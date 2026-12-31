#!/usr/bin/env bun
// Compares both apps with spec/features.json and with the functions of the core. See docs/PARITY.md.
//   bun scripts/parity.ts            fails when the code and the list differ
//   bun scripts/parity.ts ios        checks only one app, as its build script does
//   bun scripts/parity.ts --gaps     also lists the features that only one app has
//   bun scripts/parity.ts --release  also fails when a feature exists in only one app
import { Glob } from "bun";
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { findUnlabeledButtons } from "./buttons";

type State = "done" | "todo" | "native";
type Feature = { id: string; what: string; ios: State; android: State; note?: string; details?: string[] };
type Spec = { screens: { name: string; features: Feature[] }[]; unusedCore: Record<string, Record<string, string>> };

const root = join(import.meta.dir, "..");
// Without the trackers, spec/FEATURES.md would lose their settings.
if (!existsSync(join(root, "plugins/trackers"))) throw new Error("The trackers are missing. Get them with: git submodule update --init");
const spec: Spec = JSON.parse(readFileSync(join(root, "spec/features.json"), "utf8"));
const design = JSON.parse(readFileSync(join(root, "spec/design.json"), "utf8"));
const allPlatforms = [
  { id: "ios", name: "iPhone", folder: "ios/Sources/Vendetta", files: "**/*.swift" },
  { id: "android", name: "Android", folder: "android/app/src/main", files: "**/*.kt" },
] as const;
const requestedPlatforms = allPlatforms.filter((p) => process.argv.includes(p.id));
const platforms = requestedPlatforms.length ? requestedPlatforms : allPlatforms;
const problems: string[] = [];
const features = spec.screens.flatMap((s) => s.features);

const featureIds = new Set<string>();
for (const f of features) {
  if (featureIds.has(f.id)) problems.push(`${f.id} is listed twice`);
  featureIds.add(f.id);
  for (const p of platforms) if (f[p.id] === "native" && !f.note) problems.push(`${f.id} is "native" on ${p.name} without a note that explains it`);
}

