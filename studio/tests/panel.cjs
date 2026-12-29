// Settings sent by older Studio pages still reach the panel's list; the page itself no longer sends them.
const fs = require("node:fs"),
  path = require("node:path"),
  assert = require("node:assert/strict"),
  sharp = require("sharp"),
  { chromium } = require("playwright-core");
const scratch = fs.mkdtempSync(path.join(require("node:os").tmpdir(), "rupa-panel-"));
process.env.RUPA_DATA = scratch;
process.env.RUPA_PORT = "3291";
process.env.RUPA_VIDEOS = path.join(scratch, "videos");
const bridge = async (prompt) => {
  assert.ok(!prompt, "Codex must not be used");
  return true;
};
Object.assign(bridge, { models: async () => [], reset() {}, readQuota: async () => ({ plan: "plus", checked: Date.now(), windows: [] }) });
require.cache[require.resolve("../bridge")] = { exports: bridge };
require("../server");
const url = "http://127.0.0.1:3291";
const list = async () => (await fetch(url + "/api/panel/presets")).json();
(async () => {
  const browser = await chromium.launch({ channel: "chrome" });
  try {
    const page = await browser.newPage({ viewport: { width: 1280, height: 860 } });
    page.setDefaultTimeout(8000);
    const dialogs = [];
    page.on("dialog", (d) => (dialogs.push(d.message()), d.accept()));
    await page.goto(url);
    assert.equal(await page.locator("#sendPanel, #panelDialog").count(), 0);
    const photo = await sharp({ create: { width: 60, height: 80, channels: 3, background: "#884422" } }).png().toBuffer();
    const inputs = page.locator('#settings input[type="file"]');
    const image = { name: "a.png", mimeType: "image/png", buffer: photo };
    for (let i = 0; i < await inputs.count(); i++) await inputs.nth(i).setInputFiles(image);
    await page.fill("#productTitle", "Rok rahasia");
    await page.selectOption("#shot", "full");
    await page.click("#duration button:nth-child(4)");
    await page.click("#ratio button:nth-child(2)");
    await page.evaluate(async () => {
      const data = settingsData(false);
      data.append("name", " Balkon sore ");
      const reply = await fetch("/api/panel/presets", { method: "POST", headers: { "X-Rupa": "1" }, body: data });
      if (!reply.ok) throw Error(await reply.text());
    });
    const [sent, more] = await list();
    assert.ok(sent && !more);
    assert.deepEqual([sent.name, sent.ratio, sent.duration, sent.framing.shot, sent.ref, sent.location], ["Balkon sore", "9:16", 12, "full", true, true]);
    assert.ok(!JSON.stringify(sent).includes("rahasia"), "the product stays out");
    const files = fs.readdirSync(path.join(scratch, "panel-presets", sent.id)).sort();
    assert.deepEqual(files, ["face.png", "location.png", "preset.json", "ref.png"]);
    const face = await fetch(url + "/api/panel/presets/" + sent.id + "/face");
    assert.equal(face.headers.get("content-type"), "image/png");
    assert.equal((await fetch(url + "/api/panel/presets/" + sent.id + "/preset")).status, 404);
    const post = (headers) => fetch(url + "/api/panel/presets/" + sent.id + "/taken", { method: "POST", headers });
    assert.equal((await post({})).status, 403);
    assert.equal((await post({ "X-Rupa": "1" })).status, 200);
    assert.deepEqual(await list(), []);
    assert.equal((await (await fetch(url + "/api/status")).json()).history.length, 0, "no image was made");
    assert.deepEqual(dialogs, []);
    console.log("PASS older settings still reach the panel");
  } finally {
    await browser.close();
  }
})().then(() => process.exit(0)).catch((e) => {
  console.error(e);
  process.exit(1);
});
