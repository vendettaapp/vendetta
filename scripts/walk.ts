#!/usr/bin/env bun
// Smoke test of the Android app on a connected phone or an emulator. Takes about five minutes.
//   bun scripts/walk.ts                      installs the APK that scripts/build-android.sh made
//   bun scripts/walk.ts FILE.apk             installs this APK
//   bun scripts/walk.ts --screenshots DIR    also saves a screenshot of every screen
// The script turns the demo on, opens the main screens, sheets and the reader, rotates and unfolds the screen, and returns to the app after
// Android killed its process. It fails when the app crashes, isn't responding or shows an empty screen. Afterwards it uninstalls the app.
// With several devices connected, set ANDROID_SERIAL to the serial number of one.
import { existsSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { join } from "node:path";

const root = join(import.meta.dir, "..");
const appId = "party.cleo.vendetta";
const args = process.argv.slice(2);
const screenshots = args.includes("--screenshots") ? args.splice(args.indexOf("--screenshots"), 2)[1] : undefined;
const apk = args[0] ?? join(root, "android/app/build/outputs/apk/release/app-release.apk");
const buildTools = process.env.TOOLS ?? join(homedir(), ".cache/vendetta-build/android");
const adb = [join(process.env.ANDROID_HOME ?? "", "platform-tools/adb"), join(buildTools, "sdk/platform-tools/adb")].find(existsSync) ?? "adb";

class WalkError extends Error {}
const fail = (message: string): never => { throw new WalkError(message); };
const sleep = (seconds: number) => Bun.sleep(seconds * 1000);

function runAdb(...command: string[]): Buffer {
  const { stdout, stderr } = Bun.spawnSync([adb, ...command], { timeout: 120_000 });
  return stdout.length ? stdout : stderr;
}
async function runAdbAsync(...command: string[]): Promise<Buffer> {
  return Buffer.from(await new Response(Bun.spawn([adb, ...command], { stderr: "ignore" }).stdout).arrayBuffer());
}
const shell = (command: string) => runAdb("shell", command).toString().trim();

const languages = readdirSync(join(root, "texts")).filter((file) => file.endsWith(".toml"))
  .map((file) => Bun.TOML.parse(readFileSync(join(root, "texts", file), "utf8")) as Record<string, Record<string, unknown>>);
/** The text of a key in all languages, so that the language of the phone doesn't matter. */
function translations(key: string): Set<unknown> {
  const [section, name] = key.split(".") as [string, string];
  const found = languages.map((language) => language[section]?.[name]).filter((text) => typeof text === "string");
  return found.length ? new Set(found) : fail(`texts/ has no ${key}`);
}

// Starting and stopping

const launcherIntent = "-a android.intent.action.MAIN -c android.intent.category.LAUNCHER";
const launchCommand = `am start ${launcherIntent} -n $(cmd package resolve-activity --brief ${launcherIntent} ${appId} | tail -1)`;
async function launchApp() {
  shell(launchCommand);
  cachedNodes = undefined;
  for (let i = 0; i < 30 && !shell("dumpsys window | grep mCurrentFocus").includes(`${appId}/`); i++) await sleep(0.5);
}
/**
 * Opens the app again while uiautomator is running. Android 9 has a bug: after a dialog opened or closed, uiautomator reads the previous
 * window until the focus changes while it is connected.
 */
async function refocusApp() {
  await runAdbAsync("shell", `(sleep 0.7; input keyevent HOME; sleep 0.8; ${launchCommand}) >/dev/null & uiautomator dump /sdcard/walk.xml; wait`);
  await launchApp();
}

const settingNames = ["system accelerometer_rotation", "system user_rotation", "global heads_up_notifications_enabled"];
const originalSettings = settingNames.map((name) => ({ name, value: shell(`settings get ${name}`) }));
function restorePhone() {
  // When uiautomator ends, Android sets the rotation back to what it was when uiautomator started.
  shell("for i in 1 2 3 4 5 6 7 8 9 10; do pgrep -f '[u]iautomator' >/dev/null || break; sleep 1; done");
  for (const { name, value } of originalSettings) shell(value === "null" ? `settings delete ${name}` : `settings put ${name} ${value}`);
  shell("wm size reset; rm -f /sdcard/walk.xml");
  runAdb("uninstall", appId);
  shell("input keyevent SLEEP");
}

// Reading the screen

type Node = { text: string; isClickable: boolean; left: number; top: number; right: number; bottom: number };
/** The last result of `readNodes`, because uiautomator needs two seconds. Every action clears it. */
let cachedNodes: Node[] | undefined;
/** Reads the accessibility tree of the window in front. */
async function readNodes(): Promise<Node[]> {
  for (let i = 0; i < 6 && !cachedNodes; i++) {
    const output = (await runAdbAsync("shell", "rm -f /sdcard/walk.xml; uiautomator dump /sdcard/walk.xml 2>&1; cat /sdcard/walk.xml")).toString();
    const nodes = [...output.matchAll(/<node ([^>]*)>/g)].map(([, attributes]) => {
      const attribute = (name: string) => (attributes!.match(new RegExp(`(?:^| )${name}="([^"]*)"`))?.[1] ?? "")
        .replace(/&#(\d+);/g, (_, code) => String.fromCodePoint(+code))
        .replaceAll("&quot;", '"').replaceAll("&apos;", "'").replaceAll("&lt;", "<").replaceAll("&gt;", ">").replaceAll("&amp;", "&");
      const [left, top, right, bottom] = attribute("bounds").match(/-?\d+/g)!.map(Number) as [number, number, number, number];
      return { text: attribute("text") || attribute("content-desc"), isClickable: attribute("clickable") === "true", left, top, right, bottom };
    });
    // Rows below the end of the window are reported with a height of zero.
    if (nodes.length) cachedNodes = nodes.filter((node) => node.bottom > node.top);
    else if (output.includes("null root")) await refocusApp();
  }
  return cachedNodes ?? [];
}
const textsOf = (nodes: Node[]) => new Set(nodes.map((node) => node.text).filter(Boolean));

/** Counts the colors in the middle of the screen, without the system bars. */
async function countColors(): Promise<number> {
  const image = await runAdbAsync("exec-out", "screencap");
  if (image.length < 1000) return 0;
  // Four bytes per pixel, after a header whose length depends on the version of Android.
  const width = image.readUInt32LE(0), height = image.readUInt32LE(4), offset = image.length - width * height * 4;
  const colors = new Set<number>();
  for (let y = Math.round(height * 0.12); y < height * 0.88; y += 5) {
    for (let x = 0; x < width; x += 5) colors.add(image.readUInt32LE(offset + (y * width + x) * 4) & 0xf0f0f0);
  }
  return colors.size;
}

function readScreenSize() {
  const [, width, height] = shell("dumpsys window displays").match(/cur=(\d+)x(\d+)/) ?? fail("The size of the screen is unknown");
  return { width: +width!, height: +height! };
}
let screen = { width: 0, height: 0 };

/** The phone's time of the installation. The event log can still contain crashes of an earlier version. */
let installedAt = "";
/** Whether the app is in front. The window of a dropdown menu has a title without a package. */
function isInFront(windows = shell("dumpsys window | grep -E 'mCurrentFocus|mFocusedApp'")): boolean {
  const focusedApp = windows.match(/mFocusedApp=.*/)?.[0] ?? "", focusedWindow = windows.match(/mCurrentFocus=.*/)?.[0] ?? "";
  return focusedApp.includes(appId) && (!focusedWindow.includes("/") || focusedWindow.includes(appId));
}
/** Fails when the app crashed or isn't responding, or when another app is in front, so that no other app gets a tap. */
function checkApp() {
  const output = shell(`logcat -b events -d -T '${installedAt}' | grep -E 'am_(crash|anr)' | grep -F ${appId}; echo =====; dumpsys window | grep -E 'mCurrentFocus|mFocusedApp'`);
  const [event, windows] = output.split("=====") as [string, string];
  if (event.trim()) fail(event.includes("am_anr") ? "The app isn't responding" : "The app crashed");
  if (!isInFront(windows)) fail(`Another app is in front: ${windows.trim()}`);
}

/** The log lines of the app's processes, and those that name the app. */
function readAppLog(): string {
  const lines = shell(`logcat -d -b main,crash,events -T '${installedAt}'`).split("\n").map((line) => line.trimEnd());
  // am_proc_start: [user, process id, …]
  const processIds = new Set(lines.flatMap((line) => line.includes("am_proc_start") && line.includes(appId) ? line.match(/\[\d+,(\d+)/)?.[1] ?? [] : []));
  // Date, time, process id
  return lines.filter((line) => line.includes(appId) || processIds.has(line.split(/\s+/)[2] ?? "")).join("\n");
}

// Actions

function act(command: string) {
  checkApp();
  // Checked again on the phone: after a crash, the tap would open an app on the home screen.
  shell(`dumpsys window | grep mFocusedApp | grep -qF ${appId} && ${command}`);
  cachedNodes = undefined;
}
const toPixels = (x: number, y: number) => `${Math.round(x * screen.width)} ${Math.round(y * screen.height)}`;
const tap = (node: Node) => act(`input tap ${(node.left + node.right) >> 1} ${(node.top + node.bottom) >> 1}`);
/** Coordinates are fractions of the screen. */
const swipe = (fromX: number, fromY: number, toX: number, toY: number) => act(`input swipe ${toPixels(fromX, fromY)} ${toPixels(toX, toY)} 300`);
const goBack = () => act("input keyevent BACK");

/** Waits for a node with the text of a key. */
async function findText(key: string, { scrolls = false } = {}): Promise<Node> {
  const texts = translations(key), deadline = Date.now() + 20_000;
  let previousTop: number | undefined;
  for (let attempt = 1; Date.now() < deadline; attempt++) {
    const node = (await readNodes()).find((node) => texts.has(node.text));
    // The system's navigation bar covers the lowest rows of a list, until the list was scrolled to its end.
    if (node && (!scrolls || node.bottom < screen.height * 0.88 || node.top === previousTop)) return node;
    previousTop = node?.top;
    if (scrolls) swipe(0.5, 0.75, 0.5, 0.45);
    else if (attempt === 2) await refocusApp();
    await sleep(0.5);
    cachedNodes = undefined;
  }
  return fail(`${key} isn't on the screen (${[...texts].join(", ")})`);
}
const tapText = async (key: string, options = {}) => tap(await findText(key, options));

/** Waits for the first row of a list. Rows are as wide as the screen. */
async function findFirstRow(): Promise<Node> {
  for (let i = 0; i < 20; i++) {
    const row = (await readNodes()).find(({ isClickable, left, top, right, bottom }) => isClickable && right - left > screen.width * 0.9
      && bottom - top > screen.height * 0.08 && top > screen.height * 0.15 && bottom < screen.height * 0.88);
    if (row) return row;
    await sleep(0.5);
    cachedNodes = undefined;
  }
  return fail("The list has no rows");
}

type CheckOptions = {
  minTexts?: number;
  /** Fails when the screen shows only texts of these nodes, because then nothing opened. */
  previousNodes?: Node[];
  /** The button that opens the screen. It is tapped again when the first tap had no effect, because an overlay of another app can take a tap. */
  button?: Node;
};
let currentScreen = "start";
let lastCheckAt = Date.now();
/** Waits until a screen has content. Checks texts and colors, because a page in the reader has no texts. */
async function checkScreen(name: string, { minTexts = 3, previousNodes = [], button }: CheckOptions = {}) {
  currentScreen = name;
  const deadline = Date.now() + 20_000, previousTexts = textsOf(previousNodes);
  for (let attempt = 1; ; attempt++) {
    await sleep(0.6);
    cachedNodes = undefined;
    const [nodes, colorCount] = await Promise.all([readNodes(), countColors()]);
    checkApp();
    const texts = [...textsOf(nodes)];
    const hasOpened = !previousNodes.length || texts.some((text) => !previousTexts.has(text));
    if (texts.length >= minTexts && colorCount >= 6 && hasOpened) break;
    if (Date.now() > deadline) fail(hasOpened ? `The screen is empty: ${texts.length} texts, ${colorCount} colors` : "The screen didn't open");
    if (attempt === 2) await refocusApp();
    if (attempt === 3 && button && texts.length && !hasOpened) {
      console.log(`  The first tap for ${name} had no effect`);
      tap(button);
    }
  }
  if (screenshots) writeFileSync(join(screenshots, `${name}.png`), runAdb("exec-out", "screencap", "-p"));
  console.log(`  ${name} (${((Date.now() - lastCheckAt) / 1000).toFixed(1)} s)`);
  lastCheckAt = Date.now();
}

/** Opens a screen, sheet or menu by its button and checks it. Returns the nodes of the previous screen. */
async function openScreen(key: string, { name = key.split(".")[1]!.replaceAll("_", " "), scrolls = false } = {}): Promise<Node[]> {
  const button = await findText(key, { scrolls }), previousNodes = await readNodes();
  tap(button);
  await checkScreen(name, { previousNodes, button });
  return previousNodes;
}
/** Opens a screen and returns from it. */
async function visit(key: string, options = {}) {
  const previousNodes = await openScreen(key, options);
  goBack();
  await sleep(1);
  // The previous screen is unchanged. If it isn't, the next `visit` fails.
  cachedNodes = previousNodes;
}
async function visitFromMenu(menuKey: string, key: string) {
  await openScreen(menuKey);
  await visit(key);
  cachedNodes = undefined;
}

async function rotate(name: string, options: CheckOptions = {}) {
  shell("settings put system accelerometer_rotation 0; settings put system user_rotation 1");
  await sleep(1.5);
  await checkScreen(`${name}, landscape`, options);
  if (readScreenSize().width === screen.width) fail("The screen didn't rotate");
  shell("settings put system user_rotation 0");
  await sleep(1.5);
}
/** Gives the screen the shape of an unfolded phone, and the original one again. */
async function unfold(name: string, options: CheckOptions = {}) {
  shell(`wm size ${Math.round(screen.height * 0.88)}x${screen.height}`);
  await sleep(1.5);
  await checkScreen(`${name}, unfolded`, options);
  shell("wm size reset");
  await sleep(1.5);
  await checkScreen(`${name}, folded again`, options);
}
/** Kills the process in the background, as Android does when memory is low. The app has to restore the same screen. */
async function killAndReturn(name: string, options: CheckOptions = {}) {
  const processId = shell(`pidof ${appId}`), previousTexts = textsOf(await readNodes());
  shell("input keyevent HOME");
  for (let i = 0; i < 20 && shell(`pidof ${appId}`) === processId; i++) {
    await sleep(1);
    shell(`am kill ${appId}`);
  }
  if (shell(`pidof ${appId}`) === processId) fail("Android didn't kill the process in the background");
  await launchApp();
  await checkScreen(`${name}, after the process was killed`, options);
  const texts = textsOf(await readNodes());
  if ([...previousTexts].filter((text) => texts.has(text)).length < previousTexts.size / 2) fail("The app didn't restore the screen");
}

async function walk() {
  shell("input keyevent WAKEUP; wm dismiss-keyguard");
  // A notification of another app would cover the buttons at the top.
  for (const name of settingNames) shell(`settings put ${name} 0`);
  await sleep(2);
  // -g grants all permissions, so that Android shows no permission dialogs.
  const { stdout, stderr } = Bun.spawnSync([adb, "install", "-g", apk], { timeout: 120_000 });
  if (!stdout.includes("Success")) fail(`The APK can't be installed: ${stderr.toString().trim() || stdout}`);
  installedAt = shell("date '+%m-%d %H:%M:%S.000'");
  screen = readScreenSize();
  await launchApp();

  await findText("community.not_now");
  goBack();
  await checkScreen("welcome");
  await openScreen("settings.settings");
  await openScreen("settings_screen.debug", { scrolls: true });
  await tapText("demo.start", { scrolls: true });
  await findText("page.see_all");
  await checkScreen("home");
  await visit("page.edit_page");

  await openScreen("tab_bar.library");
  await visit("library.new_chapters");
  await visit("library.history");
  await visit("library.filter");
  await visitFromMenu("common.options", "library.statistics");
  await rotate("library");
  await unfold("library");

  tap(await findFirstRow());
  await checkScreen("series");
  await visit("library.chapter_2");
  await visitFromMenu("library.more", "series.categories");
  await rotate("series");
  await killAndReturn("series");
  goBack();

  await openScreen("tab_bar.search");
  await visit("filters.filters");
  tap(await findFirstRow());
  await checkScreen("series from search");
  goBack();

  shell(`am start -a android.intent.action.VIEW -d vendetta://resume -p ${appId}`);
  await checkScreen("reader", { minTexts: 0 });
  swipe(0.7, 0.5, 0.2, 0.5);
  await checkScreen("reader, next page", { minTexts: 0 });
  await rotate("reader", { minTexts: 0 });
  await unfold("reader", { minTexts: 0 });
  await killAndReturn("reader", { minTexts: 0 });
  act(`input tap ${toPixels(0.5, 0.5)}`);
  await checkScreen("reader, controls");
  for (const button of ["chapters", "pages", "settings"]) await visit(`reader_button.${button}`);
  await tapText("common.close");
  await sleep(1);

  await openScreen("settings.settings");
  for (const page of ["general", "appearance", "library", "reader", "sources", "comments", "downloads", "notifications", "privacy", "backup", "storage", "about"]) {
    await visit(`settings_screen.${page}`, { name: `settings, ${page}`, scrolls: true });
  }
}

function exitWith(message: string): never {
  console.error(message);
  process.exit(2);
}
if (!/^\d+$/.test(shell("getprop ro.build.version.sdk"))) exitWith(`No device is connected: ${shell("true")}`);
if (shell(`pm path ${appId}`)) exitWith("The app is already installed, and its library would be lost. Uninstall it first, or use another device.");
if (!existsSync(apk)) exitWith(`${apk} is missing. Build it with scripts/build-android.sh`);
if (screenshots) mkdirSync(screenshots, { recursive: true });
for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"]) process.on(signal, () => { restorePhone(); process.exit(130); });
const startedAt = Date.now();
try {
  await walk();
  console.log(`All screens opened, in ${Math.round((Date.now() - startedAt) / 1000)} s`);
} catch (error) {
  if (!(error instanceof WalkError)) throw error;
  const folder = screenshots ?? join(tmpdir(), "vendetta-walk");
  mkdirSync(folder, { recursive: true });
  // Nothing of other apps is saved, because it can be private.
  writeFileSync(join(folder, "failure.txt"), readAppLog());
  if (isInFront()) writeFileSync(join(folder, "failure.png"), runAdb("exec-out", "screencap", "-p"));
  console.error(`Failed at "${currentScreen}": ${error.message}\nThe log is in ${folder}, with a screenshot if the app was still open`);
  process.exitCode = 1;
} finally {
  restorePhone();
}
