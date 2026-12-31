// Simulated iPhones and iPads (x86sim) and Android emulators or phones (adb), behind the same commands.
import { existsSync, mkdtempSync, readFileSync, rmSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { basename, join } from "node:path";

/** Something on the screen with a text. Coordinates are points on iOS and pixels on Android. */
export type Item = { role: string; text: string; value: string; left: number; top: number; right: number; bottom: number; isSelected: boolean; isEnabled: boolean };
export type Setting = "light" | "dark" | "normal-text" | "large-text" | "portrait" | "landscape";
export const settings: Setting[] = ["light", "dark", "normal-text", "large-text", "portrait", "landscape"];

/** An entry of the device list, see `loadDevices`. */
type Entry = {
  platform: "ios" | "android";
  /** The name of the x86sim device, or the serial number for adb. */
  id: string;
  /** The program, x86sim or adb, with its first arguments. */
  command: string[];
  /** The computer the device runs on, for ssh. Without it, the device runs on this one. */
  host?: string;
  /** A folder on that computer for files to install. */
  folder?: string;
  environment?: Record<string, string>;
  /** Android only: gives the screen another size in pixels and density, such as "1840x2208" and 420. Several entries can share one emulator. */
  size?: string;
  density?: number;
  /** The commands that start and stop the device. x86sim devices don't need them. */
  start?: string;
  stop?: string;
};

export class DeviceError extends Error {}
export const appId = "party.cleo.vendetta";
const quote = (text: string) => `'${text.replaceAll("'", `'"'"'`)}'`;

/**
 * Runs a command for at most `timeout` seconds. Returns null after that. Something that the command left running can hold its output open
 * for hours, even after it was killed, so the end of the output isn't waited for.
 */
export async function runLimited(command: string[], input: string, timeout: number): Promise<{ exitCode: number; output: Buffer; errors: string } | null> {
  const process = Bun.spawn(command, { stdin: new Blob([input]), stdout: "pipe", stderr: "pipe" });
  const collect = (stream: ReadableStream<Uint8Array>) => {
    const reader = stream.getReader(), chunks: Uint8Array[] = [];
    const end = (async () => {
      for (let part = await reader.read(); !part.done; part = await reader.read()) chunks.push(part.value);
    })().catch(() => {});
    return { reader, end, get: () => Buffer.concat(chunks) };
  };
  const streams = [collect(process.stdout), collect(process.stderr)] as const;
  let timer: ReturnType<typeof setTimeout> | undefined;
  const limit = (seconds: number) => new Promise<null>((done) => { timer = setTimeout(() => done(null), seconds * 1000); });
  const ends = Promise.all(streams.map((stream) => stream.end));
  try {
    const exitCode = await Promise.race([process.exited, limit(timeout)]);
    clearTimeout(timer);
    if (exitCode === null) return null;
    // What the command itself wrote is here within moments.
    await Promise.race([ends, limit(3)]);
    return { exitCode, output: streams[0].get(), errors: streams[1].get().toString() };
  } finally {
    clearTimeout(timer);
    process.kill("SIGKILL");
    for (const { reader } of streams) reader.cancel().catch(() => {});
  }
}

export abstract class Device {
  constructor(readonly name: string, protected readonly entry: Entry) {}
  get platform() { return this.entry.platform; }
  /** The same for entries that share one emulator, which can only be used one after another. */
  get machine() { return `${this.entry.host ?? ""}/${this.entry.id}`; }

  /** Runs a shell script on the device's computer. */
  protected async script(text: string, { timeout = 120, mayFail = false } = {}): Promise<Buffer> {
    const { host } = this.entry;
    const command = host
      ? ["ssh", "-o", "BatchMode=yes", "-o", "ControlMaster=auto", "-o", "ControlPath=~/.ssh/ui-%C", "-o", "ControlPersist=5m", host, "bash", "-s"]
      : ["bash", "-s"];
    const result = await runLimited(command, text, timeout);
    if (!result && !mayFail) throw new DeviceError(`${this.name}: no end after ${timeout} s: ${text.slice(0, 200)}`);
    if (!result) console.log(`  ${this.name}: given up after ${timeout} s: ${text.slice(0, 200)}`);
    if (result && result.exitCode !== 0 && !mayFail) throw new DeviceError(`${this.name}: ${(result.errors.trim() || result.output.toString().trim() || "no answer").slice(-600)}`);
    return result?.output ?? Buffer.alloc(0);
  }
  protected async run(args: string[], options = {}): Promise<Buffer> {
    const environment = Object.entries(this.entry.environment ?? {}).map(([name, value]) => `${name}=${quote(value)}`).join(" ");
    return this.script(`${environment} ${[...this.entry.command, ...args].map(quote).join(" ")} </dev/null`, options);
  }
  protected async text(args: string[], options = {}) { return (await this.run(args, options)).toString().trim(); }
  /** Copies a file to the device's computer. Returns its path there. */
  protected async upload(file: string): Promise<string> {
    const { host, folder = "/tmp" } = this.entry;
    if (!host) return file;
    const target = `${folder}/${this.name}-${basename(file)}`;
    const { exitCode, stderr } = Bun.spawnSync(["scp", "-q", file, `${host}:${target}`], { timeout: 300_000 });
    if (exitCode !== 0) throw new DeviceError(`${this.name}: ${stderr}`);
    return target;
  }

  /** Starts the device if it doesn't run yet. */
  abstract start(): Promise<void>;
  abstract isRunning(): Promise<boolean>;
  abstract stop(): Promise<void>;
  /** Installs the app. With `isNew`, its data is deleted before. */
  abstract install(file: string, isNew: boolean): Promise<void>;
  /** Opens the app, or a link in it. */
  abstract open(link?: string): Promise<void>;
  abstract close(): Promise<void>;
  /** Whether the app is in front. */
  abstract isInFront(): Promise<boolean>;
  abstract size(): Promise<{ width: number; height: number }>;
  abstract read(): Promise<Item[]>;
  abstract tap(x: number, y: number, isLong?: boolean): Promise<void>;
  abstract swipe(fromX: number, fromY: number, toX: number, toY: number): Promise<void>;
  /** Types into the field with the focus. */
  abstract type(text: string): Promise<void>;
  /**
   * Android's back gesture, and the one from the left edge on iOS. Also while a screen of the system is in front, such as the one that picks a
   * file. There, iOS has a Cancel button instead.
   */
  abstract back(): Promise<void>;
  /** A PNG of the screen. */
  abstract screenshot(): Promise<Buffer>;
  abstract set(setting: Setting): Promise<void>;
  /** The app's crash reports since it was installed. Empty if it didn't crash. */
  abstract crashes(): Promise<string>;
  /** The last lines the app wrote to the system's log. */
  abstract log(): Promise<string>;
}

type SnapshotElement = { role: string; label?: string; value?: string; frame: [number, number, number, number]; app: string; layer?: string; selected?: boolean; enabled?: boolean };

class Simulator extends Device {
  private x86sim(...args: string[]) { return this.text(["--phone", this.entry.id, ...args]); }
  async isRunning() { return (await this.text(["--phone", this.entry.id, "app-state"], { mayFail: true })).includes("running"); }
  async start() {
    // While an app is open, there is no home screen to wait for.
    if (await this.isRunning()) return;
    await this.text(["start", this.entry.id]);
    await this.run(["--phone", this.entry.id, "wait", "home", "300"], { timeout: 320 });
  }
  async stop() { await this.text(["stop", this.entry.id]); }
  async install(file: string, isNew: boolean) {
    if (isNew) await this.text(["--phone", this.entry.id, "uninstall", appId], { mayFail: true });
    const version = (await this.text(["device", "list"])).split("\n").find((line) => line.trim().endsWith(` ${this.entry.id}`))?.match(/ iOS +([\d.]+)/)?.[1];
    if (!version) throw new DeviceError(`${this.name}: x86sim has no iPhone or iPad ${this.entry.id}`);
    const folder = mkdtempSync(join(tmpdir(), "vendetta-ui-")), copy = join(folder, basename(file));
    let output: Buffer;
    try {
      const { exitCode, stderr } = Bun.spawnSync(["python3", join(import.meta.dir, "ios-version.py"), file, copy, version]);
      if (exitCode !== 0) throw new DeviceError(`${this.name}: ${stderr}`);
      output = await this.run(["install", this.entry.id, await this.upload(copy)], { timeout: 300 });
    } finally {
      rmSync(folder, { recursive: true });
    }
    if (!output.toString().includes(`(${appId}): ok`)) throw new DeviceError(`${this.name}: ${output.toString().slice(-600)}`);
  }
  async open(link?: string) { await this.x86sim(...(link ? ["openurl", link] : ["launch", appId])); }
  async close() { await this.x86sim("terminate", appId); }
  private async snapshot(): Promise<{ screen: [number, number]; front: string[]; elements: SnapshotElement[] }> {
    return JSON.parse(await this.x86sim("snapshot", "--compact"));
  }
  async isInFront() { return (await this.snapshot()).front.includes(appId); }
  async size() { const [width, height] = (await this.snapshot()).screen; return { width, height }; }
  async read() {
    const { elements } = JSON.parse(await this.x86sim("snapshot", "--json")) as { elements: SnapshotElement[] };
    // The clock and the frame of the window belong to the system.
    return elements.filter((element) => element.layer !== "status" && element.layer !== "window").map(({ role, label, value, frame: [left, top, width, height], selected, enabled }) => ({
      role, text: label ?? "", value: value ?? "", left, top, right: left + width, bottom: top + height, isSelected: selected === true, isEnabled: enabled !== false,
    }));
  }
  async tap(x: number, y: number, isLong = false) { await this.x86sim(isLong ? "long-press" : "tap", `${Math.round(x)},${Math.round(y)}`); }
  async swipe(fromX: number, fromY: number, toX: number, toY: number) {
    await this.x86sim("swipe", `${Math.round(fromX)},${Math.round(fromY)}`, `${Math.round(toX)},${Math.round(toY)}`, "300");
  }
  async type(text: string) { await this.x86sim("type", text); }
  async back() {
    const { front } = await this.snapshot();
    if (front.length && !front.includes(appId)) await this.x86sim("tap", "Cancel");
    else await this.x86sim("swipe", "back");
  }
  async screenshot() {
    const file = `${this.entry.folder ?? "/tmp"}/${this.name}.png`;
    await this.x86sim("screenshot", file, "--fresh=300");
    return this.script(`cat ${quote(file)}`);
  }
  /** A device that has just started already counts as running, but can't be turned yet. */
  private async rotate(orientation: string) {
    for (let tries = 1; ; tries++) {
      try { return void await this.x86sim("orientation", orientation); } catch (error) { if (!(error instanceof DeviceError) || tries === 10) throw error; }
      await Bun.sleep(2000);
    }
  }
  async set(setting: Setting) {
    if (setting === "light" || setting === "dark") await this.x86sim("ui", "appearance", setting);
    else if (setting === "portrait") await this.rotate("portrait");
    else if (setting === "landscape") await this.rotate("landscapeRight");
    else await this.x86sim("ui", "content_size", setting === "large-text" ? "accessibility-large" : "large");
  }
  async crashes() {
    const state = await this.x86sim("logs", appId, "--lines", "0", "--translator", "0");
    return /exception|SIG[A-Z]{3,}|EXC_/i.test(state) ? state : "";
  }
  async log() { return this.x86sim("logs", appId, "--lines", "200"); }
}

class Android extends Device {
  /** The device's time of the installation. The logs can still contain crashes of an earlier version. */
  private installedAt = "";
  private adb(...args: string[]) { return this.text(["-s", this.entry.id, ...args]); }
  private shell(command: string) { return this.text(["-s", this.entry.id, "shell", command], { mayFail: true }); }
  async isRunning() { return await this.shell("getprop sys.boot_completed") === "1"; }
  async start() {
    if (!await this.isRunning()) {
      if (!this.entry.start) throw new DeviceError(`${this.name} isn't connected`);
      await this.script(`${this.entry.start} </dev/null`, { timeout: 400 });
    }
    await this.shell("input keyevent WAKEUP; wm dismiss-keyguard; settings put global heads_up_notifications_enabled 0; settings put secure immersive_mode_confirmations confirmed");
    const { size = "reset", density = "reset" } = this.entry;
    await this.shell(`wm size ${size}; wm density ${density}`);
    await Bun.sleep(1500);
  }
  async stop() { if (this.entry.stop) await this.script(`${this.entry.stop} </dev/null`, { mayFail: true }); }
  async install(file: string, isNew: boolean) {
    const path = await this.upload(file);
    // Only on emulators, because a phone can have a real library.
    if (isNew && !this.entry.id.startsWith("emulator-")) throw new DeviceError(`${this.name} isn't an emulator, so its library isn't deleted`);
    if (isNew) await this.text(["-s", this.entry.id, "uninstall", appId], { mayFail: true });
    this.installedAt = await this.shell("date '+%m-%d %H:%M:%S.000'");
    // -g grants all permissions, so that Android shows no permission dialogs.
    const output = await this.run(["-s", this.entry.id, "install", "-r", "-g", path], { timeout: 300 });
    if (!output.includes("Success")) throw new DeviceError(`${this.name}: ${output}`);
  }
  async open(link?: string) {
    const launcher = "-a android.intent.action.MAIN -c android.intent.category.LAUNCHER";
    await this.shell(link ? `am start -a android.intent.action.VIEW -d ${quote(link)} -p ${appId}`
      : `am start ${launcher} -n $(cmd package resolve-activity --brief ${launcher} ${appId} | tail -1)`);
  }
  async close() { await this.shell(`am force-stop ${appId}`); }
  async isInFront() { return (await this.shell("dumpsys window | grep mFocusedApp")).includes(`${appId}/`); }
  async size() {
    const [, width, height] = (await this.shell("dumpsys window displays")).match(/cur=(\d+)x(\d+)/) ?? [];
    if (!width) throw new DeviceError(`${this.name}: the size of the screen is unknown`);
    return { width: +width, height: +height! };
  }
  async read() {
    let output = "";
    for (let i = 0; i < 5 && !output.includes("<node"); i++) {
      if (i) await Bun.sleep(700);
      output = await this.shell("rm -f /sdcard/ui.xml; uiautomator dump /sdcard/ui.xml >/dev/null 2>&1; cat /sdcard/ui.xml; rm -f /sdcard/ui.xml");
    }
    // A tab is selected as a whole, but its text is a node inside it.
    const selected = [...output.matchAll(/<node [^>]*\bselected="true"[^>]*\bbounds="\[(-?\d+),(-?\d+)\]\[(-?\d+),(-?\d+)\]"/g)].map((match) => match.slice(1).map(Number) as [number, number, number, number]);
    return [...output.matchAll(/<node ([^>]*)>/g)].flatMap(([, attributes]) => {
      const attribute = (name: string) => (attributes!.match(new RegExp(`(?:^| )${name}="([^"]*)"`))?.[1] ?? "")
        .replace(/&#(\d+);/g, (_, code) => String.fromCodePoint(+code))
        .replaceAll("&quot;", '"').replaceAll("&apos;", "'").replaceAll("&lt;", "<").replaceAll("&gt;", ">").replaceAll("&amp;", "&");
      const [left, top, right, bottom] = attribute("bounds").match(/-?\d+/g)!.map(Number) as [number, number, number, number];
      const text = attribute("text") || attribute("content-desc"), className = attribute("class").split(".").pop()!;
      const isCheckable = attribute("checkable") === "true", isClickable = attribute("clickable") === "true";
      // Rows below the end of the window are reported with a height of zero.
      if (bottom <= top || (!text && !isClickable)) return [];
      return {
        role: isCheckable ? "switch" : className === "EditText" ? "field" : isClickable ? "button" : "text", text,
        value: isCheckable ? (attribute("checked") === "true" ? "1" : "0") : "", left, top, right, bottom,
        isSelected: selected.some((area) => area[0] <= left && area[1] <= top && area[2] >= right && area[3] >= bottom), isEnabled: attribute("enabled") !== "false",
      };
    });
  }
  /** Runs an input command only while the app is in front, so that no other app gets a tap. */
  private async input(command: string) {
    const output = await this.shell(`if dumpsys window | grep mFocusedApp | grep -qF ${appId}/; then input ${command}; else dumpsys window | grep mFocusedApp; echo NOT-IN-FRONT; fi`);
    if (output.includes("NOT-IN-FRONT")) throw new DeviceError(`${this.name}: another app is in front: ${output}`);
  }
  async tap(x: number, y: number, isLong = false) {
    const point = `${Math.round(x)} ${Math.round(y)}`;
    await this.input(isLong ? `swipe ${point} ${point} 700` : `tap ${point}`);
  }
  async swipe(fromX: number, fromY: number, toX: number, toY: number) { await this.input(`swipe ${[fromX, fromY, toX, toY].map(Math.round).join(" ")} 300`); }
  async type(text: string) { await this.input(`text ${quote(text.replaceAll(" ", "%s"))}`); }
  /** Back only leaves what is in front, so it is allowed in other apps. */
  async back() { await this.shell("input keyevent BACK"); }
  async screenshot() { return this.run(["-s", this.entry.id, "exec-out", "screencap", "-p"]); }
  async set(setting: Setting) {
    if (setting === "light" || setting === "dark") await this.shell(`cmd uimode night ${setting === "dark" ? "yes" : "no"}`);
    else if (setting === "portrait" || setting === "landscape") {
      // Tablets are wide without a rotation. The settings alone aren't enough, because uiautomator puts them back to what they were.
      for (const rotation of [0, 1]) {
        await this.shell(`cmd window user-rotation lock ${rotation} || cmd window set-user-rotation lock ${rotation}`);
        for (let i = 0; i < 4; i++) {
          await Bun.sleep(700);
          const { width, height } = await this.size();
          if (width > height === (setting === "landscape")) return;
        }
      }
    } else await this.shell(`settings put system font_scale ${setting === "large-text" ? "1.8" : "1.0"}`);
  }
  async crashes() {
    const since = this.installedAt ? `-T '${this.installedAt}'` : "";
    if (!await this.shell(`logcat -b events -d ${since} | grep -E 'am_(crash|anr)' | grep -F ${appId}`)) return "";
    return this.shell(`logcat -b crash,events -d ${since} | grep -v am_wtf | tail -80`);
  }
  async log() { return this.shell(`logcat -d --pid=$(pidof ${appId}) | tail -200`); }
}

/**
 * The devices of this computer, from a TOML file with one table for each device, see `Entry`. It isn't part of the repository.
 * `VENDETTA_DEVICES` sets another path.
 */
export function loadDevices(): Map<string, Device> {
  const file = process.env.VENDETTA_DEVICES ?? join(homedir(), ".config/vendetta/devices.toml");
  if (!existsSync(file)) throw new DeviceError(`${file} is missing. It lists the devices, see scripts/ui/README.md`);
  const entries = Object.entries(Bun.TOML.parse(readFileSync(file, "utf8")) as Record<string, Entry>);
  return new Map(entries.map(([name, entry]) => [name, entry.platform === "ios" ? new Simulator(name, entry) : new Android(name, entry)]));
}
