#!/usr/bin/env bun
// Writes core/crates/vendetta-core/licences.json with the licences of all dependencies in the apps.
// Run it after adding or updating a dependency. Only Rust crates are found automatically: add all others to `nonRustLicences`.
import { existsSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";

type Entry = { names: string[]; licence: string; text: string };

const root = join(import.meta.dir, "..");
const readLicenceText = (file: string) => readFileSync(join(root, "core/licences", `${file}.txt`), "utf8");
const bothPlatforms = ["ios", "android"];

/** Normalizes line endings and removes the appendix of the Apache licence, which explains how to apply it. */
const cleanLicenceText = (text: string) => text.replaceAll("\r\n", "\n").replace(/\n\s*APPENDIX: How to apply the Apache[^]*$/, "\n").trim();

const nonRustLicences: [names: string[], licence: string, platforms: string[], file: string][] = [
  [["OpenJDK Mobile"], "GPL-2.0 with Classpath Exception", ["ios"], "GPL-2.0-with-classpath-exception"],
  [["M-Extension-Server"], "MPL-2.0", bothPlatforms, "MPL-2.0"],
  [["Kotlin", "kotlinx.coroutines", "kotlinx.serialization", "OkHttp", "Okio", "RxJava", "Mihon (parts)", "QuickJS for Java", "LaMa"], "Apache-2.0", bothPlatforms, "Apache-2.0"],
  [["AndroidX", "Jetpack Compose", "Coil", "Conscrypt", "Java Native Access"], "Apache-2.0", ["android"], "Apache-2.0"],
  [["Chicory", "Typesafe Config", "Config4k", "kotlin-logging", "Multiplatform Settings"], "Apache-2.0", ["ios"], "Apache-2.0"],
  [["Injekt"], "MIT", bothPlatforms, "injekt"],
  [["jsoup"], "MIT", bothPlatforms, "jsoup"],
  [["Kodein"], "MIT", ["ios"], "kodein"],
  [["SLF4J"], "MIT", ["ios"], "slf4j"],
  [["APK Parser"], "BSD-2-Clause", ["ios"], "apk-parser"],
  [["TwelveMonkeys ImageIO"], "BSD-3-Clause", ["ios"], "twelvemonkeys"],
  [["ICU4J"], "Unicode-3.0", ["ios"], "icu"],
  [["ML Kit"], "ML Kit Terms of Service", ["android"], "ml-kit"],
];

const metadata = (target: string) =>
  JSON.parse(Bun.spawnSync(["cargo", "metadata", "--format-version", "1", "--filter-platform", target], { cwd: join(root, "core") }).stdout.toString());

/** Returns the crates that are part of the app, without dev and build dependencies and without macros. */
function findCrates(target: string) {
  const { packages, resolve } = metadata(target);
  const nodes = new Map(resolve.nodes.map((n: any) => [n.id, n]));
  const visited = new Set<string>();
  const macros = new Set(packages.filter((p: any) => p.targets.some((t: any) => t.kind.includes("proc-macro"))).map((p: any) => p.id));
  const visit = (id: string) => {
    if (visited.has(id) || macros.has(id)) return;
    visited.add(id);
    for (const dep of (nodes.get(id) as any).deps) if (dep.dep_kinds.some((k: any) => k.kind === null)) visit(dep.pkg);
  };
  visit(packages.find((p: any) => p.name === "vendetta-core").id);
  return packages.filter((p: any) => visited.has(p.id) && !p.name.startsWith("vendetta-"));
}

const lists: Record<string, Map<string, Entry>> = { ios: new Map(), android: new Map() };
const add = (name: string, licence: string, platforms: string[], text: string) => {
  for (const platform of platforms) {
    const list = lists[platform]!;
    const entry = list.get(text) ?? { names: [], licence, text };
    if (!entry.names.includes(name)) entry.names.push(name);
    list.set(text, entry);
  }
};

for (const [platform, target] of [["ios", "aarch64-apple-ios"], ["android", "aarch64-linux-android"]] as const) {
  for (const p of findCrates(target)) {
    const folder = dirname(p.manifest_path);
    const files = readdirSync(folder).filter((f) => /^(licen[cs]e|copying|unlicense)/i.test(f) && !/apache/i.test(f));
    // Every licence joined by AND applies, but only one of those joined by OR, as in "(MIT OR Apache-2.0) AND Unicode-3.0".
    const [licence = "", ...otherLicences] = [...(p.license ?? "").matchAll(/\([^)]*\)|[^()\s]+(?: (?:OR|WITH) [^()\s]+)*/g)].map(([part]) => part.replace(/[()]/g, "")).filter((part) => part !== "AND")
      .map((part) => (/\bMIT\b/.test(part) ? "MIT" : part.split(" OR ")[0]!));
    const licenceFile = files.find((f) => /mit/i.test(f)) ?? files.toSorted((a, b) => a.length - b.length)[0];
    const text = licenceFile
      ? readFileSync(join(folder, licenceFile), "utf8")
      : licence === "MIT"
        ? `Copyright (c) ${p.authors.map((a: string) => a.replace(/ *<.*>/, "")).join(", ") || `the authors of ${p.name}`}\n\n${readLicenceText("MIT")}`
        : existsSync(join(root, "core/licences", `${licence}.txt`)) ? readLicenceText(licence) : "";
    if (!text) throw new Error(`No licence text for ${p.name} (${p.license})`);
    add(p.name, licence, [platform], cleanLicenceText(text));
    for (const other of otherLicences.filter((o) => o !== licence)) {
      const file = files.find((f) => f.toLowerCase().includes(other.split("-")[0]!.toLowerCase()));
      add(p.name, other, [platform], cleanLicenceText(file ? readFileSync(join(folder, file), "utf8") : readLicenceText(other)));
    }
  }
}
for (const [names, licence, platforms, file] of nonRustLicences) for (const name of names) add(name, licence, platforms, cleanLicenceText(readLicenceText(file)));

// QuickJS is bundled in the crate rquickjs-sys, which has a separate licence.
const quickjs = metadata("aarch64-apple-ios").packages.find((p: any) => p.name === "rquickjs-sys");
add("QuickJS", "MIT", bothPlatforms, cleanLicenceText(readFileSync(join(dirname(quickjs.manifest_path), "quickjs/LICENSE"), "utf8")));

const compareNames = (a: string, b: string) => a.localeCompare(b, "en");
const texts = [...new Set(Object.values(lists).flatMap((l) => [...l.keys()]))];
const output = Object.fromEntries(
  Object.entries(lists).map(([platform, list]) => [
    platform,
    [...list.values()]
      .map((e) => ({ names: e.names.toSorted(compareNames), licence: e.licence, text: texts.indexOf(e.text) }))
      .toSorted((a, b) => compareNames(a.names[0]!, b.names[0]!)),
  ]),
);
writeFileSync(join(root, "core/crates/vendetta-core/licences.json"), JSON.stringify({ texts, ...output }, null, 1) + "\n");
for (const [platform, list] of Object.entries(output)) console.log(`${platform}: ${list.reduce((n, e) => n + e.names.length, 0)} dependencies with ${list.length} licence texts`);
