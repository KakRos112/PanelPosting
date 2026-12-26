/**
 * Utilitas DOM tingkat rendah: pencarian teks, klik realistis, menunggu elemen,
 * mengenali checkbox/radio/dropdown, dan mengetik ke input React.
 */
(function () {
  'use strict';
  const NS = (globalThis.FBAA = globalThis.FBAA || {});
  if (NS.dom) return;

  const OWN_HOST_ID = 'fbaa-overlay-host';
  const SHIELD_HOST_ID = 'fbaa-shield-host';

  const SEL = {
    CLICKABLE:
      '[role=button],[role=radio],[role=checkbox],[role=option],[role=menuitem],[role=menuitemradio],' +
      '[role=menuitemcheckbox],[role=combobox],[role=switch],[role=tab],button,a,label,input,select',
    RADIO: 'input[type=radio],[role=radio],[role=menuitemradio]',
    // Termasuk opsi dropdown multi-pilih (role=option dengan aria-selected/aria-checked)
    CHECK:
      'input[type=checkbox],[role=checkbox],[role=menuitemcheckbox],[role=switch],' +
      '[role=option][aria-selected],[role=option][aria-checked]',
    TRIGGER: '[role=combobox],[aria-haspopup]:not(a)',
    TEXT_INPUT:
      'input:not([type=hidden]):not([type=radio]):not([type=checkbox]):not([type=button]):not([type=submit]),textarea',
  };
  SEL.TOGGLE = `${SEL.RADIO},${SEL.CHECK}`;

  class AbortedError extends Error {
    constructor() {
      super('Dihentikan oleh pengguna');
      this.name = 'AbortedError';
    }
  }

  const norm = (s) => (s || '').replace(/\s+/g, ' ').trim();

  function sleep(ms, signal) {
    return new Promise((resolve, reject) => {
      if (signal?.aborted) return reject(new AbortedError());
      const onAbort = () => {
        clearTimeout(timer);
        reject(new AbortedError());
      };
      const timer = setTimeout(() => {
        signal?.removeEventListener('abort', onAbort);
        resolve();
      }, ms);
      signal?.addEventListener('abort', onAbort, { once: true });
    });
  }

  function isVisible(el) {
    if (!el || !el.isConnected) return false;
    const r = el.getBoundingClientRect();
    if (r.width === 0 && r.height === 0) return false;
    const cs = getComputedStyle(el);
    return cs.visibility !== 'hidden' && cs.display !== 'none';
  }

  /**
   * Elemen ada di halaman dan tidak disembunyikan (display/visibility/opacity), walau sedang
   * di luar layar dan belum digambar (content-visibility: auto). Sama seperti yang ditemukan Ctrl+F.
   */
  function isPresent(el) {
    if (!el || !el.isConnected) return false;
    if (typeof el.checkVisibility === 'function') {
      return el.checkVisibility({ checkOpacity: true, checkVisibilityCSS: true });
    }
    const cs = getComputedStyle(el);
    return cs.display !== 'none' && cs.visibility !== 'hidden' && el.getClientRects().length > 0;
  }

  function inViewport(el) {
    const r = el.getBoundingClientRect();
    return r.bottom > 0 && r.right > 0 && r.top < innerHeight && r.left < innerWidth;
  }

  /**
   * Scroll langsung ke elemen (seperti Ctrl+F) lalu tunggu sampai digambar browser.
   * Tidak melakukan apa-apa bila elemen sudah tampil di layar.
   */
  async function reveal(el, signal, timeout = 1500) {
    if (isVisible(el) && inViewport(el)) return el;
    el.scrollIntoView({ block: 'center', inline: 'nearest', behavior: 'instant' });
    await waitFor(() => isVisible(el) && inViewport(el), { timeout, interval: 50, signal });
    return el;
  }

  const isOwn = (el) => !!el.closest?.(`#${OWN_HOST_ID},#${SHIELD_HOST_ID}`);

  /** Elemen (termasuk yang di luar layar) yang teksnya sama persis (exact) atau mengandung (exact=false). */
  function findAllText(text, { root = document.body, exact = true } = {}) {
    const needle = norm(text).toLowerCase();
    if (!needle) return [];
    const hit = (v) => (exact ? v === needle : v.includes(needle));
    const out = [];

    const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
    let node;
    while ((node = walker.nextNode())) {
      const v = norm(node.nodeValue).toLowerCase();
      if (v && hit(v)) {
        const el = node.parentElement;
        if (el && !isOwn(el) && isPresent(el)) out.push(el);
      }
    }
    // Dropdown sering berupa input readonly yang menampilkan nilai sebagai value
    for (const inp of root.querySelectorAll('input[readonly],input[type=button]')) {
      if (hit(norm(inp.value).toLowerCase()) && isPresent(inp)) out.push(inp);
    }
    return out;
  }

  const clickable = (el) => el.closest(SEL.CLICKABLE) || el;

  function realClick(el) {
    if (!el) return false;
    el.scrollIntoView({ block: 'center', inline: 'nearest' });
    // Checkbox/radio asli: click() saja agar status tidak terbalik dua kali.
    // Input teks tetap dapat urutan pointer/mouse lengkap (typeahead sering mendengar mousedown).
    if (el.tagName === 'INPUT' && /^(checkbox|radio)$/i.test(el.type)) {
      el.click();
      return true;
    }
    const r = el.getBoundingClientRect();
    const base = {
      bubbles: true,
      cancelable: true,
      view: window,
      button: 0,
      clientX: r.left + r.width / 2,
      clientY: r.top + r.height / 2,
    };
    el.dispatchEvent(new PointerEvent('pointerdown', { ...base, pointerType: 'mouse' }));
    el.dispatchEvent(new MouseEvent('mousedown', base));
    el.dispatchEvent(new PointerEvent('pointerup', { ...base, pointerType: 'mouse' }));
    el.dispatchEvent(new MouseEvent('mouseup', base));
    el.dispatchEvent(new MouseEvent('click', base));
    return true;
  }

  async function waitFor(fn, { timeout = 8000, interval = 150, signal } = {}) {
    const end = Date.now() + timeout;
    for (;;) {
      if (signal?.aborted) throw new AbortedError();
      const v = fn();
      if (v) return v;
      if (Date.now() >= end) return null;
      await sleep(interval, signal);
    }
  }

  const isScrollable = (el) => {
    if (!el || isOwn(el) || el.clientHeight < 150 || el.scrollHeight <= el.clientHeight + 20) return false;
    if (el === document.scrollingElement) return true;
    const oy = getComputedStyle(el).overflowY;
    return oy === 'auto' || oy === 'scroll' || oy === 'overlay';
  };

  /**
   * Area scroll utama: yang ada di tengah layar (mis. kolom form Ads Manager),
   * bila tidak ada pakai area scroll terbesar, terakhir halaman itu sendiri.
   */
  function mainScroller() {
    // Lewati lapisan milik ekstensi (pelindung layar) yang menutupi halaman
    const hit = document.elementsFromPoint(innerWidth / 2, innerHeight / 2).find((e) => !isOwn(e));
    for (let el = hit; el; el = el.parentElement) {
      if (isScrollable(el)) return el;
    }
    let best = null;
    for (const el of document.querySelectorAll('div,main,section')) {
      if (isScrollable(el) && (!best || el.clientWidth * el.clientHeight > best.clientWidth * best.clientHeight)) best = el;
    }
    return best || document.scrollingElement;
  }

  /**
   * Scroll area utama sesuai perintah:
   *   "bawah" / "atas"            : satu layar (90%)
   *   "paling bawah" / "paling atas"
   *   angka piksel, mis. 600 atau -400 (negatif = ke atas)
   * Mengembalikan keterangan singkat.
   */
  async function scrollBy(command, signal) {
    const c = mainScroller();
    const cmd = norm(command).toLowerCase() || 'bawah';
    const page = Math.round(c.clientHeight * 0.9);
    const max = c.scrollHeight - c.clientHeight;
    let top;
    let label;
    if (/^paling\s*bawah$|^akhir$/.test(cmd)) [top, label] = [max, 'paling bawah'];
    else if (/^paling\s*atas$|^awal$/.test(cmd)) [top, label] = [0, 'paling atas'];
    else if (cmd === 'bawah') [top, label] = [c.scrollTop + page, `${page}px ke bawah`];
    else if (cmd === 'atas') [top, label] = [c.scrollTop - page, `${page}px ke atas`];
    else if (/^-?\d+(px)?$/.test(cmd)) {
      const px = parseInt(cmd, 10);
      [top, label] = [c.scrollTop + px, `${Math.abs(px)}px ke ${px < 0 ? 'atas' : 'bawah'}`];
    } else {
      throw new Error(`Perintah scroll "${command}" tidak dikenal (pakai: bawah, atas, paling bawah, paling atas, atau angka px)`);
    }
    const before = c.scrollTop;
    c.scrollTo({ top: Math.max(0, Math.min(max, top)), behavior: 'smooth' });
    // Tunggu animasi selesai (posisi berhenti berubah)
    let last = -1;
    await waitFor(() => {
      const same = c.scrollTop === last;
      last = c.scrollTop;
      return same;
    }, { timeout: 1500, interval: 120, signal });
    return c.scrollTop === before ? `tidak bergerak (sudah ${top > before ? 'paling bawah' : 'paling atas'})` : label;
  }

  /** Cari satu kontrol (sel) milik sebuah label dengan naik ke ancestor. */
  function controlFor(el, sel, maxUp = 6) {
    const own = el.closest(sel);
    if (own) return own;
    let p = el;
    for (let i = 0; i < maxUp && p; i++) {
      p = p.parentElement;
      if (!p) break;
      const found = p.querySelectorAll(sel);
      if (found.length === 1) return found[0];
      if (found.length > 1) return null; // ambigu
    }
    return null;
  }

  const toggleControl = (el) => (el.matches(SEL.TOGGLE) ? el : controlFor(el, SEL.TOGGLE));

  function isChecked(c) {
    if (!c) return null;
    if (c.tagName === 'INPUT') return c.checked;
    const a = c.getAttribute('aria-checked') ?? c.getAttribute('aria-selected');
    if (a != null) return a === 'true';
    const inp = c.querySelector('input[type=checkbox],input[type=radio]');
    return inp ? inp.checked : null;
  }

  const widest = (list) =>
    list.sort((a, b) => b.getBoundingClientRect().width - a.getBoundingClientRect().width)[0] || null;

  /** Dari target (mis. judul bagian), temukan tombol pembuka dropdown terdekat. */
  function resolveTrigger(el) {
    const own = el.closest(SEL.TRIGGER) || el.closest('[role=button],button');
    if (own) return own;
    let p = el;
    for (let i = 0; i < 8 && p; i++) {
      p = p.parentElement;
      if (!p) break;
      const list = [...p.querySelectorAll(SEL.TRIGGER)].filter(
        (x) => isVisible(x) && x.getBoundingClientRect().width >= 80
      );
      if (list.length) return widest(list);
    }
    return clickable(el);
  }

  /** Dari target (mis. label), temukan field input yang bisa diketik terdekat. */
  function resolveInput(el) {
    if (el.matches(SEL.TEXT_INPUT) && !el.readOnly) return el;
    const usable = (x) => isVisible(x) && !x.readOnly && !x.disabled;
    const inner = [...el.querySelectorAll(SEL.TEXT_INPUT)].find(usable);
    if (inner) return inner;
    let p = el;
    for (let i = 0; i < 6 && p; i++) {
      p = p.parentElement;
      if (!p) break;
      const found = [...p.querySelectorAll(SEL.TEXT_INPUT)].find(usable);
      if (found) return found;
    }
    return null;
  }

  /**
   * Ketik nilai ke input yang dikontrol React dan diformat otomatis (Rp, koma ribuan).
   * Dikosongkan dulu, diketik per karakter dengan kursor di akhir, lalu diverifikasi.
   */
  async function typeValue(inp, value, signal) {
    const target = String(value ?? '');
    const numeric = /^[\d\s.,]+$/.test(target);
    const digits = (s) => String(s).replace(/\D/g, '');
    const chars = numeric ? digits(target) : target;
    const matches = () => (numeric ? digits(inp.value) === chars : inp.value === target);

    const setter = Object.getOwnPropertyDescriptor(Object.getPrototypeOf(inp), 'value')?.set;
    const setRaw = (v) => {
      setter ? setter.call(inp, v) : (inp.value = v);
      inp.dispatchEvent(new Event('input', { bubbles: true }));
    };
    const caretEnd = () => {
      try { inp.setSelectionRange(inp.value.length, inp.value.length); } catch (_) { /* type=number */ }
    };

    inp.scrollIntoView({ block: 'center' });
    for (let attempt = 0; attempt < 3; attempt++) {
      inp.focus();
      await sleep(80, signal);
      try { inp.setSelectionRange(0, inp.value.length); } catch (_) { inp.select?.(); }
      document.execCommand('delete');
      if (numeric ? digits(inp.value) : inp.value) setRaw('');
      await sleep(120, signal);

      for (const ch of chars) {
        caretEnd();
        if (!document.execCommand('insertText', false, ch)) setRaw(inp.value + ch);
        await sleep(50, signal);
      }
      await sleep(200, signal);

      if (!matches()) {
        setRaw(chars);
        inp.dispatchEvent(new Event('change', { bubbles: true }));
        await sleep(200, signal);
      }
      inp.blur();
      inp.dispatchEvent(new FocusEvent('focusout', { bubbles: true }));
      await sleep(350, signal);
      if (matches()) return true;
    }
    return false;
  }

  /**
   * Ketik teks tanpa blur (untuk kotak pencarian di dropdown: blur bisa menutup popup).
   */
  async function typeText(inp, text, signal) {
    // Klik dulu seperti mouse: sebagian typeahead Facebook baru membuka daftar hasil saat field diklik
    realClick(inp);
    inp.focus();
    await sleep(80, signal);
    try { inp.setSelectionRange(0, inp.value.length); } catch (_) { inp.select?.(); }
    document.execCommand('delete');
    for (const ch of String(text)) {
      await typeChar(inp, ch);
      await sleep(40, signal);
    }
  }

  /** Kotak pencarian / typeahead (bukan field nilai biasa seperti budget). */
  const isSearchField = (x) =>
    x.type === 'search' ||
    x.getAttribute('role') === 'combobox' ||
    x.getAttribute('aria-autocomplete') != null ||
    /search|cari/i.test(`${x.placeholder || ''} ${x.getAttribute('aria-label') || ''}`);

  /** Satu karakter dengan event keyboard lengkap (keydown → input → keyup). */
  async function typeChar(inp, ch) {
    const key = ch === '\b' ? 'Backspace' : ch;
    const opts = { key, bubbles: true, cancelable: true };
    inp.dispatchEvent(new KeyboardEvent('keydown', opts));
    if (key === 'Backspace') {
      document.execCommand('delete');
    } else if (!document.execCommand('insertText', false, ch)) {
      const setter = Object.getOwnPropertyDescriptor(Object.getPrototypeOf(inp), 'value')?.set;
      setter ? setter.call(inp, inp.value + ch) : (inp.value += ch);
      inp.dispatchEvent(new InputEvent('input', { bubbles: true, data: ch, inputType: 'insertText' }));
    }
    inp.dispatchEvent(new KeyboardEvent('keyup', opts));
  }

  /**
   * Dorong typeahead agar menampilkan hasil: klik field lagi, lalu hapus & ketik ulang huruf terakhir.
   */
  async function nudgeSearch(inp, signal, step = 0) {
    if (step === 0) {
      // Klik field lagi seperti pengguna (tanpa blur: blur bisa menutup popup dropdown)
      realClick(inp);
      inp.focus();
      return;
    }
    const last = inp.value.slice(-1);
    if (!last) return;
    inp.focus();
    try { inp.setSelectionRange(inp.value.length, inp.value.length); } catch (_) { /* abaikan */ }
    await typeChar(inp, '\b');
    await sleep(120, signal);
    await typeChar(inp, last);
  }

  /** Semua input teks yang terlihat saat ini. */
  const visibleTextInputs = () =>
    [...document.querySelectorAll(SEL.TEXT_INPUT)].filter((x) => isVisible(x) && !x.readOnly && !x.disabled && !isOwn(x));

  function pressKey(key) {
    const codes = { Escape: 27, Enter: 13, Tab: 9, ArrowDown: 40, ArrowUp: 38 };
    const target = document.activeElement || document.body;
    for (const type of ['keydown', 'keyup']) {
      target.dispatchEvent(
        new KeyboardEvent(type, {
          key, code: key, keyCode: codes[key] || 0, which: codes[key] || 0, bubbles: true, cancelable: true,
        })
      );
    }
  }

  NS.dom = Object.freeze({
    OWN_HOST_ID, SHIELD_HOST_ID, SEL, AbortedError,
    norm, sleep, isVisible, isPresent, inViewport, reveal, isOwn, findAllText, clickable, realClick, waitFor, mainScroller, scrollBy,
    controlFor, toggleControl, isChecked, resolveTrigger, resolveInput, typeValue, typeText, nudgeSearch, isSearchField, visibleTextInputs, pressKey,
  });
})();
