/** Posting status of a product. Panel Posting sends its own list; older results come from FB Autofill. */
const key = (path) => path.replaceAll("/", "\\").toLowerCase();
const usable = (item) => item.videos.filter((video) => !video.missing);
const ofVideo = (video) => embed.posts[key(video.path)] || [];

function postsOf(item) {
  return [
    ...item.videos.flatMap((video) => ofVideo(video).map((post) => ({ ...post, file: video.name }))),
    ...item.posts
      .filter((post) => post.status === "terbit")
      .map((post) => ({ name: post.name, status: "posted", label: "Terposting", time: post.at, file: post.file })),
  ];
}
export function matchesPosting(item, filter) {
  if (!filter) return true;
  const posts = postsOf(item);
  if (filter === "new")
    return Boolean(item.caption) && usable(item).some((video) => !posts.some((post) => post.file === video.name));
  return posts.some((post) => post.status === filter);
}

function element(parent, tag, className, text) {
  const child = document.createElement(tag);
  if (className) child.className = className;
  if (text !== undefined) child.textContent = text;
  parent.append(child);
  return child;
}
export function postCell(tr, item) {
  const td = element(tr, "td", "posting");
  const posts = postsOf(item);
  if (!posts.length) {
    td.textContent = "—";
    return;
  }
  const list = element(td, "div", "post-list");
  for (const post of posts) {
    const box = element(list, "div", "post-item " + post.status);
    box.title = post.file;
    element(box, "strong", "", post.name);
    element(box, "span", "", post.label);
    if (item.videos.length > 1) element(box, "small", "", post.file);
    if (post.time) element(box, "small", "", post.time);
  }
}
