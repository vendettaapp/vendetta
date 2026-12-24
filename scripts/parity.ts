#!/usr/bin/env bun
// Compares both apps with spec/features.json and with everything the core offers. See docs/PARITY.md.
//   bun scripts/parity.ts            fails when code and list disagree
//   bun scripts/parity.ts ios        looks at one of them only, as its build does
//   bun scripts/parity.ts --release  also fails when one platform has something that the other lacks
import { Glob } from "bun";
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";

type State = "done" | "todo" | "native";
type Feature = { id: string; what: string; ios: State; android: State; note?: string; details?: string[] };
type Spec = { screens: { name: string; features: Feature[] }[]; unusedCore: Record<string, Record<string, string>> };

const root = join(import.meta.dir, "..");
const spec: Spec = JSON.parse(readFileSync(join(root, "spec/features.json"), "utf8"));
const design = JSON.parse(readFileSync(join(root, "spec/design.json"), "utf8"));
const all = [
  { id: "ios", name: "iPhone", folder: "ios/Sources/Vendetta", files: "**/*.swift" },
  { id: "android", name: "Android", folder: "android/app/src/main", files: "**/*.kt" },
] as const;
const asked = all.filter((p) => process.argv.includes(p.id));
const platforms = asked.length ? asked : all;
const problems: string[] = [];
const features = spec.screens.flatMap((s) => s.features);

const seen = new Set<string>();
for (const f of features) {
  if (seen.has(f.id)) problems.push(`${f.id} is listed twice`);
  seen.add(f.id);
  for (const p of platforms) if (f[p.id] === "native" && !f.note) problems.push(`${f.id} is "native" on ${p.name} without a note that says why`);
}

