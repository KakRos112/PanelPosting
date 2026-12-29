import { createMirror } from './mirror.js';
import { createProduce } from './produce.js';
import { createStudio } from './studio.js';

const { invoke, convertFileSrc } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const $ = (id) => document.getElementById(id);

const ACTIONS = {
  open: ['Buka halaman', false, 'Alamat'],
  click: ['Klik', true, ''],
  type: ['Isi teks', true, 'Teks'],
  upload: ['Unggah file', true, 'Lokasi file'],
  wait: ['Tunggu muncul', true, ''],
  key: ['Tekan tombol', false, 'Enter, Escape, Tab, ArrowDown, ArrowUp'],
  delay: ['Jeda', false, 'Detik'],
  publish: ['Publikasikan', true, 'Teks tanda berhasil (boleh kosong)'],
  window: ['Jendela Chrome', false, ''],
  close: ['Tutup browser', false, ''],
  halt: ['Berhenti', false, 'Pesan'],
  repeat: ['Ulangi', false, ''],
  note: ['Pemisah', false, ''],
};
const BY = { xpath: 'XPath', text: 'Teks persis', contains: 'Mengandung teks', css: 'CSS' };
/** Langkah untuk aplikasi di HP. Unsur kedua: true butuh sasaran, 'boleh' berarti sasarannya boleh kosong. */
const PHONE_ACTIONS = {
  wake: ['Nyalakan layar dan buka kunci', false, ''],
  send: ['Kirim video ke HP', false, ''],
  share: ['Bagikan ke aplikasi', false, ''],
  app: ['Buka aplikasi', false, ''],
  click: ['Ketuk', true, ''],
  type: ['Isi teks', 'boleh', 'Teks'],
  product: ['Pilih produk yang cocok', true, 'Nama produk yang dicari'],
  wait: ['Tunggu muncul', true, ''],
  key: ['Tekan tombol', false, 'Enter, Tutup keyboard, Kembali, Beranda'],
  scroll: ['Gulir', false, ''],
  delay: ['Jeda', false, 'Detik'],
  if: ['Bila muncul, jalankan bagian ini', true, ''],
  endif: ['Akhir bagian', false, ''],
  publish: ['Publikasikan', true, 'Teks tanda berhasil'],
  close: ['Tutup aplikasi', false, ''],
  home: ['Ke beranda HP', false, ''],
  halt: ['Berhenti', 'boleh', 'Pesan'],
  repeat: ['Ulangi', false, ''],
  note: ['Pemisah', false, ''],
};
const PHONE_BY = { text: 'Teks persis', contains: 'Mengandung teks', id: 'ID elemen', point: 'Titik di layar (persen)' };
/** Nama dan ikon tiap jenis akun. */
const PLATFORM = { '': ['Facebook Reels', 'facebook-logo'], tiktok: ['TikTok di HP', 'tiktok-logo', 'TikTok'], shopee: ['Shopee Video di HP', 'shopee', 'Shopee'] };
/** Pilihan tetap di langkah Buka dan Tutup aplikasi. Aplikasi lain dari HP disimpan sebagai "YouTube (com.google.android.youtube)". */
const APPS = ['TikTok', 'Shopee'];
/** Nama aplikasi dari isi langkahnya, atau kosong bila isinya berarti aplikasi akunnya. */
const appName = (value) => (APPS.includes(value) ? value : value.match(/^(.+) \([\w.]+\)$/)?.[1] ?? '');
/** Aplikasi yang terpasang, per serial HP. Dibaca sekali, lalu lagi bila tombol muat ulang ditekan. */
const installed = {};
const FIELDS = ['caption', 'link', 'hashtag', 'keyword'];
const KIND = { open: 'globe', click: 'cursor-click', type: 'text-t', upload: 'upload-simple', wait: 'hourglass-medium', key: 'keyboard', delay: 'timer', publish: 'paper-plane-tilt', halt: 'hand-palm', send: 'upload-simple', share: 'share-fat', app: 'squares-four', scroll: 'arrows-vertical', if: 'question', product: 'shopping-bag', close: 'x-square', home: 'house', wake: 'lock-key-open', window: 'monitor', repeat: 'arrows-clockwise' };
/** Penjelasan tiap aksi, tampil di pilihan Aksi dan di ikon langkah. Yang berbeda di HP ada di PHONE_ABOUT. */
const ABOUT = {
  open: 'Membuka alamat di Chrome.',
  click: 'Menekan tombol atau elemen di halaman, setelah ditunggu sampai muncul. Tidak bisa menekan tombol Post atau Publish; untuk itu pakai Publikasikan.',
  type: 'Mengganti isi kolom dengan teks. Bisa memakai variabel seperti {{caption}}.',
  upload: 'Memilih file video untuk diunggah.',
  wait: 'Menunggu sampai elemennya muncul, tanpa menekannya. Bila batas waktunya habis, tugas gagal di sini.',
  key: 'Menekan satu tombol keyboard, misalnya Enter atau Escape.',
  delay: 'Diam selama beberapa detik, berapa pun cepatnya halaman. Kalau yang ditunggu punya teks atau tombol, Tunggu muncul lebih pasti.',
  publish: 'Menekan tombol Post, lalu memastikan postingnya berhasil. Wajib ada satu di tugas yang dijadwalkan. Lewat Jalankan atau Coba, panel berhenti di sini tanpa menekannya.',
  halt: 'Berhenti supaya sisanya kamu kerjakan sendiri. Tugas yang berhenti sebelum Publikasikan tidak bisa dijadwalkan.',
  close: 'Menutup Chrome. Login tetap tersimpan.',
  window: 'Menyembunyikan atau menampilkan jendela Chrome untuk tugas ini saja (mode headless). Selalu menjadi langkah 1, supaya jendelanya tidak sempat muncul.',
  repeat: 'Mengulang langkah-langkah di atasnya, misalnya Jeda dan Gulir, sebanyak yang kamu isi. Taruh tepat di bawah langkah terakhir yang diulang.',
  note: 'Judul untuk mengelompokkan langkah di daftar. Tidak menjalankan apa pun.',
};
const PHONE_ABOUT = {
  wake: 'Menyalakan layar HP dan membuka kuncinya. Hanya untuk kunci geser; kunci dengan PIN, pola, atau sidik jari harus dibuka sendiri.',
  send: 'Menyalin video ke HP supaya muncul di galeri. Salinan yang sudah lebih dari 3 hari dihapus dari HP.',
  share: 'Menyerahkan video itu langsung ke TikTok, tanpa memilih di galeri. Shopee tidak menyediakan jalur ini.',
  app: 'Membuka aplikasi di HP. Bisa dipilih dari semua aplikasi yang terpasang.',
  click: 'Mengetuk tombol atau elemen di layar, setelah ditunggu sampai muncul. Tidak bisa menekan tombol Posting; untuk itu pakai Publikasikan.',
  type: 'Mengganti isi kolom dengan teks. Bisa memakai variabel seperti {{caption}}. Tanpa sasaran, teks masuk ke kolom yang sedang aktif.',
  product: 'Membuka produk di hasil pencarian satu per satu sampai namanya cocok, lalu berhenti di halaman namanya.',
  key: 'Enter, Tutup keyboard, Kembali, atau Beranda.',
  scroll: 'Menggeser layar HP sekali, ke bawah atau ke atas, sejauh yang kamu tentukan. Yang cepat meluncur seperti sentakan jari, cocok untuk pindah video.',
  delay: 'Diam selama beberapa detik, berapa pun cepatnya HP. Kalau yang ditunggu punya teks atau tombol, Tunggu muncul lebih pasti.',
  if: 'Langkah di bawahnya sampai Akhir bagian hanya dijalankan bila sasarannya muncul. Cocok untuk popup yang kadang ada. Publikasikan tidak boleh di dalamnya.',
  endif: 'Penutup untuk Bila muncul. Langkah setelah ini selalu dijalankan.',
  publish: 'Mengetuk tombol Posting, lalu memastikan postingnya berhasil. Wajib ada satu di tugas yang dijadwalkan. Lewat Jalankan atau Coba, panel berhenti di sini tanpa mengetuknya.',
  close: 'Menutup aplikasi sepenuhnya. Unggahan yang belum selesai ikut terputus, jadi beri Jeda dulu.',
  home: 'Kembali ke layar beranda HP. Aplikasinya tetap berjalan di belakang.',
  halt: 'Berhenti supaya sisanya kamu kerjakan sendiri. Bila punya sasaran, hanya berhenti saat sasarannya muncul.',
};
const about = (action) => (onPhone() && PHONE_ABOUT[action]) || ABOUT[action] || '';
const BY_ABOUT = {
  text: 'Seluruh teks elemennya harus sama dengan Sasaran.',
  contains: 'Cukup sebagian teks elemennya yang sama. Berguna bila teksnya panjang atau berubah-ubah.',
  id: 'Nama tetap elemen di dalam aplikasi, misalnya btn_post. Cocok untuk ikon tanpa teks. Bisa berubah saat aplikasinya diperbarui.',
  point: 'Mengetuk titik tertentu, ditulis persen lebar lalu persen tinggi, misalnya 50, 90. Tidak memeriksa apa yang ada di titik itu, dan tidak bisa untuk Publikasikan.',
  xpath: 'Alamat elemen di dalam halaman. Terisi sendiri lewat tombol Pilih di Chrome.',
  css: 'Pemilih CSS, untuk yang terbiasa dengan kode halaman.',
};
const MARK = { run: 'circle-notch', ok: 'check-circle', skip: 'skip-forward', fail: 'x-circle', halt: 'hand-palm', stop: 'pause-circle', need: 'crosshair' };
const RESULT = { need: 'Sasaran belum dipilih', run: 'Berjalan', ok: 'Berhasil', skip: 'Dilewati', fail: 'Gagal', halt: 'Berhenti', stop: 'Dihentikan' };

let data;
let busy = false;
let paused = ''; // 'asked' selama menunggu langkahnya selesai, 'on' saat tugasnya benar-benar berhenti sementara
let running = false; // tugas sedang dijalankan, bukan pekerjaan Chrome lain
let logTask = ''; // tugas yang lognya ditampilkan
let lastTask = '';
let drawn = ''; // akun dan tugas yang terakhir digambar
let jobTask = ''; // tugas yang terakhir berjalan
let looking = false; // sedang melihat tugas lain selagi ada yang berjalan
let attached = false; // tugasnya dimulai sebelum jendela ini dibuka
let selected = null; // id langkah yang dipilih
let options = {}; // alternatif XPath hasil Pilih, per langkah
let results = {};
let videos = [];
let clipboard = null;

const task = () => data.tasks.find((t) => t.id === data.task);
const steps = () => task().steps;
const account = (id = data.current) => data.accounts.find((a) => a.id === id);
/** Akun yang dipilih memakai HP, bukan Chrome. */
const onPhone = (id) => !!account(id)?.kind;
const acts = () => (onPhone() ? PHONE_ACTIONS : ACTIONS);
const tasksOf = (id = data.current) => data.tasks.filter((t) => t.kind === account(id)?.kind);
const DEVICE = () => (onPhone() ? 'HP' : 'Chrome');
const at = () => steps().findIndex((s) => s.id === selected);

function el(tag, props = {}, ...children) {
  const node = Object.assign(document.createElement(tag), props);
  node.append(...children);
  return node;
}

/** Phosphor Icons (MIT), disimpan di folder icons. Warnanya mengikuti teks. */
function icon(name) {
  const node = el('i', { className: 'icon', ariaHidden: 'true' });
  node.style.setProperty('--icon', `url(/icons/${name}.svg)`);
  return node;
}
const setIcon = (button, name) => button.querySelector('.icon').style.setProperty('--icon', `url(/icons/${name}.svg)`);
document.querySelectorAll('[data-icon]').forEach((node) => node.prepend(icon(node.dataset.icon)));

/** Nama dan guna tombol atau ikon, tampil di tooltip dan terbaca pembaca layar. */
function hint(node, name, info = '') {
  node.setAttribute('aria-label', name);
  node.dataset.tip = info;
  return node;
}

/** Sintaks tiap kolom, siap ditempel ke isi langkah. */
document.querySelectorAll('[data-syntax]').forEach((node) => {
  const text = node.dataset.syntax;
  node.append(el('code', { textContent: text }));
  copier(node, () => text);
  hint(node, `Salin ${text}`, 'Tempel di kolom isi pada langkah. Saat dijalankan, diganti dengan isi kolom di atas untuk video yang diproses.');
});
copier(hint($('copyProfile'), 'Salin letak folder', 'Salin letak folder data Chrome akun ini.'), () => $('profilePath').textContent);
copier(hint($('copyProgram'), 'Salin letak Chrome', 'Salin letak program Google Chrome yang dipakai panel.'), () => $('programPath').textContent);

/** Tombol salin; ikonnya berubah menjadi centang sebentar bila berhasil. */
function copier(node, read) {
  node.append(icon('copy'));
  let timer;
  node.onclick = async () => {
    const text = read();
    try {
      await navigator.clipboard.writeText(text);
    } catch {
      return notice(`${text} tidak bisa disalin.`, 'fail');
    }
    notice(`${text} disalin.`, 'ok');
    node.classList.add('copied');
    setIcon(node, 'check-circle');
    clearTimeout(timer);
    timer = setTimeout(() => {
      node.classList.remove('copied');
      setIcon(node, 'copy');
    }, 1500);
  };
}

/** Terang atau gelap. Sebelum dipilih, mengikuti Windows. */
function showTheme() {
  const dark = matchMedia('(prefers-color-scheme: dark)').matches;
  const now = document.documentElement.dataset.theme || (dark ? 'dark' : 'light');
  setIcon($('theme'), now === 'dark' ? 'moon' : 'sun');
  hint($('theme'), now === 'dark' ? 'Mode gelap' : 'Mode terang', `Klik untuk pindah ke mode ${now === 'dark' ? 'terang' : 'gelap'}.`);
  return now;
}
$('theme').onclick = () => {
  const next = showTheme() === 'dark' ? 'light' : 'dark';
  document.documentElement.dataset.theme = next;
  localStorage.setItem('tema', next);
  showTheme();
  invoke('set_theme', { dark: next === 'dark' });
};
if (document.documentElement.dataset.theme) invoke('set_theme', { dark: showTheme() === 'dark' });
matchMedia('(prefers-color-scheme: dark)').onchange = showTheme;
showTheme();

let tipTimer;
let tipFor = null;
function showTip(target) {
  const node = target?.closest?.('[data-tip]') || null;
  if (node === tipFor) return;
  tipFor = node;
  clearTimeout(tipTimer);
  $('tip').hidden = true;
  if (!node) return;
  tipTimer = setTimeout(() => {
    const list = node.closest('#menu');
    if (!node.isConnected || (list ? list.hidden : !$('menu').hidden)) return;
    const box = $('tip');
    // Dialog tampil di lapisan paling atas, jadi tooltip harus ikut berada di dalamnya.
    (node.closest('dialog') || document.body).append(box);
    box.firstElementChild.textContent = node.getAttribute('aria-label') || '';
    box.lastElementChild.textContent = node.dataset.tip;
    box.hidden = false;
    const at = node.getBoundingClientRect();
    // Di dalam menu, penjelasannya di samping supaya pilihan lain tetap terlihat.
    if (list) {
      const side = list.getBoundingClientRect();
      const left = side.left - box.offsetWidth - 6;
      box.style.left = `${left >= 6 ? left : Math.min(side.right + 6, innerWidth - box.offsetWidth - 6)}px`;
      box.style.top = `${Math.max(6, Math.min(at.top, innerHeight - box.offsetHeight - 6))}px`;
      return;
    }
    const below = at.bottom + 6;
    box.style.left = `${Math.max(6, Math.min(at.left + at.width / 2 - box.offsetWidth / 2, innerWidth - box.offsetWidth - 6))}px`;
    box.style.top = `${below + box.offsetHeight < innerHeight ? below : Math.max(6, at.top - box.offsetHeight - 6)}px`;
  }, 300);
}
document.addEventListener('pointerover', (event) => showTip(event.target));
document.addEventListener('focusin', (event) => showTip(event.target.matches(':focus-visible') ? event.target : null));
document.addEventListener('pointerdown', () => showTip(null), true);
document.addEventListener('keydown', () => showTip(null), true);
document.addEventListener('scroll', () => showTip(null), true);
document.documentElement.addEventListener('pointerleave', () => showTip(null));

const IDLE = 'Jalankan dan Coba selalu berhenti sebelum Publish.';
let noticeTimer;
/** Pesan di atas daftar langkah. Yang berhasil hilang sendiri; yang gagal menunggu ditutup, langkahnya diperbaiki, atau pindah tugas. */
function notice(text, state = '') {
  clearTimeout(noticeTimer);
  $('notice').firstElementChild.textContent = text;
  $('notice').className = `notice ${state}`;
  $('noticeClose').hidden = busy || text === IDLE;
  if (state === 'ok') noticeTimer = setTimeout(clearNotice, 8000);
}
const clearNotice = () => notice(IDLE);
$('noticeClose').onclick = clearNotice;
clearNotice();

/** Satu pekerjaan Chrome dalam satu waktu; galat selalu tampil. */
async function work(text, task, stoppable = false) {
  if (busy) return;
  setBusy(true, stoppable);
  notice(text);
  try {
    await flush();
    const done = await task();
    notice(done || 'Selesai.', 'ok');
  } catch (error) {
    // Dihentikan sendiri bukan kegagalan.
    notice(String(error), error === 'Dihentikan.' ? '' : 'fail');
  } finally {
    await settle();
  }
}
async function settle() {
  running = false;
  endJob();
  setBusy(false);
  if ($('notice').firstElementChild.textContent !== IDLE) $('noticeClose').hidden = false;
  await flush().catch((e) => notice(String(e), 'fail'));
  data = await invoke('load');
  render();
  refresh();
  showSample();
  // Posting terjadwal bisa mulai tepat saat pekerjaan ini selesai.
  const { job } = await invoke('session');
  if (job.running) attach(job);
}
/** Ikuti tugas yang tidak dimulai dari jendela ini: dari jadwal, atau sebelum jendela dibuka lagi dari tray. */
/** Log ikut pindah ke tugas yang mulai berjalan, kecuali pengguna sedang melihat tugas lain. */
function follow(id) {
  jobTask = id;
  if (looking && id === data.task) looking = false;
  if (!looking) logFor(id);
}
function attach(job) {
  follow(job.task);
  attached = running = true;
  startJob(job);
  setBusy(true, true);
  // Keterangannya ada di bilah atas.
  clearNotice();
}

// ---------- Bilah posting ----------
/** Pekerjaan yang sedang berjalan, langkah terakhirnya, dan hasil posting yang belum ditutup. */
let job = null;
let jobStep = null;
let ended = [];
const DONE = { posted: ['ok', 'check-circle', 'Terposting'], failed: ['fail', 'x-circle', 'Gagal'], check: ['warn', 'warning-circle', 'Perlu dicek'], missed: ['warn', 'warning-circle', 'Terlewat'] };
const goal = (id, title) => [PLATFORM[account(id)?.kind ?? '']?.[0], account(id)?.name ?? 'Akun dihapus', title].filter(Boolean).join(' · ');
const upcoming = (from, to) => data.postings.filter((p) => p.status === 'waiting' && p.time > from && p.time <= to).sort((a, b) => a.time - b.time);
const short = (list) => {
  const names = [...new Set(list.map((p) => [PLATFORM[account(p.account)?.kind ?? ''][2] ?? 'Facebook', account(p.account)?.name].filter(Boolean).join(' ')))];
  return names.slice(0, 3).join(', ') + (names.length > 3 ? ` dan ${names.length - 3} lainnya` : '');
};
function startJob(now) {
  job = now;
  paused = now.paused ? 'on' : '';
  jobStep = Object.values(now.results ?? {}).find((r) => r.state === 'run') ?? null;
  markJob();
  showJobs();
}
function endJob() {
  job = jobStep = null;
  paused = '';
  markJob();
  showJobs();
}
/** Tanda di pilihan tugas; pilihan akun menandainya saat menunya dibuka. */
function markJob() {
  for (const option of $('task').options) option.textContent = `${job?.task === option.value ? '▶ ' : ''}${data.tasks.find((t) => t.id === option.value)?.name ?? ''}`;
}
/** Bandingkan status lama dan baru, supaya hasil tiap posting terlihat dari akun mana pun, juga yang gagal sebelum langkah pertama. */
function noteEnded(before, after) {
  const old = new Map(before.map((p) => [p.id, p.status]));
  for (const post of after) {
    if (!DONE[post.status] || !ACTIVE.includes(old.get(post.id))) continue;
    ended = ended.filter((p) => p.id !== post.id).concat(post);
    if (post.status === 'posted') setTimeout(() => dropEnded(post.id), 10000);
  }
  // Yang sudah diposting ulang, ditandai, atau dihapus tidak perlu ditampilkan lagi.
  ended = ended.filter((p) => after.some((q) => q.id === p.id && q.status === p.status)).slice(-4);
}
/** Hasil satu rombongan jadwal menurut status sekarang, yang bermasalah di depan. */
const SUMMED = { failed: 'Gagal', check: 'Perlu dicek', missed: 'Terlewat', posted: 'Berhasil' };
const reported = (report) => Object.keys(SUMMED).map((status) => [status, data.postings.filter((p) => p.status === status && report.ids.includes(p.id))]).filter(([, list]) => list.length);
/** Yang sudah masuk ringkasan tidak perlu tampil sendiri-sendiri lagi. */
function mergeEnded() {
  ended = ended.filter((p) => !data.reports.some((r) => r.ids.includes(p.id)));
}
async function closeReport(time) {
  try {
    data.reports = (await invoke('close_report', { time })).reports;
    showJobs();
  } catch (error) {
    notice(String(error), 'fail');
  }
}
/** Tab Posting, langsung ke yang paling perlu dilihat. Ringkasan yang sudah ditutup membuka semua posting. */
async function seeReport(time) {
  const report = data.reports.find((r) => r.time === time);
  const [status, list] = (report && reported(report)[0]) ?? ['all', []];
  if (document.body.classList.contains('compact')) await compact(false);
  place = null;
  filter = status;
  showTab('posts');
  if (list.length) $('posts').querySelector(`[data-id="${CSS.escape(list[0].id)}"]`)?.scrollIntoView({ block: 'center' });
}
/** Notifikasi Windows yang diklik, juga saat jendelanya baru dibuka karena klik itu. */
async function openWanted() {
  const time = await invoke('wanted');
  if (time === 0) {
    if (document.body.classList.contains('compact')) await compact(false);
    showTab('make');
    await produce.results();
  } else if (time !== null) await seeReport(time);
}
/** Produk baru dari ekstensi Shopee, juga saat jendelanya baru dibuka karena kiriman itu. */
async function openArrived() {
  if (!(await invoke('arrived'))) return;
  if (document.body.classList.contains('compact')) await compact(false);
  showTab('studio');
}
function dropEnded(id) {
  ended = ended.filter((p) => p.id !== id);
  showJobs();
}
function jobRow(kind, name, title, more, ...buttons) {
  return el('div', { className: `job ${kind}` }, icon(name), el('div', { className: 'job-text' }, el('strong', { textContent: title }), ...more.filter(Boolean).map((text) => el('span', { textContent: text }))), ...buttons);
}
/** Posting dari antrean tidak bisa di-pause, supaya layarnya tidak berubah di tengah jalan. */
const canPause = () => running && !!job && !job.title;
const PAUSE = {
  '': ['pause', 'Pause', 'Berhenti sementara sesudah langkah yang sedang berjalan, supaya kamu bisa mengatur layarnya sendiri. Langkah Jeda langsung berhenti menghitung.'],
  asked: ['play', 'Batal pause', 'Menunggu langkah yang sedang berjalan selesai. Klik untuk membatalkan.'],
  on: ['play', 'Lanjutkan', 'Meneruskan tugas dari tempat berhentinya, dari layar yang sekarang.'],
};
function drawPause() {
  const [name, title, info] = PAUSE[paused];
  $('pause').hidden = !canPause();
  $('pause').classList.toggle('main', paused === 'on');
  setIcon($('pause'), name);
  hint($('pause'), title, info);
}
async function togglePause() {
  const on = !paused;
  try {
    await invoke('pause', { on });
    if (!canPause()) return;
    if (on && !paused) paused = 'asked';
    else if (!on && paused === 'asked') paused = '';
    if (paused !== 'on') notice(paused ? 'Menunggu langkah ini selesai, lalu pause…' : 'Berjalan…');
    showJobs();
  } catch (error) {
    notice(String(error), 'fail');
  }
}
function showJobs() {
  drawPause();
  const rows = [];
  const now = Date.now();
  const button = (name, title, info, act, className = '') => hint(el('button', { type: 'button', className, onclick: act }, icon(name), title), title, info);
  const drop = (act, info) => hint(el('button', { type: 'button', className: 'only', onclick: act }, icon('x')), 'Tutup', info);
  if (job) {
    const next = upcoming(0, now);
    const here = data.current === job.account && data.task === job.task;
    rows.push(jobRow(paused === 'on' ? 'soon' : 'run', paused === 'on' ? 'pause-circle' : 'circle-notch', `${job.title ? 'Memposting ke' : paused === 'on' ? 'Di-pause:' : 'Menjalankan'} ${goal(job.account, job.title)}`,
      [jobStep ? `Langkah ${jobStep.at} dari ${jobStep.total}: ${jobStep.label}` : 'Bersiap…', next.length && `Berikutnya: ${short(next)}`],
      ...(here ? [] : [button('eye', 'Lihat', 'Pindah ke akun dan tugas yang sedang berjalan.', seeJob)]),
      ...(canPause() ? [button(...PAUSE[paused], togglePause)] : []),
      button('stop', 'Hentikan', 'Hentikan pekerjaan yang sedang berjalan.', askStop, 'danger')));
  } else {
    const next = upcoming(now, now + 15000);
    if (next.length) rows.push(jobRow('soon', 'timer', `Posting terjadwal mulai ${Math.ceil((next[0].time - now) / 1000)} detik lagi`, [short(next.filter((p) => p.time === next[0].time))]));
  }
  for (const post of ended) {
    const [state, name, text] = DONE[post.status];
    rows.push(jobRow(state, name, `${text}: ${goal(post.account, fileName(post.video))}`, [post.status !== 'posted' && post.note],
      ...(post.status === 'posted' ? [] : [button('eye', 'Lihat', 'Buka di tab Posting.', () => seePost(post))]),
      drop(() => dropEnded(post.id), 'Hapus pemberitahuan ini. Postingnya tetap ada di tab Posting.')));
  }
  for (const report of [...data.reports].reverse()) {
    const groups = reported(report);
    if (!groups.length) continue;
    const [state, name] = DONE[groups[0][0]];
    const good = groups.filter(([status]) => status === 'posted');
    const count = [...good, ...groups.filter(([status]) => status !== 'posted')].map(([status, list]) => `${list.length} ${SUMMED[status].toLowerCase()}`).join(', ');
    rows.push(jobRow(state, name, `Jadwal selesai ${when(report.time)}: ${count}`, groups.map(([status, list]) => `${SUMMED[status]}: ${short(list)}`),
      button('eye', 'Lihat', 'Buka di tab Posting.', () => seeReport(report.time)),
      drop(() => closeReport(report.time), 'Hapus ringkasan ini. Postingnya tetap ada di tab Posting.')));
  }
  // Fokus tidak boleh hilang tiap kali langkahnya berganti.
  const focus = [...$('jobs').querySelectorAll('button')].indexOf(document.activeElement);
  $('jobs').replaceChildren(...rows);
  if (focus >= 0) $('jobs').querySelectorAll('button')[focus]?.focus();
}
let counting = false;
setInterval(() => {
  if (!data) return;
  const soon = !job && upcoming(Date.now(), Date.now() + 15000).length > 0;
  if (soon || counting) showJobs();
  counting = soon;
}, 1000);
/** Pindah ke satu akun beserta tugasnya. Tugas yang sudah dihapus dilewati. */
async function goTo(owner, id) {
  if (data.current !== owner) await chooseAccount(owner);
  if (data.current === owner && data.task !== id && tasksOf().some((t) => t.id === id)) await changeTask('select_task', { id });
}
async function seeJob() {
  await goTo(job.account, job.task);
  if (logOpen()) showLog(false);
  showJobs();
}
async function seePost(post) {
  if (document.body.classList.contains('compact')) await compact(false);
  place = null;
  filter = post.status;
  showTab('posts');
  dropEnded(post.id);
}
/** Posting yang dihentikan di tengah jalan bisa berakhir Perlu dicek, jadi dipastikan dulu. */
function askStop(event) {
  if (!job?.title) return invoke('stop');
  event.stopPropagation();
  const box = event.currentTarget.getBoundingClientRect();
  const pressed = data.postings.some((p) => p.status === 'publishing');
  menu(box.right - 260, box.bottom + 4, [[pressed ? 'Ya, hentikan (tombol Posting sudah ditekan)' : 'Ya, hentikan posting ini', () => invoke('stop'), false, 'stop'], ['Lanjutkan posting', () => {}, false, 'play']]);
}

