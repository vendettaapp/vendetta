#!/usr/bin/env bun
// Shows the log of the app on this computer while the app is used. Turn it on in the app: Settings › Debug › Send the Log to a Computer.
//   bun scripts/log-server.ts                 listens on port 8799 and prints each entry
//   bun scripts/log-server.ts --port 9000     listens on another port
//   bun scripts/log-server.ts --out FILE      also adds each entry to this file, as a line of JSON
// The device has to be in the same network, or in the same Tailscale network. Everybody in it can send entries here, but not read any.
import { createHash } from "node:crypto";
import { appendFileSync, readFileSync } from "node:fs";
import { homedir, hostname, networkInterfaces } from "node:os";

/** What the app sends, one per line. See core/…/log/streaming.rs. */
export type Line = {
  /** The app, the device and its system. */
  device?: string;
  /** Milliseconds since 1970. */
  at?: number; level?: string; area?: string; text?: string;
  /** How often it happened in a row, and when the last time was. Without `text`, the last `repeats` entries together happened that often. */
  count?: number; lastAt?: number; repeats?: number;
  isPrivate?: boolean; isStart?: boolean;
};

const MAX_BYTES = 8 << 20;
const COLORS: Record<string, string> = { problem: "\x1b[31m", warning: "\x1b[33m", detail: "\x1b[2m" };

const two = (n: number, length = 2) => String(n).padStart(length, "0");
const clock = (at: number) => { const d = new Date(at); return `${two(d.getHours())}:${two(d.getMinutes())}:${two(d.getSeconds())}.${two(d.getMilliseconds(), 3)}`; };
/** Entries can contain anything that a site sent, also codes that control the terminal. */
const clean = (text: string) => text.replace(/[\x00-\x09\x0b-\x1f\x7f-\x9f]/g, " ");

/** Names this computer, the same after each start. The app asks before it sends, as the address belongs to somebody else in another network. */
export function computerName(): string {
  let id = hostname();
  try { id = readFileSync("/etc/machine-id", "utf8"); } catch { /* Only Linux has it. */ }
  return createHash("sha256").update(`vendetta ${homedir()} ${id}`).digest("hex");
}

/** An entry as it is printed. `shown` is the device of the entry before it. */
export function format(line: Line, shown: string | undefined, hasColors: boolean): string {
  const paint = (color: string, text: string) => (hasColors && color ? `${color}${text}\x1b[0m` : text);
  const device = line.device && line.device !== shown ? `${paint("\x1b[1m", `== ${clean(String(line.device))}`)}\n` : "";
  const times = line.count && line.count > 1 ? `×${Number(line.count)}, last at ${clock(Number(line.lastAt))}` : "";
  if (line.text === undefined) {
    return `${device}${paint(COLORS.detail!, `             ↑ ${Number(line.repeats) > 1 ? `the last ${Number(line.repeats)} together ` : ""}${times}`)}`;
  }
  const level = line.level === "normal" ? "" : clean(String(line.level ?? "")).toUpperCase();
  const head = `${clock(Number(line.at))} ${level.padEnd(7)} ${clean(String(line.area ?? "")).padEnd(13)} `;
  const text = clean(String(line.text)).split("\n").join(`\n${" ".repeat(head.length)}`);
  return `${line.isStart ? "\n" : ""}${device}${paint(COLORS[line.level ?? ""] ?? "", `${head}${text}${times && ` (${times})`}`)}`;
}

/** The lines of a request. Those that are no entries are left out. */
export function parse(body: string): Line[] {
  return body.split("\n").filter(Boolean).flatMap((line) => {
    try {
      const entry = JSON.parse(line);
      return entry && typeof entry === "object" && !Array.isArray(entry) ? [entry as Line] : [];
    } catch { return []; }
  });
}

function main() {
  const args = process.argv.slice(2);
  const option = (name: string) => (args.includes(name) ? args[args.indexOf(name) + 1] : undefined);
  const port = Number(option("--port") ?? 8799), out = option("--out");
  if (!Number.isInteger(port) || port < 1 || port > 65535 || (args.includes("--out") && !out)) {
    console.error("Usage: bun scripts/log-server.ts [--port PORT] [--out FILE]");
    process.exit(2);
  }
  const name = computerName();
  let shown: string | undefined;
  Bun.serve({
    port, hostname: "0.0.0.0", maxRequestBodySize: MAX_BYTES,
    async fetch(request) {
      if (new URL(request.url).pathname !== "/log") return new Response("Not found", { status: 404 });
      if (request.method !== "POST") return new Response(name);
      const lines = parse(await request.text());
      // The app only forgets an entry after this worked.
      if (out) appendFileSync(out, lines.map((line) => `${JSON.stringify(line)}\n`).join(""));
      for (const line of lines) {
        console.log(format(line, shown, process.stdout.isTTY));
        shown = line.device ?? shown;
      }
      return new Response(null, { status: 204 });
    },
    error: (e) => { console.error(e.message); return new Response("Failed", { status: 500 }); },
  });
  const addresses = Object.values(networkInterfaces()).flat().filter((a) => a?.family === "IPv4" && !a.internal).map((a) => a!.address);
  console.log(`Waiting for the app. Enter one of these addresses under Settings › Debug › Send the Log to a Computer:\n${addresses.map((a) => `  ${a}${port === 8799 ? "" : `:${port}`}`).join("\n")}`);
  console.log(`If nothing arrives, the firewall of this computer may block port ${port}.`);
  if (out) console.log(`Each entry is also added to ${out}`);
}

if (import.meta.main) main();
