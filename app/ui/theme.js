// Dijalankan sebelum halaman digambar, supaya tidak berkedip. Tanpa pilihan, tema mengikuti Windows.
if (localStorage.getItem('tema')) document.documentElement.dataset.theme = localStorage.getItem('tema');