// The functions that the core exports: methods in `#[uniffi::export] impl Vendetta { pub fn … }`, and free functions.
const coreFunctions: string[] = [];
for (const file of new Glob("**/*.rs").scanSync(join(root, "core/crates/vendetta-core/src"))) {
  const text = readFileSync(join(root, "core/crates/vendetta-core/src", file), "utf8");
  for (const [, body] of text.matchAll(/#\[uniffi::export[^\]]*\]\s*impl Vendetta \{([\s\S]*?)\n\}/g))
    for (const [, name] of body!.matchAll(/^    pub (?:async )?fn (\w+)/gm)) if (name !== "new") coreFunctions.push(name!);
  for (const [, name] of text.matchAll(/^#\[uniffi::export[^\]]*\]\n(?:(?:\/\/\/|#\[).*\n)*pub (?:async )?fn (\w+)/gm)) coreFunctions.push(name!);
}
/** Removes comments and string literals, so that a function name in them doesn't count as a call. Strings with interpolated values stay. */
const removeCommentsAndStrings = (code: string) =>
  code.replace(/"(?:\\.|[^"\\\n])*"|\/\/.*|\/\*[^]*?\*\//g, (match) => (match[0] === '"' ? (/\\\(|\$/.test(match) ? match : '""') : " "));
const toCamelCase = (name: string) => name.replace(/_(\w)/g, (_, letter) => letter.toUpperCase());

// Android requires the domains of the links that the app opens in its manifest.
// It also trusts no certificates of the user for the hosts of the trackers, see network.xml.
const trackerHosts = new Set<string>();
const androidManifest = readFileSync(join(root, "android/app/src/main/AndroidManifest.xml"), "utf8");
for (const file of new Glob("plugins/trackers/*/manifest.json").scanSync(root)) {
  const { auth, hosts, seriesAddresses = [] } = JSON.parse(readFileSync(join(root, file), "utf8"));
  for (const host of hosts) trackerHosts.add(host);
  for (const url of [auth?.tokenUrl, auth?.revokeUrl]) if (url) trackerHosts.add(new URL(url).host);
  // Trackers without a client ID aren't in the app yet.
  if (auth?.clientId === "") continue;
  for (const address of seriesAddresses) {
    const { host } = new URL(address);
    if (!androidManifest.includes(`android:host="${host}"`)) problems.push(`AndroidManifest.xml doesn't have ${host} from ${file}`);
  }
}
const networkConfig = readFileSync(join(root, "android/app/src/main/res/xml/network.xml"), "utf8");
const protectedHosts = new Set(Array.from(networkConfig.matchAll(/<domain [^>]*>([^<]+)</g), ([, host]) => host!));
for (const host of trackerHosts) if (!protectedHosts.has(host)) problems.push(`network.xml doesn't have ${host}, which a tracker uses`);
for (const host of protectedHosts) if (!trackerHosts.has(host)) problems.push(`network.xml has ${host}, which no tracker uses`);

for (const p of platforms) {
  const folder = join(root, p.folder);
  const markedFiles = new Map<string, string>(); // The file with the "// parity: id" comment of each feature.
  let code = "";
  if (existsSync(folder))
    for (const file of new Glob(p.files).scanSync(folder)) {
      const text = readFileSync(join(folder, file), "utf8");
      code += text;
      for (const line of findUnlabeledButtons(p.id, text)) problems.push(`${p.name}: ${file}:${line} has a button with an icon but no label. Add one for screen readers`);
      for (const [, ids] of text.matchAll(/\/\/ parity: (.+)/g)) for (const id of ids!.split(",")) markedFiles.set(id.trim(), file);
    }
  // A plain horizontal ScrollView can also be dragged vertically, see Design/Scrolling.swift.
  if (p.id === "ios" && code.split("ScrollView(.horizontal").length > 2) problems.push("iPhone: use Sideways instead of a horizontal ScrollView");
  // The six allowed ones are in Design/ThemedList.swift, HistoryScreen.swift, ReleasesScreen.swift and DownloadsScreen.swift.
  if (p.id === "ios" && (code.match(/(?<![\w.])(List|Form)( \{|\()/g)?.length ?? 0) > 6) problems.push("iPhone: use ThemedList or ThemedForm. A plain List or Form ignores the theme");
  for (const [id, file] of markedFiles) if (!featureIds.has(id)) problems.push(`${p.name}: ${file} marks ${id}, which is missing from spec/features.json`);
  for (const f of features) {
    if (f[p.id] === "done" && !markedFiles.has(f.id)) problems.push(`${p.name}: ${f.id} is "done", but no file has the comment "// parity: ${f.id}"`);
    if (f[p.id] === "todo" && markedFiles.has(f.id)) problems.push(`${p.name}: ${f.id} is "todo", but ${markedFiles.get(f.id)} marks it as implemented`);
  }
  if (!code) continue;
  const sizesInCode = code.match(/(?:enum|object) Sizes \{([\s\S]*?)\n\}/)?.[1] ?? "";
  for (const [name, size] of Object.entries<number>(design.sizes)) {
    const sizeInCode = sizesInCode.match(new RegExp(`(?:let|val) ${name}\\b[^=\\n]*= ([\\d.]+)`))?.[1];
    if (Number(sizeInCode) !== size) problems.push(`${p.name}: Sizes.${name} is ${sizeInCode ?? "missing"}, but ${size} in spec/design.json`);
  }
  const codeWithoutStrings = removeCommentsAndStrings(code);
  const unusedFunctions = spec.unusedCore[p.id] ?? {};
  for (const name of coreFunctions) {
    const isUsed = new RegExp(`\\b${toCamelCase(name)}\\b`).test(codeWithoutStrings);
    if (!isUsed && !(name in unusedFunctions)) problems.push(`${p.name}: the function ${name} of the core is never called`);
    if (isUsed && name in unusedFunctions) problems.push(`${p.name}: ${name} is listed in unusedCore, but the app calls it`);
  }
  for (const name in unusedFunctions) if (!coreFunctions.includes(name)) problems.push(`${p.name}: ${name} is listed in unusedCore, but the core has no such function`);
}

const missingFeatures = (a: "ios" | "android", b: "ios" | "android") => features.filter((f) => f[a] === "todo" && f[b] === "done");
const gaps = [
  ...missingFeatures("android", "ios").map((f) => `Android lacks ${f.id}: ${f.what}`),
  ...missingFeatures("ios", "android").map((f) => `iPhone lacks ${f.id}: ${f.what}`),
];

// The rest writes spec/FEATURES.md. The settings come from spec/settings.json, which a test of the core writes.
type Row = { label: string; kind: string; usual: string; choices: string[]; when: string | null; only: string | null };
type Screen = { name: string; sections: { title: string | null; footer: string | null; rows: Row[] }[]; others: string[] };
const settings: Screen[] = JSON.parse(readFileSync(join(root, "spec/settings.json"), "utf8"));

const formatPlatforms = (f: Feature) => {
  const other = { ios: "Android", android: "iPhone" };
  const differences = allPlatforms.filter((p) => f[p.id] !== "done").map((p) => (f[p.id] === "native" ? `only on ${other[p.id]}` : `not on ${p.name} yet`));
  return [...differences, ...(f.note ? [f.note] : [])].map((t) => ` *(${t})*`).join("");
};
const formatSetting = (r: Row) => {
  const defaultValue = r.usual && `default: ${r.kind === "switch" ? r.usual.toLowerCase() : r.usual}`;
  const kind = { switch: "", choice: r.choices.join(", "), slider: "slider", number: r.choices.join(""), colour: "color", button: "button", screen: "opens its own screen" }[r.kind];
  const notes = [defaultValue, r.when && `shown when ${r.when}`, r.only && `only on ${r.only}`].filter(Boolean).join("; ");
  return `- **${r.label}**${kind ? `: ${kind}` : ""}${notes ? ` *(${notes})*` : ""}`;
};
// The settings of trackers are listed under General, where the app shows them.
for (const file of [...new Glob("**/manifest.json").scanSync(join(root, "plugins"))].sort()) {
  const manifest = JSON.parse(readFileSync(join(root, "plugins", file), "utf8"));
  for (const g of manifest.settings ?? [])
    settings.find((s) => s.name === "General")!.sections.push({
      title: `${g.title} (${manifest.name})`, footer: g.footer ?? null,
      rows: g.rows.map((r: any): Row => ({
        label: r.title, kind: r.options ? "choice" : "switch", usual: r.options ? r.options.find((o: any) => o.id === r.usual).title : r.usual ? "On" : "Off",
        choices: (r.options ?? []).map((o: any) => o.title), when: null, only: null,
      })),
    });
}
const settingCount = settings.reduce((n, s) => n + s.others.length + s.sections.reduce((m, x) => m + x.rows.length, 0), 0);
const markdown = [
  "# Features and settings", "",
  "Generated by `scripts/parity.ts` from `features.json` and `settings.json` in every build. Don't edit it.", "",
  `${features.length} features and ${settingCount} settings. A feature is available on both platforms unless noted otherwise.`, "",
  "**Features:** " + spec.screens.map((s) => s.name).join(" · "), "",
  "**Settings:** " + settings.map((s) => s.name).join(" · "), "",
  "# Features", "",
  ...spec.screens.flatMap((s) => [`## ${s.name}`, "", ...s.features.flatMap((f) => [`- **${f.what}**${formatPlatforms(f)}`, ...(f.details ?? []).map((d) => `  - ${d}`)]), ""]),
  "# Settings", "",
  ...settings.flatMap((s) => [
    `## ${s.name}`, "",
    ...s.sections.flatMap((x) => [...(x.title ? [`### ${x.title}`, ""] : []), ...x.rows.map(formatSetting), "", ...(x.footer ? [`> ${x.footer}`, ""] : [])]),
    ...(s.others.length ? [...s.others.map((o) => `- **${o}**`), ""] : []),
  ]),
];
if (!problems.length) writeFileSync(join(root, "spec/FEATURES.md"), markdown.join("\n"));

for (const p of platforms) console.log(`${p.name}: ${features.filter((f) => f[p.id] !== "todo").length} of ${features.length} features`);
for (const p of problems) console.error(`✗ ${p}`);
if (process.argv.includes("--gaps") || process.argv.includes("--release")) for (const g of gaps) console.log(`· ${g}`);
process.exit(problems.length || (process.argv.includes("--release") && gaps.length) ? 1 : 0);
