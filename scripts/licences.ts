#!/usr/bin/env bun
// Writes core/crates/vendetta-core/licences.json: whose code is in the apps, and under which terms.
// Run it after adding or updating a dependency. Those that aren't Rust are listed here by hand.
import { existsSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";

type Entry = { names: string[]; licence: string; text: string };

const root = join(import.meta.dir, "..");
const own = (file: string) => readFileSync(join(root, "core/licences", `${file}.txt`), "utf8");
const both = ["ios", "android"];

/** Without how to apply Apache's licence to one's own work. */
const tidy = (text: string) => text.replaceAll("\r\n", "\n").replace(/\n\s*APPENDIX: How to apply the Apache[^]*$/, "\n").trim();

const byHand: [names: string[], licence: string, platforms: string[], file: string][] = [
  [["OpenJDK Mobile"], "GPL-2.0 with Classpath Exception", ["ios"], "GPL-2.0-with-classpath-exception"],
  [["M-Extension-Server"], "MPL-2.0", both, "MPL-2.0"],
  [["Kotlin", "kotlinx.coroutines", "kotlinx.serialization", "OkHttp", "Okio", "RxJava", "Mihon (parts)", "QuickJS for Java"], "Apache-2.0", both, "Apache-2.0"],
  [["AndroidX", "Jetpack Compose", "Coil", "Conscrypt", "Java Native Access"], "Apache-2.0", ["android"], "Apache-2.0"],
  [["Chicory", "Typesafe Config", "Config4k", "kotlin-logging", "Multiplatform Settings"], "Apache-2.0", ["ios"], "Apache-2.0"],
  [["Injekt"], "MIT", both, "injekt"],
  [["jsoup"], "MIT", both, "jsoup"],
  [["Kodein"], "MIT", ["ios"], "kodein"],
  [["SLF4J"], "MIT", ["ios"], "slf4j"],
  [["APK Parser"], "BSD-2-Clause", ["ios"], "apk-parser"],
  [["TwelveMonkeys ImageIO"], "BSD-3-Clause", ["ios"], "twelvemonkeys"],
  [["ICU4J"], "Unicode-3.0", ["ios"], "icu"],
  [["ML Kit"], "ML Kit Terms of Service", ["android"], "ml-kit"],
];

const metadata = (target: string) =>
  JSON.parse(Bun.spawnSync(["cargo", "metadata", "--format-version", "1", "--filter-platform", target], { cwd: join(root, "core") }).stdout.toString());

/** Everything that ends up in the app: no tests, and nothing that only builds. */
function crates(target: string) {
  const { packages, resolve } = metadata(target);
  const nodes = new Map(resolve.nodes.map((n: any) => [n.id, n]));
  const found = new Set<string>();
  const macros = new Set(packages.filter((p: any) => p.targets.some((t: any) => t.kind.includes("proc-macro"))).map((p: any) => p.id));
  const walk = (id: string) => {
    if (found.has(id) || macros.has(id)) return;
    found.add(id);
    for (const dep of (nodes.get(id) as any).deps) if (dep.dep_kinds.some((k: any) => k.kind === null)) walk(dep.pkg);
  };
  walk(packages.find((p: any) => p.name === "vendetta-core").id);
  return packages.filter((p: any) => found.has(p.id) && !p.name.startsWith("vendetta-"));
}

const lists: Record<string, Map<string, Entry>> = { ios: new Map(), android: new Map() };
const add = (name: string, licence: string, platforms: string[], text: string) => {
  for (const platform of platforms) {
    const list = lists[platform]!;
    const known = list.get(text) ?? { names: [], licence, text };
    if (!known.names.includes(name)) known.names.push(name);
    list.set(text, known);
  }
};

for (const [platform, target] of [["ios", "aarch64-apple-ios"], ["android", "aarch64-linux-android"]] as const) {
  for (const p of crates(target)) {
    const folder = dirname(p.manifest_path);
    const files = readdirSync(folder).filter((f) => /^(licen[cs]e|copying|unlicense)/i.test(f) && !/apache/i.test(f));
    // All parts of an AND hold, and one of an OR is enough: "(MIT OR Apache-2.0) AND Unicode-3.0".
    const [licence = "", ...others] = [...(p.license ?? "").matchAll(/\([^)]*\)|[^()\s]+(?: (?:OR|WITH) [^()\s]+)*/g)].map(([part]) => part.replace(/[()]/g, "")).filter((part) => part !== "AND")
      .map((part) => (/\bMIT\b/.test(part) ? "MIT" : part.split(" OR ")[0]!));
    const mit = files.find((f) => /mit/i.test(f)) ?? files.toSorted((a, b) => a.length - b.length)[0];
    const text = mit
      ? readFileSync(join(folder, mit), "utf8")
      : licence === "MIT"
        ? `Copyright (c) ${p.authors.map((a: string) => a.replace(/ *<.*>/, "")).join(", ") || `the authors of ${p.name}`}\n\n${own("MIT")}`
        : existsSync(join(root, "core/licences", `${licence}.txt`)) ? own(licence) : "";
    if (!text) throw new Error(`No text for ${p.name} (${p.license})`);
    add(p.name, licence, [platform], tidy(text));
    for (const other of others.filter((o) => o !== licence)) {
      const file = files.find((f) => f.toLowerCase().includes(other.split("-")[0]!.toLowerCase()));
      add(p.name, other, [platform], tidy(file ? readFileSync(join(folder, file), "utf8") : own(other)));
    }
  }
}
for (const [names, licence, platforms, file] of byHand) for (const name of names) add(name, licence, platforms, tidy(own(file)));

// Quickjs comes inside a crate that has its own licence.
const quickjs = metadata("aarch64-apple-ios").packages.find((p: any) => p.name === "rquickjs-sys");
add("QuickJS", "MIT", both, tidy(readFileSync(join(dirname(quickjs.manifest_path), "quickjs/LICENSE"), "utf8")));

const order = (a: string, b: string) => a.localeCompare(b, "en");
const texts = [...new Set(Object.values(lists).flatMap((l) => [...l.keys()]))];
const made = Object.fromEntries(
  Object.entries(lists).map(([platform, list]) => [
    platform,
    [...list.values()]
      .map((e) => ({ names: e.names.toSorted(order), licence: e.licence, text: texts.indexOf(e.text) }))
      .toSorted((a, b) => order(a.names[0]!, b.names[0]!)),
  ]),
);
writeFileSync(join(root, "core/crates/vendetta-core/licences.json"), JSON.stringify({ texts, ...made }, null, 1) + "\n");
for (const [platform, list] of Object.entries(made)) console.log(`${platform}: ${list.reduce((n, e) => n + e.names.length, 0)} parts under ${list.length} texts`);
