const linkPattern =
  /^https:\/\/(?:[a-z0-9-]+\.)*(?:shopee\.(?:co\.id|com\.my|sg|com)|shope\.ee)\//i;

function validAffiliate(link, tag) {
  return (
    typeof link === "string" &&
    link.length <= 2048 &&
    (!link || (linkPattern.test(link) && URL.canParse(link))) &&
    typeof tag === "string" &&
    /^[A-Za-z0-9]{0,50}$/.test(tag)
  );
}

function createArchive(db) {
  const columns = db
    .prepare("PRAGMA table_info(imports)")
    .all()
    .map((c) => c.name);
  for (const name of ["affiliate", "tag", "caption", "label", "color"]) {
    if (!columns.includes(name))
      db.exec(
        "ALTER TABLE imports ADD COLUMN " + name + " TEXT NOT NULL DEFAULT ''",
      );
  }
  if (!columns.includes("revision"))
    db.exec(
      "ALTER TABLE imports ADD COLUMN revision INTEGER NOT NULL DEFAULT 0",
    );
  // `about` marks a date worked out afterwards, for products from before this column existed.
  for (const name of ["created", "about"]) {
    if (!columns.includes(name))
      db.exec("ALTER TABLE imports ADD COLUMN " + name + " INTEGER NOT NULL DEFAULT 0");
  }
  // AUTOINCREMENT never reuses seq, so a code always means the same product.
  const fields =
    "id,title,count,affiliate,tag,caption,label,color,revision,created,about,printf('P%03d',seq) AS code";
  const list = db.prepare(
    "SELECT " + fields + " FROM imports ORDER BY seq DESC",
  );
  const get = db.prepare("SELECT " + fields + " FROM imports WHERE id=?");
  const edit = db.prepare(
    "UPDATE imports SET affiliate=?,tag=?,caption=?,revision=revision+1 WHERE id=? AND revision=? RETURNING " +
      fields,
  );
  // Leaves the revision alone: a label must not make an open editor or caption job stale.
  const label = db.prepare(
    "UPDATE imports SET label=?,color=? WHERE id=? RETURNING " + fields,
  );
  const remove = db.prepare(
    "DELETE FROM imports WHERE id IN (SELECT value FROM json_each(?))",
  );
  /**
   * Gives products without a date the latest moment they can have been added: their own
   * first use, or that of any product added after them.
   */
  function fillDates(firstUse) {
    let latest = Date.now();
    const put = db.prepare("UPDATE imports SET created=?,about=1 WHERE id=?");
    for (const row of list.all()) {
      latest = Math.min(latest, row.created || firstUse.get(row.id) || latest);
      if (!row.created) put.run(latest, row.id);
    }
  }
  return {
    fillDates,
    all: () => list.all(),
    find: (id) => get.get(id),
    save: (id, row) =>
      edit.get(row.affiliate, row.tag, row.caption, id, row.revision),
    label: (id, text, color) => label.get(text, color, id),
    remove: (ids) => remove.run(JSON.stringify(ids)).changes,
  };
}
module.exports = { createArchive, validAffiliate };
