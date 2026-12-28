// Membaca halaman Google Flow. Hanya mencari dan melaporkan; klik dikirim panel lewat CDP,
// kecuali menu akun, yang juga dibaca dari tab di latar belakang.
// Sebisa mungkin memakai nama ikon dan elemen Flow, bukan tulisannya, supaya tidak bergantung pada bahasa.
(() => {
  const flat = (text) => (text || '').replace(/\s+/g, ' ').trim();
  const seen = (e) => {
    const r = e.getBoundingClientRect();
    return r.width > 0 && r.height > 0;
  };
  const text = (e) => flat(e.innerText) || flat(e.getAttribute('aria-label'));
  const all = (query, root = document) => [...root.querySelectorAll(query)].filter(seen);
  const CLICKABLE = 'button,a,[role=tab],[role=menuitem],[role=option],[role=radio]';
  /** Titik tengah elemen, atau null bila belum aktif atau sedang tertutup elemen lain. */
  const point = (e) => {
    if (!e || e.disabled || e.getAttribute('aria-disabled') === 'true') return null;
    e.scrollIntoView({ block: 'nearest' });
    const r = e.getBoundingClientRect();
    const [x, y] = [r.x + r.width / 2, r.y + r.height / 2];
    const top = document.elementFromPoint(x, y);
    return top && (e.contains(top) || top.contains(e)) ? { x, y } : null;
  };
  const match = (source) => all(CLICKABLE).find((e) => new RegExp(source, 'i').test(text(e)));
  const box = () => all('[role=textbox]')[0];
  const tile = () => all('flow-grid-tile-container').find((e) => e.querySelector('flow-video-tile'));
  const slot = () => all('.frame-trigger')[0];
  const account = () => all('flow-account-panel')[0];

  return {
    at: (source) => point(match(source)),
    checked: (source) => match(source)?.getAttribute('aria-checked') === 'true',
    /** ready, login, captcha, atau kosong bila belum selesai dimuat */
    state() {
      if (/^accounts\.google\./.test(location.hostname)) return 'login';
      if (/\/sorry\//.test(location.pathname) || all('iframe[src*="recaptcha/api2/bframe"]').length) return 'captcha';
      if (all(CLICKABLE).some((e) => /^(sign in|masuk|login)$/i.test(text(e)))) return 'login';
      return match('^grid_view ') || box() ? 'ready' : '';
    },
    project: () => (/\/project\/[\w-]+/.test(location.pathname) && box() ? location.origin + location.pathname : ''),
    summary: () => point(all('button').find((e) => /crop_\S+ x\d$/.test(text(e)))),
    summaryText: () => text(all('button').find((e) => /crop_\S+ x\d$/.test(text(e))) || document.createElement('i')),
    model: () => point(all('button').find((e) => /arrow_drop_down$/.test(text(e)) && /omni|veo/i.test(text(e)))),
    modelText: () => flat(text(all('button').find((e) => /arrow_drop_down$/.test(text(e)) && /omni|veo/i.test(text(e))) || document.createElement('i')).replace('arrow_drop_down', '')),
    seconds: () => Number(text(all('button').find((e) => /crop_\S+ x\d$/.test(text(e))) || document.createElement('i')).match(/· (\d+)\s*\D+ crop_/)?.[1] || 0),
    slider() {
      const e = document.querySelector('input[type=range]');
      e?.focus();
      return !!e && document.activeElement === e;
    },
    credits: () => Number(all('a').map(text).map((t) => t.match(/^(\d+) (kredit|credits?)$/i)?.[1]).find(Boolean) ?? -1),
    /** Buka menu akun, tempat sisa kredit ditampilkan. */
    openAccount() {
      const e = document.querySelector('a[href*="SignOutOptions"]');
      if (e && !account()) e.click();
      return !!e;
    },
    /** Tutup menu akun. Benar bila sudah tertutup. */
    closeAccount() {
      const e = account();
      e?.querySelector('button')?.click();
      return !e;
    },
    /** Sisa kredit dan keterangan kapan direset, atau null bila belum tampil. */
    balance() {
      const e = account()?.querySelector('.credits-count');
      const left = e && text(e).match(/^\d[\d.,\s]*/)?.[0].replace(/\D/g, '');
      if (!left) return null;
      const lines = account().innerText.split('\n').map(flat);
      return { left: Number(left), reset: lines.find((line) => /reset/i.test(line)) ?? '' };
    },
    slot: () => point(slot()?.querySelector('button') || slot()),
    filled: () => !!slot()?.querySelector('img'),
    option: (name) => point(all('[role=option]').find((e) => text(e).includes(name))),
    write() {
      const e = box();
      if (!e) return false;
      e.focus();
      getSelection().selectAllChildren(e);
      return true;
    },
    written: () => flat(box()?.innerText),
    go: () => point(all('button').filter((e) => text(e) === 'arrow_forward').at(-1)),
    /** Keadaan video di project ini, atau null bila belum ada kartunya. */
    video() {
      const e = tile();
      if (!e) return null;
      const pending = !!e.querySelector('flow-pending-tile');
      // Kartu yang sudah jadi hanya berisi gambar kecil; elemen videonya baru ada saat mouse di atasnya.
      const film = e.querySelector('flow-video-tile video, flow-video-tile img.thumbnail');
      return { pending, ready: !pending && !!(film?.currentSrc || film?.src), percent: flat(e.querySelector('.loading-percentage')?.innerText), text: flat(e.innerText).slice(0, 300) };
    },
    tile: () => point(tile()),
    download: () => point(tile()?.querySelector('button.download-button')) || point(tile()?.querySelector('button[aria-haspopup=menu]')),
    choice: () => {
      const items = all('[role=menuitem]');
      return point(items.find((e) => /720p/i.test(text(e)) && !/kredit|credit/i.test(text(e))) || items.find((e) => /^download /i.test(text(e))));
    },
    /** Pesan yang sedang ditampilkan Flow. */
    message: () => all('mat-snack-bar-container,[role=alert],[role=alertdialog]').map(text).filter(Boolean).join(' ').slice(0, 300),
    skip: () => (all('[role=dialog]').length ? point(all('[role=dialog] button').find((e) => /^(skip|lewati)$/i.test(text(e)))) : null),
  };
})()
