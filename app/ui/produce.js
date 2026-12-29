/** Tab Produksi: pilih produk Rupa Studio, lalu panel membuat gambar, video Flow, dan lagunya satu per satu. */
const { invoke, convertFileSrc } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const $ = (id) => document.getElementById(id);

const ACTIVE = ['queued', 'image', 'review', 'flow', 'music', 'check'];
const STAGES = {
  queued: ['Menunggu giliran', 'blue'], image: ['Membuat gambar', 'blue'], review: ['Periksa gambarnya', 'amber'], flow: ['Membuat video', 'blue'],
  music: ['Memasang lagu', 'blue'], done: ['Selesai', 'green'], failed: ['Gagal', 'red'], check: ['Perlu dicek di Flow', 'amber'],
};
const PRICE = 3;
const fileName = (path) => path.split('\\').pop();

export function createProduce({ showTab, el, icon, hint, notice, submit, menu, dragPick, studio, copier, thumb, openFilm, closeOutside, videosChanged }) {
  let products = [];
  let book = { presets: [], flows: [], items: {} };
  let now = {};
  let open = false;
  /** Kabar antrean yang baru selesai, tampil sampai ditutup atau antrean berikutnya berjalan. */
  let over = null;
  let today = '';
  const picked = new Set();
  const arrived = new Set(); // produk yang datang selagi panel terbuka
  const images = new Map(); // gambar kecil yang sudah dibaca
  const item = (id) => book.items[id] ?? { stage: 'draft' };
  const flowOf = (id) => book.flows.find((f) => f.id === (item(id).flow || book.flow));
  /** Sudah dibayar di akun ini dan belum diambil, jadi akunnya tidak bisa diganti. */
  const bound = (id) => !!item(id).clicked && item(id).stage !== 'done';
  /** Akun yang sedang dicek kreditnya. */
  const checking = new Set();
  const credits = (f) => (checking.has(f.id) ? 'mengecek…' : f.signed_out ? 'belum login' : f.credits == null ? '' : `${f.credits.toLocaleString('id-ID')} kredit`);
  const withCredits = (f) => [f.name, credits(f)].filter(Boolean).join(' · ');
  const checkedAt = (f) => (f.signed_out ? 'Akun ini belum login di Chrome panel ini. Klik Buka jendelanya untuk login, lalu Cek kredit.' : f.credits == null ? 'Kredit belum dicek.' : `${[f.reset, `Dicek ${new Date(f.checked).toLocaleString('id-ID', { day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit' })}`].filter(Boolean).join('. ')}.`);
  const presetOf = (id) => book.presets.find((p) => p.id === (item(id).used || item(id).preset || book.preset));

  function take(state) {
    const before = now.running;
    ({ book, now } = state);
    draw();
    // Gambar yang baru jadi belum ada di daftar yang terakhir dibaca.
    if (open && before && !now.running) refresh().catch(() => {});
  }
  /** Jalankan perintah; galatnya tampil di panel. */
  const ask = async (command, args) => {
    try {
      const state = await invoke(command, args);
      if (state?.book) take(state);
    } catch (error) {
      notice(String(error), 'fail');
    }
  };

  function picture(kind, id, alt) {
    const node = el('img', { className: 'thumb', alt, draggable: false });
    const key = `${kind}-${id}`;
    if (images.has(key)) node.src = images.get(key);
    else watch.observe(Object.assign(node, { load: async () => {
      const url = await invoke('produce_image', { kind, id }).catch(() => '');
      if (url) images.set(key, (node.src = url));
    } }));
    return node;
  }
  // Hanya yang terlihat yang dibaca.
  const watch = new IntersectionObserver((list) => {
    for (const { target, isIntersecting } of list) {
      if (!isIntersecting) continue;
      watch.unobserve(target);
      target.load();
    }
  });

  // ---------- Daftar ----------
  const waiting = (p) => !p.videos.length && item(p.id).stage === 'draft';
  const kinds = {
    bare: (p) => waiting(p) && !p.images.length,
    check: (p) => item(p.id).stage === 'review',
    ready: (p) => waiting(p) && p.images.length > 0,
    active: (p) => [...ACTIVE, 'failed'].includes(item(p.id).stage) && item(p.id).stage !== 'review',
    done: (p) => item(p.id).stage === 'done' || (p.videos.length > 0 && item(p.id).stage === 'draft'),
    all: () => true,
  };
  const EMPTY = {
    bare: 'Semua produk sudah punya gambar. Lanjutkan di Siap dibuat video.', check: 'Tidak ada gambar yang menunggu diperiksa.',
    ready: 'Belum ada gambar yang siap. Buat dulu dari Belum ada gambar.', active: 'Antrean kosong.',
  };
  let kind = 'bare';
  function list() {
    const words = $('makeSearch').value.toLowerCase().split(/\s+/).filter(Boolean);
    const found = products.filter((p) => kinds[kind](p) && words.every((w) => `${p.code} ${p.title}`.toLowerCase().includes(w)));
    const made = (p) => p.videos[0]?.time ?? 0;
    const turn = $('makeSort').value === 'old' ? -1 : 1;
    return kind === 'done' ? found.sort((a, b) => turn * (made(b) - made(a))) : found;
  }
  const free = (p) => !ACTIVE.includes(item(p.id).stage);
  /** Di Periksa gambar, yang dicentang adalah gambar yang menunggu diputuskan. */
  const tickable = (p) => (kind === 'check' ? kinds.check(p) : free(p));
  const chosen = () => products.filter((p) => picked.has(p.id));

  // ---------- Gambar ----------
  const imageKey = (image) => `${image.job}-${image.index}`;
  /** Gambar yang akan dijadikan video, atau kosong bila ada beberapa dan belum dipilih. */
  function imageOf(p) {
    const it = item(p.id);
    return p.images.find((i) => i.job === it.job && i.index === (it.pick ?? 0)) ?? (p.images.length === 1 ? p.images[0] : null);
  }
  async function showImage(p, image) {
    photo = null;
    try {
      $('photoLarge').src = await invoke('produce_image', { kind: 'besar', id: imageKey(image) });
      $('photoLarge').alt = `Gambar ${p.code}`;
      $('photoTitle').textContent = `${p.code} · ${p.title}`;
      $('photoMove').hidden = true;
      if (!$('photoDialog').open) $('photoDialog').showModal();
    } catch (error) {
      notice(String(error), 'fail');
    }
  }
  /** Pilih satu dari beberapa gambar untuk tiap produk, lalu teruskan ke `then`. */
  function choose(list, then) {
    const box = $('pickDialog');
    $('pickList').replaceChildren(...list.map((p) => {
      const now = imageOf(p) ?? p.images[0];
      return el('fieldset', {}, el('legend', { textContent: `${p.code} ${p.title}` }), ...p.images.map((image, i) => el('label', {},
        el('input', { type: 'radio', name: p.id, value: imageKey(image), checked: image === now, ariaLabel: `Gambar ${i + 1} ${p.code}` }), picture('gambar', imageKey(image), ''))));
    }));
    submit(box, async () => {
      take(await adopt(list.map((p) => [p, p.images.find((i) => imageKey(i) === $('pickList').querySelector(`input[name="${p.id}"]:checked`).value)])));
      // Setelah dialog ini tertutup.
      if (then) setTimeout(then);
    });
  }
  const adopt = (pairs) => invoke('produce_use', { picks: pairs.map(([p, image]) => ({ id: p.id, ...image })) });
  /** Gambar yang akan dipakai di daftar Siap dibuat video. */
  function imageCell(p) {
    const image = imageOf(p);
    const many = p.images.length > 1;
    const button = el('button', { type: 'button', className: 'photo-open', onclick: () => (many ? choose([p]) : showImage(p, image)) }, picture('gambar', imageKey(image ?? p.images[0]), ''));
    return hint(button, many ? `Pilih gambar ${p.code}` : `Perbesar gambar ${p.code}`, many ? `${p.images.length} gambar. Klik untuk memilih yang dijadikan video.` : 'Gambar ini yang dijadikan video.');
  }
  async function decide(list, action) {
    for (const p of list) await ask('produce_act', { id: p.id, action });
    picked.clear();
    draw();
  }
  /** Kredit yang mulai terpakai bila gambarnya disetujui. Yang hanya dibuatkan gambar belum memakai apa pun. */
  const costNow = (p) => (item(p.id).goal === 'image' ? 0 : cost(p.id));
  /** Gambar yang menunggu diperiksa, berjejer. */
  function card(p) {
    const it = item(p.id);
    const tick = el('input', { type: 'checkbox', className: 'tick', checked: picked.has(p.id), ariaLabel: `Pilih ${p.code}`, onchange: () => {
      if (tick.checked) picked.add(p.id);
      else picked.delete(p.id);
      showBar();
    } });
    const large = hint(el('button', { type: 'button', className: 'shot', onclick: () => review(p) }, picture('besar', `${it.job}-${it.pick ?? 0}`, `Gambar ${p.code}`)), `Perbesar gambar ${p.code}`, 'Lihat besar, lalu setujui atau buat ulang.');
    const yes = hint(el('button', { type: 'button', className: 'main', onclick: () => decide([p], 'approve') }, icon('check'), costNow(p) ? `Setujui (${costNow(p)} kredit)` : 'Setujui'), `Setujui ${p.code}`, costNow(p) ? 'Lanjut membuat videonya di Flow.' : 'Masuk ke Siap dibuat video. Belum memakai kredit.');
    const redo = act(`Buat ulang ${p.code}`, 'arrows-clockwise', 'Minta gambar baru. Tidak memakai kredit Flow.', () => decide([p], 'redraw'));
    const out = act(`Keluarkan ${p.code}`, 'x', 'Keluarkan dari pemeriksaan. Gambarnya tetap ada di Rupa Studio.', () => decide([p], 'remove'));
    return el('li', {}, tick, large, hint(el('p', {}, el('strong', { textContent: p.code }), ` ${p.title}`), p.code, p.title), el('div', { className: 'acts' }, yes, redo, out));
  }

  // ---------- Foto, video, dan waktu ----------
  const exact = (time) => new Date(time).toLocaleString('id-ID', { weekday: 'long', day: 'numeric', month: 'long', year: 'numeric', hour: '2-digit', minute: '2-digit' });
  function ago(time) {
    const minutes = Math.floor((Date.now() - time) / 60000);
    if (minutes < 1) return 'baru saja';
    if (minutes < 60) return `${minutes} menit lalu`;
    if (minutes < 1440) return `${Math.floor(minutes / 60)} jam lalu`;
    if (minutes < 10080) return `${Math.floor(minutes / 1440)} hari lalu`;
    return new Date(time).toLocaleDateString('id-ID', { day: 'numeric', month: 'short', year: 'numeric' });
  }
  /** Kapan videonya jadi, atau kapan produknya masuk bila belum ada video. */
  function age(p) {
    const [film] = p.videos;
    if (film?.time) return [`Video jadi ${ago(film.time)}`, exact(film.time)];
    if (!p.created) return null;
    if (p.about) return [`Ditambahkan sekitar ${new Date(p.created).toLocaleDateString('id-ID', { day: 'numeric', month: 'short' })}`, 'Perkiraan. Waktu persisnya belum dicatat saat produk ini masuk.'];
    return [`Ditambahkan ${ago(p.created)}`, exact(p.created)];
  }

  let photo = null; // produk dan nomor foto yang sedang dibuka
  async function showPhoto(p, index) {
    const mine = (photo = { p, index });
    $('photoTitle').textContent = `${p.code} · ${p.title}`;
    $('photoMove').hidden = p.photos < 2;
    $('photoCount').textContent = `${index + 1} dari ${p.photos}`;
    try {
      const url = await invoke('produce_photo', { id: p.id, index });
      if (photo !== mine) return;
      $('photoLarge').src = url;
      $('photoLarge').alt = `Foto ${p.code}`;
      if (!$('photoDialog').open) $('photoDialog').showModal();
    } catch (error) {
      if (photo === mine) notice(String(error), 'fail');
    }
  }
  const turn = (by) => photo && photo.p.photos > 1 && showPhoto(photo.p, (photo.index + by + photo.p.photos) % photo.p.photos);
  $('photoBack').onclick = () => turn(-1);
  $('photoNext').onclick = () => turn(1);
  $('photoDialog').addEventListener('keydown', (event) => {
    if (event.key === 'ArrowLeft') turn(-1);
    if (event.key === 'ArrowRight') turn(1);
  });
  $('photoDialog').addEventListener('close', () => {
    photo = null;
    $('photoLarge').removeAttribute('src');
  });
  closeOutside($('photoDialog'));

  /** Gambar kecil video terbaru. Bila videonya lebih dari satu, yang diputar dipilih dulu. */
  function filmOf(p) {
    if (!p.videos.length) return el('span');
    const picture = el('img', { className: 'thumb', alt: '', draggable: false });
    watch.observe(Object.assign(picture, { load: () => thumb(p.videos[0]).then((src) => (picture.src = src), () => {}) }));
    const button = el('button', { type: 'button', className: 'film-open', onclick: (event) => {
      if (p.videos.length < 2) return openFilm(p.videos[0].path, p.videos[0].time);
      event.stopPropagation();
      const at = button.getBoundingClientRect();
      menu(at.left, at.bottom + 4, p.videos.map((v) => [fileName(v.path), () => openFilm(v.path, v.time), false, 'play', false, '', exact(v.time)]));
    } }, picture, icon('play'));
    return hint(button, `Putar video ${p.code}`, p.videos.length > 1 ? `${p.videos.length} video. Klik untuk memilih.` : fileName(p.videos[0].path));
  }

  function act(name, iconName, info, run) {
    return hint(el('button', { type: 'button', className: 'only', onclick: run }, icon(iconName)), name, info);
  }
  function row(p) {
    const it = item(p.id);
    const tick = el('input', { type: 'checkbox', className: 'tick', checked: picked.has(p.id), disabled: !free(p), ariaLabel: `Pilih ${p.code}`, onchange: () => {
      if (tick.checked) picked.add(p.id);
      else picked.delete(p.id);
      showBar();
    } });
    hint(tick, `Pilih ${p.code}`, 'Centang satu atau beberapa, atau tahan dan seret mouse.');
    const [label, color] = it.stage === 'draft' ? (p.videos.length ? [`Sudah ada ${p.videos.length} video`, 'green'] : !p.images.length ? ['Belum ada gambar', ''] : imageOf(p) ? ['Gambar siap', 'green'] : [`Pilih dari ${p.images.length} gambar`, 'amber']) : STAGES[it.stage];
    const live = now.running && now.item === p.id;
    const own = [it.music && `lagu ${fileName(it.music)}`, book.flows.length > 1 && it.stage !== 'draft' && flowOf(p.id)?.name].filter(Boolean).join(', ');
    const note = it.error || (live ? now.text : now.ahead === p.id ? now.ahead_text : it.stage === 'done' ? fileName(it.out) : own);
    const since = age(p);
    const isNew = arrived.has(p.id) && it.stage === 'draft' && !p.videos.length;
    const text = el('p', { className: 'note' }, ...(isNew ? [el('span', { className: 'badge blue', textContent: 'Baru' }), ' · '] : []), el('span', { className: `badge ${color}`, textContent: label }), ...(since ? [' · ', hint(el('span', { className: 'since', textContent: since[0] }), ...since)] : []), note ? ` · ${note}` : '');
    if (it.error) hint(text, label, it.error);
    const acts = el('div', { className: 'acts' });
    const send = (action) => () => ask('produce_act', { id: p.id, action });
    if (it.stage === 'review') acts.append(act('Periksa gambar', 'eye', 'Lihat gambarnya, lalu setujui atau buat ulang.', () => review(p)));
    if (it.stage === 'check') {
      acts.append(act('Cek lagi', 'arrows-clockwise', 'Buka lagi project ini di Flow, lalu unduh videonya bila sudah jadi. Tanpa kredit baru.', send('resume')));
      acts.append(act('Buat ulang', 'film-strip', 'Untuk video yang memang tidak ada di Flow. Memakai kredit lagi.', () => confirm(`Buat ulang ${p.code}?`, `Pastikan videonya memang tidak ada di Flow. Membuat ulang memakai ${cost(p.id)} kredit lagi.`, 'Buat ulang', () => invoke('produce_act', { id: p.id, action: 'again' }).then(take))));
    }
    if (!['image', 'flow', 'music'].includes(it.stage)) acts.append(act(`Atur ${p.code}`, 'pencil-simple', 'Pakai lagu atau akun Flow lain khusus untuk produk ini.', () => tune(p)));
    if (['queued', 'review', 'check', 'failed'].includes(it.stage)) {
      acts.append(act('Keluarkan', 'x', 'Keluarkan dari antrean. Gambar dan video yang sudah dibuat tidak dihapus dari Rupa Studio atau Flow.', () =>
        it.clicked && it.goal !== 'song' ? confirm(`Keluarkan ${p.code}?`, 'Videonya sudah dibuat di Flow dan kreditnya sudah terpakai. Setelah dikeluarkan, menjalankannya lagi berarti membuat video baru.', 'Keluarkan', () => invoke('produce_act', { id: p.id, action: 'remove' }).then(take)) : send('remove')()));
    }
    const large = hint(el('button', { type: 'button', className: 'photo-open', onclick: () => showPhoto(p, 0) }, picture('produk', p.id, '')), `Perbesar foto ${p.code}`, p.photos > 1 ? `${p.photos} foto produk.` : 'Lihat foto produknya.');
    const copy = hint(el('button', { type: 'button', className: 'copy-title' }), `Salin judul ${p.code}`, 'Salin judul produk ini.');
    copier(copy, () => p.title);
    const title = el('div', { className: 'title' }, hint(el('p', {}, el('strong', { textContent: p.code }), ` ${p.title}`), p.code, p.title), copy);
    return el('li', { className: live ? 'running' : '' }, tick, large, ...(withFilms() ? [filmOf(p)] : kind === 'ready' ? [imageCell(p)] : []), el('div', {}, title, text), acts);
  }

  /** Saringan ini berisi produk yang sudah ada videonya, jadi kolom videonya ditampilkan. */
  const withFilms = () => ['done', 'all'].includes(kind);
  let shown = '';
  function draw() {
    if (!open) return;
    drawNow();
    for (const [name, button] of Object.entries(filters)) {
      button.setAttribute('aria-pressed', name === kind);
      button.querySelector('b').textContent = products.filter(kinds[name]).length;
    }
    filters.check.classList.toggle('call', products.some(kinds.check));
    for (const id of picked) if (!products.some((p) => p.id === id && tickable(p))) picked.delete(id);
    const account = book.flows.find((f) => f.id === book.flow);
    $('makeAccount').querySelector('span').textContent = `Flow: ${account?.name ?? ''}`;
    $('makeAccount').querySelector('b').textContent = account ? credits(account) : '';
    if (account) hint($('makeAccount'), `Akun Flow: ${withCredits(account)}`, `${checkedAt(account)} Klik untuk cek kredit, pilih akun bawaan, tambah akun, atau login.`);
    $('makeNote').textContent = `Lagu ${book.rotation?.length > 1 ? `${book.rotation.length} pilihan bergantian` : book.rotation?.length ? fileName(book.rotation[0]) : book.songs ? 'bergantian dari folder' : 'belum dipilih'} · Disimpan ke ${book.target || today}`;
    $('makeSort').hidden = kind !== 'done';
    const rows = list();
    // Digambar ulang hanya bila isinya berubah, supaya klik dan tooltip tidak terputus tiap persen kemajuan.
    const live = $('makes').querySelector('li.running .note');
    const key = JSON.stringify([rows, rows.map((p) => [item(p.id), age(p)?.[0]]), kind, now.running && now.item, now.ahead, now.ahead_text, book.preset, book.presets.length, book.flow, book.flows]);
    if (key === shown) {
      if (live && !item(now.item).error) live.lastChild.textContent = ` · ${now.text}`;
      return showBar();
    }
    shown = key;
    const top = $('makes').scrollTop;
    $('makes').classList.toggle('films', withFilms() || kind === 'ready');
    $('makes').classList.toggle('cards', kind === 'check');
    $('makes').replaceChildren(...rows.map((p) => {
      const line = (kind === 'check' ? card : row)(p);
      // Hanya yang bisa dicentang yang ikut terpilih saat diseret.
      if (tickable(p)) line.dataset.id = p.id;
      return line;
    }));
    if (!rows.length) $('makes').append(el('li', { className: 'empty', textContent: products.length ? (!$('makeSearch').value && EMPTY[kind]) || 'Tidak ada produk di saringan ini.' : studio.state() !== 'on' ? 'Rupa Studio belum menyala.' : 'Belum ada produk. Tambahkan dulu dari Shopee ke Rupa Studio.' }));
    $('makes').scrollTop = top;
    showBar();
  }

  const count = () => ($('makeCount').textContent = `${picked.size} dipilih`);
  function showBar() {
    // Bilahnya menunggu seretan selesai, supaya daftarnya tidak bergeser di bawah mouse.
    if (!$('lasso').hidden) return;
    $('makeBar').hidden = !picked.size;
    count();
    const list0 = chosen();
    const checking = kind === 'check';
    $('makeYes').hidden = $('makeRedo').hidden = !checking;
    $('makeRun').hidden = $('makeDraw').hidden = checking;
    $('makeSong').hidden = checking || !list0.length || !list0.every(swappable);
    // Tombol utamanya langkah berikutnya untuk saringan ini.
    $('makeDraw').classList.toggle('main', kind === 'bare');
    $('makeRun').classList.toggle('main', kind !== 'bare');
    const name = kind === 'bare' ? 'Langsung sampai video' : 'Buat video';
    $('makeRun').lastChild.textContent = name;
    $('makeRun').setAttribute('aria-label', name);
    $('makes').querySelectorAll('.tick').forEach((tick, i) => (tick.checked = picked.has(list()[i]?.id)));
  }

  dragPick($('makes'), picked, 'id', '.acts', { count, cancel: showBar, done: showBar });

  /** Bilah kemajuan, atau alasan antrean ditahan. */
  function drawNow() {
    const queued = Object.values(book.items).filter((i) => i.stage === 'queued');
    const waiting = queued.length;
    // Variasi lain menunggu gambar contohnya disetujui, lalu jalan sendiri.
    const example = (i) => (i.twin && !i.job && !i.clicked && item(i.twin).stage === 'review' ? i.twin : '');
    const held = waiting > 0 && queued.every(example) ? products.find((p) => p.id === example(queued[0]))?.code ?? 'contohnya' : '';
    const code = products.find((p) => p.id === now.item)?.code ?? '';
    if (now.running) over = null;
    const ended = !waiting && !now.halt ? over : null;
    $('makeNow').hidden = !now.running && !waiting && !now.halt && !ended;
    $('makeNow').classList.toggle('held', !now.running && !ended?.good);
    $('makeNow').classList.toggle('over', !!ended?.good);
    const stopped = now.halt || (held ? `Setujui dulu gambar ${held}. Variasi lainnya mengikuti gambar itu.` : waiting ? 'Antrean belum dilanjutkan.' : '');
    $('makeText').textContent = now.running ? `${code} ${now.text}`.trim() : ended?.text ?? stopped;
    const ahead = now.ahead && products.find((p) => p.id === now.ahead)?.code;
    $('makeLeft').textContent = [ahead && `Sambil menyiapkan gambar ${ahead}`, waiting && `${waiting} menunggu`].filter(Boolean).join(' · ');
    $('makeStop').hidden = !now.running;
    $('makeResume').hidden = now.running || !waiting || (!!held && !now.halt);
    $('makeFlow').hidden = !!ended || (now.running && !now.flow);
    $('makeResult').hidden = !ended?.good;
    $('makeOver').hidden = !ended;
    $('makeLock').hidden = !now.flow || !now.unlocked;
  }

  // ---------- Dialog ----------
  /** Kreditnya berubah selagi dialog terbuka, misalnya karena gayanya berdurasi lain. */
  let confirmNeed = () => {};
  /** `need`: kredit yang dibutuhkan. Bila ada, akun Flow bisa dipilih dan pilihannya diteruskan ke `run`. `songs`: pilihan lagu, bila lagunya bisa dipilih. */
  function confirm(title, text, yes, run, need = 0, songs = null) {
    const box = $('sureDialog');
    $('sureStyle').hidden = $('sureCheckLabel').hidden = $('sureSameLine').hidden = true;
    $('sureSongLine').hidden = !songs;
    if (songs) {
      $('sureSong').replaceChildren(...songs);
      const show = () => {
        stopSong();
        $('sureListen').hidden = !$('sureSong').value.toLowerCase().endsWith('.mp3');
      };
      const label = (on) => {
        $('sureListen').replaceChildren(icon(on ? 'stop' : 'play'));
        hint($('sureListen'), on ? 'Hentikan lagu' : 'Putar lagu', 'Dengarkan lagu yang dipilih.');
      };
      label(false);
      show();
      $('sureSong').onchange = show;
      $('sureListen').onclick = () => {
        const mine = $('sureListen').dataset.on;
        stopSong();
        if (mine) return;
        $('sureListen').dataset.on = 'ya';
        label(true);
        stopSong = () => {
          stopSong = () => {};
          player.ontimeupdate = player.onended = player.onerror = null;
          player.pause();
          delete $('sureListen').dataset.on;
          label(false);
        };
        player.onended = player.onerror = () => stopSong();
        player.src = convertFileSrc($('sureSong').value);
        player.play().catch(() => {});
      };
    }
    $('sureFlowLabel').hidden = $('sureCredits').hidden = !need;
    $('sureSwitchLabel').hidden = !need || book.flows.length < 2;
    confirmNeed = (credits) => {
      need = credits;
      $('sureFlow').onchange?.();
    };
    if (need) {
      $('sureFlow').replaceChildren(...flowOptions(book.flow));
      $('sureSwitch').checked = book.flows.length > 1 && book.switch;
      $('sureFlow').onchange = $('sureSwitch').onchange = () => {
        const { credits: left, signed_out: out } = book.flows.find((f) => f.id === $('sureFlow').value);
        $('sureCredits').textContent = out ? 'Akun ini belum login di panel. Login dulu lewat tombol Flow, lalu Buka jendelanya; tanpa itu antrean berhenti sebelum membuat video.' : left != null && left < need
          ? `Kredit akun ini kurang ${need - left} untuk semuanya. ${$('sureSwitch').checked ? 'Sisanya dibuat di akun lain yang kreditnya cukup.' : 'Antrean berhenti sendiri sebelum video yang kreditnya tidak cukup.'}`
          : 'Sisa kredit dicek lagi sebelum dan sesudah tiap video.';
      };
      $('sureFlow').onchange();
    }
    box.querySelector('h2').textContent = title;
    $('sureText').textContent = text;
    const ok = box.querySelector('button[value=ok]');
    ok.lastElementChild.textContent = yes;
    hint(ok, yes);
    submit(box, () => run($('sureFlow').value));
  }
  /** Tawarkan satu gambar contoh untuk variasi dari produk yang sama. `drawn`: yang sudah punya gambar dan tidak dibuat ulang. */
  function offerSame(list, drawn) {
    const groups = Map.groupBy(list.filter((p) => p.title.trim()), (p) => p.title.trim());
    const lines = [...groups.values()].map((group) => {
      const first = group.find(drawn) ?? group.at(-1); // daftarnya dari yang terbaru, jadi ini yang pertama ditambahkan
      const rest = group.filter((p) => p !== first && !drawn(p));
      return rest.length ? `${rest.map((p) => p.code).join(', ')} mengikuti gambar ${first.code}.` : '';
    }).filter(Boolean);
    $('sureSameLine').hidden = !lines.length;
    $('sureSame').checked = book.same;
    $('sureSameNote').textContent = `${lines.join(' ')} Model, pose, dan latarnya sama; hanya produknya yang diganti.`;
  }
  const sameChosen = () => ($('sureSameLine').hidden ? null : $('sureSame').checked);
  // ---------- Gaya: ikut riwayat Studio ----------
  let style = ''; // yang dipilih di dialog
  let action = 'makeDraw'; // tombol yang membuka dialognya
  /** Pengguna sedang mengatur formulir di tab Studio untuk produk-produk ini. */
  let setup = null;
  /** Baru kembali dari Studio: dialognya mengikuti formulir, dengan pilihan lain seperti sebelum ditinggal. */
  let back = null;
  let picking = Promise.resolve();
  const styleNow = () => book.presets.find((p) => p.id === style);
  /** Yang diganti lewat **Ubah sedikit**, dan belum disimpan ke setelan mana pun. */
  let tweaks = {};
  let poses = [];
  const FORM = 'formulir';
  const OWN = 'Tulis sendiri';
  // Pilihannya sama dengan formulir di studio/public.
  const MOTIONS = { combined: 'Kombinasi', auto: 'Otomatis sesuai produk', reference: 'Ikuti referensi', lifestyle: 'Lifestyle', showcase: 'Product showcase', clone: 'Clone Pose' };
  const SHOTS = { reference: 'Tampilan ikut referensi', navel: 'Sampai pusar', waist: 'Sampai pinggang', thigh: 'Sampai tengah paha', knee: 'Sampai lutut', full: 'Seluruh badan' };
  const PLACES = ['Ikuti referensi', 'Studio', 'Kamar tidur', 'Ruang tamu', 'Kafe', 'Outdoor'];
  const LIGHTS = ['Ikuti referensi', 'Natural daylight', 'Soft white', 'Warm white', 'Golden hour', 'RGB ungu', 'RGB biru', 'RGB pink'];
  /** Isi satu setelan dalam sebaris, supaya yang salah ketahuan sebelum dijalankan. */
  function summary(preset) {
    const f = { ...preset.fields, ...tweaks };
    const follow = (value, what) => (value === 'Ikuti referensi' ? `${what} ikut referensi` : value);
    return [
      f.motion === 'clone' ? `Clone Pose: ${poses.find((p) => p.id === f.poseId)?.title ?? 'gaya tersimpan'}` : MOTIONS[f.motion],
      SHOTS[f.shot],
      preset.images.includes('location') ? 'Latar dari foto tempat' : follow(f.place, 'Latar'),
      follow(f.light, 'Cahaya'),
      `${f.duration} detik`,
      f.notes && `Prompt: ${f.notes.length > 80 ? `${f.notes.slice(0, 80)}…` : f.notes}`,
    ].filter(Boolean).join(' · ');
  }
  /** Foto yang akan dipakai, supaya wajah yang baru diganti langsung terlihat. */
  function showPhotos() {
    const preset = styleNow();
    $('surePhotos').replaceChildren(...[['face', 'wajah', 'Wajah'], ['ref', 'referensi', 'Referensi'], ['location', 'tempat', 'Tempat']]
      .filter(([name]) => preset?.images.includes(name))
      .map(([, kind, label]) => el('figure', {}, picture(kind, preset.id, label), el('figcaption', { textContent: label }))));
  }
  const drawSetup = (tab) => {
    $('styleBar').hidden = !setup || tab !== 'studio';
    if (!setup) return;
    $('styleText').textContent = `Mengatur gaya untuk ${setup.ids.length} produk. Foto dan judul produk di formulir ini tidak ikut dipakai.`;
    $('styleDone').lastElementChild.textContent = setup.action === 'makeRun' ? 'Selesai, lanjut Buat video' : 'Selesai, lanjut Buat gambar';
  };
  $('sureStudio').onclick = () => {
    setup = { action, ids: [...picked], kind, check: $('sureCheck').checked, same: $('sureSame').checked, switch: $('sureSwitch').checked, flow: $('sureFlow').value, song: $('sureSong').value };
    $('sureDialog').close();
    showTab('studio');
    studio.openForm();
  };
  $('styleCancel').onclick = () => {
    setup = null;
    showTab('make');
  };
  $('styleDone').onclick = async () => {
    const from = setup;
    setup = null;
    if (kind !== from.kind) picked.clear();
    kind = from.kind;
    from.ids.forEach((id) => picked.add(id));
    showTab('make');
    draw(); // melepas centang produk yang sudah tidak bisa dikerjakan
    if (!picked.size) return notice('Produknya sudah tidak bisa dikerjakan. Centang yang lain.', 'fail');
    back = from;
    try {
      await $(from.action).onclick();
    } finally {
      back = null;
    }
  };
  const follow = (on) => {
    $('sureStyle').classList.toggle('follow', on);
    $('history').inert = on;
    if (on) $('history').scrollTop = 0;
  };
  $('sureOther').onclick = () => follow(false);
  /** Isi **Ubah sedikit** dengan setelan yang dipilih. `changed` dipanggil setelah ada yang diganti. */
  function fillTweaks(changed) {
    tweaks = {};
    const preset = styleNow();
    $('sureTweak').hidden = !preset;
    if (!preset) return;
    const f = preset.fields;
    const options = (id, list, value) => $(id).replaceChildren(...list.map(([v, text]) => el('option', { value: v, textContent: text, selected: v === value })));
    options('tweakMotion', Object.entries(MOTIONS), f.motion);
    const gone = f.poseId && !poses.some((p) => p.id === f.poseId);
    options('tweakPose', [...(f.poseId && !gone ? [] : [['', gone ? 'Gayanya sudah dihapus' : 'Pilih gaya']]), ...poses.map((p) => [p.id, p.title])], f.poseId ?? '');
    options('tweakDuration', [8, 10, 11, 12, 13, 14, 15].map((n) => [String(n), `${n} detik`]), f.duration);
    for (const [id, list, value] of [['tweakPlace', PLACES, f.place ?? ''], ['tweakLight', LIGHTS, f.light ?? '']]) {
      const own = !list.includes(value);
      options(id, [...list, OWN].map((v) => [v, v]), own ? OWN : value);
      $(`${id}Own`).value = own ? value : '';
    }
    $('tweakNotes').value = f.notes ?? '';
    $('tweakPlace').parentElement.hidden = preset.images.includes('location');
    const read = () => {
      const written = (id) => ($(id).value === OWN ? $(`${id}Own`).value.trim() : $(id).value);
      const motion = $('tweakMotion').value;
      const next = { motion, place: written('tweakPlace'), light: written('tweakLight'), duration: $('tweakDuration').value, notes: $('tweakNotes').value.trim() };
      if (motion === 'clone') next.poseId = $('tweakPose').value;
      $('tweakPose').parentElement.hidden = motion !== 'clone';
      for (const id of ['tweakPlace', 'tweakLight']) $(`${id}Own`).hidden = $(id).value !== OWN;
      tweaks = Object.fromEntries(Object.entries(next).filter(([name, value]) => value !== (f[name] ?? '')));
    };
    read();
    tweaks = {};
    $('sureTweak').oninput = () => {
      read();
      changed();
    };
  }
  /** Tampilkan riwayat Studio di dialog yang sedang terbuka. `changed` dipanggil setelah pilihannya berganti. */
  async function showStyles(changed) {
    const box = $('sureDialog');
    const error = box.querySelector('form > .error');
    style = book.preset;
    picking = Promise.resolve();
    tweaks = {};
    setup = null;
    const from = back;
    back = null;
    follow(!!from);
    if (from) $('sureSame').checked = from.same;
    if (from && !$('sureCheckLabel').hidden) {
      $('sureCheck').checked = from.check;
      $('sureSwitch').checked = from.switch;
      for (const [id, value] of [['sureFlow', from.flow], ['sureSong', from.song]]) if ([...$(id).options].some((o) => o.value === value)) $(id).value = value;
      for (const id of ['sureCheck', 'sureFlow', 'sureSong']) $(id).onchange?.();
    }
    $('surePhotos').replaceChildren();
    $('sureStyle').hidden = false;
    $('sureTweak').open = false;
    $('sureTweak').hidden = true;
    $('history').replaceChildren(el('p', { className: 'hint', textContent: 'Memuat riwayat Studio…' }));
    $('sureStyleNote').textContent = '';
    const when = (time) => new Date(time).toLocaleString('id-ID', { day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit' });
    try {
      const [history, saved] = await Promise.all([invoke('produce_history'), invoke('produce_poses').catch(() => [])]);
      poses = saved;
      take(await invoke('produce_state'));
      let form = ''; // salinan isi formulir Studio, setelah diambil
      const live = { mine: () => form, node: el('span', { className: 'form' }), name: 'Pengaturan Studio', get: async () => {
        const { id, state } = await invoke('produce_form', { id: await studio.settings() });
        take(state);
        form = id;
        live.node.replaceChildren(picture('setelan', id, ''));
        return id;
      } };
      // Terakhir memakai formulir Studio, jadi isinya yang sekarang yang diambil, bukan salinan lamanya.
      const again = from || !style || styleNow()?.source === FORM;
      if (again) style = '';
      const tiles = [
        live,
        // Kiriman "Pakai di Panel", dan pilihan terakhir yang hasilnya sudah dihapus dari Studio.
        ...book.presets.filter((p) => !p.source || (p.id === style && !history.some((j) => j.id === p.source))).map((p) => ({ mine: () => p.id, node: picture('setelan', p.id, ''), name: p.name, get: async () => p.id })),
        ...history.map((job) => ({ mine: () => book.presets.find((p) => p.source === job.id)?.id, node: picture('riwayat', job.id, ''), name: when(job.time), get: async () => {
          const { id, state } = await invoke('produce_style', { job: job.id });
          take(state);
          return id;
        } })),
      ];
      const mark = () => {
        const now = tiles.find((t) => style && t.mine() === style);
        tiles.forEach((t) => t.button.setAttribute('aria-pressed', t === now));
        showPhotos();
        note(now);
      };
      const note = (now) => ($('sureStyleNote').textContent = now ? `${now.name}: ${summary(styleNow())}` : 'Belum ada yang dipilih.');
      const tweaked = () => {
        note(tiles.find((t) => t.mine() === style));
        picking = picking.then(changed).then(() => void (error.textContent = '')).catch((e) => void (error.textContent = String(e)));
      };
      for (const t of tiles) {
        t.button = hint(el('button', { type: 'button', onclick: () => {
          error.textContent = '';
          // Berurutan, supaya klik terakhir yang menang.
          picking = picking.then(async () => {
            if (t === live) $('sureStyleNote').textContent = 'Mengambil pengaturan Studio…';
            try {
              style = await t.get();
              fillTweaks(tweaked);
            } finally {
              mark();
            }
            await changed();
          }).catch((e) => void (error.textContent = String(e)));
        } }, t.node), t.name, t === live ? 'Pakai wajah, gaya, latar, dan isian yang sekarang ada di tab Studio.' : 'Pakai wajah, gaya, latar, dan pilihan dari hasil ini.');
      }
      $('history').replaceChildren(...tiles.map((t) => t.button));
      fillTweaks(tweaked);
      mark();
      if (again) live.button.click();
      $('history').querySelector('[aria-pressed=true]')?.scrollIntoView({ block: 'nearest' });
    } catch (e) {
      $('history').replaceChildren();
      error.textContent = String(e);
    }
  }
  /** Gaya yang dipilih, setelah salinannya siap. `base` menjadi pilihan awal berikutnya, tanpa yang diubah sedikit. */
  async function styleChosen() {
    await picking;
    if (!styleNow()) throw 'Pilih dulu Pengaturan Studio atau hasil yang ingin diikuti.';
    if (!Object.keys(tweaks).length) return { style, base: style };
    const { id, state } = await invoke('produce_adjust', { id: style, changes: tweaks });
    take(state);
    return { style: id, base: style };
  }
  const flowOptions = (value) => book.flows.map((f) => el('option', { value: f.id, textContent: withCredits(f), selected: f.id === value }));
  const cost = (id) => (item(id).seconds || (presetOf(id)?.duration ?? 0)) * PRICE;
  /** Video asli dari Flow masih tersimpan dan produknya sedang tidak dikerjakan. */
  const swappable = (p) => p.raw && p.videos.length > 0 && free(p) && !(bound(p.id) && item(p.id).goal !== 'song');
  /** Pilihan lagu di dialog: `own` berarti pilihan tiap produk dibiarkan. */
  async function songChoices(own) {
    const { songs } = await invoke('produce_choices', { songs: book.songs });
    const [turns, ...rest] = songOptions(songs, 'Bergantian, sesuai Setelan', '');
    return [...(own ? [el('option', { value: 'own', textContent: 'Sesuai yang diatur di tiap produk' })] : []), turns, ...rest];
  }
  const songPicked = () => ($('sureSong').value === 'own' ? null : $('sureSong').value);
  const started = (state) => {
    picked.clear();
    kind = 'active';
    take(state);
  };

  $('makeRun').onclick = async () => {
    action = 'makeRun';
    try {
      const open = chosen().filter((p) => !bound(p.id) && p.images.length);
      const several = open.filter((p) => !imageOf(p));
      if (several.length) return choose(several, $('makeRun').onclick);
      const fresh = open.map((p) => [p, imageOf(p)]).filter(([p, i]) => item(p.id).job !== i.job || (item(p.id).pick ?? 0) !== i.index);
      if (fresh.length) take(await adopt(fresh));
      const list = chosen();
      const ids = list.map((p) => p.id);
      const again = list.filter((p) => p.videos.length).length;
      const bare = list.filter((p) => !p.images.length && !bound(p.id)).length;
      const planned = (style, seconds = null) => invoke('produce_plan', { ids, goal: 'video', style, seconds });
      const plan = await planned(bare && book.preset ? book.preset : null);
      // Belum ada gaya yang dipilih bukan masalah: dipilih di dialognya.
      if (plan.problems.length && !(bare && !book.preset)) return notice(plan.problems.join(' '), 'fail');
      $('sureCheck').checked = book.check;
      let shown = plan;
      const words = (plan) => [
        plan.problems.length ? 'Jumlah kreditnya tampil setelah hasil Studio dipilih.' : `Paling banyak ${plan.credits} kredit Flow.`,
        bare && `${bare === ids.length ? 'Gambarnya' : `${bare} produk belum punya gambar, jadi gambarnya`} dibuat dulu${$('sureCheck').checked ? ' dan menunggu di Periksa gambar. Kreditnya baru terpakai setelah disetujui.' : ', lalu langsung dibuatkan video tanpa berhenti.'}`,
        bare < ids.length && 'Gambar yang sudah ada langsung dipakai.',
        again && `${again} di antaranya sudah punya video.`,
        ids.length > 1 && 'Gambar produk berikutnya disiapkan selagi video sebelumnya dibuat.',
        'Hasilnya tidak diposting otomatis.',
      ].filter(Boolean).join(' ');
      const songs = await songChoices(ids.some((id) => item(id).music));
      confirm(`Buat video ${ids.length} produk?`, words(plan), 'Buat video', async (flow) => {
        started(await invoke('produce_start', { ids, goal: 'video', ...(bare ? await styleChosen() : { style: null }), flow, switch: (plan.credits || bare) && book.flows.length > 1 ? $('sureSwitch').checked : null, music: songPicked(), check: bare ? $('sureCheck').checked : null, same: sameChosen() }));
      }, plan.credits || (bare ? PRICE : 0), songs);
      $('sureCheckLabel').hidden = !bare;
      offerSame(list, (p) => p.images.length > 0 || bound(p.id));
      $('sureCheck').onchange = () => ($('sureText').textContent = words(shown));
      if (bare) await showStyles(async () => {
        const next = await planned(style, tweaks.duration ? Number(tweaks.duration) : null);
        if (next.problems.length) throw next.problems.join(' ');
        $('sureText').textContent = words((shown = next));
        confirmNeed(next.credits);
      });
    } catch (error) {
      notice(String(error), 'fail');
    }
  };
  $('makeDraw').onclick = async () => {
    action = 'makeDraw';
    const list = chosen();
    const ids = list.map((p) => p.id);
    try {
      const plan = await invoke('produce_plan', { ids, goal: 'image', style: book.preset || null });
      if (plan.problems.length && book.preset) return notice(plan.problems.join(' '), 'fail');
      const again = list.filter((p) => p.images.length).length;
      const text = [
        'Dikerjakan satu per satu. Tidak memakai kredit Flow.',
        plan.review ? 'Hasilnya menunggu di Periksa gambar.' : 'Hasilnya langsung masuk ke Siap dibuat video.',
        again && `${again} di antaranya sudah punya gambar. Gambar lamanya tetap ada di Rupa Studio.`,
      ].filter(Boolean).join(' ');
      confirm(`Buat gambar ${ids.length} produk?`, text, 'Buat gambar', async () => started(await invoke('produce_start', { ids, goal: 'image', ...await styleChosen(), same: sameChosen() })));
      offerSame(list, () => false);
      await showStyles(async () => {});
    } catch (error) {
      notice(String(error), 'fail');
    }
  };
  $('makeSong').onclick = async () => {
    const ids = chosen().map((p) => p.id);
    try {
      const plan = await invoke('produce_plan', { ids, goal: 'song' });
      if (plan.problems.length) return notice(plan.problems.join(' '), 'fail');
      confirm(`Ganti lagu ${ids.length} video?`, 'Lagunya dipasang ke video asli dari Flow, tanpa kredit. Hasilnya menjadi file baru, dan video lamanya tidak dihapus.', 'Ganti lagu',
        async () => started(await invoke('produce_start', { ids, goal: 'song', music: songPicked() })), 0, await songChoices(false));
    } catch (error) {
      notice(String(error), 'fail');
    }
  };
  $('makeYes').onclick = () => {
    const list = chosen();
    const credits = list.reduce((sum, p) => sum + costNow(p), 0);
    if (!credits) return decide(list, 'approve');
    confirm(`Setujui ${list.length} gambar?`, `Videonya langsung dibuat di Flow, paling banyak ${credits} kredit.`, 'Setujui', () => decide(list, 'approve'));
  };
  $('makeRedo').onclick = () => decide(chosen(), 'redraw');
  $('sureDialog').addEventListener('close', () => stopSong());

  async function review(p) {
    const box = $('reviewDialog');
    box.querySelector('h2').textContent = `${p.code} ${p.title}`;
    const frame = $('reviewFrame');
    frame.replaceChildren(el('p', { className: 'hint', textContent: 'Memuat gambar…' }));
    const yes = box.querySelector('button[value=ok]');
    const free = !costNow(p);
    yes.lastElementChild.textContent = free ? 'Setujui' : `Setujui (${cost(p.id)} kredit${book.flows.length > 1 ? `, ${flowOf(p.id)?.name}` : ''})`;
    hint(yes, 'Setujui', free ? 'Masuk ke Siap dibuat video. Belum memakai kredit.' : 'Lanjut membuat videonya di Flow dengan gambar ini.');
    $('reviewAgain').onclick = async () => {
      box.close();
      await ask('produce_act', { id: p.id, action: 'redraw' });
    };
    submit(box, () => invoke('produce_act', { id: p.id, action: 'approve' }).then(take));
    try {
      frame.replaceChildren(el('img', { src: await invoke('produce_image', { kind: 'hasil', id: p.id }), alt: `Gambar ${p.code}` }));
    } catch (error) {
      frame.replaceChildren(el('p', { className: 'error', textContent: String(error) }));
    }
  }

  const songOptions = (songs, first, value) => {
    const names = songs.map((s) => el('option', { value: s.path, textContent: `${s.name} (${s.seconds.toFixed(1)} dtk)`, selected: s.path === value }));
    if (value && !songs.some((s) => s.path === value)) names.push(el('option', { value, textContent: fileName(value), selected: true }));
    return [el('option', { value: '', textContent: first }), ...names];
  };

  async function tune(p) {
    const it = item(p.id);
    const { songs } = await invoke('produce_choices', { songs: book.songs });
    const box = $('tuneDialog');
    box.querySelector('h2').textContent = `Atur ${p.code}`;
    $('tuneMusic').replaceChildren(...songOptions(songs, 'Bergantian, sesuai Setelan', it.music));
    $('tuneFlow').replaceChildren(...flowOptions(flowOf(p.id)?.id));
    $('tuneFlow').disabled = bound(p.id);
    submit(box, async () => {
      const music = $('tuneMusic').value;
      const flow = bound(p.id) || $('tuneFlow').value === flowOf(p.id)?.id ? null : $('tuneFlow').value;
      take(await invoke('produce_item', { id: p.id, preset: null, music, flow }));
    });
  }

  let folder = '';
  /** Lagu yang dicentang di dialog, belum tentu tersimpan. */
  let ticked = new Set();
  const clock = (seconds) => `${Math.floor(seconds / 60)}:${String(Math.floor(seconds % 60)).padStart(2, '0')}`;
  const player = new Audio();
  let stopSong = () => {};
  function songNote() {
    $('songsNote').textContent = ticked.size > 1 ? `${ticked.size} lagu dipakai bergantian. Lagu lain di folder ini tidak dipakai.`
      : ticked.size ? 'Hanya lagu ini yang dipakai. Centang lagi yang lain supaya bergantian.'
      : 'Belum ada yang dicentang, jadi semua lagu di folder dipakai bergantian, termasuk yang ditambahkan nanti.';
  }
  function songRow(path, name, seconds) {
    const tick = el('input', { type: 'checkbox', checked: ticked.has(path), onchange: () => {
      if (tick.checked) ticked.add(path);
      else ticked.delete(path);
      songNote();
    } });
    const time = el('time', { textContent: seconds ? clock(seconds) : seconds === 0 ? 'tidak terbaca' : 'file hilang' });
    const line = el('div', { className: 'song' }, el('label', {}, tick, el('span', { textContent: name, title: name })), time);
    if (!seconds) return line;
    const button = act(`Putar ${name}`, 'play', 'Dengarkan lagunya.', () => {
      const mine = line.classList.contains('on');
      stopSong();
      if (mine) return;
      const show = (on) => {
        line.classList.toggle('on', on);
        button.replaceChildren(icon(on ? 'stop' : 'play'));
        hint(button, `${on ? 'Hentikan' : 'Putar'} ${name}`, on ? 'Hentikan lagunya.' : 'Dengarkan lagunya.');
        time.textContent = clock(seconds);
      };
      stopSong = () => {
        stopSong = () => {};
        player.ontimeupdate = player.onended = player.onerror = null;
        player.pause();
        show(false);
      };
      show(true);
      player.ontimeupdate = () => (time.textContent = `${clock(player.currentTime)} / ${clock(seconds)}`);
      player.onended = () => stopSong();
      player.onerror = () => {
        stopSong();
        time.textContent = 'tidak bisa diputar';
      };
      player.src = convertFileSrc(path);
      // Penolakan karena lagunya dihentikan sebelum sempat mulai bukan galat; galat file ditangani onerror.
      player.play().catch(() => {});
    });
    line.append(button);
    return line;
  }
  $('setupDialog').addEventListener('close', () => stopSong());
  async function fillSongs(chosen) {
    stopSong();
    const { songs, folders, today: day } = await invoke('produce_choices', { songs: folder });
    today = day;
    $('makeSongs').textContent = folder ? `${folder} · ${songs.length} MP3` : 'Belum dipilih';
    ticked = new Set(chosen);
    const gone = chosen.filter((path) => !songs.some((s) => s.path === path));
    $('songList').replaceChildren(...songs.map((s) => songRow(s.path, s.name, s.seconds)), ...gone.map((path) => songRow(path, fileName(path), null)));
    if (songs.length || gone.length) songNote();
    else $('songsNote').textContent = folder ? 'Tidak ada MP3 di folder ini.' : 'Pilih folder berisi MP3 dulu.';
    return folders;
  }
  /** Kiriman "Pakai di Panel" menetap sampai dihapus; salinan hasil Studio dibersihkan sendiri. */
  function drawPresets() {
    const sent = book.presets.filter((p) => !p.source);
    $('sentPresets').hidden = !sent.length;
    $('presets').replaceChildren(...sent.map((p) => el('div', { className: 'preset' }, picture('setelan', p.id, ''), el('span', { textContent: `${p.name}, ${p.duration} detik` }), act(`Hapus ${p.name}`, 'trash', 'Hapus kiriman ini dari panel. Rupa Studio tidak berubah.', async () => {
      try {
        take(await invoke('produce_delete_preset', { id: p.id }));
        drawPresets();
      } catch (error) {
        $('setupDialog').querySelector('form > .error').textContent = String(error);
      }
    }))));
  }
  $('makeSetup').onclick = async () => {
    try {
      folder = book.songs;
      drawPresets();
      const folders = await fillSongs(book.rotation);
      const names = [...new Set([...folders, book.target].filter(Boolean))].filter((n) => n !== today);
      $('makeTarget').replaceChildren(el('option', { value: '', textContent: `Sesuai tanggal (hari ini ${today})` }), ...names.map((n) => el('option', { value: n, textContent: n, selected: n === book.target })));
      $('makeReview').checked = book.review;
      $('makeHidden').checked = book.hidden;
      $('makeSwitch').checked = book.switch;
      $('makeSwitch').parentElement.hidden = book.flows.length < 2;
      submit($('setupDialog'), async () => {
        take(await invoke('produce_options', { options: { songs: folder, rotation: [...ticked], target: $('makeTarget').value, review: $('makeReview').checked, hidden: $('makeHidden').checked, switch: $('makeSwitch').checked } }));
      });
    } catch (error) {
      notice(String(error), 'fail');
    }
  };
  $('songsPick').onclick = async () => {
    const chosen = await invoke('pick_folder');
    if (!chosen) return;
    folder = chosen;
    await fillSongs([]);
  };

  // ---------- Akun Flow ----------
  function editFlow(account) {
    const box = $('flowDialog');
    box.querySelector('h2').textContent = account ? 'Ganti nama akun Flow' : 'Tambah akun Flow';
    $('flowName').value = account?.name ?? '';
    $('flowHint').hidden = !!account;
    submit(box, async () => {
      const known = book.flows.map((f) => f.id);
      take(await invoke('produce_save_flow', { id: account?.id ?? '', name: $('flowName').value }));
      const added = book.flows.find((f) => !known.includes(f.id));
      if (added) ask('produce_flow', { id: added.id });
    });
  }
  async function chooseFlow(account) {
    // Yang sudah dibayar tetap di akunnya; sisanya boleh ikut pindah, misalnya karena kredit akun lama habis.
    const waiting = Object.keys(book.items).filter((id) => ['queued', 'review'].includes(item(id).stage) && !bound(id) && flowOf(id)?.id !== account.id);
    take(await invoke('produce_select_flow', { id: account.id, all: false }));
    if (waiting.length) confirm(`Pindahkan ${waiting.length} produk yang menunggu?`, `Sekarang bawaannya ${account.name}. Produk yang sudah di antrean masih memakai akun sebelumnya.`, 'Pindahkan', () => invoke('produce_select_flow', { id: account.id, all: true }).then(take));
  }
  /** Satu per satu, supaya tidak membuka banyak Chrome sekaligus. */
  async function checkCredits(accounts) {
    const list = accounts.filter((f) => !checking.has(f.id));
    list.forEach((f) => checking.add(f.id));
    draw();
    const failed = [];
    for (const { id, name } of list) {
      const state = await invoke('produce_credits', { id }).catch((error) => void failed.push(`${name}: ${error}`));
      checking.delete(id);
      if (state) take(state);
      else draw();
    }
    if (failed.length) notice(failed.join(' '), 'fail');
  }
  $('makeAccount').onclick = (event) => {
    event.stopPropagation();
    const now = book.flows.find((f) => f.id === book.flow);
    const at = $('makeAccount').getBoundingClientRect();
    menu(at.left, at.bottom + 4, [
      'Akun bawaan untuk video baru',
      ...book.flows.map((f) => [withCredits(f), () => f.id === book.flow || chooseFlow(f), false, f.id === book.flow ? 'check' : 'globe', f.id === book.flow, '', checkedAt(f)]),
      null,
      [book.flows.length > 1 ? 'Cek kredit semua akun' : 'Cek kredit', () => checkCredits(book.flows), checking.size > 0, 'arrows-clockwise', false, '', 'Baca sisa kredit dari Flow tanpa memakai kredit. Setiap video juga dicek otomatis sebelum dan sesudah dibuat.'],
      ['Tambah akun Flow', () => editFlow(), false, 'user-plus'],
      null,
      now.name,
      ...(book.flows.length > 1 ? [['Cek kredit', () => checkCredits([now]), checking.size > 0, 'arrows-clockwise']] : []),
      ['Buka jendelanya', () => ask('produce_flow', { id: now.id }), false, 'browser', false, '', 'Untuk login atau membuka project.'],
      ['Ganti nama', () => editFlow(now), false, 'pencil-simple'],
      ['Hapus dari panel', () => confirm(`Hapus ${now.name}?`, 'Login akun ini di panel ikut dihapus. Akun Google, project, dan kreditnya tidak berubah.', 'Hapus', () => invoke('produce_delete_flow', { id: now.id }).then(take)), book.flows.length < 2, 'trash'],
    ]);
  };

  // ---------- Rupa Studio ----------
  studio.changed((state) => {
    shown = '';
    if (state === 'on' && open) load();
    else draw();
  });
  $('shopeeOpen').onclick = () => invoke('shopee_open').catch((error) => notice(String(error), 'fail'));
  // Hanya mengetuk port-nya, jadi Codex yang sedang tidur tidak ikut terbangun.
  const watchStudio = async () => {
    if (!open || document.hidden) return;
    await studio.check();
    if (studio.state() !== 'on') return;
    await refresh();
    await takeSent();
  };
  setInterval(() => watchStudio().catch(() => {}), 3000);
  // Kembali dari Chrome setelah mengirim produk: langsung terlihat.
  window.addEventListener('focus', () => watchStudio().catch(() => {}));

  // ---------- Tombol ----------
  const filters = Object.fromEntries([['bare', 'Belum ada gambar'], ['check', 'Periksa gambar'], ['ready', 'Siap dibuat video'], ['active', 'Antrean'], ['done', 'Selesai'], ['all', 'Semua']].map(([name, label]) => {
    const button = el('button', { type: 'button', onclick: () => {
      if (kind !== name) picked.clear();
      kind = name;
      draw();
    } }, label, el('b'));
    $('makeFilter').append(button);
    return [name, button];
  }));
  $('makeSearch').oninput = draw;
  $('makeSort').value = localStorage.getItem('urutanSelesai') === 'old' ? 'old' : 'new';
  $('makeSort').onchange = () => {
    localStorage.setItem('urutanSelesai', $('makeSort').value);
    draw();
    $('makes').scrollTop = 0;
  };
  $('makeReload').onclick = () => load();
  $('makeAll').onclick = () => {
    list().filter(tickable).forEach((p) => picked.add(p.id));
    showBar();
  };
  $('makeNone').onclick = () => {
    picked.clear();
    showBar();
  };
  $('makeStop').onclick = () => {
    $('makeText').textContent = 'Menghentikan…';
    ask('produce_stop');
  };
  $('makeResult').onclick = () => results();
  $('makeOver').onclick = () => {
    over = null;
    drawNow();
  };
  $('makeResume').onclick = () => ask('produce_start', { ids: [], goal: 'video' });
  $('makeFlow').onclick = () => ask('produce_flow', { id: null });
  $('makeLock').onclick = () => ask('produce_lock', { on: true });

  /** Tampilkan yang perlu diperiksa, atau yang baru jadi. */
  async function results() {
    await load();
    kind = Object.values(book.items).some((i) => i.stage === 'review') ? 'check' : 'done';
    over = null;
    picked.clear();
    $('makeSort').value = 'new';
    $('makeSearch').value = '';
    draw();
  }

  let sentErrors = '';
  /** Setelan yang dikirim lewat "Pakai di Panel" di Rupa Studio. Studio versi lama tidak punya jalur ini. */
  async function takeSent() {
    const sent = await invoke('produce_sent').catch(() => null);
    if (!sent) return;
    if (sent.added.length) {
      take(sent.state);
      if ($('setupDialog').open) drawPresets();
      const last = sent.added.at(-1);
      notice(last.chosen ? `${last.name} dari Rupa Studio masuk, dan sudah terpilih saat Buat gambar.` : `${last.name} dari Rupa Studio masuk. Pilih saat Buat gambar.`, 'ok');
    }
    // Dicoba lagi tiap beberapa detik, jadi galat yang sama hanya dikabarkan sekali.
    const errors = sent.errors.join(' ');
    if (errors && errors !== sentErrors) notice(errors, 'fail');
    sentErrors = errors;
  }
  /** Samakan daftarnya dengan Rupa Studio. Digambar ulang hanya bila isinya berubah. */
  async function refresh() {
    const list = await invoke('produce_products');
    const known = new Set(products.map((p) => p.id));
    const added = products.length ? list.filter((p) => !known.has(p.id)) : [];
    products = list;
    added.forEach((p) => arrived.add(p.id));
    if (added.length) notice(`Produk baru dari Rupa Studio: ${added.map((p) => p.code).join(', ')}.`, 'ok');
    draw();
  }
  async function load() {
    await studio.check();
    try {
      await refresh();
      $('makeError').textContent = '';
    } catch (error) {
      // Studio yang mati sudah dijelaskan di baris paling atas.
      $('makeError').textContent = studio.state() === 'on' ? String(error) : '';
    }
    today = (await invoke('produce_choices', { songs: '' })).today;
    take(await invoke('produce_state'));
    if (studio.state() === 'on') await takeSent();
  }
  listen('produce', ({ payload }) => take(payload));
  // Peringatan di jendela Flow bisa ditutup kapan saja, di luar kabar kemajuan.
  setInterval(() => open && now.flow && ask('produce_state'), 1500);
  listen('finished', ({ payload }) => {
    over = payload;
    drawNow();
    if (!open) notice(payload.text, payload.good ? 'ok' : 'fail');
  });
  listen('produced', () => {
    videosChanged();
    if (open) load();
  });

  return {
    show(tab) {
      const on = tab === 'make';
      drawSetup(tab);
      if (on && !open) load();
      open = on;
      shown = '';
    },
    results,
    /** Centang produk yang dipilih di Daftar produk Studio, dan tampilkan semuanya. */
    async pick(ids) {
      await load();
      const chosen = products.filter((p) => ids.includes(p.id));
      const ready = chosen.filter(free);
      picked.clear();
      ready.forEach((p) => picked.add(p.id));
      $('makeSearch').value = '';
      kind = ['bare', 'ready', 'done', 'active'].find((name) => chosen.every(kinds[name])) ?? 'all';
      draw();
      $('makes').querySelector('li:has(.tick:checked)')?.scrollIntoView({ block: 'nearest' });
      if (ready.length < chosen.length) notice(`${chosen.length - ready.length} produk tidak dicentang karena sedang dikerjakan.`, 'fail');
    },
  };
}