function setBusy(on, stoppable = false) {
  busy = on;
  document.querySelectorAll('header button:not(#theme), #task, #taskMenu, #lock').forEach((b) => (b.disabled = on && !(running && ['account', 'task'].includes(b.id))));
  $('stop').hidden = !(on && stoppable);
  $('run').hidden = on && stoppable;
  // Elemen yang sedang dipilih akan hilang bila jendelanya dibuang; tugas tidak.
  $('tray').disabled = on && !running;
  if (on) endStill();
  drawPause();
  drawScreen();
  stepButtons();
}

// ---------- Simpan otomatis ----------
let timer;
let dirty = {};
function later(kind) {
  dirty[kind] = true;
  clearTimeout(timer);
  timer = setTimeout(() => flush().catch((e) => notice(String(e), 'fail')), 400);
}
async function flush() {
  clearTimeout(timer);
  const now = dirty;
  dirty = {};
  // Isi video dari Excel disimpan ke Excel-nya, bukan ke data panel.
  if (now.content) await invoke('save_content', { video: sheetContent() ? '' : data.draft.video, content: content(), button: data.draft.button });
  if (now.steps) await invoke('save_steps', { task: data.task, steps: steps() });
}
/** Simpan yang tertunda, jalankan perubahan, lalu tampilkan data terbaru. */
async function change(command, args) {
  await flush();
  data = await invoke(command, args);
}

// ---------- Akun ----------
/** `anyway`: akun yang dilihat baru diganti, jadi keadaannya dibaca sekali walau ada tugas berjalan. */
async function refresh(anyway = false) {
  if (busy && !anyway) return;
  try {
    const of = data.current;
    const now = await invoke('status');
    if ((busy && !anyway) || of !== data.current) return;
    if (now.phone) {
      const { state, name, free } = now.phone;
      // Kabel baru terpasang lagi: layarnya ikut disambung lagi.
      if (state === 'siap' && !plugged && view.state === 'gagal') view.state = 'mati';
      plugged = state === 'siap';
      followScreen();
      $('status').textContent = state === 'siap' ? `${name} tersambung, sisa ${(free / 1073741824).toFixed(1)} GB` : state === 'izin' ? 'Buka kunci HP, lalu terima popup izin USB debugging.' : 'HP belum tersambung. Periksa kabel USB.';
      $('status').className = `status ${state === 'siap' ? 'ok' : 'warn'}`;
      return;
    }
    $('status').textContent = !now.open ? 'Chrome tertutup' : now.user ? `Sudah login, ID ${now.user}` : 'Belum login. Login di Chrome atau impor cookies.';
    $('status').className = `status ${now.open ? (now.user ? 'ok' : 'warn') : ''}`;
    $('closeChrome').disabled = busy || !now.open;
  } catch (error) {
    $('status').textContent = String(error);
  }
}

async function showPaths(id) {
  $('chromePaths').hidden = true;
  if (!id) return;
  try {
    const now = await invoke('chrome_paths', { id });
    $('profilePath').textContent = now.profile;
    $('programPath').textContent = now.program || now.error;
    $('copyProgram').disabled = !now.program;
    $('openProfile').disabled = !now.made;
    $('profileNote').textContent = now.made ? 'Login Facebook tersimpan di folder data ini. Jangan dibagikan ke orang lain.' : 'Folder data dibuat otomatis saat Chrome akun ini pertama kali dibuka.';
    $('openProfile').onclick = () => invoke('open_profile', { id }).catch((error) => ($('accountDialog').querySelector('.error').textContent = String(error)));
    $('chromePaths').hidden = false;
  } catch (error) {
    $('accountDialog').querySelector('.error').textContent = String(error);
  }
}

async function showPhones(serial) {
  const list = await invoke('phones').catch(() => []);
  const ready = list.filter((p) => p.state === 'siap');
  if (serial && !ready.some((p) => p.serial === serial)) ready.push({ serial, name: 'HP sebelumnya, sedang tidak tersambung' });
  $('accountPhone').replaceChildren(...(ready.length ? ready.map((p) => el('option', { value: p.serial, textContent: `${p.name} (${p.serial})`, selected: p.serial === serial })) : [el('option', { value: '', textContent: 'Tidak ada HP yang tersambung' })]));
}

function askAccount(account) {
  const dialog = $('accountDialog');
  const phone = !!account.kind;
  dialog.querySelector('h2').textContent = phone ? PLATFORM[account.kind][0] : 'Akun Facebook';
  $('pageLabel').firstElementChild.textContent = phone ? `Username ${PLATFORM[account.kind][2]}` : 'Alamat fanspage';
  $('accountPage').placeholder = phone ? '@namaakun' : 'https://www.facebook.com/…';
  $('phoneLabel').hidden = !phone;
  $('readUser').onclick = () => readUser(account.kind);
  if (phone) showPhones(account.serial);
  $('accountName').value = account.name;
  $('accountPage').value = account.page;
  showPaths(phone ? '' : account.id);
  submit(dialog, async () => {
    data = await invoke('save_account', { account: { ...account, name: $('accountName').value.trim(), page: $('accountPage').value.trim(), serial: phone ? $('accountPhone').value : '' } });
    selected = null;
    results = {};
    render();
    showDetail();
    showGallery();
    refresh();
    showSample();
  });
}

async function readUser(kind) {
  const button = $('readUser');
  const error = $('accountDialog').querySelector('.error');
  error.textContent = '';
  button.disabled = true;
  button.lastElementChild.textContent = 'Membaca profil…';
  try {
    $('accountPage').value = `@${await invoke('phone_user', { kind, serial: $('accountPhone').value })}`;
  } catch (e) {
    error.textContent = String(e);
  }
  button.disabled = false;
  button.lastElementChild.textContent = 'Ambil dari HP';
}

/** Dialog tetap terbuka bila gagal, supaya isiannya tidak hilang. */
function submit(dialog, task) {
  // Hanya galat milik dialog; bagian di dalamnya (template waktu) punya galat sendiri yang bisa sedang tersembunyi.
  const error = dialog.querySelector('form > .error');
  const ok = dialog.querySelector('button[value=ok]');
  error.textContent = '';
  dialog.querySelector('form').onsubmit = async (event) => {
    if (event.submitter?.value !== 'ok') return;
    event.preventDefault();
    if (ok.disabled) return;
    ok.disabled = true;
    error.textContent = '';
    try {
      await flush();
      await task();
      dialog.close();
    } catch (e) {
      error.textContent = String(e);
      error.scrollIntoView({ block: 'nearest' });
    } finally {
      ok.disabled = false;
    }
  };
  dialog.showModal();
}

$('cookieDialog').addEventListener('close', () => {
  $('cookieText').value = '';
  $('cookieFile').value = '';
});
$('cookieFile').onchange = async () => {
  const file = $('cookieFile').files[0];
  if (file) $('cookieText').value = await file.text();
};

/** Akun menurut platform: Facebook, TikTok, lalu yang lain. Urutan ini juga urutan pengerjaan posting. */
const ranked = () => [...data.accounts].sort((a, b) => Object.keys(PLATFORM).indexOf(a.kind) - Object.keys(PLATFORM).indexOf(b.kind));
$('account').onclick = (event) => {
  event.stopPropagation();
  const box = $('account').getBoundingClientRect();
  menu(box.left, box.bottom + 4, ranked().map((a) => [`${a.name}${job?.account === a.id ? ' (sedang berjalan)' : ''}`, () => a.id === data.current || chooseAccount(a.id), false, PLATFORM[a.kind][1], a.id === data.current, a.kind || 'facebook']));
};
async function chooseAccount(id) {
  try {
    await change('select_account', { id });
  } catch (error) {
    notice(String(error), 'fail');
  }
  selected = null;
  if (!running) results = {};
  render();
  showDetail();
  showGallery();
  refresh(running);
  showSample();
}
$('editAccount').onclick = () => askAccount(account());
$('newAccount').onclick = (event) => {
  event.stopPropagation();
  const box = $('newAccount').getBoundingClientRect();
  const blank = { id: '', name: '', page: '', kind: '', serial: '' };
  menu(box.left, box.bottom + 4, [
    ['Fanspage Facebook (Chrome)', () => askAccount(blank), false, 'facebook-logo'],
    ['TikTok di HP (USB)', () => askAccount({ ...blank, kind: 'tiktok' }), false, 'tiktok-logo'],
    ['Shopee Video di HP (USB)', () => askAccount({ ...blank, kind: 'shopee' }), false, 'shopee'],
  ]);
};
$('openChrome').onclick = () => work('Membuka Chrome…', async () => {
  await invoke('open_chrome');
  return 'Chrome terbuka. Login di sana bila belum.';
});
$('closeChrome').onclick = () => work('Menutup Chrome…', closeChrome);
async function closeChrome() {
  await invoke('close_chrome');
  return 'Chrome ditutup. Login tetap tersimpan.';
}
$('importCookies').onclick = () => submit($('cookieDialog'), async () => {
  const name = account().name;
  setBusy(true);
  $('cookieWait').hidden = false;
  try {
    const user = await invoke('import_cookies', { text: $('cookieText').value });
    $('loginWhat').textContent = `Akun ${name}, ID ${user}.`;
    notice(`Berhasil masuk ke ${name}.`, 'ok');
  } finally {
    $('cookieWait').hidden = true;
    setBusy(false);
    refresh();
  }
  $('cookieDialog').close();
  submit($('loginDialog'), async () => {
    setBusy(true);
    try {
      notice(await closeChrome(), 'ok');
    } finally {
      setBusy(false);
      refresh();
    }
  });
});

// ---------- Konten ----------
const EMPTY = { caption: '', link: '', hashtag: '', keyword: '' };
const product = (path = data.draft.video) => data.rupa[path.replaceAll('/', '\\').toLowerCase()];
const sheetKey = (path) => path.replaceAll('/', '\\').toLowerCase();
/** Yang diketik di kolom kiri tetapi belum tertulis ke Excel, menurut video. Disimpan juga di WebView supaya tidak hilang bila panel ditutup selagi Excel terbuka. */
const DRAFTS = 'belum-ke-excel';
const drafts = JSON.parse(localStorage.getItem(DRAFTS) || '{}');
const sheetContent = (path = data.draft.video) => {
  const saved = data.sheets[sheetKey(path)];
  return saved && { ...saved, ...drafts[sheetKey(path)] };
};
let draftTimer;
let draftError = '';
let saving = null;
function draftLater(wait) {
  clearTimeout(draftTimer);
  draftTimer = setTimeout(saveDrafts, wait);
}
/** Tulis ketikan yang tertunda ke Excel. Yang gagal disimpan dan dicoba lagi. */
function saveDrafts() {
  clearTimeout(draftTimer);
  saving = (saving ?? Promise.resolve()).then(writeDrafts);
  return saving;
}
async function writeDrafts() {
  draftError = '';
  for (const [key, values] of Object.entries(drafts)) {
    const sent = { ...values };
    try {
      const source = data.sources.find((s) => key.startsWith(`${sheetKey(s.folder)}\\`));
      // Barisnya dicari ulang, karena Excel bisa diurutkan selagi ketikannya menunggu.
      if (!source) {
        delete drafts[key];
        continue;
      }
      const row = (await invoke('read_source', { id: source.id })).rows.find((r) => r.path && sheetKey(r.path) === key);
      if (!row) throw 'Baris video ini tidak ada lagi di Excel.';
      await invoke('set_source_content', { id: source.id, line: row.line, name: row.name, values: sent });
      data.sheets = (await invoke('read_source', { id: source.id })).contents;
      // Yang diketik lagi selagi menyimpan belum ikut tertulis.
      for (const [field, value] of Object.entries(sent)) if (drafts[key][field] === value) delete drafts[key][field];
      if (!Object.keys(drafts[key]).length) delete drafts[key];
    } catch (error) {
      draftError = String(error);
    }
  }
  localStorage.setItem(DRAFTS, JSON.stringify(drafts));
  if (Object.keys(drafts).length) draftLater(5000);
  if (book() && loaded === book().id && (await readSheet().catch(() => false))) showSheet();
  showOrigin();
}
/** Isi Excel didahulukan. Selain itu perubahan di panel didahulukan, lalu isi dari Rupa Studio. */
const content = (path = data.draft.video) => sheetContent(path) || data.contents[path] || product(path)?.content || EMPTY;

function showOrigin() {
  // Kolomnya bisa sedang disembunyikan, jadi kegagalan menyimpan juga ditandai di tombolnya.
  $('side').classList.toggle('warn', !!draftError && !!Object.keys(drafts).length);
  if (sheetContent()) {
    const { own_button: button } = sheetContent();
    const pending = !!drafts[sheetKey(data.draft.video)];
    const scheduled = data.postings.some((p) => p.video === data.draft.video && p.status === 'waiting');
    $('product').classList.toggle('warn', pending && !!draftError);
    if (pending) $('product').textContent = draftError ? `Belum tersimpan ke Excel: ${draftError} Dicoba lagi otomatis.` : 'Menyimpan ke Excel…';
    else $('product').textContent = `Tersimpan di Excel. ${scheduled ? 'Video ini sudah terjadwal dengan isi sebelumnya; untuk memakai isi baru, batalkan lalu jadwalkan lagi. ' : ''}${button ? `Teks tombolnya: ${button}` : 'Kolom teks_tombol kosong, jadi memakai teks tombol di bawah.'}`;
    $('origin').hidden = true;
    return;
  }
  $('product').classList.remove('warn');
  const from = product();
  const edited = data.contents[data.draft.video];
  $('product').textContent = from ? `${from.code} · ${from.title}` : data.draft.video ? `Video ini belum dipasang ke produk di Rupa Studio.${onPhone() ? ' Isi sendiri nama produknya di bawah.' : ''}` : '';
  $('origin').hidden = !(from && edited && FIELDS.some((key) => edited[key] !== from.content[key]));
}
$('revert').onclick = async () => {
  try {
    await change('revert_content', { video: data.draft.video });
    showDetail();
    mark();
  } catch (error) {
    notice(String(error), 'fail');
  }
};

for (const key of FIELDS) {
  $(key).oninput = () => {
    if (sheetContent()) {
      const at = sheetKey(data.draft.video);
      drafts[at] = { ...drafts[at], [key]: $(key).value };
      localStorage.setItem(DRAFTS, JSON.stringify(drafts));
      draftLater(1000);
      showOrigin();
      return;
    }
    data.contents[data.draft.video] = { ...content(), [key]: $(key).value };
    later('content');
    if (key === 'caption') mark();
    showOrigin();
  };
}
$('button').oninput = () => {
  data.draft.button = $('button').value;
  later('content');
  showSample();
};
async function showSample() {
  try {
    const text = await invoke('sample', { text: data.draft.button });
    $('sample').textContent = text ? `Contoh: ${text} (${[...text].length} karakter)` : '';
  } catch (error) {
    $('sample').textContent = String(error);
  }
}

function showDetail() {
  const video = videos.find((v) => v.path === data.draft.video);
  $('detailTitle').textContent = video ? video.name : 'Belum ada video dipilih';
  $('fields').disabled = !video;
  // Kolom yang sedang diketik tidak ditimpa.
  for (const key of FIELDS) if (document.activeElement !== $(key)) $(key).value = content()[key];
  $('buttonLabel').textContent = onPhone() ? 'Teks di keranjang (paling banyak 30 karakter), berlaku untuk semua video' : 'Teks tombol produk, berlaku untuk semua video yang tidak punya teks_tombol di Excel';
  // Di Shopee namanya hanya untuk mencocokkan produk dari link, jadi cukup diisi bila Rupa Studio tidak punya.
  const shopee = document.body.dataset.kind === 'shopee';
  $('keywordBox').hidden = shopee && !!product();
  $('keywordLabel').textContent = shopee ? 'Nama produk, samakan dengan awal namanya di Shopee' : 'Kata kunci cari produk di TikTok';
  $('keyword').placeholder = '';
  if (video && onPhone()) invoke('keyword', { video: video.path }).then((word) => ($('keyword').placeholder = word));
  showOrigin();
  if (document.activeElement !== $('button')) $('button').value = data.draft.button;
}
async function selectVideo(path) {
  try {
    // Kolom yang aktif tidak ditimpa, jadi dilepas dulu supaya isi video lama tidak tertinggal di video baru.
    if ($('fields').contains(document.activeElement)) document.activeElement.blur();
    await change('select_video', { video: path });
    showDetail();
    mark();
  } catch (error) {
    notice(String(error), 'fail');
  }
}

const source = (video) => `${convertFileSrc(video.path)}?${video.time}`;

// Galeri hanya berisi gambar kecil. Tiap gambar dibuat sekali dari videonya, satu per satu, lalu disimpan.
const THUMBS = 'gambar-kecil';
const thumbKey = (video) => `/gambar/${encodeURIComponent(video.path)}?${video.time}`;
const thumbs = new Map();
const queue = [];
let making = false;

async function shoot(video) {
  const film = el('video', { muted: true, preload: 'auto', crossOrigin: 'anonymous' });
  let timeout;
  try {
    await new Promise((done, fail) => {
      timeout = setTimeout(() => fail('Terlalu lama'), 10000);
      film.onloadedmetadata = () => (film.currentTime = Math.min(0.5, film.duration / 2 || 0));
      film.onseeked = done;
      film.onerror = () => fail('Tidak bisa dibaca');
      film.src = source(video);
    });
    const width = 300;
    const canvas = el('canvas', { width, height: Math.round((width * film.videoHeight) / film.videoWidth) });
    canvas.getContext('2d').drawImage(film, 0, 0, canvas.width, canvas.height);
    return await new Promise((done, fail) => canvas.toBlob((blob) => (blob ? done(blob) : fail('Kosong')), 'image/jpeg', 0.8));
  } finally {
    clearTimeout(timeout);
    film.onerror = null;
    film.removeAttribute('src');
    film.load();
  }
}

const waits = new Map(); // gambar yang sedang disiapkan, supaya video yang sama tidak dibaca dua kali
let turn = Promise.resolve();
async function thumb(video) {
  const key = thumbKey(video);
  if (thumbs.has(key)) return thumbs.get(key);
  if (!waits.has(key)) waits.set(key, readThumb(video, key).finally(() => waits.delete(key)));
  return waits.get(key);
}
async function readThumb(video, key) {
  const store = await caches.open(THUMBS);
  const saved = await store.match(key);
  let blob;
  if (saved) blob = await saved.blob();
  else {
    const shot = turn.then(() => shoot(video));
    turn = shot.catch(() => {});
    blob = await shot;
    await store.put(key, new Response(blob));
  }
  const url = URL.createObjectURL(blob);
  thumbs.set(key, url);
  return url;
}

/** Waktu file semua video di daftar Posting, dari sumber mana pun; null berarti filenya sudah tidak ada. */
let postFiles = {};
let filing = null;
function readPostFiles() {
  return (filing ??= invoke('posting_files').then((files) => {
    const changed = Object.keys(files).some((path) => files[path] !== postFiles[path]);
    postFiles = files;
    for (const { video } of data.postings) postFiles[video] ??= null;
    return changed;
  }).finally(() => (filing = null)));
}
/** Daftar Posting bisa berisi video dari sumber yang sedang tidak dibuka. */
function showPostFiles() {
  readPostFiles().then((changed) => changed && showPosts(), () => {});
}

async function makeThumbs() {
  if (making) return;
  making = true;
  while (queue.length) {
    const { video, frame } = queue.shift();
    // Video yang tidak terbaca dibiarkan tanpa gambar; tetap bisa dipilih dan diunggah.
    const src = await thumb(video).catch(() => '');
    if (src && frame.isConnected) frame.prepend(el('img', { src, alt: '' }));
  }
  making = false;
}

/** Buang gambar milik video yang sudah tidak ada di folder maupun di daftar Posting. */
async function tidy() {
  const keep = new Set(videos.map(thumbKey));
  await readPostFiles();
  for (const [path, time] of Object.entries(postFiles)) if (time !== null) keep.add(thumbKey({ path, time }));
  for (const [key, url] of thumbs) {
    if (keep.has(key)) continue;
    URL.revokeObjectURL(url);
    thumbs.delete(key);
  }
  const store = await caches.open(THUMBS);
  for (const request of await store.keys()) {
    const { pathname, search } = new URL(request.url);
    if (!keep.has(pathname + search)) await store.delete(request);
  }
}

const seen = new IntersectionObserver((entries) => {
  for (const { isIntersecting, target } of entries) {
    if (!isIntersecting) continue;
    seen.unobserve(target);
    queue.push({ video: target.video, frame: target });
  }
  makeThumbs();
}, { root: $('gallery'), rootMargin: '300px' });

