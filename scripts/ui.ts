#!/usr/bin/env bun
// Uses the app on simulated and connected devices: one step at a time, or in whole test suites. See scripts/ui/README.md.
import { writeFileSync } from "node:fs";
import { type Device, DeviceError, type Item, loadDevices, settings, type Setting } from "./ui/devices";
import { runSuites } from "./ui/suite";

const usage = `bun scripts/ui.ts COMMAND DEVICE …
  devices                         the devices of this computer
  start DEVICE | stop DEVICE
  install DEVICE FILE [--new]     installs an ipa or apk; --new deletes the app's data before
  open DEVICE [LINK]              opens the app, or a vendetta:// link
  close DEVICE
  read DEVICE                     the texts on the screen
  tap DEVICE TEXT|X,Y [--long]    then shows the screen, as do the next three
  type DEVICE TEXT
  swipe DEVICE up|down|left|right
  back DEVICE
  shot DEVICE FILE.png
  set DEVICE ${settings.join("|")}
  log DEVICE | crashes DEVICE
  suite NAME… [--on DEVICE,…] [--app FILE,…] [--out FOLDER] [--accept]
                                  runs suites: quick, settings, reader, features, looks or full`;

export function describe(items: Item[]): string {
  return items.filter((item) => item.text || item.value).map((item) => {
    const states = [item.value && `= ${item.value}`, item.isSelected && "selected", !item.isEnabled && "disabled"].filter(Boolean).join(", ");
    return `${item.role} "${item.text.replaceAll("\n", " / ").slice(0, 160)}" ${Math.round((item.left + item.right) / 2)},${Math.round((item.top + item.bottom) / 2)}${states && ` (${states})`}`;
  }).join("\n");
}

/** Finds the item with this text: exactly, or else the only one that contains it. */
export function find(items: Item[], text: string): Item {
  const exact = items.filter((item) => item.text === text);
  const found = exact.length ? exact : items.filter((item) => item.text.toLowerCase().includes(text.toLowerCase()));
  // A button and its label can have the same text.
  const [first, ...others] = found.sort((a, b) => Number(b.role !== "text") - Number(a.role !== "text"));
  if (!first) throw new DeviceError(`"${text}" isn't on the screen:\n${describe(items)}`);
  if (!exact.length && others.length) throw new DeviceError(`"${text}" matches several items:\n${describe(found)}`);
  return first;
}

async function showScreen(device: Device) {
  await Bun.sleep(device.platform === "android" ? 700 : 100);
  const crashes = await device.crashes();
  if (crashes) throw new DeviceError(`The app crashed:\n${crashes}`);
  console.log(await device.isInFront() ? describe(await device.read()) : "Another app is in front");
}

async function run(command: string | undefined, args: string[]) {
  const hasFlag = (name: string) => args.includes(name) && args.splice(args.indexOf(name), 1).length > 0;
  const option = (name: string) => (args.includes(name) ? args.splice(args.indexOf(name), 2)[1] : undefined);
  const devices = loadDevices();
  if (command === "devices") return console.log([...devices.values()].map((device) => `${device.name} (${device.platform})`).join("\n"));
  if (command === "suite") {
    const names = option("--on")?.split(",") ?? [...devices.keys()], apps = option("--app")?.split(",") ?? [], out = option("--out"), accept = hasFlag("--accept");
    const chosen = names.map((name) => devices.get(name) ?? fail(`There is no device ${name}`));
    process.exitCode = await runSuites(args, chosen, { apps, out, accept }) ? 0 : 1;
    return;
  }
  const isNew = hasFlag("--new"), isLong = hasFlag("--long");
  const [name = "", argument] = args;
  const device = devices.get(name) ?? fail(usage);
  const needed = argument ?? "";
  if (["install", "tap", "type", "swipe", "shot", "set"].includes(command ?? "") && !needed) fail(usage);
  switch (command) {
    case "start": return device.start();
    case "stop": return device.stop();
    case "install": return device.install(needed, isNew);
    case "open": await device.open(argument); await Bun.sleep(2000); return showScreen(device);
    case "close": return device.close();
    case "read": return showScreen(device);
    case "tap": {
      const point = needed.match(/^(\d+),(\d+)$/);
      if (point) await device.tap(+point[1]!, +point[2]!, isLong);
      else {
        const item = find(await device.read(), needed);
        await device.tap((item.left + item.right) / 2, (item.top + item.bottom) / 2, isLong);
      }
      return showScreen(device);
    }
    case "type": await device.type(needed); return showScreen(device);
    case "swipe": {
      const { width, height } = await device.size();
      const [x, y] = { up: [0, -1], down: [0, 1], left: [-1, 0], right: [1, 0] }[needed] ?? fail(usage);
      await device.swipe(width * (0.5 - x! * 0.3), height * (0.5 - y! * 0.2), width * (0.5 + x! * 0.3), height * (0.5 + y! * 0.2));
      return showScreen(device);
    }
    case "back": await device.back(); return showScreen(device);
    case "shot": return writeFileSync(needed, await device.screenshot());
    case "set": return settings.includes(needed as Setting) ? device.set(needed as Setting) : fail(usage);
    case "log": return console.log(await device.log());
    case "crashes": return console.log(await device.crashes() || "The app didn't crash");
    default: return fail(usage);
  }
}
function fail(message: string): never { throw new DeviceError(message); }

if (import.meta.main) {
  const [command, ...args] = process.argv.slice(2);
  try {
    await run(command, args);
  } catch (error) {
    if (!(error instanceof DeviceError)) throw error;
    console.error(error.message);
    process.exit(1);
  }
}
