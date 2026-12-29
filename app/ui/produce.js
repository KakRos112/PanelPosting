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

export function createProduce({ el, icon, hint, notice, submit, menu, studio, copier, thumb, openFilm, closeOutside, videosChanged }) {
  let products = [];
  let book = { presets: [], flows: [], items: {} };
  let now = {};
  let open = false;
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
  const credits = (f) => (checking.has(f.id) ? 'mengecek…' : f.credits == null ? '' : `${f.credits.toLocaleString('id-ID')} kredit`);
  const withCredits = (f) => [f.name, credits(f)].filter(Boolean).join(' · ');
  const checkedAt = (f) => (f.credits == null ? 'Kredit belum dicek.' : `${[f.reset, `Dicek ${new Date(f.checked).toLocaleString('id-ID', { day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit' })}`].filter(Boolean).join('. ')}.`);
  const presetOf = (id) => book.presets.find((p) => p.id === (item(id).used || item(id).preset || book.preset));

  function take(state) {
    ({ book, now } = state);
    draw();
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
  const kinds = {
    todo: (p) => !p.videos.length && item(p.id).stage === 'draft',
    active: (p) => [...ACTIVE, 'failed'].includes(item(p.id).stage),
    done: (p) => item(p.id).stage === 'done' || (p.videos.length > 0 && item(p.id).stage === 'draft'),
    all: () => true,
  };
  let kind = 'todo';
  function list() {
    const words = $('makeSearch').value.toLowerCase().split(/\s+/).filter(Boolean);
    return products.filter((p) => kinds[kind](p) && words.every((w) => `${p.code} ${p.title}`.toLowerCase().includes(w)));
  }
  const free = (p) => !ACTIVE.includes(item(p.id).stage);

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
    const [label, color] = it.stage === 'draft' ? (p.videos.length ? [`Sudah ada ${p.videos.length} video`, 'green'] : ['Belum ada video', '']) : STAGES[it.stage];
    const live = now.running && now.item === p.id;
    const own = [it.preset && `setelan ${presetOf(p.id)?.name ?? ''}`, it.music && `lagu ${fileName(it.music)}`, book.flows.length > 1 && it.stage !== 'draft' && flowOf(p.id)?.name].filter(Boolean).join(', ');
    const note = it.error || (live ? now.text : it.stage === 'done' ? fileName(it.out) : own);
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
    if (!['image', 'flow', 'music'].includes(it.stage)) acts.append(act(`Atur ${p.code}`, 'pencil-simple', 'Pakai setelan gambar atau lagu lain khusus untuk produk ini.', () => tune(p)));
    if (['queued', 'review', 'check', 'failed'].includes(it.stage)) {
      acts.append(act('Keluarkan', 'x', 'Keluarkan dari antrean. Gambar dan video yang sudah dibuat tidak dihapus dari Rupa Studio atau Flow.', () =>
        it.clicked ? confirm(`Keluarkan ${p.code}?`, 'Videonya sudah dibuat di Flow dan kreditnya sudah terpakai. Setelah dikeluarkan, menjalankannya lagi berarti membuat video baru.', 'Keluarkan', () => invoke('produce_act', { id: p.id, action: 'remove' }).then(take)) : send('remove')()));
    }
    const large = hint(el('button', { type: 'button', className: 'photo-open', onclick: () => showPhoto(p, 0) }, picture('produk', p.id, '')), `Perbesar foto ${p.code}`, p.photos > 1 ? `${p.photos} foto produk.` : 'Lihat foto produknya.');
    const copy = hint(el('button', { type: 'button', className: 'copy-title' }), `Salin judul ${p.code}`, 'Salin judul produk ini.');
    copier(copy, () => p.title);
    const title = el('div', { className: 'title' }, hint(el('p', {}, el('strong', { textContent: p.code }), ` ${p.title}`), p.code, p.title), copy);
    return el('li', { className: live ? 'running' : '' }, tick, large, ...(withFilms() ? [filmOf(p)] : []), el('div', {}, title, text), acts);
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
    for (const id of picked) if (!products.some((p) => p.id === id && free(p))) picked.delete(id);
    const preset = book.presets.find((p) => p.id === book.preset);
    const account = book.flows.find((f) => f.id === book.flow);
    $('makeAccount').querySelector('span').textContent = `Flow: ${account?.name ?? ''}`;
    $('makeAccount').querySelector('b').textContent = account ? credits(account) : '';
    if (account) hint($('makeAccount'), `Akun Flow: ${withCredits(account)}`, `${checkedAt(account)} Klik untuk cek kredit, pilih akun bawaan, tambah akun, atau login.`);
    $('makeNote').textContent = preset
      ? `Setelan ${preset.name}, ${preset.duration} detik · Lagu ${book.rotation?.length > 1 ? `${book.rotation.length} pilihan bergantian` : book.rotation?.length ? fileName(book.rotation[0]) : book.songs ? 'bergantian dari folder' : 'belum dipilih'} · Disimpan ke ${book.target || today}`
      : 'Klik Setelan untuk memilih wajah, gaya, latar, dan folder lagu.';
    const rows = list();
    // Digambar ulang hanya bila isinya berubah, supaya klik dan tooltip tidak terputus tiap persen kemajuan.
    const live = $('makes').querySelector('li.running .note');
    const key = JSON.stringify([rows, rows.map((p) => [item(p.id), age(p)?.[0]]), kind, now.running && now.item, book.preset, book.presets.length, book.flow, book.flows]);
    if (key === shown) {
      if (live && !item(now.item).error) live.lastChild.textContent = ` · ${now.text}`;
      return showBar();
    }
    shown = key;
    const top = $('makes').scrollTop;
    $('makes').classList.toggle('films', withFilms());
    $('makes').replaceChildren(...rows.map(row));
    if (!rows.length) $('makes').append(el('li', { className: 'empty', textContent: products.length ? 'Tidak ada produk di saringan ini.' : studio.state() !== 'on' ? 'Rupa Studio belum menyala.' : 'Belum ada produk. Tambahkan dulu dari Shopee ke Rupa Studio.' }));
    $('makes').scrollTop = top;
    showBar();
  }

  function showBar() {
    $('makeBar').hidden = !picked.size;
    $('makeCount').textContent = `${picked.size} dipilih`;
    $('makes').querySelectorAll('.tick').forEach((tick, i) => (tick.checked = picked.has(list()[i]?.id)));
  }

  /** Bilah kemajuan, atau alasan antrean ditahan. */
  function drawNow() {
    const waiting = Object.values(book.items).filter((i) => i.stage === 'queued').length;
    const code = products.find((p) => p.id === now.item)?.code ?? '';
    $('makeNow').hidden = !now.running && !waiting && !now.halt;
    $('makeNow').classList.toggle('held', !now.running);
    const stopped = now.halt || (waiting ? 'Antrean belum dilanjutkan.' : '');
    $('makeText').textContent = now.running ? `${code} ${now.text}`.trim() : stopped;
    $('makeLeft').textContent = waiting ? `${waiting} menunggu` : '';
    $('makeStop').hidden = !now.running;
    $('makeResume').hidden = now.running || !waiting;
    $('makeFlow').hidden = now.running && !now.flow;
    $('makeLock').hidden = !now.flow || !now.unlocked;
  }

  // ---------- Dialog ----------
  /** `need`: kredit yang dibutuhkan. Bila ada, akun Flow bisa dipilih dan pilihannya diteruskan ke `run`. */
  function confirm(title, text, yes, run, need = 0) {
    const box = $('sureDialog');
    $('sureFlowLabel').hidden = $('sureCredits').hidden = !need;
    $('sureSwitchLabel').hidden = !need || book.flows.length < 2;
    if (need) {
      $('sureFlow').replaceChildren(...flowOptions(book.flow));
      $('sureSwitch').checked = book.flows.length > 1 && book.switch;
      $('sureFlow').onchange = $('sureSwitch').onchange = () => {
        const { credits: left } = book.flows.find((f) => f.id === $('sureFlow').value);
        $('sureCredits').textContent = left != null && left < need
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
  const flowOptions = (value) => book.flows.map((f) => el('option', { value: f.id, textContent: withCredits(f), selected: f.id === value }));
  const cost = (id) => (presetOf(id)?.duration ?? 0) * PRICE;

  $('makeRun').onclick = async () => {
    const ids = products.filter((p) => picked.has(p.id)).map((p) => p.id);
    try {
      const plan = await invoke('produce_plan', { ids });
      if (plan.problems.length) return notice(plan.problems.join(' '), 'fail');
      const again = products.filter((p) => picked.has(p.id) && p.videos.length).length;
      const text = [
        `Paling banyak ${plan.credits} kredit Flow.`,
        plan.review ? 'Gambarnya dibuat dulu dan menunggu persetujuanmu. Kredit baru terpakai setelah disetujui.' : 'Kredit terpakai tanpa menunggu persetujuan gambar.',
        again && `${again} di antaranya sudah punya video.`,
        'Dikerjakan satu per satu, dan hasilnya tidak diposting otomatis.',
      ].filter(Boolean).join(' ');
      confirm(`Jalankan ${ids.length} produk?`, text, 'Jalankan', async (flow) => {
        const state = await invoke('produce_start', { ids, flow, switch: plan.credits && book.flows.length > 1 ? $('sureSwitch').checked : null });
        picked.clear();
        kind = 'active';
        take(state);
      }, plan.credits);
    } catch (error) {
      notice(String(error), 'fail');
    }
  };

  async function review(p) {
    const box = $('reviewDialog');
    box.querySelector('h2').textContent = `${p.code} ${p.title}`;
    const frame = $('reviewFrame');
    frame.replaceChildren(el('p', { className: 'hint', textContent: 'Memuat gambar…' }));
    const yes = box.querySelector('button[value=ok]');
    yes.lastElementChild.textContent = `Setujui (${cost(p.id)} kredit${book.flows.length > 1 ? `, ${flowOf(p.id)?.name}` : ''})`;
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
    $('tunePreset').replaceChildren(el('option', { value: '', textContent: 'Setelan bawaan' }), ...book.presets.map((s) => el('option', { value: s.id, textContent: `${s.name}, ${s.duration} detik`, selected: s.id === it.preset })));
    $('tuneMusic').replaceChildren(...songOptions(songs, 'Bergantian, sesuai Setelan', it.music));
    $('tuneFlow').replaceChildren(...flowOptions(flowOf(p.id)?.id));
    $('tuneFlow').disabled = bound(p.id);
    submit(box, async () => {
      const [preset, music] = [$('tunePreset').value, $('tuneMusic').value];
      const flow = bound(p.id) || $('tuneFlow').value === flowOf(p.id)?.id ? null : $('tuneFlow').value;
      // Setelan yang tidak diganti tidak dikirim, supaya gambar yang sudah jadi tidak dibuat ulang.
      take(await invoke('produce_item', { id: p.id, preset: preset === (it.preset ?? '') ? null : preset, music, flow }));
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
  function drawPresets(chosen) {
    $('presets').replaceChildren(...book.presets.map((p) => {
      const radio = el('input', { type: 'radio', name: 'preset', value: p.id, checked: p.id === chosen });
      return el('div', { className: 'preset' }, el('label', {}, radio, picture('setelan', p.id, ''), el('span', { textContent: `${p.name}, ${p.duration} detik` })), act(`Hapus ${p.name}`, 'trash', 'Hapus setelan ini dari panel. Hasil di Rupa Studio tetap ada.', async () => {
        try {
          take(await invoke('produce_delete_preset', { id: p.id }));
          drawPresets(book.preset);
        } catch (error) {
          $('setupDialog').querySelector('form > .error').textContent = String(error);
        }
      }));
    }));
  }
  $('makeSetup').onclick = async () => {
    try {
      folder = book.songs;
      drawPresets(book.preset);
      const folders = await fillSongs(book.rotation);
      const names = [...new Set([...folders, book.target].filter(Boolean))].filter((n) => n !== today);
      $('makeTarget').replaceChildren(el('option', { value: '', textContent: `Sesuai tanggal (hari ini ${today})` }), ...names.map((n) => el('option', { value: n, textContent: n, selected: n === book.target })));
      $('makeReview').checked = book.review;
      $('makeHidden').checked = book.hidden;
      $('makeSwitch').checked = book.switch;
      $('makeSwitch').parentElement.hidden = book.flows.length < 2;
      submit($('setupDialog'), async () => {
        const preset = $('presets').querySelector('input:checked')?.value ?? '';
        take(await invoke('produce_options', { options: { preset, songs: folder, rotation: [...ticked], target: $('makeTarget').value, review: $('makeReview').checked, hidden: $('makeHidden').checked, switch: $('makeSwitch').checked } }));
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

  // Setelan baru disalin dari hasil di Rupa Studio, jadi semua pilihannya sama persis dengan yang pernah dipakai.
  $('presetNew').onclick = async () => {
    const box = $('presetDialog');
    const error = box.querySelector('form > .error');
    let chosen = '';
    $('presetName').value = '';
    $('history').replaceChildren();
    submit(box, async () => {
      if (!chosen) throw 'Klik satu gambar dulu.';
      const known = book.presets.map((p) => p.id);
      const before = $('presets').querySelector('input:checked')?.value;
      take(await invoke('produce_add_preset', { job: chosen, name: $('presetName').value }));
      drawPresets(before ?? book.presets.find((p) => !known.includes(p.id))?.id);
    });
    try {
      const history = await invoke('produce_history');
      $('history').replaceChildren(...history.map((job) => {
        const button = el('button', { type: 'button', onclick: () => {
          chosen = job.id;
          $('history').querySelectorAll('button').forEach((b) => b.setAttribute('aria-pressed', b === button));
        } }, picture('riwayat', job.id, ''));
        return hint(button, new Date(job.time).toLocaleString('id-ID', { day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit' }), 'Pakai wajah, gaya, latar, dan pilihan dari hasil ini.');
      }));
      if (!history.length) error.textContent = 'Belum ada hasil 9:16 di Rupa Studio.';
    } catch (e) {
      error.textContent = String(e);
    }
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
  const filters = Object.fromEntries([['todo', 'Belum ada video'], ['active', 'Antrean'], ['done', 'Selesai'], ['all', 'Semua']].map(([name, label]) => {
    const button = el('button', { type: 'button', onclick: () => {
      kind = name;
      draw();
    } }, label, el('b'));
    $('makeFilter').append(button);
    return [name, button];
  }));
  $('makeSearch').oninput = draw;
  $('makeReload').onclick = () => load();
  $('makeAll').onclick = () => {
    list().filter(free).forEach((p) => picked.add(p.id));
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
  $('makeResume').onclick = () => ask('produce_start', { ids: [] });
  $('makeFlow').onclick = () => ask('produce_flow', { id: null });
  $('makeLock').onclick = () => ask('produce_lock', { on: true });

  /** Setelan yang dikirim lewat "Pakai di Panel" di Rupa Studio. Studio versi lama tidak punya jalur ini. */
  let sentErrors = '';
  async function takeSent() {
    const sent = await invoke('produce_sent').catch(() => null);
    if (!sent) return;
    if (sent.added.length) {
      take(sent.state);
      if ($('setupDialog').open) drawPresets(book.preset);
      const last = sent.added.at(-1);
      notice(last.chosen ? `Setelan ${last.name} dari Rupa Studio masuk dan menjadi bawaan. Bisa diganti di Setelan.` : `Setelan ${last.name} dari Rupa Studio masuk. Bawaannya belum diganti karena antrean masih memakai yang lama; pilih di Setelan.`, 'ok');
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
  listen('produced', () => {
    videosChanged();
    if (open) load();
  });

  return {
    show(on) {
      if (on && !open) load();
      open = on;
      shown = '';
    },
    /** Centang produk yang dipilih di Daftar produk Studio, dan tampilkan semuanya. */
    async pick(ids) {
      await load();
      const chosen = products.filter((p) => ids.includes(p.id));
      const ready = chosen.filter(free);
      picked.clear();
      ready.forEach((p) => picked.add(p.id));
      $('makeSearch').value = '';
      kind = ['todo', 'done', 'active'].find((name) => chosen.every(kinds[name])) ?? 'all';
      draw();
      $('makes').querySelector('li:has(.tick:checked)')?.scrollIntoView({ block: 'nearest' });
      if (ready.length < chosen.length) notice(`${chosen.length - ready.length} produk tidak dicentang karena sedang dikerjakan.`, 'fail');
    },
  };
}