/** Hanya satu video dimuat dalam satu waktu, dan dilepas dari memori begitu berhenti. */
let film = null;
function stopFilm() {
  if (!film) return;
  const old = film;
  film = null;
  old.onerror = old.onended = null;
  old.pause();
  old.removeAttribute('src');
  old.load();
  const frame = old.parentElement;
  if (document.fullscreenElement === frame) document.exitFullscreen();
  old.remove();
  frame.querySelector('.film').remove();
  frame.classList.remove('playing');
  playButton(frame.querySelector('.play'), false);
}
function playButton(button, on) {
  setIcon(button, on ? 'stop' : 'play');
  hint(button, on ? 'Hentikan video' : 'Putar video', on ? 'Kembali ke gambar kecil.' : 'Memutar video di sini. Video lain yang sedang diputar berhenti.');
}
/** Kendali video sendiri: bawaan WebView menyembunyikan layar penuh di balik menu titik tiga. */
function filmBar(film, frame) {
  const clock = (s) => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, '0')}`;
  const button = (name, title, act) => hint(el('button', { type: 'button', onclick: act }, icon(name)), title);
  const change = (node, name, title) => {
    setIcon(node, name);
    hint(node, title);
  };
  const toggle = () => (film.paused ? film.play().catch(() => {}) : film.pause());
  const full = () => (document.fullscreenElement ? document.exitFullscreen() : frame.requestFullscreen());
  const pause = button('pause', 'Jeda', toggle);
  const sound = button('speaker-high', 'Matikan suara', () => (film.muted = !film.muted));
  const wide = button('corners-out', 'Layar penuh', full);
  const seek = el('input', { type: 'range', min: 0, max: 1, step: 'any', value: 0, ariaLabel: 'Posisi video', oninput: () => (film.currentTime = seek.value * (film.duration || 0)) });
  const time = el('span');
  film.onplay = film.onpause = () => change(pause, film.paused ? 'play' : 'pause', film.paused ? 'Lanjutkan' : 'Jeda');
  film.onvolumechange = () => change(sound, film.muted ? 'speaker-x' : 'speaker-high', film.muted ? 'Nyalakan suara' : 'Matikan suara');
  film.ontimeupdate = film.onloadedmetadata = () => {
    seek.value = film.currentTime / film.duration || 0;
    time.textContent = `${clock(film.currentTime)} / ${clock(film.duration || 0)}`;
  };
  film.onclick = toggle;
  film.ondblclick = full;
  frame.onfullscreenchange = () => change(wide, document.fullscreenElement ? 'corners-in' : 'corners-out', document.fullscreenElement ? 'Keluar dari layar penuh' : 'Layar penuh');
  return el('div', { className: 'film' }, seek, pause, sound, time, wide);
}
function playFilm(video, frame) {
  const again = film?.parentElement === frame;
  stopFilm();
  if (again) return;
  film = el('video', { autoplay: true, playsInline: true, src: source(video), onended: stopFilm, onerror: () => {
    stopFilm();
    notice(`${video.name} tidak bisa diputar di panel, tetapi tetap bisa diunggah.`, 'fail');
  } });
  frame.classList.add('playing');
  frame.querySelector('.play').before(film, filmBar(film, frame));
  frame.parentElement.scrollIntoView({ block: 'nearest' });
  playButton(frame.querySelector('.play'), true);
}

function clip(video) {
  const play = el('button', { type: 'button', className: 'play' }, icon('play'));
  playButton(play, false);
  const tick = hint(el('input', { type: 'checkbox', className: 'tick', onchange: () => {
    if (tick.checked) picked.add(video.path);
    else picked.delete(video.path);
    showPicked();
  } }), 'Pilih untuk diposting', 'Centang satu atau beberapa video, lalu klik Posting sekarang atau Jadwalkan.');
  const frame = el('div', { className: 'frame' }, tick, play);
  frame.video = video;
  play.onclick = () => playFilm(video, frame);
  const card = el('div', { className: 'clip', onclick: (event) => {
    // Yang baru dicentang ikut dibuka, supaya tombol Jalankan memakai video yang sama.
    if (event.target === tick && tick.checked) return selectVideo(video.path);
    if (!event.target.closest('.play, video, .film, .tick')) selectVideo(video.path);
  } }, frame, el('button', { type: 'button', className: 'pick' }, el('span'), el('small')));
  card.dataset.path = video.path;
  card.dataset.name = video.name;
  seen.observe(frame);
  return card;
}

/** Perbarui tanda pilihan dan caption tanpa memuat ulang gambarnya. */
function mark() {
  for (const line of $('sheet').children) line.classList.toggle('on', !!line.dataset.path && line.dataset.path === data.draft.video);
  for (const card of $('gallery').children) {
    const { path, name } = card.dataset;
    const [title, state] = card.lastElementChild.children;
    const from = product(path);
    const ready = content(path).caption.trim();
    title.textContent = `${from ? `${from.code} · ` : ''}${name}`;
    const sent = ranked().map((a) => [a, postOf(path, a.id)]).filter(([, post]) => post);
    const said = sent.map(([a, post]) => `${a.name}: ${postLabel(post)}`);
    state.className = sent.length ? 'sent' : ready ? 'ready' : '';
    state.replaceChildren(...(sent.length ? sent.map(([a, post], i) => hint(el('span', { className: STATUS[post.status][1], role: 'img' }, icon(PLATFORM[a.kind][1])), said[i], post.note)) : [ready ? 'Caption siap' : 'Belum ada caption']));
    if (sent.length === 1) state.append(el('span', { className: STATUS[sent[0][1].status][1], textContent: postLabel(sent[0][1]) }));
    card.querySelector('.tick').checked = picked.has(path);
    card.classList.toggle('on', path === data.draft.video);
    hint(card.lastElementChild, `${title.textContent}, ${said.join(', ') || state.textContent}`, from ? `${from.title}. ${path}` : path).setAttribute('aria-pressed', path === data.draft.video);
  }
}

// ---------- Sumber Excel ----------
/** Sumber Excel yang sedang dibuka, atau tidak ada bila galerinya Rupa Studio. Akun di HP selalu memakai Rupa Studio. */
const book = () => (onPhone() ? undefined : data.sources.find((s) => s.id === data.source));
let rows = []; // isi Excel sumber itu
let loaded = null; // ID sumber yang isinya sedang ada di `videos`
let sheetNote = { fresh: 0, unwritten: '' };
const rowTime = (row) => (row.day && row.clock ? new Date(`${row.day}T${row.clock}`).getTime() : 0);
const dayText = (day) => new Date(`${day}T00:00`).toLocaleDateString('id-ID', { weekday: 'short', day: 'numeric', month: 'short', year: 'numeric' });

/** Teks, warna, penjelasan, dan golongan satu baris. Golongan `sent` tidak bisa dicentang lagi. */
function rowState(row) {
  const post = row.path && postOf(row.path, book().account);
  if (post && !['failed', 'missed'].includes(post.status)) {
    const now = row.content;
    const time = rowTime(row);
    const moved = post.status === 'waiting' && (['caption', 'link', 'hashtag', 'own_button'].some((key) => now[key] !== post.content[key]) || (time && time !== post.time));
    if (moved) return [`${postLabel(post)}, berbeda dengan Excel`, 'amber', 'Isi atau jam di Excel tidak sama dengan yang sudah dijadwalkan. Yang dipakai adalah jadwalnya. Untuk memakai isi Excel, batalkan jadwalnya di tab Posting, lalu jadwalkan lagi.', 'sent'];
    return [postLabel(post), STATUS[post.status][1], post.note, 'sent'];
  }
  if (row.done) return [row.status, row.status.toLowerCase() === 'terposting' ? 'green' : 'amber', 'Menurut kolom status di Excel. Kosongkan sel statusnya bila video ini memang ingin diposting lagi.', 'sent'];
  if (row.problem) return [row.problem, 'amber', `Perbaiki baris ${row.line} di Excel, lalu simpan.`, 'problem'];
  if (post) return [`${STATUS[post.status][0]}, bisa dijadwalkan lagi`, STATUS[post.status][1], post.note, 'ready'];
  const time = rowTime(row);
  if (time && time < Date.now()) return ['Jamnya sudah lewat', 'amber', 'Ganti tanggal atau jamnya di Excel, atau pakai Posting sekarang.', 'ready'];
  return ['Siap', 'green', 'Centang, lalu klik Jadwalkan.', 'ready'];
}

/** Ubah jam terbit satu baris, disimpan ke Excel. Yang sudah terjadwal ikut pindah jadwalnya. */
function askRowTime(row) {
  const dialog = $('timeDialog');
  const { id, account: owner } = book();
  const post = row.path && postOf(row.path, owner);
  const waiting = post?.status === 'waiting' ? post : null;
  $('timeWhat').textContent = row.name;
  const now = waiting ? local(waiting.time) : '';
  $('timeDay').value = now ? now.slice(0, 10) : row.day;
  $('timeClock').value = now ? now.slice(11) : row.clock;
  $('timeDay').min = local(Date.now()).slice(0, 10);
  $('timeClear').hidden = !!waiting;
  $('timeHint').textContent = waiting ? 'Video ini sudah terjadwal. Jadwal dan Excel diubah bersamaan.' : 'Jam boleh kosong, berarti memakai jam template di tanggal itu.';
  $('timeClear').onclick = () => {
    $('timeDay').value = $('timeClock').value = '';
    dialog.querySelector('button[value=ok]').click();
  };
  submit(dialog, async () => {
    const [day, clock] = [$('timeDay').value, $('timeClock').value];
    if (clock && !day) throw 'Isi tanggalnya juga.';
    if (waiting && !(day && clock)) throw 'Isi tanggal dan jamnya.';
    const time = day && clock ? new Date(`${day}T${clock}`).getTime() : 0;
    if (time ? time <= Date.now() : day && day < local(Date.now()).slice(0, 10)) throw 'Jam itu sudah lewat.';
    await invoke('set_source_time', { id, line: row.line, name: row.name, day, clock });
    try {
      if (waiting) await change('set_posting', { id: waiting.id, action: 'time', time });
    } catch (error) {
      throw `Excel sudah diubah, tetapi jadwalnya belum: ${error}`;
    } finally {
      await loadVideos();
    }
  });
}

/** Tampilan isi Excel: daftar menurun, atau kotak-kotak bergambar besar seperti galeri Rupa Studio. */
const VIEW = 'tampilan-excel';
let grid = localStorage.getItem(VIEW) === 'kotak';
function showView() {
  $('sheet').classList.toggle('grid', grid);
  setIcon($('sheetView'), grid ? 'list' : 'squares-four');
  hint($('sheetView'), grid ? 'Tampilkan sebagai daftar' : 'Tampilkan sebagai kotak', grid ? 'Satu baris per video, lengkap dengan captionnya.' : 'Gambar videonya besar, seperti galeri Rupa Studio.');
}
$('sheetView').onclick = () => {
  grid = !grid;
  localStorage.setItem(VIEW, grid ? 'kotak' : 'daftar');
  showView();
  $('sheet').scrollTop = 0;
};
showView();
/** Di tampilan kotak hanya tombol putarnya yang memutar; bagian gambar lain memilih videonya. Enter dan Spasi selalu memutar. */
const plays = (event) => !grid || !event.detail || !!event.target.closest('.icon');

/** Baris yang belum siap tetap bisa dipilih, supaya jelas mana yang masih harus diisi; saat dijadwalkan dilewati. */
const pickable = (row, kind) => !!row.path && kind !== 'sent';

function sheetRow(row) {
  const [text, color, info, kind] = rowState(row);
  const video = videos.find((v) => v.path === row.path);
  const picture = el('img', { className: 'thumb', alt: '' });
  if (video) thumb(video).then((src) => (picture.src = src), () => {});
  const tick = hint(el('input', { type: 'checkbox', className: 'tick', checked: picked.has(row.path), disabled: !pickable(row, kind), onchange: () => {
    if (tick.checked) picked.add(row.path);
    else picked.delete(row.path);
    showPicked();
  } }), `Pilih ${row.name}`, 'Centang satu atau beberapa baris, atau tahan dan seret mouse, lalu klik Posting sekarang atau Jadwalkan.');
  if (!pickable(row, kind)) hint(tick, 'Tidak bisa dipilih', kind === 'sent' ? 'Sudah dijadwalkan atau diposting.' : text);
  const play = hint(el('button', { type: 'button', className: 'film-open', disabled: !video, onclick: (event) => plays(event) && openFilm(row.path, video.time) }, picture, icon('play')), 'Putar video', row.name);
  const name = hint(el('button', { type: 'button', className: 'pick cell', disabled: !video, textContent: row.name || '(kosong)' }), row.name || 'Nama video kosong', `Baris ${row.line} di Excel. Klik untuk mencentang dan membukanya.`);
  const time = row.day ? `${dayText(row.day)}${row.clock ? ` ${row.clock.replace(':', '.')}` : ', jam template'}` : 'Jam template';
  // Yang sudah atau sedang diposting tidak punya jam untuk diubah lagi.
  const fixed = kind === 'sent' && postOf(row.path, book().account)?.status !== 'waiting';
  const words = [row.content.caption, row.content.hashtag].filter(Boolean).join(' ');
  const line = el('li', { className: row.path && row.path === data.draft.video ? 'on' : '', onclick: (event) => {
    // Yang baru dicentang ikut dibuka, supaya tombol Jalankan memakai video yang sama.
    if (video && event.target === tick && tick.checked) return selectVideo(row.path);
    if (!video || event.target.closest('.tick, .when') || (event.target.closest('.film-open') && plays(event))) return;
    // Dari kotak centang sampai nama video ikut mencentang; caption dan status hanya membuka barisnya di kolom kiri.
    if (!tick.disabled && !event.target.closest('.words, .state') && event.clientX <= name.getBoundingClientRect().right) {
      tick.click();
      if (tick.checked) return;
    }
    selectVideo(row.path);
  } }, tick, play, name, hint(el('span', { className: `cell words ${words ? '' : 'dim'}`, textContent: words || '(kosong)' }), 'Caption', words),
  hint(el('button', { type: 'button', className: `when ${row.day ? '' : 'dim'}`, textContent: time, disabled: fixed, onclick: () => askRowTime(row) }), `Jam terbit: ${time}`, fixed ? '' : 'Klik untuk mengubah. Tersimpan ke Excel.'), hint(el('span', { className: `cell state ${color}`, textContent: text }), text, info));
  line.dataset.kind = kind;
  if (row.path) line.dataset.path = row.path;
  if (pickable(row, kind)) line.dataset.pick = row.path;
  return line;
}

/** Urutan tabel menurut jam terbit: '' seperti di Excel, 'up' paling awal dulu, 'down' paling akhir dulu. Excel-nya tidak ikut diurutkan. */
let sorted = '';
const SORTS = {
  '': ['up', 'Klik untuk mengurutkan dari yang paling awal terbit.'],
  up: ['down', 'Terurut dari yang paling awal. Klik untuk membalik.'],
  down: ['', 'Terurut dari yang paling akhir. Klik untuk kembali ke urutan Excel.'],
};
/** Jadwal yang berlaku, lalu jam di Excel. Yang hanya bertanggal dihitung akhir harinya; 0 berarti belum ada jamnya. */
function sortTime(row) {
  const post = row.path && postOf(row.path, book().account);
  if (post && !['failed', 'missed'].includes(post.status)) return post.time;
  return rowTime(row) || (row.day ? new Date(`${row.day}T23:59:59`).getTime() : 0);
}
function sortHead() {
  const [next, info] = SORTS[sorted];
  return hint(el('button', { type: 'button', className: `sort ${sorted}`, onclick: () => {
    sorted = next;
    showSheet();
    $('sheet').scrollTop = 0;
    $('sheet').querySelector('.sort').focus({ preventScroll: true });
  } }, 'Jam terbit', icon(sorted ? 'caret-down' : 'arrows-vertical')), 'Urutkan jam terbit', info);
}

function showSheet() {
  const list = rows.map((row) => [row, rowState(row)[3]]);
  for (const path of picked) if (!list.some(([row, kind]) => row.path === path && pickable(row, kind))) picked.delete(path);
  if ($('lasso').hidden) showPicked();
  const find = $('search').value.trim().toLowerCase();
  const only = $('sheetOnly').value;
  const shown = list.filter(([row, kind]) => (!only || kind === only) && `${row.name} ${row.content.caption} ${row.content.hashtag}`.toLowerCase().includes(find)).map(([row]) => row);
  if (sorted) {
    const times = new Map(shown.map((row) => [row, sortTime(row)]));
    // Yang belum punya jam selalu di bawah.
    shown.sort((a, b) => {
      const [x, y] = [times.get(a), times.get(b)];
      return !x || !y ? !x - !y : sorted === 'up' ? x - y : y - x;
    });
  }
  const top = $('sheet').scrollTop;
  const head = el('li', { className: 'head' }, el('span', { textContent: 'Video' }), el('span', { className: 'words', textContent: 'Caption' }), sortHead(), el('span', { className: 'state', textContent: 'Status' }));
  $('sheet').replaceChildren(head, ...shown.map(sheetRow));
  if (!shown.length) $('sheet').append(el('li', { className: 'empty', textContent: rows.length ? 'Tidak ada baris yang cocok.' : 'Excel-nya masih kosong. Taruh video di foldernya, lalu tambahkan ke Excel.' }));
  $('sheet').scrollTop = top;
  const count = (kind) => list.filter(([, k]) => k === kind).length;
  const to = account(book().account);
  $('libraryNote').textContent = [`Ke ${to ? to.name : 'akun yang sudah dihapus'}`, `${count('ready')} siap`, count('problem') && `${count('problem')} perlu diperbaiki`, count('sent') && `${count('sent')} sudah dijadwalkan atau diposting`].filter(Boolean).join(' · ');
  $('rupa').textContent = sheetNote.unwritten ? `Status belum ditulis ke Excel: ${sheetNote.unwritten}` : '';
  $('rupa').className = 'status warn';
  $('sheetFresh').hidden = !sheetNote.fresh;
  $('sheetFresh').firstElementChild.textContent = `${sheetNote.fresh} video di folder belum ada di Excel.`;
}

/** Baca ulang Excel. Hasilnya true bila ada yang berubah. */
async function readSheet() {
  const { id } = book();
  const now = await invoke('read_source', { id });
  if (book()?.id !== id) return false;
  const next = { fresh: now.fresh, unwritten: now.unwritten };
  const same = JSON.stringify([rows, sheetNote]) === JSON.stringify([now.rows, next]);
  rows = now.rows;
  sheetNote = next;
  data.sheets = now.contents;
  return !same;
}

function showSources() {
  const now = book();
  $('source').replaceChildren(el('option', { value: '', textContent: 'Rupa Studio' }), ...data.sources.map((s) => el('option', { value: s.id, textContent: `${s.name} (Excel)` })));
  $('source').value = now?.id ?? '';
  for (const id of ['sourceEdit', 'sourceExcel', 'sourceFolder', 'sheetOnly', 'sheetView', 'sheet']) $(id).hidden = !now;
  for (const id of ['group', 'only', 'folder', 'gallery']) $(id).hidden = !!now;
  $('search').placeholder = now ? 'Cari video atau caption' : 'Cari video atau produk';
  if (!now) $('sheetFresh').hidden = true;
}
/** Pindah sumber, dan bila bisa, panel ikut pindah ke fanspage dan tugasnya. */
async function openSource() {
  picked.clear();
  showPicked();
  rows = [];
  const now = book();
  if (now && !busy && account(now.account)) await goTo(now.account, now.task);
  await loadVideos();
  sync();
}
$('source').onchange = async () => {
  try {
    await change('select_source', { id: $('source').value });
    await openSource();
  } catch (error) {
    notice(String(error), 'fail');
  }
};
function askSource(now) {
  const dialog = $('sourceDialog');
  const pages = data.accounts.filter((a) => !a.kind);
  dialog.querySelector('h2').textContent = now.id ? 'Ubah sumber' : 'Tambah sumber Excel';
  $('sourceName').value = now.name;
  $('sourcePath').value = now.folder;
  $('sourceAccount').replaceChildren(...pages.map((a) => el('option', { value: a.id, textContent: a.name, selected: a.id === now.account })));
  $('sourceTask').replaceChildren(...data.tasks.filter((t) => !t.kind).map((t) => el('option', { value: t.id, textContent: t.name, selected: t.id === now.task })));
  $('sourceDelete').hidden = !now.id;
  $('sourceDelete').lastElementChild.textContent = 'Lepaskan';
  const error = dialog.querySelector('.error');
  $('sourcePick').onclick = async () => {
    try {
      const folder = await invoke('pick_folder');
      if (folder) $('sourcePath').value = folder;
    } catch (e) {
      error.textContent = String(e);
    }
  };
  $('sourceDelete').onclick = async () => {
    const text = $('sourceDelete').lastElementChild;
    if (text.textContent === 'Lepaskan') return (text.textContent = 'Klik lagi untuk melepaskan');
    try {
      await change('delete_source', { id: now.id });
      dialog.close();
      await openSource();
    } catch (e) {
      error.textContent = String(e);
    }
  };
  submit(dialog, async () => {
    data = await invoke('save_source', { source: { id: now.id, name: $('sourceName').value, folder: $('sourcePath').value, account: $('sourceAccount').value, task: $('sourceTask').value } });
    await openSource();
  });
}
$('sourceNew').onclick = () => askSource({ id: '', name: '', folder: '', account: data.current, task: data.task });
$('sourceEdit').onclick = () => askSource(book());
for (const [id, folder] of [['sourceExcel', false], ['sourceFolder', true]]) $(id).onclick = () => invoke('open_source', { id: book().id, folder }).catch((error) => notice(String(error), 'fail'));
$('sheetFill').onclick = async () => {
  try {
    const count = await invoke('fill_source', { id: book().id });
    await loadVideos();
    notice(`${count} video ditambahkan ke Excel. Klik Buka Excel untuk mengisi captionnya.`, 'ok');
  } catch (error) {
    notice(String(error), 'fail');
  }
};
$('sheetOnly').onchange = () => showSheet();

function showGallery() {
  showSources();
  // Pindah antara akun Facebook dan HP juga bisa mengganti sumbernya.
  if (loaded !== null && loaded !== (book()?.id ?? '')) return void loadVideos();
  if (book()) {
    seen.disconnect();
    queue.length = 0;
    stopFilm();
    $('gallery').replaceChildren();
    showSheet();
    return;
  }
  const find = $('search').value.trim().toLowerCase();
  const group = $('group').value;
  const only = $('only').value;
  const list = videos.filter((v) => (!group || v.group === group) && (!only || !!postOf(v.path) === (only === 'any')) && `${v.name} ${product(v.path)?.code ?? ''} ${product(v.path)?.title ?? ''}`.toLowerCase().includes(find));
  seen.disconnect();
  queue.length = 0;
  stopFilm();
  $('gallery').replaceChildren(...list.map(clip));
  $('libraryNote').textContent = list.length ? `${list.length} video di ${data.folder}` : videos.length ? 'Tidak ada video yang cocok.' : `Belum ada video di ${data.folder}`;
  mark();
}

async function loadVideos() {
  let problem = '';
  const source = book()?.id ?? '';
  try {
    const list = await invoke('videos', { source });
    // Sumbernya diganti selagi dibaca; pembacaan berikutnya yang berlaku.
    if ((book()?.id ?? '') !== source) return;
    videos = list;
    loaded = source;
    showPostFiles();
    if (source) await readSheet();
    else tidy().catch(() => {});
    // Video dari sumber lain tidak boleh tertinggal sebagai pilihan, karena tombol Jalankan akan mengunggahnya.
    if (data.draft.video && !videos.some((v) => v.path === data.draft.video)) await change('select_video', { video: '' });
    for (const path of picked) if (!videos.some((v) => v.path === path)) picked.delete(path);
    showPicked();
  } catch (error) {
    videos = [];
    rows = [];
    loaded = source;
    problem = String(error);
  }
  const group = $('group').value;
  const groups = [...new Set(videos.map((v) => v.group).filter(Boolean))].sort((a, b) => a.localeCompare(b, 'id'));
  $('group').replaceChildren(el('option', { value: '', textContent: 'Semua folder' }), ...groups.map((g) => el('option', { value: g, textContent: g, selected: g === group })));
  showGallery();
  showPosts();
  if (problem) $('libraryNote').textContent = problem;
  showDetail();
}
$('search').oninput = showGallery;
$('group').onchange = showGallery;
$('only').onchange = showGallery;
/** Samakan dengan Rupa Studio dan isi folder. Galeri hanya digambar ulang bila daftar videonya berubah. */
let syncing = false;
async function sync() {
  if (syncing || busy) return;
  syncing = true;
  try {
    const source = book()?.id ?? '';
    if (source) {
      const list = await invoke('videos', { source });
      if (book()?.id === source && ((await readSheet()) || JSON.stringify(list) !== JSON.stringify(videos))) await loadVideos();
      return;
    }
    let state = ['Rupa Studio tersambung.', 'ok'];
    try {
      if (await invoke('sync_rupa')) {
        await flush();
        data.rupa = (await invoke('load')).rupa;
        showDetail();
        mark();
      }
    } catch (error) {
      state = [`${error} Memakai data terakhir.`, 'warn'];
    }
    if (book()) return;
    $('rupa').textContent = state[0];
    $('rupa').className = `status ${state[1]}`;
    const now = await invoke('videos', { source: '' }).catch(() => null);
    if (now && !book() && JSON.stringify(now) !== JSON.stringify(videos)) await loadVideos();
  } catch (error) {
    notice(String(error), 'fail');
  } finally {
    syncing = false;
  }
}
$('reload').onclick = async () => {
  await loadVideos();
  sync();
};
window.addEventListener('focus', sync);
setInterval(sync, 30000);
listen('sheet', ({ payload }) => data && payload === book()?.id && sync());
$('folder').onclick = () => ask('Folder konten', 'Lokasi folder', data.folder, null, async (folder) => {
  await change('set_folder', { folder });
  await loadVideos();
});

// ---------- Posting ----------
const STATUS = {
  waiting: ['Terjadwal', 'blue'], running: ['Berjalan', 'blue'], publishing: ['Menekan Publish', 'blue'], posted: ['Terposting', 'green'],
  failed: ['Gagal', 'red'], check: ['Perlu dicek', 'amber'], missed: ['Terlewat', 'amber'],
};
const picked = new Set();
const when = (time) => new Date(time).toLocaleString('id-ID', { weekday: 'short', day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit' });
const fileName = (path) => path.split('\\').pop();
const postLabel = (post) => (post.status !== 'waiting' ? STATUS[post.status][0] : post.time <= Date.now() ? 'Menunggu giliran' : `Terjadwal ${when(post.time)}`);

/** Keadaan terpenting satu video di satu akun: yang sedang berlangsung dulu, lalu yang sudah terposting. */
function postOf(path, id = data.current) {
  const order = ['publishing', 'running', 'waiting', 'check', 'posted', 'missed', 'failed'];
  return data.postings.filter((p) => p.video === path && p.account === id).sort((a, b) => order.indexOf(a.status) - order.indexOf(b.status))[0];
}

function countPicked() {
  if ($('rupa').classList.contains('bad')) $('rupa').textContent = '';
  const waiting = book() ? rows.filter((row) => picked.has(row.path) && rowState(row)[3] === 'problem').length : 0;
  $('pickCount').textContent = `${picked.size} dipilih${waiting ? `, ${waiting} belum siap` : ''}`;
}
function showPicked() {
  $('pickBar').hidden = !picked.size;
  countPicked();
}
/** Seret mouse di `gallery` untuk mencentang semua isi yang tersentuh kotak. Mulai dari yang bercentang berarti melepas centangnya.
    `key` adalah nama data penanda isinya, `still` bagian yang tidak memulai seretan. */
const dragPick = (gallery, picked, key, still, { count, cancel, done }) => gallery.addEventListener('pointerdown', (event) => {
  const area = () => gallery.getBoundingClientRect();
  if (event.button !== 0 || event.pointerType === 'touch' || event.target.closest(still)) return;
  if (event.clientX - area().left > gallery.clientWidth + gallery.clientLeft) return;
  const card = event.target.closest(`[data-${key}]`);
  const on = !card || !picked.has(card.dataset[key]);
  const before = new Set(picked);
  // Titik awal dicatat menurut isi galeri, supaya tetap di tempatnya saat galeri tergulung.
  const inside = (x, y) => [x - area().left, y - area().top + gallery.scrollTop];
  const start = inside(event.clientX, event.clientY);
  let [x, y] = [event.clientX, event.clientY];
  let frame = 0;
  let active = false;
  const draw = () => {
    const box = area();
    const near = 36;
    // Makin dekat atau lewat tepi, makin cepat menggulung.
    const push = y < box.top + near ? y - box.top - near : y > box.bottom - near ? y - box.bottom + near : 0;
    if (push) gallery.scrollTop += Math.max(-22, Math.min(22, push / 3));
    const [ax, ay] = start;
    const [bx, by] = inside(Math.max(box.left, Math.min(x, box.left + gallery.clientWidth)), Math.max(box.top, Math.min(y, box.bottom)));
    const [left, top, right, bottom] = [Math.min(ax, bx) + box.left, Math.min(ay, by) + box.top - gallery.scrollTop, Math.max(ax, bx) + box.left, Math.max(ay, by) + box.top - gallery.scrollTop];
    const [from, to] = [Math.max(top, box.top), Math.min(bottom, box.bottom)];
    Object.assign($('lasso').style, { left: `${left}px`, top: `${from}px`, width: `${right - left}px`, height: `${Math.max(0, to - from)}px` });
    for (const item of gallery.children) {
      const c = item.getBoundingClientRect();
      const path = item.dataset[key];
      if (!path) continue;
      const hit = c.left < right && c.right > left && c.top < bottom && c.bottom > top;
      const now = hit ? on : before.has(path);
      if (now === picked.has(path)) continue;
      if (now) picked.add(path);
      else picked.delete(path);
      item.querySelector('.tick').checked = now;
    }
    // Bilah tombolnya baru muncul saat selesai; kalau muncul sekarang, galeri bergeser di bawah mouse.
    count();
    frame = requestAnimationFrame(draw);
  };
  const move = (e) => {
    [x, y] = [e.clientX, e.clientY];
    if (active || Math.hypot(x - event.clientX, y - event.clientY) < 6) return;
    active = true;
    gallery.setPointerCapture(event.pointerId);
    $('lasso').classList.toggle('off', !on);
    $('lasso').hidden = false;
    frame = requestAnimationFrame(draw);
  };
  const end = (keep) => {
    for (const [name, act] of Object.entries(events)) removeEventListener(name, act, true);
    if (!active) return;
    if (keep) draw();
    cancelAnimationFrame(frame);
    $('lasso').hidden = true;
    if (!keep) {
      picked.clear();
      for (const path of before) picked.add(path);
      cancel();
    }
    done();
    // Klik yang mengikuti seretan tidak boleh ikut membuka, memutar, atau mencentang video.
    const stop = (e) => {
      e.preventDefault();
      e.stopPropagation();
    };
    addEventListener('click', stop, { capture: true, once: true });
    setTimeout(() => removeEventListener('click', stop, true));
  };
  const events = { pointermove: move, pointerup: (e) => {
    move(e);
    cancelAnimationFrame(frame);
    end(true);
  }, pointercancel: () => end(false), blur: (e) => e.target === window && end(false), keydown: (e) => {
    if (e.key !== 'Escape' || !active) return;
    e.preventDefault();
    e.stopPropagation();
    end(false);
  } };
  for (const [name, act] of Object.entries(events)) addEventListener(name, act, true);
});
dragPick($('gallery'), picked, 'path', 'video, .film', { count: countPicked, cancel: mark, done: showPicked });
dragPick($('sheet'), picked, 'pick', '.head, .words, .when, .state', { count: countPicked, cancel: () => showSheet(), done: showPicked });
$('pickAll').onclick = () => {
  if (book()) {
    for (const row of $('sheet').querySelectorAll('[data-pick]')) picked.add(row.dataset.pick);
    showSheet();
    return;
  }
  for (const card of $('gallery').children) picked.add(card.dataset.path);
  mark();
  showPicked();
};
$('pickNone').onclick = () => {
  picked.clear();
  mark();
  showPicked();
  if (book()) showSheet();
};

/** Waktu setempat untuk isian datetime-local. */
const local = (time) => new Date(time - new Date(time).getTimezoneOffset() * 60000).toISOString().slice(0, 16);
const nextHour = () => Math.ceil((Date.now() + 60000) / 3600000) * 3600000;
function postDialog(title, what, okText, okIcon) {
  const dialog = $('postDialog');
  const ok = dialog.querySelector('button[value=ok]');
  dialog.querySelector('h2').textContent = title;
  $('postWhat').textContent = what;
  setIcon(ok, okIcon);
  ok.lastElementChild.textContent = okText;
  $('postTime').min = local(Date.now());
  $('postTask').hidden = true;
  return dialog;
}

/** Satu baris per akun: centang, platform, dan tugasnya. `saved` adalah tujuan terakhir folder ini. */
function goals(list, saved) {
  const known = saved.filter((t) => tasksOf(t.account).some((x) => x.id === t.task));
  return ranked().map((a) => {
    const before = known.find((t) => t.account === a.id);
    const tasks = tasksOf(a.id);
    const [platform, logo] = PLATFORM[a.kind];
    const tick = el('input', { type: 'checkbox', checked: known.length ? !!before : a.id === data.current, disabled: !tasks.length });
    const choose = el('select', { ariaLabel: `Tugas untuk ${a.name}`, disabled: !tasks.length }, ...tasks.map((t) => el('option', { value: t.id, textContent: t.name, selected: t.id === (before?.task ?? data.task) })));
    if (!tasks.length) choose.append(el('option', { textContent: 'Belum ada tugas' }));
    const sent = list.filter((path) => data.postings.some((p) => p.video === path && p.account === a.id && !['failed', 'missed'].includes(p.status))).length;
    const row = el('div', { className: 'goal' }, el('label', {}, tick, icon(logo), el('span', {}, a.name, el('small', { textContent: a.kind ? `${platform} · @${a.page}` : platform }))), choose);
    if (sent) row.append(el('span', { className: 'already warn', textContent: `${sent} dari ${list.length} video sudah diposting atau dijadwalkan ke sini.` }));
    return Object.assign(row, { tick, task: choose, account: a.id, sent });
  });
}

// ---------- Template waktu ----------
/** Video dan tujuan dialog yang sedang terbuka; `edit` adalah id template yang diubah, '' untuk yang baru.
    `rows` adalah baris Excel seurutan `list`, atau null bila videonya bukan dari Excel. */
const plan = { list: [], edit: null, rows: null };
/** Jam dari Excel. Yang jamnya kosong memakai jam template yang kosong berikutnya, di tanggalnya bila tanggalnya diisi. */
function sheetTimes() {
  const minute = (time) => Math.floor(time / 60000);
  const to = goalsNow().map((t) => t.account);
  const taken = new Set([...data.postings.filter((p) => p.status === 'waiting' && to.includes(p.account)).map((p) => p.time), ...plan.rows.map(rowTime)].map(minute));
  const slots = slotsNow()?.times ?? [];
  const next = (day) => {
    const first = day ? new Date(`${day}T00:00`) : new Date();
    for (let far = 0; far < (day ? 1 : 3650); far++) for (const slot of slots) {
      const time = new Date(first.getFullYear(), first.getMonth(), first.getDate() + far, ...slot.split(':').map(Number)).getTime();
      if (time <= Date.now() + 60000 || taken.has(minute(time))) continue;
      taken.add(minute(time));
      return time;
    }
    return 0;
  };
  // Yang bertanggal didahulukan, supaya jamnya tidak diambil baris tanpa tanggal.
  const times = new Map();
  for (const row of [...plan.rows].sort((a, b) => !!b.day - !!a.day)) times.set(row, rowTime(row) || next(row.day));
  return plan.rows.map((row) => ({ path: row.path, time: times.get(row), skip: false }));
}
const slotsNow = () => (data.slots || []).find((s) => s.id === $('planPick').value);
const goalsNow = () => [...$('targets').children].filter((row) => row.tick.checked).map((row) => ({ account: row.account, task: row.task.value }));

/** Pasangkan tiap video dengan jam berikutnya. Jam yang sudah lewat atau sudah terisi di tujuan yang sama dilewati. */
function planTimes() {
  if (plan.rows) return sheetTimes();
  const slots = slotsNow();
  const first = new Date(`${$('planDate').value}T00:00`);
  if (!slots || !first.getTime()) return [];
  const to = goalsNow().map((t) => t.account);
  const minute = (time) => Math.floor(time / 60000);
  const taken = new Set(data.postings.filter((p) => p.status === 'waiting' && to.includes(p.account)).map((p) => minute(p.time)));
  const free = (function* () {
    for (let day = 0; ; day++) for (const slot of slots.times) {
      const time = new Date(first.getFullYear(), first.getMonth(), first.getDate() + day, ...slot.split(':').map(Number)).getTime();
      if (time > Date.now() + 60000 && !taken.has(minute(time))) yield time;
    }
  })();
  const again = $('postAgain').checked;
  const has = (path, account) => data.postings.some((p) => p.video === path && p.account === account && !['failed', 'missed'].includes(p.status));
  let next = free.next().value;
  return plan.list.map((path) => {
    const skip = !again && to.length > 0 && to.every((account) => has(path, account));
    const time = next;
    if (!skip) next = free.next().value;
    return { path, time, skip };
  });
}
function showPlan() {
  const slots = slotsNow();
  const later = !$('postPlan').hidden;
  $('planUse').hidden = !(slots || plan.rows) || plan.edit !== null;
  $('planForm').hidden = plan.edit === null;
  $('planPick').disabled = $('planNew').disabled = plan.edit !== null;
  $('planEdit').disabled = !slots || plan.edit !== null;
  if (later && !plan.rows) {
    $('postTimeLabel').hidden = !!slots || plan.edit !== null;
    $('postGap').hidden = !!slots || plan.edit !== null || plan.list.length < 2;
  }
  $('postDialog').querySelector('button[value=ok]').disabled = plan.edit !== null;
  if (!slots && !plan.rows) return;
  const day = new Intl.DateTimeFormat('id-ID', { weekday: 'short', day: 'numeric', month: 'short' });
  const clock = new Intl.DateTimeFormat('id-ID', { hour: '2-digit', minute: '2-digit' });
  let last = '';
  $('planList').replaceChildren(...planTimes().map(({ path, time, skip }) => {
    if (!time) return el('li', { className: 'skip' }, el('span'), el('b', { textContent: '–' }), el('span', { textContent: `${fileName(path)}, belum dapat jam` }));
    const date = skip ? '' : day.format(time);
    const row = el('li', { className: skip ? 'skip' : '' }, el('span', { textContent: date === last ? '' : date }), el('b', { textContent: skip ? '–' : clock.format(time) }), el('span', { textContent: skip ? `${fileName(path)}, sudah pernah` : fileName(path) }));
    if (date) last = date;
    return row;
  }));
}
function fillPlans() {
  const all = data.slots || [];
  $('planPick').replaceChildren(...all.map((s) => el('option', { value: s.id, textContent: `${s.name} (${s.times.join(', ').replaceAll(':', '.')})` })), ...(plan.rows ? [] : [el('option', { value: '', textContent: 'Jam mulai dan jeda acak' })]));
  $('planPick').value = all.some((s) => s.id === data.plan) ? data.plan : plan.rows ? all[0]?.id ?? '' : '';
}
function timeRow(value) {
  const row = el('span', { className: 'slot' }, el('input', { type: 'time', value, ariaLabel: 'Jam posting' }),
    hint(el('button', { type: 'button', className: 'only', onclick: () => {
      row.remove();
      showTimes();
    } }, icon('x')), 'Hapus jam ini'));
  return row;
}
const addTime = hint(el('button', { type: 'button', onclick: () => {
  const row = timeRow('');
  addTime.before(row);
  showTimes();
  row.firstChild.focus();
} }, icon('plus'), 'Tambah jam'), 'Tambah jam');
function showTimes() {
  const rows = $('planTimes').querySelectorAll('.slot');
  for (const row of rows) row.lastChild.disabled = rows.length < 2;
}
function editPlan(slots) {
  plan.edit = slots.id;
  $('planName').value = slots.name;
  $('planTimes').replaceChildren(...slots.times.map(timeRow), addTime);
  $('planError').textContent = '';
  $('planDelete').hidden = !slots.id;
  $('planDelete').lastElementChild.textContent = 'Hapus';
  showTimes();
  showPlan();
  $('planName').focus();
}
async function closePlan(command, args) {
  try {
    if (command) {
      data = await invoke(command, args);
      fillPlans();
    }
    plan.edit = null;
    showPlan();
    $('planPick').focus();
  } catch (error) {
    $('planError').textContent = String(error);
  }
}
$('planEdit').onclick = () => editPlan(slotsNow());
$('planNew').onclick = () => editPlan({ id: '', name: '', times: ['08:00', '19:00'] });
$('planCancel').onclick = () => closePlan();
$('planSave').onclick = () => closePlan('save_slots', { slots: { id: plan.edit, name: $('planName').value, times: [...$('planTimes').querySelectorAll('input')].map((i) => i.value) } });
$('planDelete').onclick = () => {
  const text = $('planDelete').lastElementChild;
  if (text.textContent === 'Hapus') text.textContent = 'Klik lagi untuk menghapus';
  else closePlan('delete_slots', { id: plan.edit });
};
// Enter dan Escape di sini milik template, bukan dialog jadwalnya.
$('planForm').onkeydown = (event) => {
  if (event.key === 'Enter' && event.target.matches('input')) {
    event.preventDefault();
    $('planSave').click();
  } else if (event.key === 'Escape') {
    event.preventDefault();
    closePlan();
  }
};
$('postDialog').addEventListener('close', () => {
  plan.edit = null;
  $('postDialog').querySelector('button[value=ok]').disabled = false;
});
$('planPick').onchange = $('planDate').oninput = $('postAgain').onchange = showPlan;

/** Alasan yang dicentang belum bisa dipakai, tampil tepat di atas tabelnya sampai pilihannya berubah. */
function sheetWarn(text) {
  $('rupa').textContent = text;
  $('rupa').className = 'status bad';
}
/** Jadwalkan atau posting baris Excel yang dicentang, ke fanspage milik sumbernya. */
async function askSheet(later) {
  try {
    if (Object.keys(drafts).length) await saveDrafts();
    await loadVideos();
    if ([...picked].some((path) => drafts[sheetKey(path)])) return sheetWarn(`Ketikanmu belum tersimpan ke Excel: ${draftError} Tutup Excel-nya, lalu coba lagi.`);
  } catch (error) {
    return notice(String(error), 'fail');
  }
  const source = book();
  const marked = rows.filter((row) => row.path && picked.has(row.path));
  if (!source || !marked.length) return notice('Baris yang dicentang sudah berubah di Excel. Centang lagi.', 'fail');
  const reason = (row) => row.problem || (later && rowTime(row) && rowTime(row) < Date.now() ? 'Jamnya sudah lewat' : '');
  const chosen = marked.filter((row) => !reason(row));
  const left = marked.filter(reason);
  const why = left.slice(0, 3).map((row) => `${fileName(row.path)} (${reason(row)})`).join(', ') + (left.length > 3 ? ` dan ${left.length - 3} lainnya` : '');
  if (!chosen.length) return sheetWarn(`Belum bisa ${later ? 'dijadwalkan' : 'diposting'}: ${why}.`);
  const list = chosen.map((row) => row.path);
  const dialog = postDialog(later ? 'Jadwalkan posting' : 'Posting sekarang?', `${list.length} video ke ${account(source.account)?.name ?? 'akun yang sudah dihapus'}, dari Excel ${source.name}`, later ? 'Jadwalkan' : 'Posting sekarang', later ? 'calendar-plus' : 'paper-plane-tilt');
  hint(dialog.querySelector('button[value=ok]'), later ? 'Jadwalkan' : 'Posting sekarang', later ? 'Panel akan memposting sendiri saat jamnya tiba.' : 'Panel menekan tombol Publish sendiri. Tidak bisa dibatalkan setelah terposting.');
  Object.assign(plan, { list, edit: null, rows: chosen });
  $('targets').replaceChildren(...goals(list, [{ account: source.account, task: source.task }]).filter((row) => row.account === source.account));
  for (const id of ['postTo', 'postTimeLabel', 'postAgainLabel']) $(id).hidden = true;
  // Fanspage-nya tetap, tugasnya boleh diganti untuk kali ini saja.
  const [goal] = $('targets').children;
  if (goal) {
    goal.tick.checked = !goal.task.disabled;
    $('postTask').replaceChildren('Tugas', hint(goal.task, 'Tugas', 'Awalnya tugas milik sumber ini. Gantinya hanya untuk posting ini; tugas tetapnya diatur di Ubah sumber.'));
    $('postTask').hidden = false;
  }
  $('postAgain').checked = false;
  $('postPlan').hidden = !later;
  const open = later && chosen.some((row) => !row.clock);
  for (const node of [$('postPlan').querySelector('label'), $('planPick').parentElement]) node.hidden = !open;
  $('planDate').parentElement.hidden = true;
  $('postGap').hidden = later || list.length < 2;
  [$('gapLow').value, $('gapHigh').value] = data.gap;
  fillPlans();
  showPlan();
  $('postHint').textContent = `${left.length ? `${left.length} baris dilewati: ${why}. ` : ''}${open ? 'Yang jamnya kosong di Excel memakai jam template. ' : ''}Isi dikunci sekarang, jadi perubahan Excel sesudahnya tidak ikut.`;
  submit(dialog, async () => {
    const targets = goalsNow();
    if (!targets.length) throw 'Fanspage atau tugas sumber ini sudah dihapus. Klik Ubah sumber.';
    const planned = later ? sheetTimes() : [];
    const full = planned.filter((v) => !v.time);
    if (full.length) throw `Tidak ada jam template yang masih kosong untuk: ${full.map((v) => fileName(v.path)).join(', ')}. Isi jamnya di Excel atau ganti template.`;
    const gap = [Number($('gapLow').value), Number($('gapHigh').value)].map((n) => Math.max(0, Math.round(n) || 0));
    data = await invoke('add_postings', { new: { videos: list, targets, group: null, time: null, gap: !later && list.length > 1 ? gap : data.gap, times: planned.map((v) => v.time), plan: open ? $('planPick').value : null, again: false } });
    picked.clear();
    showPicked();
    showSheet();
    showTab('posts');
  });
}
function askPost(later) {
  if (book()) return askSheet(later);
  for (const node of [$('postPlan').querySelector('label'), $('planPick').parentElement, $('planDate').parentElement]) node.hidden = false;
  plan.rows = null;
  const list = videos.map((v) => v.path).filter((path) => picked.has(path));
  const groups = new Set(videos.filter((v) => picked.has(v.path)).map((v) => v.group));
  const group = groups.size === 1 ? [...groups][0] : null;
  const names = list.slice(0, 4).map(fileName).join(', ') + (list.length > 4 ? ` dan ${list.length - 4} lainnya` : '');
  const dialog = postDialog(later ? 'Jadwalkan posting' : 'Posting sekarang?', `${list.length} video: ${names}`, later ? 'Jadwalkan' : 'Posting sekarang', later ? 'calendar-plus' : 'paper-plane-tilt');
  hint(dialog.querySelector('button[value=ok]'), later ? 'Jadwalkan' : 'Posting sekarang', later ? 'Panel akan memposting sendiri saat jamnya tiba.' : 'Panel menekan tombol Publish atau Posting sendiri. Tidak bisa dibatalkan setelah terposting.');
  $('postTo').hidden = false;
  $('targets').replaceChildren(...goals(list, data.targets[group] || []));
  Object.assign(plan, { list, edit: null });
  $('postPlan').hidden = !later;
  $('postTimeLabel').hidden = !later;
  $('postTime').value = local(nextHour());
  $('planDate').value = $('planDate').min = local(Date.now()).slice(0, 10);
  if (later) fillPlans();
  else $('planPick').value = '';
  $('postGap').hidden = list.length < 2;
  [$('gapLow').value, $('gapHigh').value] = data.gap;
  $('postAgain').checked = false;
  const old = () => {
    const rows = [...$('targets').children];
    $('postAgainLabel').hidden = !rows.some((row) => row.tick.checked && row.sent);
    showPlan();
  };
  $('postAgainLabel').lastElementChild.textContent = 'Posting lagi juga yang sudah pernah. Tanpa ini, yang sudah pernah dilewati.';
  $('targets').onchange = old;
  old();
  $('postHint').textContent = `${group === null ? 'Videonya dari beberapa folder, jadi pilihan tujuan tidak diingat.' : `Tujuan ini diingat untuk ${group ? `folder ${group}` : 'video di folder utama'}.`} Caption dan teks tombol dikunci sekarang, jadi perubahan sesudahnya tidak ikut.`;
  submit(dialog, async () => {
    const slots = later && slotsNow();
    const times = slots ? planTimes().map((v) => v.time) : [];
    if (slots && !times.length) throw 'Isi tanggal mulainya.';
    const time = later && !slots ? new Date($('postTime').value).getTime() : null;
    if (later && !slots && !time) throw 'Isi jam mulainya.';
    const gap = [Number($('gapLow').value), Number($('gapHigh').value)].map((n) => Math.max(0, Math.round(n) || 0));
    const targets = goalsNow();
    data = await invoke('add_postings', { new: { videos: list, targets, group, time, gap: list.length > 1 && !slots ? gap : data.gap, times, plan: later ? $('planPick').value : null, again: $('postAgain').checked } });
    picked.clear();
    showPicked();
    showTab('posts');
  });
}
$('postNow').onclick = () => askPost(false);
$('postLater').onclick = () => askPost(true);

async function actPost(id, action, time = null) {
  try {
    await change('set_posting', { id, action, time });
    showPosts();
  } catch (error) {
    notice(String(error), 'fail');
  }
}
function askTime(post) {
  const dialog = postDialog('Ubah jam', fileName(post.video), 'Simpan', 'calendar-blank');
  hint(dialog.querySelector('button[value=ok]'), 'Simpan', 'Posting menunggu sampai jam ini.');
  for (const id of ['postTo', 'postPlan', 'postGap', 'postAgainLabel']) $(id).hidden = true;
  $('postTimeLabel').hidden = false;
  $('postTime').value = local(post.time > Date.now() ? post.time : nextHour());
  $('postHint').textContent = '';
  submit(dialog, async () => {
    const time = new Date($('postTime').value).getTime();
    if (!time) throw 'Isi jamnya.';
    await change('set_posting', { id: post.id, action: 'time', time });
    showPosts();
  });
}
/** Putar video satu posting di atas panel. Videonya dilepas dari memori begitu ditutup. */
async function showFilm(post) {
  try {
    openFilm(await invoke('posting_video', { id: post.id }), post.id);
  } catch (error) {
    notice(String(error), 'fail');
  }
}
/** `stamp` membuat video yang sudah diganti tidak diambil dari cache. */
function openFilm(path, stamp) {
  try {
    if ($('filmDialog').open) return;
    stopFilm();
    const from = product(path);
    $('filmTitle').textContent = `${from ? `${from.code} · ` : ''}${fileName(path)}`;
    const frame = $('filmFrame');
    const film = el('video', { autoplay: true, playsInline: true, src: `${convertFileSrc(path)}?${stamp}`, onerror: () => {
      $('filmDialog').close();
      notice(`${fileName(path)} tidak bisa diputar di panel, tetapi tetap bisa diunggah.`, 'fail');
    } });
    frame.replaceChildren(film, filmBar(film, frame));
    $('filmDialog').showModal();
  } catch (error) {
    notice(String(error), 'fail');
  }
}
$('filmDialog').addEventListener('close', () => {
  const film = $('filmFrame').querySelector('video');
  if (!film) return;
  film.onerror = null;
  film.pause();
  film.removeAttribute('src');
  film.load();
  $('filmFrame').replaceChildren();
});
// Isi dialog menutupi seluruh kotaknya, jadi klik yang mengenai dialog sendiri berarti di luarnya.
const closeOutside = (dialog) => dialog.addEventListener('click', (event) => event.target === dialog && dialog.close());
closeOutside($('filmDialog'));

async function showShot(post) {
  try {
    $('shotImage').src = await invoke('read_shot', { name: post.shot });
    $('shotNote').textContent = `${fileName(post.video)}: ${post.note}`;
    $('shotDialog').showModal();
  } catch (error) {
    notice(String(error), 'fail');
  }
}

/** Tombol untuk tiap status. Tindakan yang tidak bisa dibatalkan meminta konfirmasi lewat menu kecil. */
function postActions(post) {
  const button = (name, title, info, act) => hint(el('button', { type: 'button', onclick: act }, icon(name)), title, info);
  const sure = (name, title, info, text, act) => button(name, title, info, (event) => {
    event.stopPropagation();
    const box = event.currentTarget.getBoundingClientRect();
    menu(box.right - 230, box.bottom + 4, [[text, act, false, name], ['Batal', () => {}, false, 'x-circle']]);
  });
  const { id, status } = post;
  const list = [];
  if (status === 'running' || status === 'publishing') return [button('stop', 'Hentikan', 'Menghentikan posting ini. Bila Publish sudah ditekan, statusnya menjadi Perlu dicek.', askStop)];
  if (['waiting', 'missed', 'failed'].includes(status)) {
    list.push(sure('paper-plane-tilt', status === 'failed' ? 'Coba lagi' : 'Posting sekarang', 'Memposting video ini sekarang juga.', 'Ya, posting sekarang', () => actPost(id, 'time', Date.now())));
    list.push(button('clock-clockwise', 'Ubah jam', 'Pindahkan ke jam lain.', () => askTime(post)));
  }
  if (status === 'check') {
    list.push(button('check-circle', 'Tandai berhasil', 'Pakai ini bila videonya sudah ada di akunnya.', () => actPost(id, 'posted')));
    list.push(sure('x-circle', 'Tandai gagal', 'Pakai ini bila videonya tidak ada di akunnya. Setelah itu bisa dicoba lagi.', 'Ya, videonya tidak ada di akunnya', () => actPost(id, 'failed')));
  }
  if (post.shot) list.push(button('image', 'Lihat layar', 'Tampilan Chrome atau HP saat posting ini berakhir.', () => showShot(post)));
  if (status === 'failed' || status === 'check') list.push(button('scroll', 'Lihat log', 'Catatan lengkap tiap langkah, termasuk galatnya.', () => showLog(true, post.task)));
  list.push(sure('trash', status === 'waiting' ? 'Batalkan jadwal' : 'Hapus dari daftar', status === 'waiting' ? 'Video ini tidak akan diposting.' : 'Hanya menghapus catatannya. Postingannya tidak berubah.', status === 'waiting' ? 'Ya, batalkan jadwal' : 'Ya, hapus catatan', () => actPost(id, 'delete')));
  return list;
}

/** ID posting yang dicentang di daftar. */
const postPicked = new Set();
/** Yang dicentang dan pasti belum terposting. */
const retryable = () => data.postings.filter((p) => postPicked.has(p.id) && ['waiting', 'missed', 'failed'].includes(p.status)).map((p) => p.id);
function showPostBar() {
  $('postBar').hidden = !postPicked.size;
  $('postRetry').hidden = !retryable().length;
  $('postPicked').textContent = `${postPicked.size} dipilih`;
}
dragPick($('posts'), postPicked, 'id', '.acts', { count: () => ($('postPicked').textContent = `${postPicked.size} dipilih`), cancel: () => showPosts(), done: showPostBar });
$('postAll').onclick = () => {
  for (const row of $('posts').children) if (row.dataset.id) postPicked.add(row.dataset.id);
  showPosts();
};
$('postNone').onclick = () => {
  postPicked.clear();
  showPosts();
};
$('postRetry').onclick = (event) => {
  event.stopPropagation();
  const box = $('postRetry').getBoundingClientRect();
  const ids = retryable();
  const skipped = postPicked.size - ids.length;
  menu(box.left, box.bottom + 4, [[`Ya, posting ${ids.length} sekarang${skipped ? ` (${skipped} dilewati)` : ''}`, async () => {
    await change('retry_postings', { ids });
    postPicked.clear();
    showPosts();
  }, false, 'paper-plane-tilt'], ['Batal', () => {}, false, 'x-circle']]);
};
$('postDelete').onclick = (event) => {
  event.stopPropagation();
  const box = $('postDelete').getBoundingClientRect();
  const ids = [...postPicked];
  const waiting = data.postings.filter((p) => postPicked.has(p.id) && p.status === 'waiting').length;
  menu(box.left, box.bottom + 4, [[`Ya, hapus ${ids.length} posting${waiting ? ` (${waiting} jadwal batal)` : ''}`, async () => {
    try {
      await change('delete_postings', { ids });
      showPosts();
    } catch (error) {
      notice(String(error), 'fail');
    }
  }, false, 'trash'], ['Batal', () => {}, false, 'x-circle']]);
};

/** Ikon dan nama akun di atas warna platformnya. Diklik, panel pindah ke akun dan tugas posting itu. */
function ownerTag(owner, id) {
  const tag = hint(el('button', { type: 'button', className: 'owner', onclick: () => {
    if ($('account').disabled) return notice('Tunggu sampai yang sedang berjalan selesai, lalu pindah akun.', 'fail');
    goTo(owner.id, id).catch((error) => notice(String(error), 'fail'));
  } }, icon(PLATFORM[owner.kind][1]), owner.name), `Buka ${PLATFORM[owner.kind][0]}: ${owner.name}`, 'Panel pindah ke akun dan tugas posting ini.');
  tag.dataset.platform = owner.kind || 'facebook';
  return tag;
}
function postRow(post) {
  const picture = el('img', { className: 'thumb', alt: '' });
  const stamp = postFiles[post.video];
  if (stamp != null) thumb({ path: post.video, time: stamp }).then((src) => (picture.src = src), () => {});
  const from = product(post.video);
  const title = `${from ? `${from.code} · ` : ''}${fileName(post.video)}`;
  const owner = account(post.account);
  const time = post.done ? when(post.done) : post.time <= Date.now() ? '' : when(post.time);
  const label = post.status === 'waiting' && post.time <= Date.now() ? 'Menunggu giliran' : STATUS[post.status][0];
  const detail = [`Tombol: ${post.button || '-'}`, post.note, post.content.caption].filter(Boolean).join('. ');
  const going = ['running', 'publishing'].includes(post.status);
  const tick = hint(el('input', { type: 'checkbox', className: 'tick', checked: postPicked.has(post.id), disabled: going, onchange: () => {
    if (tick.checked) postPicked.add(post.id);
    else postPicked.delete(post.id);
    showPostBar();
  } }), 'Pilih posting ini', 'Centang satu atau beberapa, atau tahan dan seret mouse, lalu klik Posting sekarang atau Hapus.');
  const play = hint(el('button', { type: 'button', className: 'film-open', onclick: () => showFilm(post) }, picture, icon('play')), 'Putar video', fileName(post.video));
  const line = el('li', { className: going ? 'running' : '' }, tick, play, el('div', {},
    hint(el('p', {}, el('strong', { textContent: title })), title, detail),
    el('p', {}, el('span', { className: `badge ${STATUS[post.status][1]}`, textContent: label }), ` ${time} `, owner ? ownerTag(owner, post.task) : 'Akun dihapus'),
    ...(post.note ? [hint(el('p', { className: 'note', textContent: post.note }), label, post.note)] : [])),
  el('div', { className: 'acts' }, ...postActions(post)));
  // Yang sedang berjalan tidak bisa dihapus, jadi tidak bisa dicentang.
  if (!going) line.dataset.id = post.id;
  return line;
}

const ACTIVE = ['publishing', 'running', 'waiting'];
const FILTERS = {
  all: ['Semua', '', () => true, 'Semua posting.'],
  next: ['Menunggu', 'blue', (p) => ACTIVE.includes(p.status), 'Yang terjadwal dan yang sedang berjalan.'],
  posted: ['Terposting', 'green', (p) => p.status === 'posted', 'Yang sudah terposting.'],
  failed: ['Gagal', 'red', (p) => p.status === 'failed', 'Berhenti sebelum Publish ditekan, jadi aman dicoba lagi.'],
  check: ['Perlu dicek', 'amber', (p) => p.status === 'check', 'Publish sudah ditekan tetapi hasilnya tidak jelas. Periksa di akunnya.'],
  missed: ['Terlewat', 'amber', (p) => p.status === 'missed', 'Panel atau PC mati saat jamnya tiba.'],
};
let filter = 'all';
let place = null; // jenis akun yang ditampilkan, null berarti semua
const placed = (post) => place === null || account(post.account)?.kind === place;
/** Saringan platform hanya tampil bila ada lebih dari satu. */
function showPlaces() {
  const kinds = Object.keys(PLATFORM).filter((kind) => data.accounts.some((a) => a.kind === kind));
  if (!kinds.includes(place)) place = null;
  $('postPlace').hidden = kinds.length < 2;
  const chip = (kind, text, info, ...inside) => {
    const button = hint(el('button', { type: 'button', onclick: () => {
      place = kind;
      showPosts();
      $('postPlace').querySelector('[aria-pressed=true]').focus();
    } }, ...inside, text), text, info);
    button.setAttribute('aria-pressed', kind === place);
    return button;
  };
  $('postPlace').replaceChildren(chip(null, 'Semua platform', 'Posting ke semua platform.'), ...kinds.map((kind) => chip(kind, PLATFORM[kind][0], `Hanya posting ke ${PLATFORM[kind][0]}.`, icon(PLATFORM[kind][1]))));
}
$('postFilter').append(...Object.entries(FILTERS).map(([key, [name, color, , info]]) => {
  const chip = hint(el('button', { type: 'button', className: color, onclick: () => {
    filter = key;
    showPosts();
  } }, name, el('b')), name, info);
  chip.dataset.filter = key;
  return chip;
}));

/** Saringan hari, hanya di Semua dan Menunggu. `null` berarti semua hari, selain itu jarak harinya dari hari ini. */
const DAYS = [
  [null, 'Semua hari', 'Tanpa menyaring hari.'],
  [0, 'Hari ini', 'Yang dijadwalkan hari ini. Di Semua, termasuk yang sudah diposting hari ini.'],
  [1, 'Besok', 'Yang dijadwalkan besok.'],
];
let day = null;
/** Yang masih antre lewat jamnya dihitung hari ini, karena akan diposting begitu gilirannya tiba. */
function onDay(post, far) {
  if (far === null) return true;
  const date = new Date();
  date.setDate(date.getDate() + far);
  const time = ACTIVE.includes(post.status) ? Math.max(post.time, Date.now()) : post.done || post.time;
  return new Date(time).toDateString() === date.toDateString();
}
$('postDay').append(...DAYS.map(([far, name, info]) => hint(el('button', { type: 'button', className: 'blue', onclick: () => {
  day = far;
  showPosts();
} }, name, el('b')), name, info)));

/** Info singkat semua posting di kanan tab, bergantian satu per satu. Yang jumlahnya nol tidak ikut. */
let briefKey = '';
function briefs() {
  const count = (test) => data.postings.filter(test).length;
  const next = data.postings.filter((p) => p.status === 'waiting' && p.time > Date.now()).sort((a, b) => a.time - b.time)[0];
  const today = next && new Date(next.time).toDateString() === new Date().toDateString();
  const list = [
    ['next', FILTERS.next[1], 'hourglass-medium', count(FILTERS.next[2]), 'menunggu'],
    ['posted', FILTERS.posted[1], 'check-circle', count(FILTERS.posted[2]), 'terposting'],
    ['failed', FILTERS.failed[1], 'x-circle', count(FILTERS.failed[2]), 'gagal'],
    ['check', FILTERS.check[1], 'warning-circle', count(FILTERS.check[2]), 'perlu dicek'],
    ['missed', FILTERS.missed[1], 'clock-clockwise', count(FILTERS.missed[2]), 'terlewat'],
  ].filter(([, , , n]) => n).map(([key, color, name, n, word]) => [key, color, name, `${n} ${word}`]);
  if (next) list.splice(1, 0, ['time', 'blue', 'timer', `Berikutnya ${today ? `jam ${clock(next.time, { hour: '2-digit', minute: '2-digit' })}` : when(next.time)}`]);
  return list;
}
/** Tanpa `step`, info yang sedang tampil hanya diperbarui isinya, supaya tidak meloncat tiap ada perubahan. */
function showBrief(step = 0) {
  const list = briefs();
  $('brief').hidden = !list.length;
  if (!list.length) return;
  $('brief').classList.toggle('alone', list.length === 1);
  hint($('brief'), 'Ringkasan semua posting', `${list.map(([, , , text]) => text).join(' · ')}. Klik untuk info berikutnya.`);
  const at = list.findIndex(([key]) => key === briefKey);
  const [key, color, name, text] = list[(Math.max(at, 0) + (at < 0 ? 0 : step)) % list.length];
  const old = $('brief').firstElementChild;
  if (old && key === briefKey && !step) {
    old.lastChild.textContent = text;
    return;
  }
  briefKey = key;
  $('brief').replaceChildren(el('span', { className: color }, icon(name), text));
}
$('brief').onclick = () => showBrief(1);
$('brief').addEventListener('animationend', () => showBrief(1));
// Setelah ditahan mouse, lanjut tanpa mengulang animasi munculnya.
$('brief').addEventListener('pointerenter', () => $('brief').firstElementChild?.style.setProperty('animation-delay', '-0.4s'));
function showPosts() {
  const now = ACTIVE;
  showBrief();
  mark();
  if (book() && loaded === book().id) showSheet();
  if ($('postsPane').hidden) return;
  if (data.postings.some((p) => !(p.video in postFiles))) showPostFiles();
  showPlaces();
  const shown = data.postings.filter(placed);
  for (const chip of $('postFilter').children) {
    const count = shown.filter(FILTERS[chip.dataset.filter][2]).length;
    chip.lastElementChild.textContent = count;
    chip.classList.toggle('some', count > 0);
    chip.setAttribute('aria-pressed', chip.dataset.filter === filter);
  }
  const some = shown.filter(FILTERS[filter][2]);
  const daily = ['all', 'next'].includes(filter);
  $('postDay').hidden = !daily;
  DAYS.forEach(([far], at) => {
    const chip = $('postDay').children[at];
    const count = some.filter((p) => onDay(p, far)).length;
    chip.lastElementChild.textContent = count;
    chip.classList.toggle('some', count > 0);
    chip.setAttribute('aria-pressed', far === day);
  });
  const list = some.filter((p) => !daily || onDay(p, day)).sort((a, b) => {
    const [x, y] = [now.includes(a.status), now.includes(b.status)];
    return x !== y ? y - x : x ? a.time - b.time : b.done - a.done || b.time - a.time;
  });
  // Hanya yang terlihat yang boleh ikut terhapus.
  const free = new Set(list.filter((p) => !['running', 'publishing'].includes(p.status)).map((p) => p.id));
  for (const id of postPicked) if (!free.has(id)) postPicked.delete(id);
  if ($('lasso').hidden) showPostBar();
  const top = $('posts').scrollTop;
  $('posts').replaceChildren(...list.map(postRow));
  if (!list.length) $('posts').append(el('li', { className: 'empty', textContent: data.postings.length ? 'Tidak ada posting yang cocok dengan saringan ini.' : 'Belum ada posting. Centang video di tab Konten, lalu klik Posting sekarang atau Jadwalkan.' }));
  $('posts').scrollTop = top;
}

/** Status posting tiap video untuk kolom Posting di Daftar produk Studio. */
const STUDIO_STATUS = { waiting: 'next', running: 'next', publishing: 'next', missed: 'failed' };
function panelPosts() {
  const posts = {};
  for (const p of data?.postings ?? []) {
    (posts[p.video.replaceAll('/', '\\').toLowerCase()] ??= []).push({ name: account(p.account)?.name ?? 'Akun dihapus', status: STUDIO_STATUS[p.status] ?? p.status, label: STATUS[p.status][0], time: p.done || p.time ? when(p.done || p.time) : '' });
  }
  return posts;
}
const TABS = { content: ['tabContent', 'contentPane'], studio: ['tabStudio', 'studioPane'], make: ['tabMake', 'makePane'], posts: ['tabPosts', 'postsPane'], screen: ['tabScreen', 'screenPane'] };
let tab = 'content';
const studio = createStudio({ icon, hint, notice, presetSent: () => showTab('make'), makeVideos: (ids) => { showTab('make'); produce.pick(ids); }, posts: panelPosts });
const produce = createProduce({ showTab, el, icon, hint, notice, submit, menu, dragPick, studio, copier, thumb, openFilm, closeOutside, videosChanged: async () => { await loadVideos(); await sync(); } });
function showTab(name) {
  tab = name;
  studio.show(name);
  produce.show(name);
  stopFilm();
  for (const [key, [button, pane]] of Object.entries(TABS)) {
    $(pane).hidden = key !== name;
    $(button).setAttribute('aria-selected', key === name);
  }
  endStill();
  followScreen();
  showPosts();
}
for (const [name, [tab]] of Object.entries(TABS)) $(tab).onclick = () => showTab(name);

// ---------- Lebar kolom langkah ----------
const WIDTH = 'lebar-langkah';
let wide = Number(localStorage.getItem(WIDTH)) || 600;
/** Lebar pilihan tetap diingat walau jendela sedang terlalu sempit untuknya. */
const fit = () => Math.max(480, Math.min(wide, innerWidth - (document.body.classList.contains('wide') ? 200 : 500)));
function widen(value) {
  if (value) wide = value;
  wide = value ? fit() : wide;
  document.documentElement.style.setProperty('--work', `${fit()}px`);
  if (value) localStorage.setItem(WIDTH, wide);
}
$('resizer').onpointerdown = (event) => {
  const bar = $('resizer');
  bar.setPointerCapture(event.pointerId);
  bar.classList.add('on');
  bar.onpointermove = (e) => widen(innerWidth - e.clientX - 4);
  bar.onlostpointercapture = () => {
    bar.onpointermove = null;
    bar.classList.remove('on');
  };
};
$('resizer').ondblclick = () => widen(600);
$('resizer').onkeydown = (event) => {
  const by = { ArrowLeft: 20, ArrowRight: -20 }[event.key];
  if (!by) return;
  event.preventDefault();
  widen(fit() + by);
};
window.addEventListener('resize', () => widen());

// ---------- Kolom isi video ----------
const SIDE = 'kolom-isi';
/** Tampilkan atau sembunyikan kolom kiri. Isinya tetap terbaca saat posting walau disembunyikan. */
function showSide(on) {
  document.body.classList.toggle('wide', !on);
  // Tombolnya ada di kolomnya sendiri, dan baru pindah ke baris tab selama kolom itu disembunyikan.
  (on ? $('detail') : document.querySelector('.tabline')).prepend($('side'));
  $('side').setAttribute('aria-expanded', on);
  hint($('side'), on ? 'Sembunyikan isi video' : 'Tampilkan isi video', on ? 'Tutup kolom caption, link, dan hashtag supaya daftar video lebih lebar. Isinya tetap dipakai saat posting.' : 'Buka lagi kolom caption, link, hashtag, dan teks tombol.');
  widen();
}
$('side').onclick = () => {
  const on = document.body.classList.contains('wide');
  localStorage.setItem(SIDE, on ? 'tampil' : 'sembunyi');
  showSide(on);
  $('side').focus({ focusVisible: false });
};
showSide(localStorage.getItem(SIDE) !== 'sembunyi');

// ---------- Tugas ----------
/** Dialog satu isian. `from` berisi pilihan isi awal untuk tugas baru. */
function ask(title, label, value, from, task) {
  const dialog = $('nameDialog');
  dialog.querySelector('h2').textContent = title;
  $('nameLabel').firstElementChild.textContent = label;
  $('nameInput').value = value;
  $('fromLabel').hidden = !from;
  $('fromInput').replaceChildren(...(from || []).map(([v, t]) => el('option', { value: v, textContent: t })));
  submit(dialog, () => task($('nameInput').value, $('fromInput').value));
  $('nameInput').select();
}

async function changeTask(command, args) {
  await change(command, args);
  selected = null;
  if (!running) results = {};
  render();
}
$('task').onchange = () => changeTask('select_task', { id: $('task').value }).catch((e) => {
  notice(String(e), 'fail');
  render();
});
$('taskMenu').onclick = (event) => {
  event.stopPropagation();
  const box = $('taskMenu').getBoundingClientRect();
  const { id, name } = task();
  menu(box.right - 200, box.bottom + 4, [
    ['Tugas baru', () => ask('Tugas baru', 'Nama tugas', '', [['', 'Kosong'], ['bawaan', { tiktok: 'Bawaan Posting TikTok', shopee: 'Bawaan Posting Shopee Video' }[account()?.kind] ?? 'Bawaan Upload Reels Facebook']], (n, from) => changeTask('add_task', { name: n, from })), false, 'plus'],
    ['Ganti nama', () => ask('Ganti nama tugas', 'Nama tugas', name, null, (n) => changeTask('rename_task', { id, name: n })), false, 'pencil-simple'],
    ['Duplikat', () => changeTask('add_task', { name: `${name} (salinan)`, from: id }), false, 'copy'],
    null,
    ['Ekspor tugas ini', () => exportTasks(id), false, 'upload-simple'],
    [`Ekspor semua tugas (${data.tasks.length})`, () => exportTasks(''), false, 'upload-simple'],
    ['Impor tugas', () => $('taskFile').click(), false, 'download-simple'],
    null,
    ['Hapus tugas', () => {
      const box = $('taskMenu').getBoundingClientRect();
      menu(box.right - 200, box.bottom + 4, [[`Ya, hapus "${name}"`, () => changeTask('delete_task', { id }), false, 'trash'], ['Batal', () => {}, false, 'x-circle']]);
    }, tasksOf().length < 2 || locked(), 'trash'],
  ]);
};

/** Simpan tugas ke file. Id kosong berarti semua tugas di semua platform. */
async function exportTasks(id) {
  await flush();
  const path = await invoke('export_tasks', { id });
  if (path) notice(`Tersimpan di ${path}`, 'ok');
}
$('taskFile').onchange = async () => {
  const [file] = $('taskFile').files;
  if (!file) return;
  try {
    if (file.size > 5e6) throw 'File ini terlalu besar untuk file tugas.';
    const text = await file.text();
    await flush();
    const [now, made] = await invoke('import_tasks', { text });
    data = now;
    selected = null;
    results = {};
    render();
    const away = made.some(([, kind]) => kind !== (account()?.kind ?? ''));
    notice(`Masuk: ${made.map(([name, kind]) => `${name} (${PLATFORM[kind][0]})`).join(', ')}.${away ? ' Tugas platform lain tampil saat akun platform itu dipilih.' : ''}`, 'ok');
  } catch (error) {
    notice(String(error), 'fail');
  } finally {
    // Supaya file yang sama bisa dipilih lagi.
    $('taskFile').value = '';
  }
};

// ---------- Menu ----------
let opener = null;
/** Isi `items`: null berarti garis, teks berarti judul kelompok. `find` adalah tulisan di kolom cari; kosong berarti tanpa kolom cari. */
function menu(x, y, items, find = '') {
  const box = $('menu');
  const back = document.activeElement;
  opener = back;
  const rows = items.map((item) => {
    if (!item) return el('hr');
    if (typeof item === 'string') return el('p', { className: 'group', textContent: item });
    const [text, act, disabled = false, name = 'minus', current = false, platform, info] = item;
    const button = el('button', { role: 'menuitem', disabled, ariaCurrent: current ? 'true' : null, onclick: async (event) => {
      event.stopPropagation();
      box.hidden = true;
      back?.focus?.();
      try {
        await act();
      } catch (error) {
        notice(String(error), 'fail');
      }
    } }, icon(name), text);
    if (platform) button.dataset.platform = platform;
    if (info) hint(button, text, info);
    return button;
  });
  const none = el('p', { className: 'none', role: 'status', textContent: 'Tidak ada yang cocok.', hidden: true });
  const search = find && el('input', { type: 'search', placeholder: find, ariaLabel: find, spellcheck: false, autocomplete: 'off', oninput: () => {
    const words = search.value.toLowerCase().split(/\s+/).filter(Boolean);
    let group = null;
    let any = false;
    for (const row of rows) {
      if (row.matches('button')) {
        row.hidden = !words.every((word) => row.textContent.toLowerCase().includes(word));
        if (row.hidden) continue;
        any = true;
        if (group) group.hidden = false;
      } else {
        // Judul kelompok baru tampil lagi bila ada isinya yang cocok.
        row.hidden = words.length > 0;
        group = row;
      }
    }
    none.hidden = any;
    box.scrollTop = 0;
  } });
  box.replaceChildren(...(search ? [search] : []), ...rows, none);
  box.classList.toggle('find', !!search);
  box.style.width = box.style.height = '';
  box.hidden = false;
  box.scrollTop = 0;
  // Ukurannya tetap walaupun pilihannya tersaring, supaya menunya tidak melayang jauh dari tombolnya.
  if (search) Object.assign(box.style, { width: `${box.offsetWidth}px`, height: `${box.offsetHeight}px` });
  box.style.left = `${Math.max(4, Math.min(x, innerWidth - box.offsetWidth - 4))}px`;
  box.style.top = `${Math.max(4, Math.min(y, innerHeight - box.offsetHeight - 4))}px`;
  if (search) {
    box.querySelector('[aria-current=true]')?.scrollIntoView({ block: 'center' });
    search.focus({ preventScroll: true });
  } else box.querySelector('button:enabled')?.focus();
  box.onkeydown = (event) => {
    const list = [...box.querySelectorAll('button:enabled:not([hidden])')];
    const move = { ArrowDown: 1, ArrowUp: -1 }[event.key];
    if (event.key === 'Escape') {
      event.preventDefault();
      box.hidden = true;
      back?.focus?.();
    } else if (move) {
      event.preventDefault();
      if (!list.length) return;
      let from = list.indexOf(document.activeElement);
      // Dari kolom cari yang kosong, panah mulai dari pilihan yang sekarang.
      if (from < 0 && !search?.value) from = list.findIndex((b) => b.ariaCurrent === 'true');
      list[from < 0 ? (move > 0 ? 0 : list.length - 1) : (from + move + list.length) % list.length].focus();
    } else if (search) {
      if (event.target === search) {
        if (event.key !== 'Enter' || event.isComposing) return;
        event.preventDefault();
        if (search.value.trim()) list[0]?.click();
      } else if ((event.key.length === 1 && event.key !== ' ' && !event.ctrlKey && !event.altKey) || event.key === 'Backspace') {
        // Hurufnya langsung masuk ke kolom cari.
        search.focus();
      }
    } else if (event.key.length === 1 && event.key !== ' ' && !event.ctrlKey && !event.altKey) {
      // Huruf melompat ke pilihan berikutnya yang diawali huruf itu.
      const from = list.indexOf(document.activeElement) + 1;
      [...list.slice(from), ...list.slice(0, from)].find((b) => b.textContent.toLowerCase().startsWith(event.key.toLowerCase()))?.focus();
    }
  };
}
/** Tombol yang menunya baru ditutup oleh tekanan ini, supaya kliknya tidak membukanya lagi. */
let shut = null;
// Tahap capture: tetap terpanggil walaupun bagian yang diklik menahan event-nya sendiri.
addEventListener('pointerdown', (event) => {
  const box = $('menu');
  shut = null;
  if (box.hidden || box.contains(event.target)) return;
  box.hidden = true;
  if (event.button === 0 && opener !== document.body && opener?.contains(event.target)) shut = opener;
}, true);
addEventListener('click', (event) => {
  if (shut?.contains(event.target)) event.stopImmediatePropagation();
  shut = null;
}, true);
// Bilah judul dan aplikasi lain tidak mengirim klik ke halaman ini.
listen('frame', () => ($('menu').hidden = true));
addEventListener('blur', () => ($('menu').hidden = true));

// ---------- Langkah ----------
const locked = () => task().locked;

/** Riwayat perubahan langkah per tugas, selama aplikasi terbuka. */
const history = new Map();
function past() {
  if (!history.has(data.task)) history.set(data.task, { undo: [], redo: [], tag: null, time: 0 });
  return history.get(data.task);
}
/** Dipanggil sebelum langkah diubah. Ketikan beruntun di kolom yang sama (`tag`) dihitung satu perubahan. */
function remember(tag = null) {
  const h = past();
  const same = tag && h.tag === tag && Date.now() - h.time < 1500;
  Object.assign(h, { tag, time: Date.now(), redo: [] });
  if (same) return;
  h.undo.push(JSON.stringify(steps()));
  if (h.undo.length > 100) h.undo.shift();
}
function travel(from, to) {
  const h = past();
  if (locked() || !h[from].length) return;
  const before = new Map(steps().map((s) => [s.id, JSON.stringify(s)]));
  h[to].push(JSON.stringify(steps()));
  task().steps = JSON.parse(h[from].pop());
  h.tag = null;
  const changed = steps().filter((s) => before.get(s.id) !== JSON.stringify(s));
  for (const step of changed) delete results[step.id];
  if (changed.length) selected = changed[0].id;
  later('steps');
  render();
  $('steps').querySelector('[aria-selected=true]')?.scrollIntoView({ block: 'nearest' });
}
$('undo').onclick = () => travel('undo', 'redo');
$('redo').onclick = () => travel('redo', 'undo');
document.addEventListener('keydown', (event) => {
  // Di kolom isian, Ctrl+Z tetap milik kolom itu.
  if (!event.ctrlKey || event.altKey || event.target.closest('input, textarea, select, dialog')) return;
  const key = event.key.toLowerCase();
  if (key === 'y' || (key === 'z' && event.shiftKey)) travel('redo', 'undo');
  else if (key === 'z') travel('undo', 'redo');
  else return;
  event.preventDefault();
});
$('lock').onclick = async () => {
  try {
    await change('lock_task', { id: data.task, locked: !locked() });
  } catch (error) {
    notice(String(error), 'fail');
  }
  render();
};
$('hidden').onclick = async () => {
  try {
    await change('set_hidden', { hidden: !data.hidden });
  } catch (error) {
    notice(String(error), 'fail');
    data = await invoke('load');
  }
  stepButtons();
};

const needsTarget = (step) => acts()[step.action]?.[1] === true && !step.target.trim();

function render() {
  const now = account();
  $('account').replaceChildren(...(now ? [icon(PLATFORM[now.kind][1])] : []), el('span', { textContent: now?.name ?? 'Pilih akun' }), icon('caret-down'));
  hint($('account'), `Akun: ${now?.name ?? 'belum dipilih'}`, `${now ? `${PLATFORM[now.kind][0]}. ` : ''}Klik untuk pindah akun.`);
  document.body.classList.toggle('on-phone', onPhone());
  document.body.dataset.kind = now?.kind ?? '';
  $('account').dataset.platform = now ? now.kind || 'facebook' : '';
  $('task').replaceChildren(...tasksOf().map((t) => el('option', { value: t.id, textContent: t.name, selected: t.id === data.task })));
  markJob();
  if (at() < 0) selected = null;
  // Pesan milik tugas atau akun sebelumnya tidak berlaku di sini.
  if (drawn && drawn !== `${data.current} ${data.task}` && !(busy && !attached)) clearNotice();
  if (drawn !== `${data.current} ${data.task}`) showJobs();
  drawn = `${data.current} ${data.task}`;
  if (data.task !== lastTask) {
    lastTask = data.task;
    looking = running && data.task !== jobTask;
    logFor(data.task);
  }
  if (tab === 'screen' && !onPhone()) showTab('content');
  followScreen();
  drawSteps();
  drawEditor();
}

/** Grup langkah: kepalanya pemisah yang `group`-nya berisi ID-nya sendiri, anggotanya berada tepat di bawahnya. Urutan jalannya tidak berubah. */
const isGroup = (step) => step?.action === 'note' && !!step.group && step.group === step.id;
const headOf = (step) => (step?.group ? steps().find((s) => s.id === step.group) : undefined);
/** Posisi kepala grup dan posisi setelah anggota terakhirnya. */
function span(id) {
  const from = steps().findIndex((s) => s.id === id);
  let to = from + 1;
  while (to < steps().length && steps()[to].group === id) to++;
  return [from, to];
}
/** Lepaskan anggota yang tidak lagi menyambung dengan kepala grupnya. */
function tidyGroups(list) {
  let now = '';
  for (const step of list) {
    if (isGroup(step)) now = step.id;
    else if (!step.group || step.group !== now) now = step.group = '';
  }
}
/** Grup yang sedang ditutup. Hanya soal tampilan, jadi disimpan di WebView, bukan di tugasnya. */
const FOLDED = 'grup-tutup';
const folded = new Set(JSON.parse(localStorage.getItem(FOLDED) || '[]'));
function fold(id, shut = !folded.has(id)) {
  foldThese([id], shut);
}
function foldThese(ids, shut) {
  for (const id of ids) {
    if (shut) folded.add(id);
    else folded.delete(id);
  }
  const known = new Set(data.tasks.flatMap((t) => t.steps.map((s) => s.id)));
  localStorage.setItem(FOLDED, JSON.stringify([...folded].filter((x) => known.has(x))));
  // Langkah yang isiannya terbuka tidak boleh ikut hilang dari daftar.
  if (shut && ids.includes(steps()[at()]?.group) && !ids.includes(selected)) selected = null;
  drawSteps();
  drawEditor();
}
const groupIds = () => steps().filter(isGroup).map((s) => s.id);
/** Selama masih ada grup yang terbuka, tombolnya menutup semuanya. */
const anyOpen = () => groupIds().some((id) => !folded.has(id));
$('foldAll').onclick = () => foldThese(groupIds(), anyOpen());
const tucked = (step) => !!step.group && !isGroup(step) && folded.has(step.group);

/** Langkah yang dipilih bersama lewat Ctrl+klik atau Shift+klik. Kosong berarti hanya `selected`. */
const chosen = new Set();
function choose(id, range) {
  const all = steps();
  if (!chosen.size && selected) chosen.add(selected);
  if (range && chosen.size) {
    const [a, b] = [all.findIndex((s) => chosen.has(s.id)), all.findIndex((s) => s.id === id)];
    for (const step of all.slice(Math.min(a, b), Math.max(a, b) + 1)) chosen.add(step.id);
  } else if (chosen.has(id)) chosen.delete(id);
  else chosen.add(id);
  drawSteps();
  if (!busy) notice(chosen.size ? `${chosen.size} langkah dipilih. Klik kanan untuk membuat grup, atau Escape untuk batal.` : IDLE);
}
function unchoose() {
  if (!chosen.size) return;
  chosen.clear();
  drawSteps();
  if (!busy) clearNotice();
}
/** Yang dikenai perintah: semua yang dipilih bersama, satu grup utuh, atau satu langkah. */
function targets() {
  if (chosen.size) return steps().filter((s) => chosen.has(s.id));
  const step = steps()[at()];
  return isGroup(step) ? steps().slice(...span(step.id)) : step ? [step] : [];
}

/** Langkah di antara Bila muncul dan Akhir bagian. */
function inside(index) {
  const above = steps().slice(0, index).findLast((s) => ['if', 'endif'].includes(s.action));
  return above?.action === 'if' && steps()[index].action !== 'if';
}

function drawSteps() {
  const list = $('steps');
  const top = list.scrollTop;
  for (const id of chosen) if (!steps().some((s) => s.id === id)) chosen.delete(id);
  list.replaceChildren(...steps().map(row));
  if (!steps().length) list.append(el('li', { className: 'empty note', textContent: '' }, el('span'), el('span', { textContent: 'Belum ada langkah. Klik Tambah langkah.' })));
  list.scrollTop = top;
  $('foldAll').hidden = !groupIds().length;
  $('foldAll').setAttribute('aria-expanded', anyOpen());
  hint($('foldAll'), anyOpen() ? 'Tutup semua grup' : 'Buka semua grup', anyOpen() ? 'Klik untuk menutup isi semua grup sekaligus.' : 'Klik untuk membuka isi semua grup sekaligus.');
  stepButtons();
}

/** Isian Berapa kali di langkah Ulangi: [penjelasan, isiannya salah, tanda di daftar langkah]. Aturannya sama dengan `rounds` di template.rs. */
function repeatText(value) {
  if (!value.trim()) return ['Kosong berarti jalan sekali.', false, '1×'];
  const list = value.split(',').map((part) => part.split(/[-–]/).map((t) => (/^\s*\d+\s*$/.test(t) ? Math.min(100, Math.max(1, Number(t))) : NaN)));
  if (list.some((p) => p.length > 2 || p.some(Number.isNaN))) return ['Isian ini tidak dikenal, jadi tugasnya tidak bisa dijalankan. Contoh: 8 atau 6-10.', true, '?'];
  const ranges = list.map(([a, b = a]) => [Math.min(a, b), Math.max(a, b)]);
  const names = ranges.map(([a, b]) => (a === b ? `${a}` : `${a} sampai ${b}`));
  const mark = `${ranges.map(([a, b]) => (a === b ? a : `${a}-${b}`)).join(',')}×`;
  if (ranges.length === 1 && ranges[0][0] === ranges[0][1]) return [`Total dijalankan ${names[0]} kali.`, false, mark];
  return [`Acak tiap kali berjalan: ${names.length > 1 ? `${names.slice(0, -1).join(', ')} atau ${names.at(-1)}` : names[0]} kali.`, false, mark];
}
/** Langkah di atas Ulangi yang bisa menjadi awalnya: sampai Ulangi, Publikasikan, atau Jendela Chrome sebelumnya. */
function starts(step) {
  const above = steps().slice(0, steps().indexOf(step));
  const stop = above.findLastIndex((s) => s.action === 'window' || (['repeat', 'publish'].includes(s.action) && !s.off));
  return above.slice(stop + 1).filter((s) => !['note', 'endif'].includes(s.action));
}
const nameOf = (step) => step.label || (step.action === 'app' && appName(step.value) ? `Buka ${appName(step.value)}` : acts()[step.action]?.[0] ?? step.action);
/** Tambahan nama langkah Gulir yang diulang, misalnya " · 8×". */
function scrollMark(step) {
  const { round, rounds } = results[step.id] ?? {};
  if (round) return ` · ${round} dari ${rounds}`;
  const mark = step.action === 'scroll' ? repeatText(step.times || '')[2] : '1×';
  return mark === '1×' ? '' : ` · ${mark}`;
}
/** Tulisan langkah Ulangi di daftar, misalnya "Ulangi langkah 2 sampai 3 · 8×". */
function repeatName(step) {
  const from = starts(step).find((s) => s.id === step.start);
  const [first, last] = [steps().indexOf(from) + 1, steps().indexOf(step)];
  const { round, rounds } = results[step.id] ?? {};
  return `${step.label || 'Ulangi'} ${from ? `langkah ${first === last ? first : `${first} sampai ${last}`}` : '(langkah awal belum dipilih)'} · ${round ? `putaran ${round} dari ${rounds}` : repeatText(step.value)[2]}`;
}

/** Sisa waktu langkah Jeda yang sedang berjalan: { id, seconds }. */
let countdown = null;
/** Arti isian Jeda, dan apakah isiannya salah. Aturannya sama dengan `seconds` di template.rs. */
function delayText(value) {
  if (value.includes('{{')) return ['', false];
  const list = value.split(',').map((part) => part.split(/[-–]/).map((t) => (/^\s*\d*\.?\d+\s*$/.test(t) ? Math.min(600, Number(t)) : NaN)));
  if (list.some((p) => p.length > 2 || p.some(Number.isNaN))) return ['Isian ini tidak dikenal, jadi langkahnya akan gagal.', true];
  const names = list.map(([a, b = a]) => (a === b ? `${a}` : `${Math.min(a, b)} sampai ${Math.max(a, b)}`));
  if (names.length === 1 && list[0].length === 1) return [`Selalu ${names[0]} detik.`, false];
  return [`Acak tiap kali berjalan: ${names.length > 1 ? `${names.slice(0, -1).join(', ')} atau ${names.at(-1)}` : names[0]} detik.`, false];
}
const clockLeft = (seconds) => (seconds < 60 ? `${seconds} dtk` : `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, '0')}`);

/** Warna pemisah, disimpan di `value` langkahnya supaya ikut tersalin dan terekspor. Yang lama kosong, berarti kuning. */
const TONES = { kuning: 'Kuning', oranye: 'Oranye', merah: 'Merah', pink: 'Merah muda', ungu: 'Ungu', biru: 'Biru', toska: 'Toska', hijau: 'Hijau', abu: 'Abu-abu' };
const toneOf = (step) => (Object.hasOwn(TONES, step.value) ? step.value : 'kuning');
function askTone(x, y) {
  const now = toneOf(steps()[at()]);
  menu(x, y, Object.entries(TONES).map(([key, name]) => [name, () => arrange((list) => (list[at()].value = key)), false, 'circle', key === now]));
  $('menu').querySelectorAll('button .icon').forEach((node, i) => (node.dataset.tone = Object.keys(TONES)[i]));
}

/** Kepala grup: panah, nama, jumlah langkah, dan keadaan isinya saat grupnya ditutup. */
function groupRow(step, index) {
  const [from, to] = span(step.id);
  const inner = steps().slice(from + 1, to).filter((s) => s.action !== 'note');
  const shut = folded.has(step.id);
  const states = inner.map((s) => results[s.id]?.state);
  const now = ['run', 'fail', 'stop', 'halt'].find((s) => states.includes(s)) ?? (inner.length && states.every((s) => ['ok', 'skip'].includes(s)) ? 'ok' : '');
  const result = el('span', { className: 'result' });
  if (shut && now) {
    result.append(icon(MARK[now]));
    result.setAttribute('role', 'img');
    hint(result, RESULT[now], inner.find((s) => results[s.id]?.state === now)?.label ?? '');
  }
  const edit = hint(el('button', { type: 'button', className: 'edit', tabIndex: -1, onclick: () => {
    unchoose();
    select(step.id);
  } }, icon('pencil-simple')), 'Ubah grup', 'Ganti nama dan warna grup ini.');
  const li = el('li', { className: `note group ${shut ? `shut ${now}` : ''} ${inner.length && inner.every((s) => s.off) ? 'off' : ''} ${chosen.has(step.id) ? 'chosen' : ''}` },
    el('span', { className: 'dim', textContent: index + 1 }), icon('caret-down'),
    hint(el('span', { className: 'name', textContent: step.label || 'Grup' }), step.label || 'Grup', shut ? 'Klik untuk membuka isinya.' : 'Klik untuk menutup isinya.'),
    el('span', { className: 'dim', textContent: `${inner.length} langkah` }), result, el('div', { className: 'acts' }, edit));
  li.dataset.tone = toneOf(step);
  li.dataset.id = step.id;
  li.setAttribute('role', 'option');
  li.setAttribute('aria-expanded', !shut);
  li.setAttribute('aria-selected', step.id === selected);
  return li;
}

function row(step, index) {
  if (isGroup(step)) return groupRow(step, index);
  const state = results[step.id]?.state || '';
  const note = ['note', 'endif'].includes(step.action);
  const need = !state && needsTarget(step);
  const name = step.action === 'repeat' ? repeatName(step) : nameOf(step) + scrollMark(step);
  const li = el('li', { className: `${state} ${step.off ? 'off' : ''} ${need ? 'need' : ''} ${note ? 'note' : ''} ${inside(index) ? 'inside' : ''} ${step.group ? 'member' : ''} ${chosen.has(step.id) ? 'chosen' : ''}`, hidden: tucked(step) },
    el('span', { className: 'dim', textContent: index + 1 }));
  if (!note) li.append(hint(el('span', { className: 'dim kind', role: 'img' }, icon(KIND[step.action] || 'minus')), acts()[step.action]?.[0] ?? step.action, about(step.action)));
  li.append(note ? el('span', { textContent: name }) : hint(el('span', { textContent: name }), name, step.off ? 'Dimatikan, jadi dilewati saat dijalankan.' : step.target || step.value));
  if (!note) {
    const act = (name, title, info) => hint(el('button', { type: 'button', tabIndex: -1, disabled: busy, onclick: () => {
      select(step.id);
      run(at(), true);
    } }, icon(name)), title, info);
    const now = need ? 'need' : state;
    const result = el('span', { className: 'result' });
    if (MARK[now]) {
      result.append(now === 'run' && countdown?.id === step.id ? el('span', { className: 'left', textContent: clockLeft(countdown.seconds) }) : icon(MARK[now]));
      result.setAttribute('role', 'img');
      hint(result, RESULT[now], need ? `Klik langkah ini, lalu pilih elemennya di ${DEVICE()}.` : results[step.id].text);
    }
    const look = acts()[step.action]?.[1] ? [hint(el('button', { type: 'button', tabIndex: -1, disabled: busy, onclick: () => showStep(step) }, icon('eye')), `Tunjukkan di ${DEVICE()}`, onPhone() ? 'Membekukan tab Layar HP dan menandai elemen langkah ini, tanpa mengetuknya.' : 'Menandai elemen langkah ini di halaman selama 4 detik, tanpa mengkliknya.')] : [];
    if (step.action === 'window') look.push(hint(el('span', { className: 'dim kind', role: 'img' }, icon('lock-key')), 'Tetap di langkah 1', 'Jendela Chrome berlaku sejak tugas dimulai, jadi tidak bisa dipindah. Bisa dimatikan atau dihapus lewat klik kanan.'));
    li.append(result, el('div', { className: 'acts' }, ...look, ...(step.action === 'repeat' ? [] : [act('play', 'Coba langkah ini', 'Menjalankan satu langkah ini saja. Klik kanan untuk menjalankan dari sini sampai selesai.')])));
  }
  if (step.action === 'note') li.dataset.tone = toneOf(step);
  if (step.group) {
    const stripe = el('i', { className: 'stripe' });
    stripe.dataset.tone = toneOf(headOf(step) ?? step);
    li.append(stripe);
  }
  li.dataset.id = step.id;
  li.setAttribute('role', 'option');
  li.setAttribute('aria-selected', step.id === selected);
  return li;
}

function stepButtons() {
  if (!data) return;
  $('run').disabled = busy || !steps().length;
  document.querySelectorAll('#steps button').forEach((b) => (b.disabled = busy));
  document.querySelectorAll('[data-pick]').forEach((b) => (b.disabled = busy || locked()));
  $('addStep').disabled = locked();
  $('undo').disabled = locked() || !past().undo.length;
  $('redo').disabled = locked() || !past().redo.length;
  setIcon($('lock'), locked() ? 'lock-key' : 'lock-key-open');
  $('lock').setAttribute('aria-pressed', locked());
  hint($('lock'), locked() ? 'Langkah terkunci' : 'Kunci langkah', locked() ? 'Langkah tidak bisa diubah, tetapi tetap bisa dijalankan. Klik untuk membuka kunci.' : 'Mencegah langkah berubah atau terhapus tanpa sengaja.');
  setIcon($('hidden'), data.hidden ? 'ghost' : 'monitor');
  $('hidden').setAttribute('aria-pressed', data.hidden);
  hint($('hidden'), data.hidden ? 'Chrome disembunyikan' : 'Chrome ditampilkan', data.hidden ? 'Tugas berjalan tanpa jendela Chrome, kecuali yang punya langkah Jendela Chrome. Klik untuk menampilkannya, atau klik Buka Chrome untuk melihat sebentar.' : 'Klik supaya tugas berjalan tanpa jendela Chrome. Bisa diganti kapan saja, juga saat tugas berjalan.');
}

function select(id) {
  const step = steps().find((s) => s.id === id);
  if (step && tucked(step)) fold(step.group, false);
  if (selected === id) return;
  selected = id;
  drawSteps();
  drawEditor();
  $('steps').querySelector('[aria-selected=true]')?.scrollIntoView({ block: 'nearest' });
}
/** Tutup isian langkah. Isinya sudah tersimpan sendiri. */
function closeEditor() {
  const inside = $('editor').contains(document.activeElement);
  select(null);
  if (inside) $('steps').focus({ preventScroll: true });
}
document.addEventListener('keydown', (event) => {
  if (event.key !== 'Escape' || event.defaultPrevented || !(selected || chosen.size) || view.still || logOpen() || document.querySelector('dialog[open]')) return;
  event.preventDefault();
  if (chosen.size) unchoose();
  else closeEditor();
});

/** Jendela Chrome berlaku sejak tugas dimulai, jadi hanya ada satu dan selalu di langkah 1. */
const pinned = (index) => index === 0 && steps()[0]?.action === 'window';
function pin(list) {
  const index = list.findIndex((s) => s.action === 'window');
  if (index > 0) list.unshift(...list.splice(index, 1));
}
/** Ubah susunan langkah, pilih langkah `next`, lalu simpan. */
function arrange(edit, next = selected) {
  if (locked()) return;
  remember();
  edit(steps());
  pin(steps());
  tidyGroups(steps());
  if (chosen.size && !busy) clearNotice();
  chosen.clear();
  selected = next;
  later('steps');
  render();
}
const fresh = (step) => ({ ...step, id: crypto.randomUUID() });
const blank = () => fresh({ group: '', label: '', action: 'click', by: onPhone() ? 'text' : 'xpath', target: '', near: '', value: '', start: '', times: '0', rest: '', timeout: 20, optional: false, off: false });

/** Sisipkan di bawah yang terpilih. Di dalam grup, langkahnya ikut grup itu; grup baru selalu di luar grup lain. */
function insert(...made) {
  if (made.some((s) => s.action === 'window') && steps().some((s) => s.action === 'window')) return notice('Tugas ini sudah punya langkah Jendela Chrome.', 'fail');
  const above = chosen.size ? targets().at(-1) : steps()[at()];
  let to = above ? steps().indexOf(above) + 1 : steps().length;
  if (above?.group) {
    if (made.some(isGroup) || (isGroup(above) && folded.has(above.id))) to = span(above.group)[1];
    else for (const step of made) step.group = above.group;
  }
  arrange((list) => list.splice(to, 0, ...made), made[0].id);
}
/** Salinan dengan ID baru. Anggota tetap ikut grupnya hanya bila kepalanya ikut disalin. */
function clones(list) {
  const ids = new Map(list.map((s) => [s.id, crypto.randomUUID()]));
  const heads = new Set(list.filter(isGroup).map((s) => s.id));
  return list.map((s) => ({ ...s, id: ids.get(s.id), group: heads.has(s.group) ? ids.get(s.group) : '', start: ids.get(s.start) ?? s.start ?? '' }));
}
function drop(gone) {
  if (!gone.length) return;
  const last = steps().indexOf(gone.at(-1));
  const next = steps()[last + 1] || steps().slice(0, last).findLast((s) => !gone.includes(s));
  arrange((list) => list.splice(0, list.length, ...list.filter((s) => !gone.includes(s))), next && !isGroup(next) && !tucked(next) ? next.id : null);
}
/** Hapus yang terpilih. Untuk kepala grup hanya grupnya yang dibubarkan; langkah di dalamnya tetap ada. */
function remove() {
  const step = steps()[at()];
  drop(!chosen.size && isGroup(step) ? [step] : targets());
}
/** Kumpulkan langkah yang dipilih ke grup baru, tanpa mengubah urutannya. */
function makeGroup() {
  const list = targets().filter((s) => s.action !== 'window');
  const refuse = (text) => notice(text, 'fail');
  if (!list.length) return refuse('Langkah Jendela Chrome selalu di langkah 1, jadi tidak bisa masuk grup.');
  const taken = list.find((s) => s.group);
  if (taken) return refuse(`Langkah ${steps().indexOf(taken) + 1} sudah berada di grup "${headOf(taken)?.label || 'Grup'}". Keluarkan dulu, atau bubarkan grupnya.`);
  const from = steps().indexOf(list[0]);
  const gap = steps().slice(from, steps().indexOf(list.at(-1))).find((s) => !list.includes(s));
  if (gap) return refuse(`Langkah ${steps().indexOf(gap) + 1} di antaranya belum dipilih. Isi grup harus berurutan, supaya urutan jalannya tidak berubah.`);
  const heads = steps().filter(isGroup);
  const head = { ...blank(), action: 'note', label: `Fase ${heads.length + 1}` };
  head.group = head.id;
  head.value = Object.keys(TONES).find((tone) => !heads.some((s) => toneOf(s) === tone)) ?? 'kuning';
  arrange((all) => {
    for (const step of list) step.group = head.id;
    all.splice(from, 0, head);
  }, head.id);
  $('editor').querySelector('input')?.select();
}
/** Grup yang bisa dimasuki langkah ini tanpa pindah tempat: yang berakhir tepat di atasnya, atau mulai tepat di bawahnya. */
function groupBeside() {
  const [index, step] = [at(), steps()[at()]];
  if (!step || step.group || step.action === 'window') return null;
  const [above, below] = [steps()[index - 1], steps()[index + 1]];
  return headOf(above) ?? (isGroup(below) ? below : null);
}
/** Pindahkan langkah dari `from` ke celah `to`, menjadi anggota `group`. */
function putStep(all, from, to, group) {
  const [step] = all.splice(from, 1);
  step.group = group;
  all.splice(to > from ? to - 1 : to, 0, step);
}
function joinGroup(head) {
  const index = at();
  const from = steps().indexOf(head);
  arrange((all) => (from > index ? putStep(all, index, from + 1, head.id) : (all[index].group = head.id)));
}
/** Hanya anggota pertama dan terakhir yang bisa keluar tanpa mengubah urutan langkah lain. */
function canLeave() {
  const [from, to] = span(steps()[at()].group);
  return at() === from + 1 || at() === to - 1;
}
function leaveGroup() {
  const index = at();
  const [from, to] = span(steps()[index].group);
  arrange((all) => putStep(all, index, index === to - 1 ? to : from, ''));
}
/** Alt+panah: satu langkah masuk, melewati, atau keluar dari grup sedikit demi sedikit; kepala grup membawa isinya. */
function shift(by) {
  const all = steps();
  const index = at();
  const step = all[index];
  if (pinned(index)) return;
  if (isGroup(step)) {
    const [from, to] = span(step.id);
    const beside = all[by < 0 ? from - 1 : to];
    if (!beside || (by < 0 && pinned(from - 1))) return;
    const edge = beside.group ? span(beside.group) : [from - 1, to + 1];
    return arrange((list) => {
      const block = list.splice(from, to - from);
      list.splice(by < 0 ? edge[0] : edge[1] - block.length, 0, ...block);
    });
  }
  const beside = all[index + by];
  if (step.group) {
    if (beside?.group === step.group && !isGroup(beside)) return arrange((list) => putStep(list, index, by < 0 ? index - 1 : index + 2, step.group));
    return leaveGroup();
  }
  if (!beside || (by < 0 && pinned(index - 1))) return;
  if (!beside.group) return arrange((list) => putStep(list, index, by < 0 ? index - 1 : index + 2, ''));
  const [from, to] = span(beside.group);
  if (folded.has(beside.group)) return arrange((list) => putStep(list, index, by < 0 ? from : to, ''));
  joinGroup(all[from]);
}
/** Pemisah baru di bawah langkah terpilih, siap diberi nama. */
function divide() {
  insert({ ...blank(), action: 'note' });
  $('editor').querySelector('input')?.focus();
}
const commands = {
  copy: () => (clipboard = structuredClone(targets())),
  // Sebelum ada grup, papan salinnya berisi satu langkah saja.
  paste: () => clipboard && insert(...clones([clipboard].flat())),
  duplicate: () => insert(...clones(targets())),
  toggle: () => {
    const off = !allOff();
    const list = targets();
    arrange(() => list.forEach((s) => (s.off = off && !isGroup(s))));
  },
};
const allOff = () => targets().filter((s) => !isGroup(s)).every((s) => s.off);

$('addStep').onclick = () => insert(blank());
$('steps').oncontextmenu = (event) => {
  event.preventDefault();
  // Tombol menu di keyboard mengenai daftar, bukan barisnya.
  const id = event.target.closest('li')?.dataset.id || selected;
  if (!id) return;
  const { clientX: x, clientY: y } = event;
  const power = (what) => [`${allOff() ? 'Nyalakan' : 'Matikan'}${what}`, commands.toggle, locked(), allOff() ? 'eye' : 'eye-slash'];
  if (chosen.size && (chosen.has(id) || !event.target.closest('li'))) {
    const many = `${chosen.size} langkah`;
    return menu(x, y, [
      [`Buat grup dari ${many}`, makeGroup, locked(), 'folder-open'],
      null,
      [`Duplikat ${many}`, commands.duplicate, locked(), 'copy'],
      [`Salin ${many}`, commands.copy, false, 'copy'],
      null,
      power(` ${many}`),
      [`Hapus ${many}`, remove, locked(), 'trash'],
      null,
      ['Batal pilih', unchoose, false, 'x'],
    ]);
  }
  unchoose();
  select(id);
  const step = steps()[at()];
  if (isGroup(step)) {
    const shut = folded.has(id);
    return menu(x, y, [
      [shut ? 'Buka grup' : 'Tutup grup', () => fold(id), false, 'caret-down'],
      ['Jalankan dari sini', () => run(at(), false), busy, 'fast-forward'],
      null,
      ['Ubah nama grup', () => $('editor').querySelector('input')?.select(), locked(), 'pencil-simple'],
      ['Warna grup', () => askTone(x, y), locked(), 'circle'],
      ['Tambah langkah di grup', () => {
        fold(id, false);
        insert(blank());
      }, locked(), 'plus'],
      null,
      ['Duplikat grup', commands.duplicate, locked(), 'copy'],
      ['Salin grup', commands.copy, false, 'copy'],
      ['Tempel di bawah', commands.paste, !clipboard || locked(), 'clipboard-text'],
      null,
      power(' isi grup'),
      ['Bubarkan grup', remove, locked(), 'arrows-out-simple', false, '', 'Langkah di dalamnya tetap ada.'],
      ['Hapus grup dan isinya', () => drop(targets()), locked(), 'trash'],
    ]);
  }
  const still = busy || ['note', 'endif', 'repeat'].includes(step.action);
  const beside = groupBeside();
  menu(event.clientX, event.clientY, [
    ['Coba langkah ini', () => run(at(), true), still, 'play'],
    ['Jalankan dari sini', () => run(at(), false), still, 'fast-forward'],
    null,
    ['Tambah di bawah', () => insert(blank()), locked(), 'plus'],
    ['Tambah pemisah di bawah', divide, locked(), 'minus'],
    ...(step.action === 'note' ? [['Warna pemisah', () => askTone(event.clientX, event.clientY), locked(), 'circle']] : []),
    ['Duplikat', commands.duplicate, locked(), 'copy'],
    ['Salin', commands.copy, false, 'copy'],
    ['Tempel di bawah', commands.paste, !clipboard || locked(), 'clipboard-text'],
    null,
    step.group
      ? ['Keluarkan dari grup', leaveGroup, locked() || !canLeave(), 'arrows-out-simple', false, '', canLeave() ? 'Langkahnya tetap ada, tepat di luar grup.' : 'Hanya langkah pertama atau terakhir di grup, supaya urutannya tidak berubah. Yang di tengah bisa diseret keluar.']
      : ['Buat grup', makeGroup, locked() || step.action === 'window', 'folder-open', false, '', 'Untuk beberapa langkah sekaligus, pilih dulu dengan Ctrl+klik atau Shift+klik.'],
    ...(beside ? [[`Masukkan ke grup "${beside.label || 'Grup'}"`, () => joinGroup(beside), locked(), 'arrows-in-simple']] : []),
    null,
    power(''),
    ['Hapus', remove, locked(), 'trash'],
  ]);
};
$('steps').onkeydown = (event) => {
  const index = at();
  const key = event.key.toLowerCase();
  const move = { arrowdown: 1, arrowup: -1 }[key];
  if (index < 0) {
    if (!move || !steps().length) return;
    event.preventDefault();
    return select(steps()[0].id);
  }
  const act = event.ctrlKey ? { c: commands.copy, v: commands.paste, d: commands.duplicate }[key] : key === 'delete' && remove;
  if (move && event.altKey) shift(move);
  else if (move) {
    unchoose();
    select((move > 0 ? steps().slice(index + 1).find((s) => !tucked(s)) : steps().slice(0, index).findLast((s) => !tucked(s)))?.id ?? selected);
  } else if (isGroup(steps()[index]) && ['enter', ' ', 'arrowleft', 'arrowright'].includes(key)) fold(selected, { arrowleft: true, arrowright: false }[key]);
  else if (act) act();
  else return;
  event.preventDefault();
};

/** Klik membuka isian langkah, klik lagi menutupnya, seret memindahkan. */
$('steps').onpointerdown = (event) => {
  const id = event.target.closest('li')?.dataset.id;
  if (!id || event.button !== 0 || event.target.closest('button')) return;
  const list = $('steps');
  if (event.ctrlKey || event.shiftKey) {
    choose(id, event.shiftKey);
    return list.focus({ preventScroll: true });
  }
  unchoose();
  const open = selected === id;
  // Klik di kepala grup membuka atau menutup isinya; nama dan warnanya diubah lewat ikon pensil.
  const head = isGroup(steps().find((s) => s.id === id));
  if (!head) select(id);
  list.focus({ preventScroll: true });
  const fixed = locked() || pinned(steps().findIndex((s) => s.id === id));
  const start = event.clientY;
  let to = null;
  const rows = () => [...list.children];
  const clear = () => rows().forEach((li) => li.classList.remove('drop-before', 'drop-after'));
  const move = (e) => {
    if (fixed || (to === null && Math.abs(e.clientY - start) < 5)) return;
    const box = list.getBoundingClientRect();
    if (e.clientY < box.top + 20) list.scrollTop -= 12;
    if (e.clientY > box.bottom - 20) list.scrollTop += 12;
    to = rows().findIndex((li) => !li.hidden && e.clientY < li.getBoundingClientRect().top + li.offsetHeight / 2);
    if (to < 0) to = steps().length;
    if (pinned(to)) to = 1;
    // Grup tidak bisa masuk ke dalam grup lain.
    if (head && steps()[to]?.group && !isGroup(steps()[to])) to = span(steps()[to].group)[1];
    clear();
    if (to < steps().length) rows()[to].classList.add('drop-before');
    else rows().findLast((li) => !li.hidden).classList.add('drop-after');
  };
  const end = (apply) => {
    window.removeEventListener('pointermove', move);
    window.removeEventListener('pointerup', up);
    window.removeEventListener('pointercancel', cancel);
    window.removeEventListener('keydown', escape, true);
    clear();
    const from = steps().findIndex((s) => s.id === id);
    if (!apply || to === null || from < 0) return;
    if (head) {
      const [, last] = span(id);
      if (to >= from && to <= last) return;
      return arrange((all) => {
        const block = all.splice(from, last - from);
        all.splice(to > from ? to - block.length : to, 0, ...block);
      });
    }
    if (to === from || to === from + 1) return;
    // Di tengah grup berarti ikut grup itu. Di ujung bawahnya, hanya yang memang anggotanya yang tetap di dalam.
    const [above, below] = [steps()[to - 1], steps()[to]];
    const group = below?.group && !isGroup(below) ? below.group : above?.group && !folded.has(above.group) && (isGroup(above) || above.group === steps()[from].group) ? above.group : '';
    arrange((all) => putStep(all, from, to, group));
  };
  const up = (e) => {
    end(true);
    if (to !== null || Math.abs(e.clientY - start) >= 5) return;
    if (head) fold(id);
    else if (open && selected === id) closeEditor();
  };
  const cancel = () => end(false);
  const escape = (e) => {
    if (e.key !== 'Escape') return;
    e.preventDefault();
    end(false);
  };
  window.addEventListener('pointermove', move);
  window.addEventListener('pointerup', up);
  window.addEventListener('pointercancel', cancel);
  window.addEventListener('keydown', escape, true);
};

/** Editor langkah terpilih, di bawah daftar. */
function drawEditor() {
  const step = steps()[at()];
  const box = $('editor');
  if (!step) return box.replaceChildren();
  const [, needs, valueLabel] = acts()[step.action] || ['', false, ''];
  const save = (key, value, redraw) => {
    remember(`${step.id} ${key}`);
    // Isi langkah lama (misalnya pesan Berhenti) bukan teks tanda berhasil, dan batas waktunya sering terlalu pendek.
    if (key === 'action' && value === 'publish') Object.assign(step, { value: '', timeout: Math.max(60, step.timeout), label: step.action === 'halt' ? 'Publikasikan' : step.label });
    if (key === 'action' && value === 'product') Object.assign(step, { by: 'text', target: 'button_add_product', near: '', value: '{{judul}}' });
    // Langkah baru belum punya nama; ketiga aksi ini tidak perlu isian lain.
    if (key === 'action' && ['product', 'close', 'home', 'window', 'wake'].includes(value) && !step.label.trim()) step.label = acts()[value][0];
    if (key === 'action' && value === 'window') Object.assign(step, { value: 'Sembunyikan' });
    if (key === 'action' && (['app', 'close', 'note'].includes(value) || ['note', 'repeat'].includes(step.action))) step.value = '';
    // Bawaannya dua langkah di atasnya, misalnya Jeda dan Gulir.
    if (key === 'action' && value === 'repeat') Object.assign(step, { value: '2', start: starts(step).slice(-2)[0]?.id ?? '' });
    step[key] = value;
    if (key === 'action' && value === 'window') {
      pin(steps());
      tidyGroups(steps());
    }
    // Yang gagal baru saja diperbaiki, jadi pesannya tidak berlaku lagi.
    if (!busy && results[step.id]?.state === 'fail') clearNotice();
    delete results[step.id];
    later('steps');
    drawSteps();
    if (redraw) drawEditor();
    if (key === 'action' && value === 'window') $('steps').scrollTop = 0;
  };
  const input = (label, key, props = {}, tag = 'input') =>
    el('label', {}, label, el(tag, { value: step[key], spellcheck: false, oninput: (e) => save(key, e.target.value), ...props }));
  const choice = (label, key, list) =>
    el('label', {}, label, el('select', { onchange: (e) => save(key, e.target.value, true) },
      ...Object.entries(list).map(([value, name]) => el('option', { value, textContent: name, selected: step[key] === value }))));
  /** Seperti `choice`, tetapi tiap pilihannya punya penjelasan saat ditunjuk mouse. Pilihan bawaan browser tidak bisa. */
  const explained = (label, key, list, tell, look, off = () => false) => {
    const now = list[step[key]] ?? step[key];
    const node = hint(el('button', { type: 'button', className: 'select', ariaHasPopup: 'menu', onclick: (event) => {
      event.stopPropagation();
      const box = node.getBoundingClientRect();
      menu(box.left, box.bottom + 4, Object.entries(list).map(([value, name]) => [name, () => {
        if (value !== step[key]) save(key, value, true);
        $('editor').querySelector(`[data-key=${key}]`)?.focus();
      }, off(value), look(value), value === step[key], '', off(value) ? 'Tugas ini sudah punya langkah ini, di langkah 1.' : tell(value)]), Object.keys(list).length > 8 ? `Cari ${label.toLowerCase()}` : '');
      if (!$('menu').querySelector('input')) $('menu').querySelector('[aria-current=true]')?.focus();
    } }, el('span', { textContent: now }), icon('caret-down')), `${label}: ${now}`, tell(step[key]));
    node.dataset.key = key;
    return el('div', { className: 'field' }, label, node);
  };
  const check = (label, key) =>
    el('label', {}, el('input', { type: 'checkbox', checked: step[key], onchange: (e) => save(key, e.target.checked) }), label);

  /** Angka desimal: panah mengubah 0.1, dengan Shift 1. `store` menerima teks yang sudah berubah. */
  const number = (label, key, min, max, store) => input(label, key, { inputMode: 'decimal', oninput: (e) => store(e.target.value), onkeydown: (e) => {
    const by = { ArrowUp: 1, ArrowDown: -1 }[e.key];
    // Di Jeda koma memisahkan pilihan acak, jadi panah hanya mengubah angka tunggal.
    const now = Number(step.action === 'delay' && key === 'value' ? e.target.value : e.target.value.trim().replace(',', '.'));
    if (!by || Number.isNaN(now)) return;
    e.preventDefault();
    const next = Math.min(max, Math.max(min, now + by * (e.shiftKey ? 1 : 0.1)));
    e.target.value = String(Math.round(next * 100) / 100);
    store(e.target.value);
  }, onblur: (e) => (e.target.value = Math.max(min, Number(step[key])) || step[key]), value: Math.max(min, Number(step[key])) || step[key] });
  const NUDGE = 'Panah atas/bawah mengubah 0.1 detik. Dengan Shift, 1 detik.';

  const parts = [];
  const extra = [];
  const failed = results[step.id]?.state === 'fail' ? results[step.id].text : '';
  // Panel memang menunggu selama ini setelah Posting ditekan, jadi angkanya ditampilkan apa adanya.
  const least = step.action === 'publish' ? 90 : 0.1;
  if (failed) extra.push(el('p', { className: 'error', textContent: failed }));
  extra.push(hint(el('button', { type: 'button', className: 'only shut', onclick: closeEditor }, icon('x')), 'Tutup isian', 'Perubahan sudah tersimpan sendiri. Klik lagi langkahnya atau tekan Escape juga menutup.'));
  if (isGroup(step)) parts.push(input('Nama grup', 'label'));
  else parts.push(el('div', { className: 'pair' }, explained('Aksi', 'action', Object.fromEntries(Object.entries(acts()).map(([k, v]) => [k, v[0]])), about, (k) => KIND[k], (k) => k === 'window' && step.action !== k && steps().some((s) => s.action === k)), input('Nama langkah', 'label')));
  if (needs) {
    const pick = hint(el('button', { type: 'button', className: 'only', disabled: busy, onclick: () => pickFor(step) }, icon('crosshair')),
      `Pilih di ${DEVICE()}`, onPhone() ? 'Klik tombol ini, lalu klik elemennya di tab Layar HP. HP tidak ikut terketuk.' : 'Klik tombol ini, lalu klik elemennya di jendela Chrome. Sasarannya terisi sendiri.');
    pick.dataset.pick = '';
    showReading([pick]);
    parts.push(el('div', {}, el('label', {}, needs === 'boleh' ? 'Sasaran (boleh kosong)' : 'Sasaran', el('div', { className: 'target' },
      el('input', { value: step.target, spellcheck: false, ariaLabel: 'Sasaran', oninput: (e) => save('target', e.target.value) }), pick))));
    const list = options[step.id];
    if (list) {
      parts.push(el('label', {}, 'Pilihan lain untuk elemen yang sama', el('select', { onchange: (e) => {
        const { by, target } = list[e.target.value];
        save('by', by);
        save('target', target, true);
      } }, ...list.map((c, i) => el('option', { value: i, textContent: `${c.label}: ${c.target}`, selected: c.target === step.target && c.by === step.by })))));
    }
    parts.push(el('div', { className: 'pair' }, explained('Cari dengan', 'by', onPhone() ? PHONE_BY : BY, (k) => BY_ABOUT[k] ?? '', () => 'crosshair'), number(step.action === 'publish' ? 'Paling lama menunggu (detik, minimal 90)' : 'Batas menunggu (detik)', 'timeout', least, 1800, (text) => {
      const value = Number(text.trim().replace(',', '.'));
      if (value > 0) save('timeout', Math.min(1800, Math.max(least, value)));
    })), el('p', { className: 'hint', textContent: step.action === 'publish' ? 'Begitu postingnya terbukti berhasil, panel langsung lanjut tanpa menunggu habis. Kalau waktunya habis, statusnya Perlu dicek.' : NUDGE }));
    if (onPhone() && step.by !== 'point') parts.push(input('Paling dekat di bawah teks (boleh kosong)', 'near'));
  }
  if (step.action === 'note') {
    const now = toneOf(step);
    parts.push(el('div', { className: 'field' }, 'Warna', el('div', { className: 'tones', role: 'radiogroup', ariaLabel: isGroup(step) ? 'Warna grup' : 'Warna pemisah' }, ...Object.entries(TONES).map(([key, name]) => {
      const node = hint(el('input', { type: 'radio', name: 'tone', value: key, checked: key === now, onchange: () => save('value', key) }), name);
      node.dataset.tone = key;
      return node;
    }))));
  }
  if (step.action === 'repeat') {
    const list = starts(step);
    const told = el('p');
    const tell = () => {
      const [text, bad] = repeatText(step.value);
      told.textContent = list.length ? text : 'Belum ada langkah di atasnya yang bisa diulang. Geser langkah ini ke bawah langkah yang mau diulang.';
      told.className = bad || !list.length ? 'hint warn' : 'hint';
    };
    tell();
    const known = list.some((s) => s.id === step.start);
    parts.push(el('div', { className: 'pair' },
      el('label', {}, 'Ulangi mulai dari', el('select', { onchange: (e) => save('start', e.target.value, true) },
        ...(known ? [] : [el('option', { value: '', textContent: 'Pilih langkah', selected: true, disabled: true })]),
        ...list.map((s) => el('option', { value: s.id, textContent: `${steps().indexOf(s) + 1}. ${nameOf(s)}`, selected: s.id === step.start })))),
      hint(input('Berapa kali', 'value', { inputMode: 'numeric', oninput: (e) => {
        save('value', e.target.value);
        tell();
      } }), 'Berapa kali dijalankan', [
        '8 = total 8 kali',
        '6-10 = acak antara 6 sampai 10 kali',
        '3,5 = acak salah satu: 3 atau 5 kali',
        'Jeda acak yang ikut diulang diundi lagi di tiap putaran. Paling banyak 100 kali.',
      ].join('\n'))), told, el('p', { className: 'hint', textContent: 'Yang diulang: dari langkah itu sampai tepat di atas langkah Ulangi ini.' }));
  } else if (step.action === 'delay') {
    const told = el('p');
    const tell = () => {
      const [text, bad] = delayText(step.value);
      told.textContent = text;
      told.className = bad ? 'hint warn' : 'hint';
    };
    tell();
    parts.push(hint(number(valueLabel, 'value', 0, 600, (text) => {
      save('value', text);
      tell();
    }), 'Lama jeda dalam detik', [
      '5 = selalu 5 detik',
      '2.5 = dua setengah detik, desimal pakai titik',
      '3,5,9 = acak salah satu: 3, 5, atau 9 detik',
      '3-20 = acak antara 3 sampai 20 detik',
      '5,10-15 = acak: 5, atau antara 10 sampai 15 detik',
      'Yang acak diundi ulang tiap kali langkah ini berjalan. Paling lama 600 detik.',
    ].join('\n')), told, el('p', { className: 'hint', textContent: `Bisa acak: 3,5,9 atau 3-20. ${NUDGE}` }));
  } else if (valueLabel) {
    parts.push(input(valueLabel, 'value', step.action === 'type' ? { rows: 3 } : {}, step.action === 'type' ? 'textarea' : 'input'));
    if (['open', 'type', 'upload'].includes(step.action) && !onPhone()) {
      parts.push(el('p', { className: 'hint', textContent: 'Variabel: {{fanspage}} {{video}} {{caption}} {{link}} {{hashtag}} {{teks_tombol}}' }));
    }
  }
  if (step.action === 'scroll') {
    // Disimpan sebagai "bawah 15" atau "bawah cepat 15". Langkah lama tanpa angka berarti 40.
    const WAYS = { bawah: 'Ke bawah', atas: 'Ke atas', 'bawah cepat': 'Ke bawah (cepat)', 'atas cepat': 'Ke atas (cepat)' };
    let way = `${/atas/i.test(step.value) ? 'atas' : 'bawah'}${/cepat/i.test(step.value) ? ' cepat' : ''}`;
    let far = Math.min(60, Math.max(5, Number(step.value.match(/\d+/)?.[0] ?? 40)));
    const store = () => save('value', `${way} ${far}`);
    parts.push(el('div', { className: 'pair' },
      el('label', {}, 'Arah', el('select', { onchange: (e) => {
        way = e.target.value;
        store();
      } }, ...Object.entries(WAYS).map(([value, name]) => el('option', { value, textContent: name, selected: value === way })))),
      el('label', {}, 'Seberapa jauh (% tinggi layar)', el('input', { type: 'number', min: 5, max: 60, step: 5, value: far, oninput: (e) => {
        const next = Math.round(Number(e.target.value));
        if (next < 5 || next > 60) return;
        far = next;
        store();
      }, onblur: (e) => (e.target.value = far) }))),
    el('p', { className: 'hint', textContent: '5 sampai 60. Misalnya 10 untuk sedikit, 50 untuk setengah layar. Yang cepat meluncur lebih jauh dari angkanya; di TikTok atau Reels biasanya pindah satu video.' }));
    const told = el('p');
    const tell = () => {
      const [text, bad, mark] = repeatText(step.times || '');
      const [pause, wrong] = step.rest?.trim() ? delayText(step.rest) : ['', false];
      const once = !bad && mark === '1×';
      told.textContent = once ? '0 berarti tidak diulang, jadi gulir sekali saja.' : bad ? text : wrong ? `Jeda: ${pause}` : `${text} ${pause ? `Jeda di antaranya: ${pause}` : 'Tanpa jeda di antaranya.'}`;
      told.className = bad || (wrong && !once) ? 'hint warn' : 'hint';
    };
    tell();
    const field = (label, key, value, info) => hint(input(label, key, { value, inputMode: 'decimal', oninput: (e) => {
      save(key, e.target.value);
      tell();
    } }), label, info);
    parts.push(el('div', { className: 'pair' },
      field('Ulangi (kali)', 'times', step.times || '0', ['0 = tidak diulang', '8 = total 8 kali gulir', '6-10 = acak antara 6 sampai 10 kali', 'Paling banyak 100 kali.'].join('\n')),
      field('Jeda tiap ulang (detik)', 'rest', step.rest || '', ['Kosong = tanpa jeda', '5 = selalu 5 detik', '5-15 = acak antara 5 sampai 15 detik', 'Diundi lagi di setiap gulir.'].join('\n'))), told);
  }
  if (onPhone() && ['app', 'close'].includes(step.action)) {
    const serial = account().serial;
    const own = `Sesuai akun (${PLATFORM[account().kind][2]})`;
    const text = el('span');
    const state = el('p', { className: 'hint', role: 'status' });
    const show = () => {
      const list = installed[serial];
      const now = appName(step.value) ? step.value : '';
      const item = (value, name, look = 'squares-four') => [name, () => {
        if (value !== now) save('value', value, true);
        $('editor').querySelector('[data-key=app]')?.focus();
      }, false, look, value === now];
      const group = (label, system) => {
        const some = (list ?? []).filter((a) => a.system === system);
        return some.length ? [label, ...some.map((a) => item(`${a.name} (${a.package})`, a.name))] : [];
      };
      const has = !now || APPS.includes(now) || list?.some((a) => `${a.name} (${a.package})` === now);
      const box = node.getBoundingClientRect();
      menu(box.left, box.bottom + 4, [item('', own, PLATFORM[account().kind][1]), item('TikTok', 'TikTok', 'tiktok-logo'), item('Shopee', 'Shopee', 'shopee'),
        ...(has ? [] : [item(now, list ? `${appName(now)} (tidak ada di HP ini)` : appName(now))]), ...group('Dipasang sendiri', false), ...group('Bawaan HP', true)], 'Cari aplikasi');
      if (again.disabled) $('menu').querySelector('.none').textContent = 'Masih membaca aplikasi di HP…';
    };
    const node = el('button', { type: 'button', className: 'select', ariaHasPopup: 'menu', onclick: (event) => {
      event.stopPropagation();
      show();
    } }, text, icon('caret-down'));
    node.dataset.key = 'app';
    text.textContent = appName(step.value) || own;
    node.ariaLabel = `Aplikasi: ${text.textContent}`;
    const again = hint(el('button', { type: 'button', className: 'only', onclick: () => read() }, icon('arrows-clockwise')), 'Muat ulang daftar', 'Baca lagi aplikasi yang terpasang di HP, misalnya setelah memasang yang baru.');
    const read = async () => {
      again.disabled = true;
      state.textContent = 'Membaca aplikasi di HP…';
      try {
        installed[serial] = await invoke('phone_apps');
        state.textContent = '';
      } catch (error) {
        state.textContent = `Aplikasi lain belum bisa ditampilkan: ${error}`;
      }
      again.disabled = false;
      // Pilihannya sedang terbuka: tampilkan lagi dengan daftar yang baru, tanpa menghapus yang sudah diketik.
      if (!node.isConnected || $('menu').hidden || opener !== node) return;
      const typed = $('menu').querySelector('input').value;
      node.focus();
      show();
      const search = $('menu').querySelector('input');
      search.value = typed;
      search.dispatchEvent(new Event('input'));
    };
    parts.push(el('div', { className: 'field' }, 'Aplikasi', el('div', { className: 'target' }, node, again)), state);
    if (!installed[serial]) read();
    if (step.action === 'app') parts.push(el('p', { className: 'hint', textContent: 'Publikasikan hanya berjalan di aplikasi akunnya. Kalau membuka aplikasi lain, buka lagi aplikasi akunnya sebelum Publikasikan.' }));
  }
  if (step.action === 'window') {
    parts.push(choice('Jendela', 'value', { Sembunyikan: 'Sembunyikan', Tampilkan: 'Tampilkan' }),
      el('p', { className: 'hint', textContent: 'Berlaku untuk tugas ini saja, dan didahulukan dari tombol Chrome ditampilkan/disembunyikan di atas. Di langkah 1, jendelanya langsung tersembunyi sejak Chrome dibuka.' }));
  }
  if (step.action === 'close') {
    parts.push(el('p', { className: 'hint', textContent: onPhone()
      ? 'Unggahan yang belum selesai ikut terputus. Taruh langkah Jeda (misalnya 60 detik) di atasnya, atau pakai Ke beranda HP.'
      : 'Taruh setelah Publikasikan. Hanya dijalankan bila videonya terposting.' }));
  }
  if (onPhone() && needs) parts.push(el('p', { className: 'hint', textContent: 'Variabel: {{caption}} {{caption_pendek}} {{awal_caption}} {{link}} {{hashtag}} {{teks_tombol}} {{kata_kunci}} {{judul}} {{awal_judul}}' }));
  if (!['note', 'endif'].includes(step.action)) {
    const checks = el('div', { className: 'checks' });
    if (needs && !['if', 'halt'].includes(step.action)) checks.append(check('Lewati bila tidak ditemukan', 'optional'));
    checks.append(check('Matikan', 'off'));
    parts.push(checks);
  }
  box.replaceChildren(...extra, el('fieldset', { disabled: locked() }, ...parts));
}

function setTarget(id, list) {
  const current = steps().find((s) => s.id === id);
  if (!current) return 'Langkahnya sudah dihapus.';
  remember();
  options[id] = list;
  Object.assign(current, { by: list[0].by, target: list[0].target });
  delete results[id];
  dirty.steps = true;
  return `Sasaran dipilih: ${list[0].target}`;
}

/** Sasaran yang mungkin untuk satu elemen HP. Teks yang juga dipakai elemen di atasnya tidak ditawarkan, karena yang teratas yang akan terpilih. */
function targetsAt(nodes, node, at) {
  const plain = (text) => text.split(/\s+/).join(' ').trim().toLowerCase();
  const first = (test) => nodes.find(test) === node;
  const list = [];
  for (const text of node ? new Set([node.text, node.desc]) : []) {
    if (text && first((n) => [n.text, n.desc].some((t) => plain(t) === plain(text)))) list.push({ label: 'Teks persis', by: 'text', target: text });
  }
  if (node?.id && first((n) => n.id === node.id)) list.push({ label: 'ID elemen', by: 'id', target: node.id });
  return [...list, { label: 'Titik di layar', by: 'point', target: at }];
}

// ---------- Layar HP ----------
/** Layar hanya dikirim dari HP selama tabnya terbuka. `of` adalah akun yang layarnya sedang tampil. */
const view = { state: 'mati', of: null, turn: 0, since: 0, error: '', still: null };
let plugged = true;
const mirror = createMirror($('live'), {
  size: (width, height) => view.still || $('screen').style.setProperty('--shape', width / height),
  error: (text) => notice(text, 'fail'),
  ended: () => {
    // Putus setelah lama tampil biasanya kabel goyang, jadi disambung lagi sendiri.
    const steady = Date.now() - view.since > 10000;
    Object.assign(view, { state: steady ? 'mati' : 'gagal', error: 'Sambungan layar HP terputus.' });
    drawScreen();
    if (steady) setTimeout(followScreen, 1500);
  },
});

/** Kualitas layar HP, berlaku untuk semua HP. Angkanya diatur di mirror.rs. */
const QUALITY = {
  tinggi: ['Tinggi', 'paling tajam', 'Maksimal 60 fps, sisi terpanjang 1600 px, bitrate 8 Mbps.'],
  sedang: ['Sedang', 'cukup tajam', 'Maksimal 30 fps, sisi terpanjang 1280 px, bitrate 4 Mbps.'],
  hemat: ['Hemat', 'paling ringan', 'Maksimal 24 fps, sisi terpanjang 800 px, bitrate 1,5 Mbps.'],
};
let quality = QUALITY[localStorage.getItem('quality')] ? localStorage.getItem('quality') : 'tinggi';
const drawQuality = () => hint($('keyQuality'), `Kualitas layar: ${QUALITY[quality][0]}`, `${QUALITY[quality][2]} Klik untuk mengganti.`);
drawQuality();
$('keyQuality').onclick = (event) => {
  event.stopPropagation();
  const box = $('keyQuality').getBoundingClientRect();
  menu(box.left, box.bottom, Object.entries(QUALITY).map(([key, [name, brief, info]]) => [`${name} (${brief})`, () => {
    if (key === quality) return;
    quality = key;
    localStorage.setItem('quality', key);
    drawQuality();
    // Pengaturannya hanya bisa diberikan saat menyambung, jadi layarnya disambung ulang.
    if (view.of) view.of = 'ganti kualitas';
    followScreen();
  }, false, 'monitor', key === quality, '', info]));
  $('menu').style.top = `${Math.max(4, box.top - $('menu').offsetHeight - 6)}px`;
  $('menu').querySelector('[aria-current=true]')?.focus();
};

/** Menyalakan dan mematikan layar berurutan, supaya perintah lama tidak mematikan sambungan baru. */
let lane = Promise.resolve();
/** Samakan sambungan layar dengan tab, akun, dan mode ringkas yang sekarang. */
function followScreen() {
  const wanted = tab === 'screen' && onPhone() && !document.body.classList.contains('compact') ? `hp ${account().serial}` : null;
  if (view.of && view.of !== wanted) {
    view.turn++;
    Object.assign(view, { state: 'mati', of: null });
    mirror.stop();
    endStill();
    drawScreen();
    lane = lane.then(() => invoke('mirror_stop'));
    return followScreen();
  }
  if (!wanted || view.state !== 'mati') return;
  const mine = ++view.turn;
  Object.assign(view, { state: 'menyambung', of: wanted });
  drawScreen();
  lane = lane.then(() => mine === view.turn && connect(mine));
}
async function connect(mine) {
  try {
    await mirror.start(quality);
    if (mine !== view.turn) return;
    Object.assign(view, { state: 'tampil', since: Date.now() });
    askLock(false);
  } catch (error) {
    if (mine !== view.turn) return;
    Object.assign(view, { state: 'gagal', error: String(error) });
  }
  drawScreen();
}

function drawScreen() {
  const live = view.state === 'tampil';
  const still = view.still;
  const held = running && paused !== 'on';
  $('screen').classList.toggle('off', !live && !still?.shot);
  // Ketukan tidak sengaja bisa mengacaukan tugas yang sedang berjalan atau layar yang sedang dibaca.
  $('screen').classList.toggle('held', held || !!still);
  if (held || still) $('live').blur();
  $('live').tabIndex = held || still ? -1 : 0;
  $('still').hidden = !still?.shot;
  $('still').classList.toggle('pick', !!still?.pick);
  $('keys').hidden = !!still;
  $('stillKeys').hidden = !still;
  $('screenAgain').disabled = !!still?.reading;
  // Volume tidak mengganggu tugas, jadi tetap bisa diatur selagi tugas berjalan.
  for (const button of $('keys').querySelectorAll('button')) button.disabled = !live || (held && button.id !== 'keyVolume');
  if (!live) showVolume(false);
  const wait = still ? still.reading : view.state === 'menyambung';
  $('stage').classList.toggle('wait', !!wait);
  $('loading').hidden = !wait;
  if (wait) $('loading').lastElementChild.textContent = still ? 'Membaca layar HP…' : 'Menyambungkan layar HP…';
  showReading();
  $('screenRetry').hidden = view.state !== 'gagal' || !!still?.shot;
  const text = still ? still.text : held ? 'Tugas sedang berjalan. Layar ini hanya bisa dilihat. Klik Pause kalau mau mengaturnya sendiri.'
    : { mati: '', menyambung: 'Menyambungkan layar HP…', gagal: view.error, tampil: 'Klik, geser, gulir, dan ketik langsung di layar ini. Ctrl+V menempel teks dari PC.' }[view.state];
  if ($('screenNote').textContent !== text) $('screenNote').textContent = text;
  $('screenNote').classList.toggle('error', still ? !!still.failed : view.state === 'gagal' && !running);
}
/** Tombol pilih ikut berputar selama layar HP dibaca, supaya kliknya terlihat diterima. */
function showReading(buttons = document.querySelectorAll('[data-pick]')) {
  for (const button of buttons) {
    const wait = !!view.still?.reading && view.still.pick;
    if (button.classList.contains('wait') === wait) continue;
    button.classList.toggle('wait', wait);
    setIcon(button, wait ? 'circle-notch' : 'crosshair');
  }
}
$('screenRetry').onclick = () => {
  view.state = 'mati';
  followScreen();
};
for (const [id, name] of [['keyBack', 'kembali'], ['keyHome', 'beranda'], ['keyRecent', 'terakhir']]) $(id).onclick = () => {
  mirror.press(name);
  $('live').focus();
};

/** Ikonnya mengikuti keadaan HP: gembok terbuka berarti klik mengunci, gembok tertutup berarti klik membuka. */
function drawLock(locked) {
  setIcon($('keyLock'), locked ? 'lock-key' : 'lock-key-open');
  hint($('keyLock'), locked ? 'Buka kunci HP' : 'Kunci HP', locked ? 'Menyalakan layar dan membuka kunci geser. PIN, pola, atau sidik jari harus dibuka sendiri di HP.' : 'Mematikan layar HP dan menguncinya.');
}
drawLock(false);
let lockBusy = false;
/** Baca keadaan kunci HP; dengan `flip`, balikkan dulu. */
async function askLock(flip) {
  if (lockBusy || view.state !== 'tampil') return;
  lockBusy = true;
  const { turn } = view;
  try {
    const locked = await invoke('mirror_lock', { flip });
    if (turn === view.turn) drawLock(locked);
  } catch (error) {
    if (flip) notice(String(error), 'fail');
  }
  lockBusy = false;
}
$('keyLock').onclick = async () => {
  // Pembacaan berkala yang sedang berjalan ditunggu, supaya kliknya tidak hilang.
  while (lockBusy) await new Promise((done) => setTimeout(done, 50));
  await askLock(true);
  if (!$('keyLock').disabled) $('live').focus();
};
// HP juga bisa terkunci sendiri atau dibuka dengan tangan.
setInterval(() => (!running || paused === 'on') && !view.still && !document.hidden && askLock(false), 3000);

function showVolume(on) {
  $('volume').hidden = !on;
  $('keyVolume').ariaExpanded = String(on);
}
function drawVolume() {
  const { value, max } = $('volumeLevel');
  $('volume').lastElementChild.textContent = `${Math.round((value / max) * 100)}%`;
  setIcon($('keyVolume'), Number(value) ? 'speaker-high' : 'speaker-x');
}
$('keyVolume').onclick = async () => {
  if (!$('volume').hidden) return showVolume(false);
  try {
    // Dibaca tiap dibuka, karena bisa diubah lewat tombol di HP.
    const [now, max] = await invoke('mirror_volume');
    Object.assign($('volumeLevel'), { max, value: now });
    drawVolume();
    showVolume(view.state === 'tampil');
    $('volumeLevel').focus();
  } catch (error) {
    notice(String(error), 'fail');
  }
};
addEventListener('pointerdown', (event) => {
  if (!$('volume').hidden && !event.target.closest('.volume')) showVolume(false);
}, true);
$('volume').parentElement.onkeydown = (event) => {
  if (event.key !== 'Escape' || $('volume').hidden) return;
  event.preventDefault();
  showVolume(false);
  $('keyVolume').focus();
};
/** Selama digeser, hanya posisi terbaru yang dikirim setelah kiriman sebelumnya selesai. */
let volumeNext = null;
let volumeBusy = false;
$('volumeLevel').oninput = async () => {
  drawVolume();
  volumeNext = Number($('volumeLevel').value);
  if (volumeBusy) return;
  volumeBusy = true;
  try {
    while (volumeNext !== null) {
      const level = volumeNext;
      volumeNext = null;
      await invoke('mirror_volume', { level });
    }
  } catch (error) {
    volumeNext = null;
    notice(String(error), 'fail');
  }
  volumeBusy = false;
};

/** Bekukan layar HP dan tandai elemen langkah ini; dengan `pick`, klik memilih sasaran baru. */
async function phoneScreen(step, pick) {
  if (document.body.classList.contains('compact')) await compact(false);
  if (tab !== 'screen') showTab('screen');
  if (view.still?.reading && view.still.step.id === step.id && view.still.pick === pick) return;
  view.still = { step, pick, shot: null };
  await readStill();
}
function endStill() {
  if (!view.still) return;
  view.still = null;
  $('still').querySelector('img').removeAttribute('src');
  if ($('live').width) $('screen').style.setProperty('--shape', $('live').width / $('live').height);
  drawScreen();
}
function placeBox(box, rect) {
  const image = $('still').querySelector('img');
  box.hidden = !rect;
  if (!rect) return;
  const [x, y] = [100 / image.naturalWidth, 100 / image.naturalHeight];
  Object.assign(box.style, { left: `${rect[0] * x}%`, top: `${rect[1] * y}%`, width: `${(rect[2] - rect[0]) * x}%`, height: `${(rect[3] - rect[1]) * y}%` });
}
/** Pembacaan yang belum selesai. HP hanya bisa dibaca satu kali dalam satu waktu. */
let reading = Promise.resolve();
async function readStill() {
  const still = view.still;
  const { step, pick } = still;
  const image = $('still').querySelector('img');
  Object.assign(still, { shot: null, reading: true, failed: false, text: 'Membaca layar HP, beberapa detik…' });
  placeBox($('screenHover'));
  placeBox($('screenHit'));
  drawScreen();
  try {
    await reading;
    if (view.still !== still) return;
    const job = invoke('capture', { step });
    reading = job.catch(() => {});
    const made = await job;
    if (view.still !== still) return;
    image.src = made.image;
    await image.decode();
    if (view.still !== still) return;
    $('screen').style.setProperty('--shape', image.naturalWidth / image.naturalHeight);
    still.shot = made;
    placeBox($('screenHit'), made.hit);
    const state = step.by === 'point' || !step.target.trim() ? '' : made.hit ? 'Elemen langkah ini ditandai oranye.' : 'Elemen langkah ini tidak ada di layar sekarang.';
    still.text = [made.error, state, pick && 'Klik elemennya di gambar ini. HP tidak ikut terketuk.'].filter(Boolean).join(' ');
  } catch (error) {
    if (view.still !== still) return;
    Object.assign(still, { failed: true, text: String(error) });
  }
  still.reading = false;
  drawScreen();
}
$('screenAgain').onclick = readStill;
$('stillEnd').onclick = endStill;
document.addEventListener('keydown', (event) => {
  if (event.key !== 'Escape' || !view.still || !$('menu').hidden || document.querySelector('dialog[open]')) return;
  event.preventDefault();
  endStill();
});
{
  const image = $('still').querySelector('img');
  const under = (event) => {
    const box = image.getBoundingClientRect();
    const [x, y] = [(event.clientX - box.left) / box.width, (event.clientY - box.top) / box.height];
    const [px, py] = [x * image.naturalWidth, y * image.naturalHeight];
    const size = ({ rect: [a, b, c, d] }) => (c - a) * (d - b);
    const node = view.still.shot.nodes.filter((n) => (n.text || n.desc || n.id) && n.rect[0] <= px && px < n.rect[2] && n.rect[1] <= py && py < n.rect[3]).sort((a, b) => size(a) - size(b))[0];
    return { node, at: `${(x * 100).toFixed(1)}, ${(y * 100).toFixed(1)}` };
  };
  image.draggable = false;
  image.onpointermove = (event) => view.still?.pick && view.still.shot && placeBox($('screenHover'), under(event).node?.rect);
  image.onpointerleave = () => placeBox($('screenHover'));
  image.onclick = async (event) => {
    const still = view.still;
    if (!still?.pick || !still.shot) return;
    const { node, at } = under(event);
    notice(setTarget(still.step.id, targetsAt(still.shot.nodes, node, at)), 'ok');
    endStill();
    await flush().catch((error) => notice(String(error), 'fail'));
    render();
  };
}

function pickFor(step) {
  if (onPhone()) return phoneScreen(step, true);
  work('Klik elemennya di jendela Chrome. Halaman tidak ikut terklik.', async () => {
    const picked = await invoke('pick');
    return setTarget(step.id, picked.candidates.map((c) => ({ label: c.label, by: 'xpath', target: c.xpath })));
  }, true);
}

function showStep(step) {
  select(step.id);
  if (onPhone()) return phoneScreen(step, false);
  work(`Menandai "${step.label || acts()[step.action][0]}" di Chrome…`, () => invoke('show_step', { step }), true);
}

/** Pastikan video yang dipakai langkah-langkah ini adalah yang dicentang, atau yang sedang dibuka bila tidak ada centang. */
async function aim(list) {
  if (!/\{\{(?!fanspage)/.test(JSON.stringify(list)) && (!onPhone() || list.length === 1)) return;
  if (picked.size && !picked.has(data.draft.video)) {
    if (picked.size > 1) throw 'Jalankan hanya mencoba satu video. Sisakan satu centang, atau pakai Posting sekarang untuk semuanya.';
    await selectVideo([...picked][0]);
  }
  if (!onPhone() && !videos.some((v) => v.path === data.draft.video)) throw 'Pilih video dulu di tab Konten.';
}
function run(from, only) {
  if (busy) return;
  jobTask = data.task;
  if (only) delete results[steps()[from].id];
  else for (const step of steps().slice(from)) delete results[step.id];
  drawSteps();
  running = true;
  work('Berjalan…', async () => {
    await aim(only ? [steps()[from]] : steps().slice(from));
    if (data.draft.video) notice(`Berjalan dengan ${fileName(data.draft.video)}…`);
    if (drafts[sheetKey(data.draft.video)]) await saveDrafts();
    if (drafts[sheetKey(data.draft.video)]) throw `Isi video ini belum tersimpan ke Excel. ${draftError}`;
    return doneText(await invoke('run', { from, only }));
  }, true);
}

const doneText = (text) => (data.hidden && !onPhone() && !text.endsWith('terposting.') ? `${text} Klik Buka Chrome untuk melihatnya.` : text);
await listen('step', ({ payload }) => {
  results[payload.id] = payload;
  countdown = null;
  if (payload.state === 'run') jobStep = payload;
  showJobs();
  drawSteps();
  if (payload.state === 'fail' && steps().some((s) => s.id === payload.id)) select(payload.id);
  const line = $('steps').querySelector(`[data-id="${CSS.escape(payload.id)}"]`);
  // Isi grup yang ditutup diwakili kepala grupnya.
  (line?.hidden ? $('steps').querySelector(`[data-id="${CSS.escape(steps().find((s) => s.id === payload.id).group)}"]`) : line)?.scrollIntoView({ block: 'nearest' });
});
/** Ulangi mulai putaran baru: tanda selesai dari putaran sebelumnya dihapus. */
await listen('round', ({ payload }) => {
  for (const id of payload.steps) delete results[id];
  results[payload.id] = payload;
  countdown = null;
  if (payload.state === 'run') {
    jobStep = payload;
    showJobs();
  }
  drawSteps();
});
await listen('left', ({ payload }) => {
  const first = countdown?.id !== payload.id;
  countdown = payload;
  const text = $('steps').querySelector(`[data-id="${CSS.escape(payload.id)}"] .left`);
  // Barisnya tidak digambar ulang tiap detik, supaya klik dan tooltip di sana tidak terputus.
  if (text) text.textContent = clockLeft(payload.seconds);
  else if (first) drawSteps();
});
/** Tutup tugas yang dimulai sebelum jendela ini dibuka. */
async function finish(job) {
  if (!attached) return;
  attached = false;
  // Hasil posting tampil di bilah atas.
  if (!job.title) notice(job.state === 'ok' ? doneText(job.text) : job.text, job.state);
  await settle();
}
await listen('begin', ({ payload }) => {
  follow(payload.task);
  startJob(payload);
  if (busy) return;
  results = {};
  drawSteps();
  attach(payload);
});
await listen('postings', ({ payload }) => {
  noteEnded(data.postings, payload);
  data.postings = payload;
  showPosts();
  showJobs();
});
await listen('reports', ({ payload }) => {
  data.reports = payload;
  mergeEnded();
  showJobs();
});
await listen('paused', ({ payload }) => {
  if (!job) return;
  paused = payload ? 'on' : '';
  notice(payload ? `Di-pause. Atur ${onPhone(job.account) ? 'layar HP' : 'halamannya di Chrome'}, lalu klik Lanjutkan.` : 'Berjalan…');
  showJobs();
  drawScreen();
});
await listen('done', ({ payload }) => finish(payload));
$('run').onclick = () => run(0, false);
$('stop').onclick = askStop;
$('pause').onclick = togglePause;

// ---------- Log ----------
const LOGMARK = { ...MARK, start: 'play', end: 'stop' };
const clock = (time, options) => new Date(time).toLocaleString('id-ID', options);
const full = { day: 'numeric', month: 'short', year: 'numeric', hour: '2-digit', minute: '2-digit', second: '2-digit' };
let entries = await invoke('read_log');

function logRow(entry) {
  const start = entry.kind === 'start';
  const title = entry.step || (start ? 'Mulai' : entry.kind === 'fail' ? 'Gagal' : '');
  const line = el('p', { className: 'line' }, el('strong', { textContent: title }), title ? ' ' : '', el('span', { className: 'text', textContent: entry.text }));
  // Baris yang terpotong bisa dibaca utuh di tooltip.
  hint(line, title || entry.text, [title && entry.text, start && `${clock(entry.time, full)}. ${entry.detail.replace('\n', '. ')}`].filter(Boolean).join('. '));
  const body = el('div', {}, line);
  if (!start && entry.detail) body.append(el('p', { className: 'more', textContent: entry.detail }));
  if (entry.shot) {
    const button = hint(el('button', { type: 'button', onclick: async () => {
      try {
        button.replaceWith(el('img', { src: await invoke('read_shot', { name: entry.shot }), alt: 'Layar saat langkah gagal' }));
      } catch (error) {
        notice(String(error), 'fail');
      }
    } }, icon('image'), 'Lihat gambar layar'), 'Lihat gambar layar', 'Tampilan Chrome atau HP tepat saat langkah ini gagal.');
    body.append(button);
  }
  return el('li', { className: `on-${entry.kind}` }, el('time', { textContent: clock(entry.time, { hour: '2-digit', minute: '2-digit', second: '2-digit' }) }), icon(LOGMARK[entry.kind] || 'minus'), body,
    el('span', { className: 'took', textContent: start ? '' : `${entry.seconds.toFixed(1)} dtk` }));
}
const logged = () => entries.filter((e) => e.task === logTask);
function drawLog() {
  const list = logged();
  $('logOf').textContent = `Log ${data.tasks.find((t) => t.id === logTask)?.name ?? 'tugas yang sudah dihapus'}`;
  $('log').replaceChildren(...list.map(logRow));
  if (!list.length) $('log').append(el('li', { className: 'empty', textContent: 'Belum ada catatan untuk tugas ini. Jalankan tugasnya atau coba satu langkah.' }));
  $('log').scrollTop = $('log').scrollHeight;
}
const logOpen = () => $('work').classList.contains('logs');
/** Ganti tugas yang lognya ditampilkan. */
function logFor(id) {
  if (id === logTask) return;
  logTask = id;
  if ($('work').classList.contains('logs')) drawLog();
}
function showLog(on, of = running && !looking ? jobTask : data.task) {
  logTask = of;
  $('work').classList.toggle('logs', on);
  // Selama log tampil, tombolnya menjadi jalan kembali.
  setIcon($('logs'), on ? 'arrow-left' : 'scroll');
  $('logs').lastChild.textContent = on ? 'Kembali' : 'Log';
  hint($('logs'), on ? 'Kembali' : 'Log', on ? 'Tutup log dan kembali ke daftar langkah.' : 'Tampilkan catatan lengkap tiap langkah yang sudah dijalankan, termasuk galatnya.');
  if (on) drawLog();
  else $('log').replaceChildren();
}
$('logs').onclick = () => showLog(!logOpen());
await listen('log', ({ payload }) => {
  entries.push(payload);
  if (entries.length > 1000) entries.shift();
  if (!logOpen() || payload.task !== logTask) return;
  const list = $('log');
  // Tidak menggulir sendiri bila catatan lama sedang dibaca.
  const atEnd = list.scrollHeight - list.scrollTop - list.clientHeight < 60;
  list.querySelector('.empty')?.remove();
  list.append(logRow(payload));
  if (atEnd) list.scrollTop = list.scrollHeight;
});
$('copyLog').onclick = async () => {
  const text = logged().map((e) => [`[${clock(e.time, full)}] ${e.kind.toUpperCase()} ${e.step}`.trim(), e.text, e.detail, e.kind === 'start' ? '' : `Lama: ${e.seconds.toFixed(1)} detik`].filter(Boolean).join('\n')).join('\n\n');
  try {
    await navigator.clipboard.writeText(text);
    notice('Log disalin.', 'ok');
  } catch {
    notice('Log tidak bisa disalin.', 'fail');
  }
};
$('clearLog').onclick = (event) => {
  event.stopPropagation();
  const box = $('clearLog').getBoundingClientRect();
  menu(box.right - 200, box.bottom + 4, [['Ya, kosongkan log ini', async () => {
    const task = logTask;
    await invoke('clear_log', { task });
    entries = entries.filter((e) => e.task !== task);
    drawLog();
  }, false, 'trash'], ['Batal', () => {}, false, 'x-circle']]);
};

// ---------- Ringkas dan tray ----------
function showCompact(on) {
  document.body.classList.toggle('compact', on);
  setIcon($('compact'), on ? 'arrows-out-simple' : 'arrows-in-simple');
  followScreen();
  $('compact').lastElementChild.textContent = on ? 'Perluas' : 'Ringkas';
  hint($('compact'), on ? 'Perluas' : 'Ringkas', on ? 'Tampilkan lagi galeri dan isi posting.' : 'Hanya tampilkan daftar tugas di jendela kecil yang selalu di atas, supaya mudah memilih elemen di Chrome.');
}
$('compact').onclick = () => compact(!document.body.classList.contains('compact'));
async function compact(on) {
  stopFilm();
  try {
    await invoke('compact', { on });
    showCompact(on);
  } catch (error) {
    notice(String(error), 'fail');
  }
}

/** Jendela dihancurkan di tray, jadi yang belum tersimpan di data dititipkan di sini. */
const PARKED = 'sebelum-tray';
$('tray').onclick = async () => {
  try {
    await flush();
    const state = { selected, results, options, clipboard, running, log: logOpen(), tab, picked: [...picked], notice: [$('notice').firstElementChild.textContent, $('notice').className.replace('notice', '').trim()], postings: data.postings.map(({ id, status }) => ({ id, status })), ended, history: [...history] };
    localStorage.setItem(PARKED, JSON.stringify(state));
    await invoke('to_tray');
  } catch (error) {
    localStorage.removeItem(PARKED);
    notice(String(error), 'fail');
  }
};

data = await invoke('load');
{
  const { job, compact } = await invoke('session');
  showCompact(compact);
  showLog(false);
  const parked = JSON.parse(localStorage.getItem(PARKED) || 'null');
  localStorage.removeItem(PARKED);
  if (parked) {
    ({ selected, results, options, clipboard } = parked);
    for (const [id, past] of parked.history) history.set(id, past);
    ended = parked.ended ?? [];
    noteEnded(parked.postings ?? [], data.postings);
    mergeEnded();
    notice(...parked.notice);
    showLog(parked.log);
    parked.picked.forEach((path) => picked.add(path));
    showPicked();
    showTab(parked.tab || 'content');
  }
  if (job.running || parked?.running) Object.assign(results, job.results);
  if (job.running) {
    attach(job);
  } else if (parked?.running && !job.title) notice(job.state === 'ok' ? doneText(job.text) : job.text, job.state);
}
render();
showPosts();
showJobs();
await listen('wanted', openWanted);
await openWanted();
await listen('arrived', openArrived);
await openArrived();
showSample();
refresh();
if (attached) {
  // Tugas bisa selesai tepat di antara pembacaan pertama dan pemasangan tanda di atas.
  const { job } = await invoke('session');
  if (!job.running) await finish(job);
}
setInterval(refresh, 4000);
// Lewat tengah malam, saringan Hari ini dan Besok ikut berganti.
let date = new Date().toDateString();
setInterval(() => {
  const now = new Date().toDateString();
  if (now === date) return;
  date = now;
  showPosts();
}, 4000);
await loadVideos();
sync();
if (Object.keys(drafts).length) saveDrafts();
