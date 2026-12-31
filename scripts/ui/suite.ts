// Test suites: the same steps on every device, with the demo's series, never with an account.
import { mkdirSync, existsSync, readdirSync, readFileSync, rmSync, writeFileSync, copyFileSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";
import { type Device, DeviceError, type Item } from "./devices";

const root = join(import.meta.dir, "../..");
const languages = readdirSync(join(root, "texts")).filter((file) => file.endsWith(".toml"))
  .map((file) => Bun.TOML.parse(readFileSync(join(root, "texts", file), "utf8")) as Record<string, Record<string, unknown>>);
/** The text of a key in all languages, so that the device's language doesn't matter. */
function translations(key: string): Set<string> {
  const [section, name] = key.split(".") as [string, string];
  const found = languages.map((language) => language[section]?.[name]).filter((text) => typeof text === "string");
  if (!found.length) throw new Error(`texts/ has no ${key}`);
  return new Set(found);
}

type Problem = { screen: string; message: string };
type FindOptions = {
  /** Scrolls down until the text is there. */
  scrolls?: boolean;
  seconds?: number;
  /** iOS reads a row and its value as one text: "Layout, List". */
  hasValue?: boolean;
  /** Prefers the one that is highest on the screen. Rows can have a menu with the same name as the one of their page. */
  isHighest?: boolean;
};
type Result = { device: string; screens: string[]; problems: Problem[]; changed: string[]; seconds: number };

/** Follows the steps of a suite on one device, and keeps going after a problem where it can. */
class Tester {
  readonly problems: Problem[] = [];
  readonly screens: string[] = [];
  private size = { width: 0, height: 0 };
  /** iOS names a back button after the screen it returns to. */
  private readonly backNames = new Set(["common.back", "settings_screen.settings", "settings.settings", "tab_bar.library"].flatMap((key) => {
    try { return [...translations(key)]; } catch { return []; }
  }));
  private screen = "start";

  constructor(readonly device: Device, private readonly folder: string) {}
  private problem(message: string) {
    this.problems.push({ screen: this.screen, message });
    console.log(`  ${this.device.name}: ${this.screen}: ${message.split("\n")[0]}`);
  }

  async find(key: string, { scrolls = false, seconds = scrolls ? 60 : 15, hasValue = false, isHighest = false }: FindOptions = {}): Promise<Item> {
    const texts = translations(key), deadline = Date.now() + seconds * 1000;
    let previousTop: number | undefined, previousTexts = "", step = 0.3;
    while (true) {
      const all = await this.readStill();
      const items = all.filter((item) => texts.has(item.text) || (hasValue && [...texts].some((text) => item.text.startsWith(`${text}, `))) || (item.role === "switch" && [...texts].some((text) => item.text.startsWith(text))));
      // A field, its icon and a tab can have the same text. The tabs are at the bottom, or at the edge of a large screen, where the title of
      // the page can stand next to them.
      const rank = (item: Item) => (item.role === "button" ? 2 : ["text", "image", "icon", "heading"].includes(item.role) ? 0 : 1);
      const isTab = key.startsWith("tab_bar.");
      const item = items.sort((a, b) => rank(b) - rank(a) || (isTab ? b.top - a.top : isHighest ? a.top - b.top : 0))[0];
      if (item && scrolls && this.isCovered(item, all) && Date.now() < deadline) {
        await this.scroll(-0.15);
        continue;
      }
      // The lowest rows of a list can be behind the bar at the bottom, until the list was scrolled to its end.
      if (item && (!scrolls || item.bottom < this.lowestRow(all) || item.top === previousTop)) return item;
      previousTop = item?.top;
      if (Date.now() > deadline) throw new DeviceError(`${key} isn't on the screen (${[...texts][0]})`);
      // A swipe can carry the list past the text, so at its end the way leads back, in shorter steps so that it isn't passed again.
      const allTexts = all.map((item) => item.text + item.top).join();
      if (scrolls && allTexts === previousTexts) step = -Math.sign(step) * Math.max(Math.abs(step) / 2, 0.1);
      previousTexts = allTexts;
      if (scrolls) await this.scroll(step);
      else await Bun.sleep(400);
    }
  }
  /** Where rows end that can be tapped. A tap below a sheet closes it. */
  private lowestRow(all: Item[]): number {
    const { height } = this.size, top = Math.min(...all.filter((item) => item.text).map((item) => item.top));
    // The settings are a sheet in the middle of an iPad, with as much room below as above. iOS then lists nothing from behind it.
    const isInMiddle = this.device.platform === "ios" && top > height * 0.1 && top < height * 0.35;
    return Math.min(height * 0.88, isInMiddle ? height - top : height);
  }
  /** Whether a list scrolled so far that this row is behind the title or the search field above it. iOS still lists it then. */
  private isCovered(item: Item, all: Item[]): boolean {
    if (this.device.platform !== "ios") return false;
    const x = (item.left + item.right) / 2, y = (item.top + item.bottom) / 2;
    return all.some((other) => other !== item && ["searchfield", "heading"].includes(other.role) && other.left < x && other.right > x && other.top < y && other.bottom > y);
  }
  /** Reads the screen once nothing on it moves. Otherwise a tap lands where something was before. */
  private async readStill(): Promise<Item[]> {
    const places = (items: Item[]) => items.map((item) => `${item.text}${item.left},${item.top}`).join();
    let items = await this.device.read();
    for (let i = 0; i < 6; i++) {
      await Bun.sleep(250);
      const next = await this.device.read();
      if (places(next) === places(items)) return next;
      items = next;
    }
    return items;
  }
  /** Within the middle, because a sheet on a large screen only covers that. */
  private scroll(by = 0.3) { return this.device.swipe(this.size.width / 2, this.size.height * 0.65, this.size.width / 2, this.size.height * (0.65 - by)); }
  async tap(key: string, { isLong = false, ...options }: FindOptions & { isLong?: boolean } = {}) {
    const { left, right, top, bottom } = await this.find(key, options);
    await this.device.tap((left + right) / 2, (top + bottom) / 2, isLong);
  }
  async openTab(key: string) {
    await this.tap(key);
    await Bun.sleep(700);
    if (!(await this.find(key)).isSelected) this.problems.push({ screen: key, message: "The tab didn't open" });
  }
  /** Taps at fractions of the screen. */
  async tapAt(x: number, y: number) { await this.device.tap(this.size.width * x, this.size.height * y); }
  async swipe(fromX: number, fromY: number, toX: number, toY: number) {
    const { width, height } = this.size;
    await this.device.swipe(width * fromX, height * fromY, width * toX, height * toY);
  }

  /** Waits until the screen stands still, then checks and saves it. */
  async check(name: string, { minTexts = 3 } = {}) {
    this.screen = name;
    const describe = (items: Item[]) => items.map((item) => `${item.text}${item.left},${item.top}`).join();
    let items: Item[] = [];
    for (let i = 0, previous = ""; i < 12; i++) {
      items = await this.device.read();
      const current = describe(items);
      if (items.filter((item) => item.text).length >= minTexts && current === previous) break;
      previous = current;
      await Bun.sleep(500);
    }
    const crashes = await this.device.crashes();
    if (crashes) throw new DeviceError(`The app crashed:\n${crashes}`);
    // A simulator now and then gives a wrong answer for a moment.
    for (let tries = 1; !await this.device.isInFront(); tries++) {
      if (tries === 4) throw new DeviceError("The app isn't in front");
      await Bun.sleep(1000);
    }
    const texts = items.filter((item) => item.text);
    if (texts.length < minTexts) this.problem(`The screen is empty: ${texts.length} texts`);
    const { width } = this.size;
    for (const item of texts) {
      // Rows that scroll sideways continue beyond the edge. A text that fits the screen doesn't.
      if (item.role === "text" && item.left < -1 && item.right > width + 1) this.problem(`Wider than the screen: "${item.text.slice(0, 60)}"`);
      if (/\{\w*\}|\bundefined\b|\bnull\b|Optional\(/.test(item.text)) this.problem(`An unfinished text: "${item.text.slice(0, 80)}"`);
    }
    writeFileSync(join(this.folder, `${name}.png`), await this.device.screenshot());
    this.screens.push(name);
  }
  /** Leaves a sheet or a page. */
  async leave() {
    if (this.device.platform === "ios") {
      const items = await this.device.read();
      // A page inside a sheet has a back button in its corner, and can have a Done button too.
      // Done comes first, because the screen behind a sheet can have a Close button.
      const button = ["common.done", "common.cancel", "common.close"].flatMap((key) => {
        const names = translations(key);
        return items.filter((item) => names.has(item.text) && item.role === "button");
      })[0];
      const isInCorner = (item: Item) => button ? item.left < button.left && Math.abs(item.top + item.bottom - button.top - button.bottom) < 60
        : item.left < this.size.width * 0.35 && item.top < this.size.height * 0.35;
      const corner = items.find((item) => item.role === "button" && this.backNames.has(item.text) && isInCorner(item));
      if (corner) return void (await this.device.tap((corner.left + corner.right) / 2, (corner.top + corner.bottom) / 2), await Bun.sleep(700));
      if (button) await this.device.tap((button.left + button.right) / 2, (button.top + button.bottom) / 2);
      else await this.device.back();
    } else await this.device.back();
    await Bun.sleep(700);
  }
  /** Closes a menu without choosing anything. `entry` is one of its entries. */
  async closeMenu(entry: Item) {
    const isAtLeft = entry.left < this.size.width - entry.right;
    if (this.device.platform === "ios") await this.device.tap(isAtLeft ? (entry.right + this.size.width) / 2 : entry.left / 2, (entry.top + entry.bottom) / 2);
    else await this.device.back();
    await Bun.sleep(700);
  }
  /** Starts the app anew for a part of a suite. A problem ends only this part. */
  async part(name: string, work: () => Promise<void>) {
    await this.restart();
    this.screen = name;
    try {
      await work();
    } catch (error) {
      if (!(error instanceof DeviceError) || error.message.startsWith("The app")) throw error;
      this.problem(error.message);
    }
  }
  /** Opens a screen, checks it and leaves it. A problem ends only this step, and `reopen` returns to where the button is. */
  async visit(key: string, name: string, { reopen = async () => {}, ...options }: FindOptions & { reopen?: () => Promise<void> } = {}) {
    this.screen = name;
    try {
      await this.find(key, options);
      const before = new Set((await this.device.read()).map((item) => item.text));
      await this.tap(key, options);
      await Bun.sleep(700);
      const after = (await this.readStill()).filter((item) => item.text);
      if (after.length && after.every((item) => before.has(item.text))) throw new DeviceError("The screen didn't open");
      await this.check(name);
      await this.leave();
    } catch (error) {
      if (!(error instanceof DeviceError) || error.message.startsWith("The app")) throw error;
      this.problem(error.message);
      await reopen();
    }
  }

  async start(app: string | undefined) {
    this.screen = "start";
    await this.device.start();
    for (const setting of ["portrait", "light", "normal-text"] as const) await this.device.set(setting);
    if (app) await this.device.install(app, true);
    await this.device.open();
    await Bun.sleep(1500);
    this.size = await this.device.size();
    if (!app) return;
    await this.tap("community.not_now", { seconds: 40 });
    await this.check("welcome");
    await this.tap("settings.settings");
    await this.tap("settings_screen.debug", { scrolls: true });
    await this.tap("demo.start", { scrolls: true });
    await this.find("page.see_all", { seconds: 40 });
  }
  /** Opens the app from the beginning, on its first tab. */
  async restart() {
    await this.device.close();
    await this.device.open();
    await Bun.sleep(1500);
    this.size = await this.device.size();
    await this.find("tab_bar.library", { seconds: 60 });
  }
  /** iOS lists the buttons of the reader even while they are hidden, but the slider for the page only while it is there. */
  private async showsReaderControls(): Promise<boolean> {
    const isOnIos = this.device.platform === "ios", names = translations(isOnIos ? "reader.page_2" : "reader_button.chapters");
    return (await this.device.read()).some((item) => names.has(item.text) && (!isOnIos || item.role === "adjustable"));
  }
  /** A tap on a hidden button would turn the page. Controls that somebody asked for stay, so a tap can follow. */
  async showReaderControls() {
    // Those that show when a chapter opens go away by themselves.
    for (let i = 0; i < 10 && await this.showsReaderControls(); i++) await Bun.sleep(500);
    if (!await this.showsReaderControls()) await this.tapAt(0.5, 0.5);
    await Bun.sleep(700);
    if (!await this.showsReaderControls()) throw new DeviceError("The controls of the reader didn't show");
  }
  /** Opens the menu of something that is held. A simulated device can miss the first ones, while it still prepares a new app. */
  async holdFor(menuKey: string, key: string, options: FindOptions = {}) {
    for (let i = 0; i < 5; i++) {
      await this.tap(key, { ...options, isLong: true });
      const isOpen = await this.find(menuKey, { seconds: 4 }).then(() => true, (error) => { if (error instanceof DeviceError) return false; throw error; });
      if (isOpen) return;
    }
    throw new DeviceError(`Holding ${key} opened no menu with ${menuKey}`);
  }
  async expectLandscape() {
    this.screen = "landscape";
    if (this.size.width < this.size.height) throw new DeviceError("The screen didn't rotate");
  }
  async openReader(link = "vendetta://resume") {
    await this.device.open(link);
    await Bun.sleep(3000);
  }
}

const settingsPages = ["general", "appearance", "library", "reader", "sources", "comments", "downloads", "notifications", "privacy", "backup", "storage", "about"];
/** A series of the demo that three made-up sources have. */
const linkedSeries = "tracker=co.anilist&id=101517";
const suites: Record<string, (tester: Tester) => Promise<void>> = {
  async quick(tester) {
    await tester.check("home");
    await tester.openTab("tab_bar.library");
    await tester.check("library");
    await tester.visit("library.new_chapters", "new chapters");
    await tester.visit("library.history", "history");
    await tester.openTab("tab_bar.search");
    await tester.check("search");
    await tester.openReader();
    await tester.check("reader", { minTexts: 0 });
  },
  async settings(tester) {
    await tester.tap("settings.settings");
    await tester.check("settings");
    const reopen = async () => {
      await tester.restart();
      await tester.tap("settings.settings");
    };
    for (const page of settingsPages) await tester.visit(`settings_screen.${page}`, `settings, ${page}`, { scrolls: true, reopen });
  },
  async reader(tester) {
    await tester.openReader();
    // The series of the demo is read from right to left.
    await tester.swipe(0.25, 0.5, 0.8, 0.5);
    await tester.check("reader, next page", { minTexts: 0 });
    await tester.tapAt(0.5, 0.5);
    await tester.check("reader, controls");
    for (const button of ["chapters", "pages", "settings"]) {
      await tester.showReaderControls();
      await tester.visit(`reader_button.${button}`, `reader, ${button}`);
    }
  },
  async features(tester) {
    const { device } = tester;
    await tester.part("series", async () => {
      await device.open(`vendetta://series?${linkedSeries}`);
      await tester.find("common.more", { isHighest: true });
      await tester.check("series");
      await tester.tap("common.more", { isHighest: true });
      const entry = await tester.find("series.customize");
      await tester.check("series, menu");
      await tester.closeMenu(entry);
      const showAs = async (layout: string) => {
        await tester.tap("chapters.chapter_options", { scrolls: true });
        await tester.tap("lists.layout", { scrolls: true, hasValue: true });
        await tester.tap(`chapter_layout.${layout}`);
        await Bun.sleep(700);
      };
      await tester.find("chapters.chapter_options", { scrolls: true });
      await tester.check("series, chapters as a list");
      await showAs("grid");
      await tester.check("series, chapter options");
      await tester.leave();
      await tester.check("series, chapters as a grid");
      await showAs("list");
      await tester.leave();
    });
    await tester.part("compare sources", async () => {
      await tester.openReader(`vendetta://read?${linkedSeries}`);
      // Only a page that has loaded can be compared.
      await Bun.sleep(3000);
      await tester.showReaderControls();
      await tester.tap("common.more", { isHighest: true });
      // iOS shows the choices of this button in the menu itself.
      if (device.platform === "android") await tester.tap("reader_button.source");
      await tester.tap("reader.compare_sources");
      await tester.find("reader.read_with_this_source");
      await tester.check("compare sources");
      await tester.leave();
    });
    await tester.part("shelves", async () => {
      await tester.openTab("tab_bar.library");
      await tester.check("library, shelves");
      await tester.holdFor("library.edit_shelves", "library.all", { hasValue: true });
      await tester.visit("library.edit_shelves", "categories and shelves");
    });
    await tester.part("statistics", async () => {
      await tester.openTab("tab_bar.library");
      await tester.tap("common.options", { isHighest: true });
      await tester.visit("library.statistics", "statistics of the library");
      await tester.tap("library.history");
      await tester.visit("history.statistics", "statistics of reading", { hasValue: true });
    });
    await tester.part("test sources", async () => {
      await tester.tap("settings.settings");
      await tester.tap("settings_screen.sources", { scrolls: true });
      await tester.tap("health.test_sources", { scrolls: true });
      await tester.tap("health.start");
      await tester.find("health.stop");
      // The button is back once all have answered, and one of them takes its time.
      await tester.find("health.start", { seconds: 90 });
      await tester.check("test sources");
    });
    await tester.part("activity", async () => {
      await tester.tap("settings.settings");
      await tester.tap("settings_screen.library", { scrolls: true });
      await tester.visit("activity.title", "syncing and updates", { scrolls: true });
    });
    await tester.part("last checks", async () => {
      await tester.tap("settings.settings");
      await tester.tap("settings_screen.notifications", { scrolls: true });
      await tester.visit("activity.last_checks", "last checks", { scrolls: true });
    });
    await tester.part("backup server", async () => {
      await tester.tap("settings.settings");
      await tester.tap("settings_screen.backup", { scrolls: true });
      await tester.visit("backup.copy_to_a_server", "backup server", { scrolls: true });
    });
  },
  async looks(tester) {
    const { device } = tester;
    for (const [name, setting, normal] of [["dark", "dark", "light"], ["large text", "large-text", "normal-text"], ["landscape", "landscape", "portrait"]] as const) {
      await device.set(setting);
      try {
        await tester.restart();
        if (setting === "landscape") await tester.expectLandscape();
        await tester.check(`home, ${name}`);
        await tester.openTab("tab_bar.library");
        await tester.check(`library, ${name}`);
        await tester.tap("settings.settings");
        await tester.check(`settings, ${name}`);
        await tester.leave();
        await tester.openReader();
        await tester.check(`reader, ${name}`, { minTexts: 0 });
      } finally {
        await device.set(normal);
      }
    }
  },
};

/** The part of a screen that changed since the accepted run, from 0 to 1. The status bar is left out. */
function difference(before: string, after: string): number {
  const size = (file: string) => Bun.spawnSync(["magick", "identify", "-format", "%w %h", file]).stdout.toString();
  if (size(before) !== size(after)) return 1;
  const [width, height] = size(after).split(" ").map(Number) as [number, number];
  const crop = ["-crop", `${width}x${Math.round(height * 0.93)}+0+${Math.round(height * 0.07)}`, "+repage"];
  const { stderr } = Bun.spawnSync(["magick", "compare", "-metric", "AE", "-fuzz", "6%", "(", before, ...crop, ")", "(", after, ...crop, ")", "null:"]);
  return parseFloat(stderr.toString()) / (width * height * 0.93);
}

async function runOnDevice(names: string[], device: Device, app: string | undefined, folder: string, accepted: string): Promise<Result> {
  const startedAt = Date.now();
  rmSync(folder, { recursive: true, force: true });
  mkdirSync(folder, { recursive: true });
  const tester = new Tester(device, folder);
  try {
    await tester.start(app);
    for (const name of names) {
      await tester.restart();
      try {
        await suites[name]!(tester);
      } catch (error) {
        if (!(error instanceof DeviceError)) throw error;
        tester.problems.push({ screen: `suite ${name}`, message: error.message });
        console.log(`  ${device.name}: suite ${name} ended: ${error.message.split("\n")[0]}`);
        writeFileSync(join(folder, `failure, ${name}.png`), await device.screenshot());
        writeFileSync(join(folder, `failure, ${name}.txt`), await device.log());
      }
    }
  } catch (error) {
    if (!(error instanceof DeviceError)) throw error;
    tester.problems.push({ screen: "start", message: error.message });
    console.log(`  ${device.name}: ${error.message.split("\n")[0]}`);
  }
  const changed = tester.screens.filter((screen) => {
    const before = join(accepted, `${screen}.png`);
    return !existsSync(before) || difference(before, join(folder, `${screen}.png`)) > 0.002;
  });
  return { device: device.name, screens: tester.screens, problems: tester.problems, changed, seconds: Math.round((Date.now() - startedAt) / 1000) };
}

/** Runs the suites on all devices at once. Returns whether there were no problems. */
export async function runSuites(names: string[], devices: Device[], { apps, out = "ui-run", accept }: { apps: string[]; out?: string; accept: boolean }): Promise<boolean> {
  const chosen = names.includes("full") || !names.length ? Object.keys(suites) : names;
  for (const name of chosen) if (!suites[name]) throw new DeviceError(`There is no suite ${name}: ${Object.keys(suites).join(", ")}, full`);
  const acceptedRoot = join(homedir(), ".cache/vendetta-ui/accepted");
  const queues = [...Map.groupBy(devices, (device) => device.machine).values()], results: Result[] = [];
  const work = async () => {
    for (let queue = queues.shift(); queue; queue = queues.shift()) {
      const wasRunning = await queue[0]!.isRunning();
      for (const device of queue) {
        const app = apps.find((file) => file.endsWith(device.platform === "ios" ? ".ipa" : ".apk"));
        const result = await runOnDevice(chosen, device, app, join(out, device.name), join(acceptedRoot, device.name));
        results.push(result);
        console.log(`${device.name}: done, ${result.seconds} s`);
      }
      if (!wasRunning) await queue[0]!.stop();
    }
  };
  // Each simulator needs up to 7 GB of memory.
  await Promise.all(Array.from({ length: 3 }, work));
  writeFileSync(join(out, "result.json"), JSON.stringify(results, null, 2));
  for (const { device, screens, problems, changed, seconds } of results) {
    console.log(`${device}: ${screens.length} screens, ${problems.length} problems, ${changed.length} new or changed, ${seconds} s`);
    if (accept && !problems.length) {
      mkdirSync(join(acceptedRoot, device), { recursive: true });
      for (const screen of screens) copyFileSync(join(out, device, `${screen}.png`), join(acceptedRoot, device, `${screen}.png`));
    }
  }
  return results.every((result) => !result.problems.length);
}
