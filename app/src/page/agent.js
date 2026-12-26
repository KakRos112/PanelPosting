/**
 * Perantara antara panel (Rust) dan halaman. Dijalankan di dunia terpisah (isolated world),
 * jadi tidak terlihat oleh skrip halaman. dom.js dan locator.js disalin dari ekstensi FB Autofill.
 */
(function () {
  'use strict';
  const NS = globalThis.FBAA;
  if (NS.agent) return;
  const D = NS.dom;
  const EDITABLE = '[contenteditable=""],[contenteditable="true"],[contenteditable="plaintext-only"]';
  let current = null;

  const center = (el) => {
    const r = el.getBoundingClientRect();
    return { x: r.left + r.width / 2, y: r.top + r.height / 2 };
  };

  /** Titik tengah el benar-benar mengenai el (tidak tertutup popup atau di luar area gulir). */
  function reachable(el) {
    if (!D.isVisible(el)) return false;
    const { x, y } = center(el);
    const top = document.elementFromPoint(x, y);
    return !!top && (D.clickable(el).contains(top) || top.contains(el));
  }

  const field = (el) => el.closest(EDITABLE) || el.querySelector(EDITABLE) || D.resolveInput(el);
  const isFile = (el) => el.matches('input[type=file]');
  const fileInput = (el) => (isFile(el) ? el : el.querySelector('input[type=file]') || el.closest('label')?.querySelector('input[type=file]') || null);

  /** Semua sebutan tombol, dipakai panel untuk mengenali tombol Publish. */
  function names(el) {
    const box = D.clickable(el);
    return [el, box].flatMap((e) => [e.innerText, e.value, e.getAttribute('aria-label')])
      .filter((t) => typeof t === 'string').map((t) => D.norm(t).slice(0, 80)).filter(Boolean);
  }

  function find(by, locator, mode) {
    let list;
    try {
      list = NS.locator.resolveAll({ by, locator });
    } catch (e) {
      return document.body ? { invalid: e.message } : null;
    }
    list = list.filter((el) => D.isPresent(el) || (mode === 'upload' && fileInput(el)));
    if (mode === 'type') list = list.map(field).filter(Boolean);
    const el = list.find(reachable) || list.find(D.isVisible) || list[0];
    if (!el) return null;
    current = el;
    const file = mode === 'upload' && !!fileInput(el);
    const ready = file || reachable(el);
    if (!ready) el.scrollIntoView({ block: 'center', inline: 'nearest', behavior: 'instant' });
    const box = D.clickable(el);
    return {
      ...center(el), ready, file, names: names(el),
      disabled: !!el.closest('[aria-disabled="true"],:disabled') || box.matches('[aria-disabled="true"],:disabled'),
    };
  }

  NS.agent = Object.freeze({
    find,
    element: () => current,
    file: () => current && fileInput(current),
    focused: () => {
      const a = document.activeElement;
      return !!current?.isConnected && !!a && a !== document.body && (current.contains(a) || a.contains(current));
    },
    text: () => (current?.isConnected ? (current.isContentEditable ? current.innerText : current.value) : null),
    multiline: () => !!current && (current.isContentEditable || current.tagName === 'TEXTAREA'),
    activeNames: () => (document.activeElement && document.activeElement !== document.body ? names(document.activeElement) : []),
    describe: (el) => ({ candidates: NS.locator.candidates(el), text: D.norm(el.innerText || el.getAttribute('aria-label')).slice(0, 80) }),
    page: () => ({ url: location.href, ready: document.readyState, password: !!document.querySelector('input[name=pass],input[type=password]') }),
  });
})();
