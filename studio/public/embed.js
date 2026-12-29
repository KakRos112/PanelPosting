/** Studio di dalam tab Panel Posting. Di browser biasa, file ini tidak mengubah apa pun. */
const embed = { inside: window.parent !== window, shown: true, posts: {}, send() {} };
if (embed.inside) {
  document.documentElement.classList.add("in-panel");
  embed.send = (message) => window.parent.postMessage({ from: "studio", ...message }, "*");
  // The panel says whether its Studio tab is open, so a hidden page stops
  // asking for updates and Codex may go to sleep.
  window.addEventListener("message", (event) => {
    if (event.source !== window.parent) return;
    if (event.data?.posts) {
      embed.posts = event.data.posts;
      document.dispatchEvent(new Event("panel-posts"));
    }
    if (typeof event.data?.studioShown !== "boolean") return;
    embed.shown = event.data.studioShown;
    if (embed.shown) document.dispatchEvent(new Event("studio-shown"));
  });
  // Pictures of this Studio open right here. Other pages belong in the normal browser.
  const show = (url) => {
    const { origin, href } = new URL(url, location.href);
    if (origin !== location.origin) return embed.send({ open: href });
    const picture = document.getElementById("largePhoto");
    picture.src = href;
    picture.alt = "Gambar ukuran penuh";
    document.getElementById("photoPreview").showModal();
  };
  document.addEventListener("click", (event) => {
    const link = event.target.closest?.('a[target="_blank"]');
    if (!link) return;
    event.preventDefault();
    show(link.href);
  }, true);
  window.open = (url) => {
    show(url);
    return null;
  };
  document.getElementById("openImageTab").title = "Perbesar gambar";
  document.getElementById("openImageTab").ariaLabel = "Perbesar gambar";
}
