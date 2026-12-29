// One example image per listing: other variants are edits of it and reuse its video prompt.
const fs = require("node:fs"),
  path = require("node:path"),
  assert = require("node:assert/strict"),
  sharp = require("sharp");
const scratch = fs.mkdtempSync(path.join(require("node:os").tmpdir(), "rupa-variants-"));
process.env.RUPA_DATA = scratch;
process.env.RUPA_PORT = "3293";
process.env.RUPA_VIDEOS = path.join(scratch, "videos");
const asked = [];
let slow = 0;
const bridge = async (prompt, photos, picture) => {
  if (!prompt) return true;
  asked.push({ prompt, picture, photos: photos.map((p) => path.basename(p)) });
  if (slow) await new Promise((r) => setTimeout(r, slow));
  return picture ? fs.readFileSync(photos[0]) : "Prompt " + asked.length;
};
Object.assign(bridge, { models: async () => [], reset() {}, readQuota: async () => ({ plan: "plus", checked: Date.now(), windows: [] }) });
require.cache[require.resolve("../bridge")] = { exports: bridge };
require("../server");
const url = "http://127.0.0.1:3293";
const post = (path, body, headers) => fetch(url + path, { method: "POST", headers: { "X-Rupa": "1", ...headers }, body });
const finished = async (id) => {
  for (let i = 0; i < 200; i++) {
    const job = await (await fetch(url + "/api/job/" + id)).json();
    if (!job.busy) return job;
    await new Promise((r) => setTimeout(r, 50));
  }
  throw Error("Job did not finish");
};
(async () => {
  const photo = (background) => sharp({ create: { width: 300, height: 400, channels: 3, background } }).png().toBuffer();
  const [black, blue] = [await photo("#111111"), await photo("#2244aa")];
  const ids = [];
  for (const image of [black, blue]) {
    const id = require("node:crypto").randomUUID();
    const form = new FormData();
    form.append("id", id);
    form.append("title", "Legging");
    form.append("photos", new Blob([image], { type: "image/png" }), "a.png");
    const reply = await post("/api/shopee/import", form, { "X-Rupa-Shopee": "1", Origin: "chrome-extension://" + "a".repeat(32) });
    assert.ok(reply.ok, await reply.clone().text());
    ids.push(id);
  }
  const start = async (extra) => {
    const form = new FormData();
    const fields = { shot: "thigh", headroom: "12", motion: "combined", category: "auto", duration: "10", ratio: "9:16", count: "1", auto: "true", productTitle: "Legging", shopeeId: ids[0], ...extra };
    for (const [k, v] of Object.entries(fields)) form.append(k, v);
    form.append("face", new Blob([black]), "f.png");
    form.append("product", new Blob([black]), "p.png");
    const reply = await post("/api/new", form);
    assert.ok(reply.ok, await reply.clone().text());
    return finished((await reply.json()).id);
  };
  const variant = async (parent, duration) => {
    const form = new FormData();
    for (const [k, v] of Object.entries({ type: "variant", count: "1", auto: "true", shopeeId: ids[1], duration })) form.append(k, v);
    form.append("editReference", new Blob([blue]), "b.png");
    const reply = await post(`/api/edit/${parent.id}/0`, form);
    assert.ok(reply.ok, await reply.clone().text());
    return finished((await reply.json()).id);
  };
  const texts = () => asked.filter((a) => !a.picture);

  const first = await start({ variants: "true" });
  assert.equal(first.error, "");
  assert.match(texts()[0].prompt, /reused unchanged for other color/);
  const second = await variant(first, "10");
  assert.equal(second.error, "");
  assert.equal(texts().length, 1, "the video prompt is written once");
  assert.equal(second.items[0].prompt, first.items[0].prompt);
  assert.deepEqual([second.shopeeId, second.ratio, second.duration, second.items.length], [ids[1], "9:16", 10, 1]);
  const edit = asked.at(-1);
  assert.deepEqual(edit.photos, ["original.png", "edit-reference.png"]);
  assert.match(edit.prompt, /Replace only the featured product[\s\S]*Preserve the original pose/);
  assert.equal(fs.readFileSync(path.join(scratch, second.id, "flow-0.txt"), "utf8"), first.items[0].prompt);

  // Another duration needs timings of its own, and an ordinary prompt may name the color.
  await variant(first, "12");
  assert.equal(texts().length, 2);
  const plain = await start({});
  assert.doesNotMatch(texts().at(-1).prompt, /reused unchanged/);
  await variant(plain, "10");
  assert.equal(texts().length, 4);

  // The new image belongs to the variant, not to the example.
  const products = await (await fetch(url + "/api/shopee/products")).json();
  const results = (id) => products.find((p) => p.id === id).results.join();
  assert.ok(results(ids[1]).includes(second.id) && !results(ids[0]).includes(second.id));

  // The button in Studio: every other variant without an image, from the one on screen.
  const more = [];
  for (const [title, color] of [["Rok", "#aa2222"], ["Rok", "#22aa22"], ["Rok", "#2222aa"], ["Rok lain", "#aaaaaa"]]) {
    const id = require("node:crypto").randomUUID();
    const form = new FormData();
    form.append("id", id);
    form.append("title", title);
    form.append("photos", new Blob([await photo(color)], { type: "image/png" }), "a.png");
    assert.ok((await post("/api/shopee/import", form, { Origin: "chrome-extension://" + "a".repeat(32) })).ok);
    more.push(id);
  }
  const lone = await start({ variants: "auto", shopeeId: more[3] });
  assert.equal(lone.variants, false, "no other variant, so the prompt may name the color");
  const rok = await start({ variants: "auto", shopeeId: more[0] });
  assert.deepEqual([rok.variants, rok.siblings.length], [true, 2]);
  const browser = await require("playwright-core").chromium.launch({ channel: "chrome" });
  try {
    const page = await browser.newPage({ viewport: { width: 1280, height: 860 } });
    page.setDefaultTimeout(12000);
    page.on("pageerror", (e) => { console.error(e); process.exitCode = 1; });
    await page.goto(url);
    const open = (id) => page.evaluate((next) => { id = next; idx = 0; job = null; return refresh(true); }, id);
    await open(lone.id);
    assert.equal(await page.isVisible("#makeVariants"), false);
    await open(rok.id);
    assert.equal((await page.innerText("#makeVariants")).trim(), "Buat juga untuk 2 variasi lain");
    if (process.env.SHOT) await page.screenshot({ path: process.env.SHOT });
    const before = asked.length;
    slow = 3500;
    await page.click("#makeVariants");
    await page.locator("#stage", { hasText: "Membuat variasi 1 dari 2" }).waitFor();
    await page.locator("#stage", { hasText: "Membuat variasi 2 dari 2" }).waitFor();
    await page.waitForFunction(() => !state.active && job && !job.busy && job.items.length === 1);
    slow = 0;
    const made = asked.slice(before);
    assert.deepEqual([made.length, made.every((a) => a.picture)], [2, true], "two images and no new prompt");
    const last = await page.evaluate(() => job);
    assert.deepEqual([last.shopeeId, last.items[0].prompt, last.siblings.length], [more[2], rok.items[0].prompt, 0]);
    // Making one again keeps the shared prompt.
    await page.click("#redo");
    await page.click("#redoApprove");
    await page.waitForFunction((old) => !state.active && job && job.id !== old && !job.busy && job.items.length, last.id);
    assert.equal(await page.evaluate(() => job.items[0].prompt), rok.items[0].prompt);
    assert.equal(asked.length, before + 3);
    assert.equal((await post(`/api/variants/${rok.id}/0`)).status, 400);

    // An older image, whose prompt may name the color: the variants share a neutral one. Cancelling stops the rest.
    const old = [];
    for (const color of ["#101010", "#202020", "#303030", "#404040"]) {
      const id = require("node:crypto").randomUUID();
      const form = new FormData();
      form.append("id", id);
      form.append("title", "Tas");
      form.append("photos", new Blob([await photo(color)], { type: "image/png" }), "a.png");
      await post("/api/shopee/import", form, { Origin: "chrome-extension://" + "a".repeat(32) });
      old.push(id);
    }
    const tas = await start({ shopeeId: old[0] });
    const count = () => fetch(url + "/api/job/" + tas.id).then((r) => r.json()).then((j) => j.siblings.length);
    slow = 600;
    const one = (await (await post(`/api/variants/${tas.id}/0`)).json()).id;
    assert.equal((await post(`/api/variants/${tas.id}/0`)).status, 409);
    await finished(one);
    await new Promise((r) => setTimeout(r, 200));
    const running = (await (await fetch(url + "/api/status")).json()).active;
    assert.ok(running && running !== one);
    await post(`/api/${running}/cancel/0`);
    await finished(running);
    await new Promise((r) => setTimeout(r, 300));
    slow = 0;
    assert.equal((await (await fetch(url + "/api/status")).json()).active, undefined);
    assert.ok(await count() >= 1, "the rest waits for another click");
    const from = texts().length;
    const again = (await (await post(`/api/variants/${tas.id}/0`)).json()).id;
    while ((await (await fetch(url + "/api/status")).json()).active) await new Promise((r) => setTimeout(r, 50));
    assert.equal(await count(), 0);
    assert.equal(texts().length, from + 1);
    assert.match(texts().at(-1).prompt, /reused unchanged/);
    assert.equal((await finished(tas.id)).items[0].prompt, tas.items[0].prompt, "the first image keeps its own prompt");
    assert.ok(again);
  } finally {
    await browser.close();
  }
  console.log("PASS button in Studio, one prompt for all, redo, cancel");
  console.log("PASS one example, same video prompt once, results per variant");
  process.exit();
})().catch((error) => {
  console.error(error);
  process.exit(1);
});
