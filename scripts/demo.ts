// Creates the demo library, core/crates/vendetta-core/demo.vendetta, from one or more backups:
//
//     bun scripts/demo.ts FILE.vendetta...
//
// `vendetta-cli REPOSITORY TRACKER demo FILE` writes such a backup. This script merges them and generates the reading history,
// with the same result in every run.

import { gunzipSync, gzipSync } from "node:zlib";

const DAY = 86400;
/** The highest score of each tracker, and the step between two scores. */
const SCORES: Record<string, [maximum: number, step: number]> = {
  "co.anilist": [10, 0.5], "app.kitsu": [10, 0.5], "com.mangaupdates": [10, 0.5], "dev.comick": [10, 1], "io.hikka": [10, 1], "org.mangabaka": [100, 5], "tv.bangumi": [10, 1],
};
/** The app opens the first tracker by default. */
const TRACKER_ORDER = ["co.anilist", "org.mangabaka", "app.kitsu", "com.mangaupdates", "dev.comick", "io.hikka", "tv.bangumi"];
const STATUSES = ["reading", "reading", "completed", "reading", "planned", "reading", "completed", "onHold", "reading", "planned", "completed", "reading", "dropped", "reading", "rereading"];
/** The other trackers have no status for rereading. */
const TRACKERS_WITH_REREADING = ["co.anilist", "app.kitsu", "org.mangabaka"];
/** The number of unread chapters of the series that are being read, in rotation. */
const UNREAD_CHAPTERS = [1, 0, 3, 12, 2, 0, 27, 5];

const files = process.argv.slice(2).map((f) => JSON.parse(gunzipSync(require("fs").readFileSync(f)).toString()));
if (!files.length) throw new Error("Usage: bun scripts/demo.ts FILE.vendetta...");

// A random number generator with a fixed seed, so that every run gives the same result.
let state = 7;
const random = () => ((state = (state * 48271) % 2147483647) / 2147483647);
const randomInteger = (from: number, to: number) => from + Math.floor(random() * (to - from + 1));

/** Shortly before midnight UTC. The app shifts all dates by whole days, so the time of day stays the same. */
const madeAt = Math.floor(Math.max(...files.map((f) => f.made_at)) / DAY) * DAY + DAY - 60;
const iso = (seconds: number) => new Date(seconds * 1000).toISOString().replace(/\.\d+Z$/, "Z");

const series = files.flatMap((f) => f.library);
const history: any[] = [], readingTimes: any[] = [], bookmarks: any[] = [], library: any[] = [];
for (const tracker of TRACKER_ORDER) {
  const rows = series.filter((r) => r.tracker === tracker);
  const [maximum, step] = SCORES[tracker]!;
  let recent = 0;
  rows.forEach((row, i) => {
    const { item } = row.entry;
    const preferredStatus = STATUSES[i % STATUSES.length]!;
    const status = preferredStatus === "rereading" && !TRACKERS_WITH_REREADING.includes(tracker) ? "reading" : preferredStatus;
    // Some trackers don't provide the number of chapters while a series is still being published.
    const latest = Math.floor(Number(item.chapter)) || randomInteger(60, 160);
    item.chapter = Number(item.chapter) > 0 ? item.chapter : String(latest);
    item.by = [];
    const chapter = status === "planned" ? null : status === "completed" ? latest : status === "reading" ? Math.max(1, latest - UNREAD_CHAPTERS[i % UNREAD_CHAPTERS.length]!) : Math.max(1, Math.floor(latest * (0.2 + random() * 0.6)));
    const readAt = status === "reading" ? madeAt - recent++ * DAY - randomInteger(3, 9) * 1800 : madeAt - randomInteger(15, 200) * DAY - randomInteger(0, 40000);
    const score = status === "planned" || random() < 0.2 ? null : Math.round((maximum * (status === "dropped" ? 0.4 : 0.7 + random() * 0.3)) / step) * step;
    row.entry.tracking = { status, chapter: chapter === null ? null : String(chapter), volume: null, score };
    row.entry.readAt = chapter === null ? null : iso(readAt);
    row.entry.updatedAt = iso(readAt);
    row.entry.addedAt = iso(readAt - randomInteger(20, 400) * DAY);
    Object.assign(row, { waits: false, base: null });
    library.push(row);
    if (chapter === null || status === "onHold" || status === "dropped") return;

    // Add a few chapters per evening, from the latest to earlier ones.
    let evening = readAt;
    for (let number = chapter, first = true; number > Math.max(0, chapter - (status === "reading" ? 14 : 5)); first = false) {
      const hour = Math.floor(evening / 3600);
      const count = Math.min(randomInteger(1, 4), number);
      let seconds = 0;
      for (let n = 0; n < count; n++, number--) {
        const duration = randomInteger(150, 420);
        seconds += duration;
        const at = evening - n * duration;
        const pages = randomInteger(17, 24);
        history.push({ tracker, item, reading: { chapter: `c${number}`, name: `Chapter ${number}`, page: pages - 1, offset: 0, pages, finished: true, read_at: at }, seconds: duration, first_read_at: at });
      }
      readingTimes.push({ tracker, series: item.id, hour, seconds, chapters: count });
      // For some series, the next chapter is partly read.
      if (first && status === "reading" && i % 4 === 0 && chapter < latest) {
        history.push({ tracker, item, reading: { chapter: `c${chapter + 1}`, name: `Chapter ${chapter + 1}`, page: 3, offset: 0, pages: 20, finished: false, read_at: evening + 60 }, seconds: 40, first_read_at: evening + 60 });
      }
      evening -= randomInteger(1, 6) * DAY + randomInteger(-3, 3) * 1800;
    }
    if (i % 5 === 0) bookmarks.push({ tracker, bookmark: { item, chapter: `c${chapter}`, name: `Chapter ${chapter}`, added_at: readAt } });
  });
}

const base = files[0];
const trackers = files.flatMap((f) => f.trackers).filter((t, i, list) => !t.repository && list.findIndex((o) => o.id === t.id) === i);
const trackerPosition = (id: string) => { const at = TRACKER_ORDER.findIndex((o) => id.startsWith(o)); return at < 0 ? TRACKER_ORDER.length : at; };
const backup = {
  ...Object.fromEntries(Object.entries(base).map(([key, value]) => [key, Array.isArray(value) ? [] : value])),
  made_at: madeAt, library, history, times: readingTimes, bookmarks,
  trackers: trackers.sort((a, b) => trackerPosition(a.id) - trackerPosition(b.id) || a.id.length - b.id.length),
  categories: files.flatMap((f) => f.categories),
};
const output = `${import.meta.dir}/../core/crates/vendetta-core/demo.vendetta`;
await Bun.write(output, gzipSync(JSON.stringify(backup), { level: 9 }));
console.log(`${library.length} series, ${history.length} chapters read, ${Bun.file(output).size >> 10} KB`);
