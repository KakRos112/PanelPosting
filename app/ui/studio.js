/** Mesin Rupa Studio dan tabnya. Halamannya dimuat di dalam panel; mesinnya dinyalakan panel sendiri. */
const { invoke } = window.__TAURI__.core;
const $ = (id) => document.getElementById(id);

export function createStudio({ icon, hint, notice, presetSent, makeVideos, posts }) {
  let now = { state: 'start', error: '', port: 0 };
  let open = false; // tab Studio sedang dibuka
  let wanted = false; // tab yang memerlukan Studio sedang dibuka
  let frame = null;
  let loaded = null; // selesai setelah halamannya termuat
  let needed = false; // formulirnya diminta tab lain, jadi halamannya dimuat walaupun tabnya belum dibuka
  const asked = new Map(); // permintaan isi formulir yang belum dijawab
  const listeners = [];
  const address = () => `http://127.0.0.1:${now.port}`;
  const night = matchMedia('(prefers-color-scheme: dark)');
  const theme = () => document.documentElement.dataset.theme || (night.matches ? 'dark' : 'light');
  let told = '';
  const tell = () => frame?.contentWindow?.postMessage({ studioShown: open && !document.hidden, theme: theme() }, address());
  /** Status posting dikirim saat halamannya baru dimuat atau isinya berubah. */
  function tellPosts(fresh = false) {
    if (!frame || !open) return;
    const list = posts();
    const key = JSON.stringify(list);
    if (key === told && !fresh) return;
    told = key;
    frame.contentWindow?.postMessage({ posts: list }, address());
  }

  function draw() {
    const { state, error } = now;
    $('studioBar').hidden = !wanted || state === 'on';
    $('studioNote').textContent = state === 'start' ? 'Rupa Studio sedang dinyalakan…' : error || 'Rupa Studio berhenti. Gambar dan prompt belum bisa dibuat.';
    $('studioNote').classList.toggle('warn', state === 'off');
    $('studioButton').hidden = state !== 'off';
    $('studioOutside').hidden = !open || state !== 'on';
    // Setelah mesinnya mati, halaman lama tidak berguna lagi dan dimuat ulang saat menyala.
    if (state !== 'on') {
      frame?.remove();
      frame = null;
    } else if ((open || needed) && !frame) {
      frame = document.createElement('iframe');
      frame.title = 'Rupa Studio';
      frame.allow = 'clipboard-read; clipboard-write; autoplay';
      loaded = new Promise((done) => {
        frame.onload = () => {
          tell();
          tellPosts(true);
          done();
        };
      });
      frame.src = `${address()}/?tema=${theme()}`;
      $('studioPane').append(frame);
    }
  }
  async function check() {
    const next = await invoke('studio_state');
    const changed = next.state !== now.state;
    now = next;
    draw();
    if (changed) listeners.forEach((run) => run(now.state));
  }
  const guard = (work) => work.catch((error) => notice(String(error), 'fail'));

  $('studioButton').replaceChildren(icon('play'), 'Nyalakan Studio');
  hint($('studioButton'), 'Nyalakan Studio', 'Nyalakan mesin Rupa Studio sekali lagi.');
  $('studioButton').onclick = async () => {
    const started = invoke('studio_start').catch(() => {}); // alasannya dibaca lewat studio_state
    now = { ...now, state: 'start' };
    draw();
    await started;
    await guard(check());
  };
  $('studioOutside').onclick = () => guard(invoke('studio_link', { url: `${address()}/` }));

  window.addEventListener('message', (event) => {
    if (!frame || event.source !== frame.contentWindow || event.origin !== address() || event.data?.from !== 'studio') return;
    if (typeof event.data.open === 'string') guard(invoke('studio_link', { url: event.data.open }));
    if (event.data.preset) presetSent();
    asked.get(event.data.settings)?.(event.data);
    if (Array.isArray(event.data.videos)) makeVideos(event.data.videos.map(String));
  });
  document.addEventListener('visibilitychange', tell);
  new MutationObserver(tell).observe(document.documentElement, { attributeFilter: ['data-theme'] });
  night.addEventListener('change', tell);
  setInterval(() => {
    tellPosts();
    if (now.state === 'start' || (wanted && !document.hidden)) check().catch(() => {});
  }, 1500);
  guard(check());

  /** Kirim isi formulir Studio saat ini ke mesinnya. Hasilnya nomor kiriman itu. */
  async function settings() {
    await check();
    if (now.state !== 'on') throw 'Rupa Studio belum menyala.';
    needed = true;
    draw();
    const key = crypto.randomUUID();
    let late;
    try {
      const reply = await new Promise((done, fail) => {
        late = setTimeout(() => fail('Halaman Studio tidak menjawab. Buka tab Studio, lalu coba lagi.'), 20000);
        asked.set(key, done);
        loaded.then(() => frame?.contentWindow?.postMessage({ giveSettings: key }, address()));
      });
      if (reply.error) throw reply.error;
      return reply.id;
    } finally {
      clearTimeout(late);
      asked.delete(key);
    }
  }

  return {
    settings,
    /** Tampilkan formulirnya, bukan Daftar produk atau halaman lain. Tab Studio harus sudah dibuka. */
    openForm: () => loaded?.then(() => frame?.contentWindow?.postMessage({ openForm: true }, address())),
    state: () => now.state,
    check,
    changed: (run) => listeners.push(run),
    show(name) {
      open = name === 'studio';
      wanted = open || name === 'make';
      document.body.classList.toggle('studio', open);
      draw();
      tell();
      tellPosts();
      if (wanted) guard(check());
    },
  };
}
