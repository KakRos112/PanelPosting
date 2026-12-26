/**
 * Resolusi locator (xpath / css / teks) dan pembuatan kandidat XPath dari elemen yang dipilih.
 */
(function () {
  'use strict';
  const NS = globalThis.FBAA;
  if (NS.locator) return;
  const { SEL, findAllText, isVisible, isPresent, isOwn, norm } = NS.dom;

  // ---------- Resolusi ----------

  function byXPath(expr) {
    const res = document.evaluate(expr, document, null, XPathResult.ORDERED_NODE_SNAPSHOT_TYPE, null);
    const out = [];
    for (let i = 0; i < res.snapshotLength; i++) {
      const n = res.snapshotItem(i);
      const el = n.nodeType === Node.ELEMENT_NODE ? n : n.parentElement;
      if (el && !isOwn(el)) out.push(el);
    }
    return out;
  }

  const RESOLVERS = {
    xpath: (q) => byXPath(q),
    css: (q) => [...document.querySelectorAll(q)].filter((el) => !isOwn(el)),
    text: (q) => findAllText(q, { exact: true }),
    contains: (q) => findAllText(q, { exact: false }),
  };

  /** Semua elemen yang cocok. Melempar error bila sintaks locator salah. */
  function resolveAll({ by = 'text', locator }) {
    if (!locator) return [];
    const fn = RESOLVERS[by];
    if (!fn) throw new Error(`Jenis locator "${by}" tidak dikenal`);
    try {
      return fn(locator);
    } catch (e) {
      throw new Error(`Locator tidak valid: ${e.message}`);
    }
  }

  /**
   * Elemen yang cocok: utamakan yang sudah tampil di layar, bila tidak ada ambil yang
   * ada di halaman tapi di luar layar (nanti di-scroll langsung ke sana). Null bila tidak ada.
   */
  function resolve(loc) {
    const present = resolveAll(loc).filter(isPresent);
    return present.find(isVisible) || present[0] || null;
  }

  // ---------- Pembuatan kandidat XPath ----------

  function lit(s) {
    if (!s.includes('"')) return `"${s}"`;
    if (!s.includes("'")) return `'${s}'`;
    return `concat("${s.split('"').join(`",'"',"`)}")`;
  }

  /** Kembalikan expr (dengan indeks bila perlu) yang menunjuk tepat ke el, atau null. */
  function pinpoint(expr, el) {
    let list;
    try { list = byXPath(expr); } catch (_) { return null; }
    const i = list.indexOf(el);
    if (i < 0) return null;
    return list.length === 1 ? expr : `(${expr})[${i + 1}]`;
  }

  const ownText = (el) =>
    norm([...el.childNodes].filter((n) => n.nodeType === Node.TEXT_NODE).map((n) => n.nodeValue).join(' '));

  // ID buatan otomatis Facebook/React yang berubah tiap halaman dimuat: js_z6, js_115, u_0_1a, :r1a:, mount_0_0
  const looksGenerated = (id) => /^(js_|u_\d|mount_|:r)|^[:_]|:r\w+:|\d{4,}/.test(id);

  /** Nama node untuk XPath. Elemen SVG beda namespace, jadi `//svg` tidak pernah cocok di halaman HTML. */
  const nodeTest = (el) =>
    el.namespaceURI === 'http://www.w3.org/1999/xhtml' ? el.localName : `*[local-name()=${lit(el.localName)}]`;

  /** Jalur bertingkat dari `root` (tidak ikut ditulis) ke el; tanpa root = dari <html>. */
  function pathFrom(root, el) {
    const parts = [];
    for (let n = el; n && n !== root; n = n.parentElement) {
      const same = [...(n.parentElement?.children || [])].filter((s) => s.tagName === n.tagName);
      parts.unshift(same.length > 1 ? `${nodeTest(n)}[${same.indexOf(n) + 1}]` : nodeTest(n));
    }
    return '/' + parts.join('/');
  }

  const FORM_LIKE = 'input,select,textarea,[role=checkbox],[role=radio],[role=combobox],[role=switch]';

  /** Teks label terdekat yang muncul sebelum el (untuk field/checkbox). */
  function nearestLabel(el) {
    let p = el;
    for (let i = 0; i < 5 && p; i++) {
      p = p.parentElement;
      if (!p) break;
      const walker = document.createTreeWalker(p, NodeFilter.SHOW_TEXT);
      let node, last = null;
      while ((node = walker.nextNode())) {
        if (el.contains(node)) continue;
        if (!(el.compareDocumentPosition(node) & Node.DOCUMENT_POSITION_PRECEDING)) break;
        const t = norm(node.nodeValue);
        if (t && t.length <= 60) last = t;
      }
      if (last) return last;
    }
    return null;
  }

  const ATTRS = ['data-testid', 'aria-label', 'name', 'placeholder', 'title', 'alt', 'aria-placeholder', 'data-pagelet'];
  const CONTAINER_ATTRS = ['id', 'data-testid', 'data-pagelet', 'aria-label'];
  const CONTAINER_ROLES = /^(dialog|navigation|main|banner|menu|listbox|tablist|form|region|complementary)$/;
  const MAX_TEXT = 80;
  const MAX_CANDIDATES = 20;

  const stableAttr = (el, a) => {
    const v = el.getAttribute(a);
    return v && v.length <= 120 && !(a === 'id' && looksGenerated(v)) ? v : null;
  };

  /** Syarat XPath yang mengenali el dari isinya sendiri: [{ label, cond }], tanpa nama tag. */
  function selfConditions(el) {
    const out = [];
    const role = el.getAttribute('role');
    for (const a of ATTRS) {
      const v = stableAttr(el, a);
      if (v) out.push({ label: a, cond: `@${a}=${lit(v)}` });
    }
    const own = ownText(el);
    const full = norm(el.textContent);
    const text = own && own.length <= MAX_TEXT
      ? `normalize-space(text())=${lit(own)}`
      : full && full.length <= MAX_TEXT ? `normalize-space(.)=${lit(full)}` : null;
    if (text) out.push({ label: 'teks', cond: text });
    if (role) out.push(...out.map((c) => ({ label: `role + ${c.label}`, cond: `@role=${lit(role)} and ${c.cond}` })));
    return out;
  }

  /** Induk terdekat yang punya penanda stabil: [{ el, expr }], paling banyak `max`. */
  function stableContainers(el, max = 2) {
    const out = [];
    for (let p = el.parentElement; p && p !== document.body && out.length < max; p = p.parentElement) {
      const a = CONTAINER_ATTRS.find((name) => stableAttr(p, name));
      const role = p.getAttribute('role');
      if (a) out.push({ el: p, expr: `//*[@${a}=${lit(p.getAttribute(a))}]` });
      else if (CONTAINER_ROLES.test(role || '')) out.push({ el: p, expr: `//*[@role=${lit(role)}]` });
    }
    return out;
  }

  /** Elemen `tag` ke-n setelah teks label yang mendahului el. */
  function afterLabel(el, tag) {
    const label = nearestLabel(el);
    if (!label) return null;
    const anchor = `//*[normalize-space(text())=${lit(label)}]`;
    const from = byXPath(anchor)
      .filter((n) => !n.contains(el) && n.compareDocumentPosition(el) & Node.DOCUMENT_POSITION_FOLLOWING)
      .pop();
    if (!from) return null;
    const next = document.evaluate(`following::${tag}[position()<=10]`, from, null, XPathResult.ORDERED_NODE_SNAPSHOT_TYPE, null);
    for (let i = 0; i < next.snapshotLength; i++) {
      if (next.snapshotItem(i) === el) return `${anchor}/following::${tag}[${i + 1}]`;
    }
    return null;
  }

  /** el dicari dari elemen di dalamnya yang memuat teks / aria-label / alt. */
  function fromDescendant(el, tag) {
    const inner = [...el.querySelectorAll('*')].slice(0, 200).find((n) => {
      const t = ownText(n);
      return (t && t.length <= MAX_TEXT) || stableAttr(n, 'aria-label') || stableAttr(n, 'alt');
    });
    if (!inner) return null;
    let up = 0;
    for (let p = inner.parentElement; p; p = p.parentElement) {
      if (p.localName === el.localName) up++;
      if (p === el) break;
    }
    const [{ cond } = {}] = selfConditions(inner);
    return cond ? `//${nodeTest(inner)}[${cond}]/ancestor::${tag}[${up}]` : null;
  }

  /**
   * Semua cara menunjuk el, dari yang paling tahan perubahan tampilan.
   * Urutan pertama dipakai otomatis; sisanya jadi pilihan alternatif di panel.
   */
  function candidates(el) {
    const tag = nodeTest(el);
    const seen = new Set();
    const collect = (list, label, expr, target = el) => {
      const xpath = expr && pinpoint(expr, target);
      if (!xpath || seen.has(xpath)) return;
      seen.add(xpath);
      list.push({ label, xpath });
    };
    // Yang cocok tepat satu elemen didahulukan daripada yang butuh nomor urut (…)[n]
    const uniqueFirst = (list) => [...list.filter((c) => !c.xpath.startsWith('(')), ...list.filter((c) => c.xpath.startsWith('('))];

    const strong = [];
    const conditions = selfConditions(el);
    if (stableAttr(el, 'id')) collect(strong, 'id', `//*[@id=${lit(el.id)}]`);
    for (const { label, cond } of conditions) collect(strong, label, `//${tag}[${cond}]`);
    const labelled = afterLabel(el, tag);
    if (el.matches(FORM_LIKE)) collect(strong, 'relatif label', labelled);

    const others = [];
    const containers = stableContainers(el);
    const main = conditions.find((c) => c.label === 'teks') || conditions[0];
    if (main) for (const c of containers) collect(others, `dalam induk + ${main.label}`, `${c.expr}//${tag}[${main.cond}]`);
    collect(others, 'dari isi', fromDescendant(el, tag));
    collect(others, 'relatif label', labelled);

    const words = ownText(el).split(' ');
    if (words.length > 3) {
      collect(others, 'awal teks', `//${tag}[starts-with(normalize-space(text()),${lit(words.slice(0, 3).join(' '))})]`);
    }
    const href = el.getAttribute('href')?.split(/[?#]/)[0];
    if (href && href.length > 1 && href.length <= 120) collect(others, 'href', `//${tag}[starts-with(@href,${lit(href)})]`);
    const type = el.getAttribute('type');
    if (type) collect(others, 'type', `//${tag}[@type=${lit(type)}]`);

    // Tombol/tautan yang membungkus el: elemen berbeda, tapi biasanya itu yang sebenarnya diklik
    const wrappers = [];
    const wrapper = el.parentElement?.closest(SEL.CLICKABLE);
    if (wrapper) {
      const w = nodeTest(wrapper);
      for (const { label, cond } of selfConditions(wrapper)) collect(wrappers, `tombol induk: ${label}`, `//${w}[${cond}]`, wrapper);
    }

    const paths = [];
    for (const c of containers) collect(paths, 'jalur dari induk', c.expr + pathFrom(c.el, el));
    const role = el.getAttribute('role');
    if (role) collect(paths, 'role', `//${tag}[@role=${lit(role)}]`);
    collect(paths, 'absolut', pathFrom(null, el));

    const best = [...uniqueFirst(strong), ...uniqueFirst(others), ...uniqueFirst(wrappers)];
    return [...best.slice(0, MAX_CANDIDATES - paths.length), ...paths];
  }

  NS.locator = Object.freeze({ resolve, resolveAll, candidates });
})();