// What the core exports, from its source: `#[uniffi::export] impl Vendetta { pub fn … }`, and functions that stand alone.
const exported: string[] = [];
for (const file of new Glob("**/*.rs").scanSync(join(root, "core/crates/vendetta-core/src"))) {
  const text = readFileSync(join(root, "core/crates/vendetta-core/src", file), "utf8");
  for (const [, body] of text.matchAll(/#\[uniffi::export[^\]]*\]\s*impl Vendetta \{([\s\S]*?)\n\}/g))
    for (const [, name] of body!.matchAll(/^    pub (?:async )?fn (\w+)/gm)) if (name !== "new") exported.push(name!);
  for (const [, name] of text.matchAll(/^#\[uniffi::export[^\]]*\]\n(?:(?:\/\/\/|#\[).*\n)*pub (?:async )?fn (\w+)/gm)) exported.push(name!);
}
/** Without comments and plain texts, so that a function that is only written about doesn't count as used. What a text puts in, as in "\(name)" or "${name}", stays. */
const bare = (code: string) =>
  code.replace(/"(?:\\.|[^"\\\n])*"|\/\/.*|\/\*[^]*?\*\//g, (all) => (all[0] === '"' ? (/\\\(|\$/.test(all) ? all : '""') : " "));
const camel = (name: string) => name.replace(/_(\w)/g, (_, letter) => letter.toUpperCase());

for (const p of platforms) {
  const folder = join(root, p.folder);
  const marks = new Map<string, string>();
  let code = "";
  if (existsSync(folder))
    for (const file of new Glob(p.files).scanSync(folder)) {
      const text = readFileSync(join(folder, file), "utf8");
      code += text;
      for (const [, ids] of text.matchAll(/\/\/ parity: (.+)/g)) for (const id of ids!.split(",")) marks.set(id.trim(), file);
    }
  // Plain ones can be dragged up and down as well, see Design/Scrolling.swift.
  if (p.id === "ios" && code.split("ScrollView(.horizontal").length > 2) problems.push("iPhone: use Sideways instead of a horizontal ScrollView");
  // In Design/ThemedList.swift, and for the rows of pages in Library/HistoryScreen.swift and Downloads/DownloadsScreen.swift.
  if (p.id === "ios" && (code.match(/(?<![\w.])(List|Form)( \{|\()/g)?.length ?? 0) > 5) problems.push("iPhone: use ThemedList or ThemedForm, or the list has the system's colours");
  for (const [id, file] of marks) if (!seen.has(id)) problems.push(`${p.name}: ${file} marks ${id}, which spec/features.json doesn't have`);
  for (const f of features) {
    if (f[p.id] === "done" && !marks.has(f.id)) problems.push(`${p.name}: ${f.id} counts as done, but no code has "// parity: ${f.id}"`);
    if (f[p.id] === "todo" && marks.has(f.id)) problems.push(`${p.name}: ${f.id} is in ${marks.get(f.id)}, but counts as missing`);
  }
  if (!code) continue;
  const own = code.match(/(?:enum|object) Sizes \{([\s\S]*?)\n\}/)?.[1] ?? "";
  for (const [name, size] of Object.entries<number>(design.sizes)) {
    const found = own.match(new RegExp(`(?:let|val) ${name}\\b[^=\\n]*= ([\\d.]+)`))?.[1];
    if (Number(found) !== size) problems.push(`${p.name}: Sizes.${name} is ${found ?? "missing"}, and ${size} in spec/design.json`);
  }
  const calls = bare(code);
  const excused = spec.unusedCore[p.id] ?? {};
  for (const name of exported) {
    const isUsed = new RegExp(`\\b${camel(name)}\\b`).test(calls);
    if (!isUsed && !(name in excused)) problems.push(`${p.name}: nothing calls the core's ${name}`);
    if (isUsed && name in excused) problems.push(`${p.name}: ${name} is excused as unused, but something calls it`);
  }
  for (const name in excused) if (!exported.includes(name)) problems.push(`${p.name}: ${name} is excused as unused, but the core has no such function`);
}

const behind = (a: "ios" | "android", b: "ios" | "android") => features.filter((f) => f[a] === "done" && f[b] === "todo");
const gaps = [...behind("ios", "android").map((f) => `Android lacks ${f.id}: ${f.what}`), ...behind("android", "ios").map((f) => `iPhone lacks ${f.id}: ${f.what}`)];

// The same list for people. The settings come from the core, whose tests write spec/settings.json.
type Row = { label: string; kind: string; usual: string; choices: string[]; when: string | null; only: string | null };
type Screen = { name: string; sections: { title: string | null; footer: string | null; rows: Row[] }[]; others: string[] };
const settings: Screen[] = JSON.parse(readFileSync(join(root, "spec/settings.json"), "utf8"));

const where = (f: Feature) => {
  const lacking = all.filter((p) => f[p.id] !== "done").map((p) => (f[p.id] === "native" ? `${p.name}: by itself` : `not on ${p.name} yet`));
  return [...lacking, ...(f.note ? [f.note] : [])].map((t) => ` *(${t})*`).join("");
};
const setting = (r: Row) => {
  const usual = r.usual && `usually ${r.kind === "switch" ? r.usual.toLowerCase() : r.usual}`;
  const kind = { switch: "", choice: r.choices.join(", "), slider: "slider", number: r.choices.join(""), colour: "colour", button: "button", screen: "opens its own screen" }[r.kind];
  const notes = [usual, r.when && `shown when ${r.when}`, r.only && `only on ${r.only}`].filter(Boolean).join("; ");
  return `- **${r.label}**${kind ? `: ${kind}` : ""}${notes ? ` *(${notes})*` : ""}`;
};
// What trackers bring themselves stands under General as well.
for (const file of [...new Glob("**/manifest.json").scanSync(join(root, "plugins"))].sort()) {
  const m = JSON.parse(readFileSync(join(root, "plugins", file), "utf8"));
  for (const g of m.settings ?? [])
    settings.find((s) => s.name === "General")!.sections.push({
      title: `${g.title} (${m.name})`, footer: g.footer ?? null,
      rows: g.rows.map((r: any): Row => ({
        label: r.title, kind: r.options ? "choice" : "switch", usual: r.options ? r.options.find((o: any) => o.id === r.usual).title : r.usual ? "On" : "Off",
        choices: (r.options ?? []).map((o: any) => o.title), when: null, only: null,
      })),
    });
}
const count = settings.reduce((n, s) => n + s.others.length + s.sections.reduce((m, x) => m + x.rows.length, 0), 0);
const list = [
  "# Everything Vendetta has", "",
  "Made by `scripts/parity.ts` with every build, from `features.json` and from the settings in the core. Don't edit it.", "",
  `${features.length} features and ${count} settings. A feature is on both phones unless it says otherwise.`, "",
  "**Features:** " + spec.screens.map((s) => s.name).join(" · "), "",
  "**Settings:** " + settings.map((s) => s.name).join(" · "), "",
  "# Features", "",
  ...spec.screens.flatMap((s) => [`## ${s.name}`, "", ...s.features.flatMap((f) => [`- **${f.what}**${where(f)}`, ...(f.details ?? []).map((d) => `  - ${d}`)]), ""]),
  "# Settings", "",
  ...settings.flatMap((s) => [
    `## ${s.name}`, "",
    ...s.sections.flatMap((x) => [...(x.title ? [`### ${x.title}`, ""] : []), ...x.rows.map(setting), "", ...(x.footer ? [`> ${x.footer}`, ""] : [])]),
    ...(s.others.length ? [...s.others.map((o) => `- **${o}**`), ""] : []),
  ]),
];
if (!problems.length) writeFileSync(join(root, "spec/FEATURES.md"), list.join("\n"));

for (const p of platforms) console.log(`${p.name}: ${features.filter((f) => f[p.id] !== "todo").length} of ${features.length} features`);
for (const p of problems) console.error(`✗ ${p}`);
if (process.argv.includes("--gaps") || process.argv.includes("--release")) for (const g of gaps) console.log(`· ${g}`);
process.exit(problems.length || (process.argv.includes("--release") && gaps.length) ? 1 : 0);
