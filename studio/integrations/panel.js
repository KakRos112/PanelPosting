// Settings sent from the Studio page to Panel Posting. The panel collects them
// from here, so they can be sent while the panel is closed.
const express = require("express"),
  fs = require("node:fs"),
  path = require("node:path");
const idPattern = /^[a-f0-9-]{36}$/;
const photos = ["face", "ref", "location"];

module.exports = ({ root, upload, readSettings, readPhotos }) => {
  const router = express.Router();
  const folder = path.join(root, "panel-presets");
  // `live` presets are the form as it is right now, asked for by the panel. They
  // are read by id and never show up in the list of presets waiting to be collected.
  const waiting = (live = false) => {
    if (!fs.existsSync(folder)) return [];
    return fs.readdirSync(folder).filter((id) => idPattern.test(id)).flatMap((id) => {
      try {
        return [JSON.parse(fs.readFileSync(path.join(folder, id, "preset.json")))];
      } catch {
        return [];
      }
    }).filter((preset) => !!preset.live === live).sort((a, b) => a.time - b.time);
  };
  router.post("/presets", upload, async (req, res) => {
    const name = String(req.body.name || "").trim().slice(0, 60);
    if (!name) return res.status(400).send("Isi nama setelannya.");
    const settings = readSettings(req.body, req.files);
    if (settings.error) return res.status(400).send(settings.error);
    const images = await readPhotos(Object.fromEntries(
      Object.entries(req.files).filter(([key]) => photos.includes(key)),
    ));
    const preset = {
      ...settings.value,
      id: crypto.randomUUID(),
      time: Date.now(),
      name,
      ratio: "9:16",
      ...(req.body.live === "true" && { live: true }),
    };
    // Only the newest form matters; an older one was never collected.
    if (preset.live)
      for (const old of waiting(true)) fs.rmSync(path.join(folder, old.id), { recursive: true, force: true });
    const target = path.join(folder, preset.id);
    fs.mkdirSync(target, { recursive: true });
    for (const [file, data] of images) fs.writeFileSync(path.join(target, file), data);
    // Written last, so the panel never sees a preset without its photos.
    fs.writeFileSync(path.join(target, "tmp"), JSON.stringify(preset));
    fs.renameSync(path.join(target, "tmp"), path.join(target, "preset.json"));
    res.json({ id: preset.id });
  });
  router.get("/presets", (req, res) => res.set("Cache-Control", "no-store").json(waiting()));
  router.get("/presets/:id", (req, res) => {
    const found = [...waiting(), ...waiting(true)].find((preset) => preset.id === req.params.id);
    if (!found) return res.sendStatus(404);
    res.set("Cache-Control", "no-store").json(found);
  });
  router.get("/presets/:id/:photo", (req, res) => {
    const { id, photo } = req.params;
    if (!idPattern.test(id) || !photos.includes(photo)) return res.sendStatus(404);
    res.sendFile(path.join(folder, id, photo + ".png"), (e) => e && !res.headersSent && res.sendStatus(404));
  });
  router.post("/presets/:id/taken", (req, res) => {
    if (!idPattern.test(req.params.id)) return res.sendStatus(404);
    fs.rmSync(path.join(folder, req.params.id), { recursive: true, force: true });
    res.json({ id: req.params.id });
  });
  return router;
};
