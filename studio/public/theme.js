/** Tema Panel Posting. Dijalankan sebelum halaman digambar, supaya tidak berkedip. Di browser biasa tidak ada yang berubah. */
{
  const use = (theme) => {
    if (theme === "dark" || theme === "light") document.documentElement.dataset.panel = theme;
  };
  if (window.parent !== window) {
    use(new URLSearchParams(location.search).get("tema"));
    window.addEventListener("message", (event) => event.source === window.parent && use(event.data?.theme));
  }
}
