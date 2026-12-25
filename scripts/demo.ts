// Makes the library of the demo out of a backup with series in it, such as one that `vendetta-cli REPOSITORY TRACKER demo FILE` writes:
//
//     bun scripts/demo.ts FILE.vendetta...
//
// Several are put together. What was read, and when, is invented here, and the same each time.

import { gunzipSync, gzipSync } from "node:zlib";

const DAY = 86400;
/** Scores go up to this, in these steps. */
const SCORES: Record<string, [most: number, step: number]> = {
  "co.anilist": [10, 0.5], "app.kitsu": [10, 0.5], "com.mangaupdates": [10, 0.5], "dev.comick": [10, 1], "io.hikka": [10, 1], "org.mangabaka": [100, 5], "tv.bangumi": [10, 1],
};
/** The one that opens first comes first. */
const ORDER = ["co.anilist", "org.mangabaka", "app.kitsu", "com.mangaupdates", "dev.comick", "io.hikka", "tv.bangumi"];
const STATUSES = ["reading", "reading", "completed", "reading", "planned", "reading", "completed", "onHold", "reading", "planned", "completed", "reading", "dropped", "reading", "rereading"];
/** The others have no list for it. */
const REREADS = ["co.anilist", "app.kitsu", "org.mangabaka"];
/** How many chapters are left to read. */
const LEFT = [1, 0, 3, 12, 2, 0, 27, 5];

const files = process.argv.slice(2).map((f) => JSON.parse(gunzipSync(require("fs").readFileSync(f)).toString()));
if (!files.length) throw new Error("which backups?");

// The same numbers each time.
let state = 7;
const random = () => ((state = (state * 48271) % 2147483647) / 2147483647);
const pick = (from: number, to: number) => from + Math.floor(random() * (to - from + 1));

/** Midnight, so that hours of the day stay what they are when the app moves everything on by whole days. */
const made = Math.floor(Math.max(...files.map((f) => f.made_at)) / DAY) * DAY + DAY - 60;
const iso = (seconds: number) => new Date(seconds * 1000).toISOString().replace(/\.\d+Z$/, "Z");

const all = files.flatMap((f) => f.library);
const history: any[] = [], times: any[] = [], bookmarks: any[] = [], library: any[] = [];
for (const tracker of ORDER) {
  const rows = all.filter((r) => r.tracker === tracker);
  const [most, step] = SCORES[tracker]!;
  let recent = 0;
  rows.forEach((row, i) => {
    const { item } = row.entry;
    const wanted = STATUSES[i % STATUSES.length]!;
    const status = wanted === "rereading" && !REREADS.includes(tracker) ? "reading" : wanted;
    // Some trackers don't say how many there are while a series is still coming out.
    const latest = Math.floor(Number(item.chapter)) || pick(60, 160);
    item.chapter = Number(item.chapter) > 0 ? item.chapter : String(latest);
    item.by = [];
    const chapter = status === "planned" ? null : status === "completed" ? latest : status === "reading" ? Math.max(1, latest - LEFT[i % LEFT.length]!) : Math.max(1, Math.floor(latest * (0.2 + random() * 0.6)));
    const read = status === "reading" ? made - recent++ * DAY - pick(3, 9) * 1800 : made - pick(15, 200) * DAY - pick(0, 40000);
    const score = status === "planned" || random() < 0.2 ? null : Math.round((most * (status === "dropped" ? 0.4 : 0.7 + random() * 0.3)) / step) * step;
    row.entry.tracking = { status, chapter: chapter === null ? null : String(chapter), volume: null, score };
    row.entry.readAt = chapter === null ? null : iso(read);
    row.entry.updatedAt = iso(read);
    row.entry.addedAt = iso(read - pick(20, 400) * DAY);
    Object.assign(row, { waits: false, base: null });
    library.push(row);
    if (chapter === null || status === "onHold" || status === "dropped") return;

    // A few chapters an evening, further and further back.
    let evening = read;
    for (let number = chapter, first = true; number > Math.max(0, chapter - (status === "reading" ? 14 : 5)); first = false) {
      const hour = Math.floor(evening / 3600);
      const count = Math.min(pick(1, 4), number);
      let seconds = 0;
      for (let n = 0; n < count; n++, number--) {
        const took = pick(150, 420);
        seconds += took;
        const at = evening - n * took;
        const pages = pick(17, 24);
        history.push({ tracker, item, reading: { chapter: `c${number}`, name: `Chapter ${number}`, page: pages - 1, offset: 0, pages, finished: true, read_at: at }, seconds: took, first_read_at: at });
      }
      times.push({ tracker, series: item.id, hour, seconds, chapters: count });
      // The next chapter was only begun.
      if (first && status === "reading" && i % 4 === 0 && chapter < latest) {
        history.push({ tracker, item, reading: { chapter: `c${chapter + 1}`, name: `Chapter ${chapter + 1}`, page: 3, offset: 0, pages: 20, finished: false, read_at: evening + 60 }, seconds: 40, first_read_at: evening + 60 });
      }
      evening -= pick(1, 6) * DAY + pick(-3, 3) * 1800;
    }
    if (i % 5 === 0) bookmarks.push({ tracker, bookmark: { item, chapter: `c${chapter}`, name: `Chapter ${chapter}`, added_at: read } });
  });
}

const base = files[0];
const trackers = files.flatMap((f) => f.trackers).filter((t, i, all) => !t.repository && all.findIndex((o) => o.id === t.id) === i);
const place = (id: string) => { const at = ORDER.findIndex((o) => id.startsWith(o)); return at < 0 ? ORDER.length : at; };
const backup = {
  ...Object.fromEntries(Object.entries(base).map(([key, value]) => [key, Array.isArray(value) ? [] : value])),
  made_at: made, library, history, times, bookmarks,
  trackers: trackers.sort((a, b) => place(a.id) - place(b.id) || a.id.length - b.id.length),
  categories: files.flatMap((f) => f.categories),
};
const to = `${import.meta.dir}/../core/crates/vendetta-core/demo.vendetta`;
await Bun.write(to, gzipSync(JSON.stringify(backup), { level: 9 }));
console.log(`${library.length} series, ${history.length} chapters read, ${Bun.file(to).size >> 10} KB`);
