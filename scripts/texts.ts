#!/usr/bin/env bun
// Turns texts/*.toml into names for the core and both apps. See docs/TEXTS.md.
//   bun scripts/texts.ts             writes the code, and says what is wrong or untranslated
//   bun scripts/texts.ts --check     writes nothing, and fails when the code is out of date
//   bun scripts/texts.ts --release   also fails when a language lacks something
//   bun scripts/texts.ts swift       looks for texts in the code of one app only, `swift` or `kotlin`
//   bun scripts/texts.ts --find "Crop Borders"   says which keys have a text
import { Glob } from "bun";
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";

const root = join(import.meta.dir, "..");
type Entry = string | Record<string, string>;
type Table = Record<string, Record<string, Entry>>;

/** The forms of a noun after a number, in the order of `form` in core/…/texts.rs. */
const FORMS: Record<string, string[]> = {
  en: ["one", "other"], de: ["one", "other"], es: ["one", "other"], it: ["one", "other"], fr: ["one", "other"], "pt-BR": ["one", "other"],
  ru: ["one", "few", "many"], uk: ["one", "few", "many"], pl: ["one", "few", "many"],
  ja: ["other"], ko: ["other"], "zh-Hans": ["other"], "zh-Hant": ["other"],
};
const NEXT = "\u001f";

const problems: string[] = [], gaps: string[] = [];
const read = (language: string): Table => {
  try { return Bun.TOML.parse(readFileSync(join(root, `texts/${language}.toml`), "utf8")) as Table; }
  catch (e) { problems.push(`texts/${language}.toml can't be read: ${e}`); return {}; }
};
const files = [...new Glob("*.toml").scanSync(join(root, "texts"))].map((f) => f.slice(0, -5)).sort();
const languages = ["en", ...files.filter((f) => f !== "en")];
for (const l of languages) if (!FORMS[l]) problems.push(`${l} has no plural forms in scripts/texts.ts and texts.rs`);

const english = read("en");
const holes = (e: Entry): string[] => [...new Set((typeof e === "string" ? [e] : Object.values(e)).flatMap((t) => [...t.matchAll(/\{(\w+)\}/g)].map((m) => m[1]!)))].sort();
type Text = { section: string; name: string; entry: Entry; holes: string[] };
const texts: Text[] = Object.entries(english).flatMap(([section, all]) => Object.entries(all).map(([name, entry]) => ({ section, name, entry, holes: holes(entry) })));

if (process.argv.includes("--find")) {
  const wanted = process.argv[process.argv.indexOf("--find") + 1]!.toLowerCase();
  for (const t of texts) if (JSON.stringify(t.entry).toLowerCase().includes(wanted)) console.log(`${t.section}.${t.name} = ${JSON.stringify(t.entry)}`);
  process.exit();
}

const pack = (language: string, key: string, entry: Entry): string => {
  if (typeof entry === "string") return entry;
  const forms = FORMS[language] ?? ["other"];
  for (const f of forms) if (!entry[f]) problems.push(`${language}: ${key} has no "${f}" form`);
  for (const f of Object.keys(entry)) if (!forms.includes(f)) problems.push(`${language}: ${key} has a form "${f}", which the language doesn't know`);
  return forms.map((f) => entry[f] ?? "").join(NEXT);
};
const tables = languages.map((language) => {
  const own = language === "en" ? english : read(language);
  let missing = 0;
  const list = texts.map(({ section, name, entry, holes: wanted }) => {
    const key = `${section}.${name}`, it = own[section]?.[name];
    if (it === undefined || it === "") { missing++; return undefined; }
    if (typeof it !== typeof entry) { problems.push(`${language}: ${key} should ${typeof entry === "string" ? "be one text" : "have forms for numbers"}`); return undefined; }
    const has = holes(it);
    // "One chapter" may do without the number, but not every form.
    if (has.join() !== wanted.join()) problems.push(`${language}: ${key} has {${has.join("}, {")}}, and {${wanted.join("}, {")}} in English`);
    return pack(language, key, it);
  });
  for (const [section, all] of Object.entries(own)) for (const name of Object.keys(all)) if (!english[section]?.[name]) problems.push(`${language}: ${section}.${name} isn't in English`);
  if (missing) gaps.push(`${language} lacks ${missing} of ${texts.length} texts`);
  return { language, list };
});

const camel = (name: string) => name.replace(/_(\w)/g, (_, l: string) => l.toUpperCase());
const quote = (text: string) => JSON.stringify(text).replaceAll(NEXT, "\\u001f");
const rustQuote = (text: string) => JSON.stringify(text).replace(/\\u([0-9a-f]{4})/g, "\\u{$1}").replaceAll(NEXT, "\\u{1f}");
const swiftQuote = (text: string) => quote(text).replace(/\\u([0-9a-f]{4})/g, "\\u{$1}");
const shown = (e: Entry) => (typeof e === "string" ? e : e.other ?? "").replace(/\s*\n\s*/g, " ");
const isPlural = (t: Text) => typeof t.entry !== "string";
/** Forms for numbers always need one, also when the text writes it in another way, such as "1.2k", or not at all. */
const args = (t: Text) => (isPlural(t) && !t.holes.includes("count") ? ["count", ...t.holes] : t.holes);
const RUST = new Set("as break const continue else enum extern false fn for if impl in let loop match mod move mut pub ref return self static struct super trait true type unsafe use where while async await dyn box try yield final abstract virtual override macro".split(" "));
const SWIFT = new Set("as associatedtype break case catch class continue default defer deinit do else enum extension false fileprivate for func guard if import in init inout internal is let nil open operator private protocol public repeat rethrows return self static struct subscript super switch throw throws true try typealias var where while Any Self Type".split(" "));
const KOTLIN = new Set("as break class continue do else false for fun if in interface is null object package return super this throw true try typealias typeof val var when while".split(" "));
const tick = (words: Set<string>, name: string) => (words.has(name) ? `\`${name}\`` : name);
const bySection = [...new Set(texts.map((t) => t.section))].map((s) => ({ section: s, all: texts.map((t, i) => ({ ...t, i })).filter((t) => t.section === s) }));
const NOTE = "Made by scripts/texts.ts from texts/*.toml. Don't edit it.";

const rust = [
  `//! ${NOTE}`, "#![allow(dead_code)]", "", "use std::fmt::Display;", "", "use crate::texts::{Text, fill};", "",
  `pub(crate) const COUNT: usize = ${texts.length};`,
  `pub(crate) static TABLES: &[(&str, [&str; COUNT])] = &[`,
  ...tables.map(({ language, list }) => `    ("${language}", [\n${list.map((t, i) => `        ${rustQuote(t ?? tables[0]!.list[i]!)},`).join("\n")}\n    ]),`),
  "];",
  ...bySection.flatMap(({ section, all }) => [
    "", `pub(crate) mod ${RUST.has(section) ? `r#${section}` : section} {`, "    use super::*;",
    ...all.flatMap((t) => {
      const doc = `    /// ${shown(t.entry)}`;
      if (!args(t).length) return [doc, `    pub(crate) const ${t.name.toUpperCase()}: Text = Text(${t.i});`];
      const params = args(t).map((h) => (h === "count" ? "count: u64" : `${h}: impl Display`)).join(", ");
      return [doc, `    pub(crate) fn ${RUST.has(t.name) ? `r#${t.name}` : t.name}(${params}) -> String {`, `        fill(${t.i}, ${isPlural(t) ? "Some(count)" : "None"}, &[${t.holes.map((h) => `("${h}", &${h})`).join(", ")}])`, "    }"];
    }),
    "}",
  ]), "",
].join("\n");

const swift = [
  `// ${NOTE}`, "// swiftlint:disable all", "", "/// Every text of the app, in its language. The names are the same on Android and in the core.", "nonisolated enum T {",
  ...bySection.flatMap(({ section, all }) => [
    `    enum ${tick(SWIFT, camel(section))} {`,
    ...all.map((t) => {
      const name = tick(SWIFT, camel(t.name)), doc = `        /// ${shown(t.entry)}\n`;
      if (!args(t).length) return `${doc}        static var ${name}: String { Texts.get(${t.i}) }`;
      const params = [...args(t)].sort((a, b) => Number(b === "count") - Number(a === "count"));
      return `${doc}        static func ${name}(${params.map((h) => (h === "count" ? "_ count: some BinaryInteger" : `${camel(h)}: some CustomStringConvertible`)).join(", ")}) -> String { Texts.get(${t.i}, ${isPlural(t) ? "count" : "nil as Int?"}, [${params.map((h) => `"${h}": ${h === "count" ? "Texts.number(count)" : `${camel(h)}.description`}`).join(", ")}]) }`;
    }),
    "    }",
  ]), "}", "",
].join("\n");

const kotlin = [
  `// ${NOTE}`, `@file:Suppress("ClassName", "RemoveRedundantBackticks", "RedundantVisibilityModifier")`, "", "package party.cleo.vendetta.app", "",
  "/** Every text of the app, in its language. The names are the same on the iPhone and in the core. */", "object T {",
  ...bySection.flatMap(({ section, all }) => [
    `    object ${tick(KOTLIN, camel(section))} {`,
    ...all.map((t) => {
      const name = tick(KOTLIN, camel(t.name)), doc = `        /** ${shown(t.entry).replaceAll("*/", "* /")} */\n`;
      if (!args(t).length) return `${doc}        val ${name}: String get() = Texts.get(${t.i})`;
      const params = [...args(t)].sort((a, b) => Number(b === "count") - Number(a === "count"));
      return `${doc}        fun ${name}(${params.map((h) => (h === "count" ? "count: Number" : `${camel(h)}: Any`)).join(", ")}): String = Texts.get(${t.i}, ${isPlural(t) ? "count" : "null"}, ${params.map((h) => `"${h}" to ${h === "count" ? "Texts.number(count)" : `${camel(h)}.toString()`}`).join(", ")})`;
    }),
    "    }",
  ]), "}", "",
].join("\n");

const made: [string, string][] = [
  ["core/crates/vendetta-core/src/texts/t.rs", rust],
  ["ios/Sources/Vendetta/App/T.swift", swift],
  ["android/app/src/main/kotlin/party/cleo/vendetta/app/T.kt", kotlin],
];
// What iOS itself says for the app.
const ASKS: Record<string, string> = { local_network: "NSLocalNetworkUsageDescription", photos: "NSPhotoLibraryAddUsageDescription", face_id: "NSFaceIDUsageDescription" };
for (const { language, list } of tables) {
  const lines = texts.flatMap((t, i) => (t.section === "ios_asks" && ASKS[t.name] ? [`${ASKS[t.name]} = ${JSON.stringify(list[i] ?? tables[0]!.list[i]!)};`] : []));
  made.push([`ios/Languages/${language}.lproj/InfoPlist.strings`, `/* ${NOTE} */\n${lines.join("\n")}\n`]);
}
const plist = readFileSync(join(root, "ios/Info.plist"), "utf8");
made.push(["ios/Info.plist", plist.replace(/(CFBundleLocalizations<\/key><array>).*?(<\/array>)/, (_, a, b) => a + languages.map((l) => `<string>${l}</string>`).join("") + b)]);
const isCheck = process.argv.includes("--check");
for (const [file, code] of made) {
  const path = join(root, file);
  if (existsSync(path) && readFileSync(path, "utf8") === code) continue;
  if (isCheck) problems.push(`${file} is out of date. Run bun scripts/texts.ts`);
  else if (!problems.length) { mkdirSync(dirname(path), { recursive: true }); writeFileSync(path, code); }
}

// Texts that nothing shows, and texts in the code instead of here.
const code = (folder: string, files: string, skip: string) => existsSync(join(root, folder)) ? [...new Glob(files).scanSync(join(root, folder))].filter((f) => !`/${f}`.endsWith(skip)).map((f) => ({ file: f, text: readFileSync(join(root, folder, f), "utf8") })) : [];
const sources = { rust: code("core/crates/vendetta-core/src", "**/*.rs", "/t.rs"), swift: code("ios/Sources/Vendetta", "**/*.swift", "/T.swift"), kotlin: code("android/app/src/main/kotlin", "**/*.kt", "/T.kt") };
const joined = { rust: sources.rust.map((s) => s.text).join("\n"), apps: [...sources.swift, ...sources.kotlin].map((s) => s.text).join("\n").replaceAll("`", "") };
const inRust = new Set([...joined.rust.matchAll(/\bt::(?:r#)?([a-z_]+)::(?:r#)?([A-Za-z_0-9]+)/g)].map((m) => `${m[1]}.${m[2]!.toLowerCase()}`));
const inApps = new Set([...joined.apps.matchAll(/\bT\s*\.\s*(\w+)\s*\.\s*(\w+)/g)].map((m) => `${m[1]}.${m[2]}`));
for (const t of texts) if (t.section !== "ios_asks" && !inRust.has(`${t.section}.${t.name}`) && !inApps.has(`${camel(t.section)}.${camel(t.name)}`)) problems.push(`nothing shows ${t.section}.${t.name}`);
const literal = {
  swift: /\b(?:(?:Text|Button|Label|Toggle|Section|Picker|Menu|TextField|SecureField|LabeledContent|ContentUnavailableView|navigationTitle|confirmationDialog|alert|accessibilityLabel|accessibilityHint|accessibilityValue|ProgressView|Link|NavigationLink|DisclosureGroup)\(|(?:title|subtitle|message|prompt|placeholder)\s*:)\s*"((?:[^"\\]|\\.)*)"/g,
  kotlin: /\b(?:Text|BasicText|showSnackbar|makeText\([^,"]*,|(?:contentDescription|label|title|subtitle|message|text|placeholder|supportingText)\s*=)\s*\(?\s*"((?:[^"\\\n]|\\.)*)"/g,
};
// A build of one app doesn't fail on what the other one lacks.
for (const kind of (["swift", "kotlin"] as const).filter((k) => !["swift", "kotlin"].some((o) => o !== k && process.argv.includes(o))))
  for (const { file, text } of sources[kind])
    for (const m of text.matchAll(literal[kind])) {
      // What is left without the values, the start of an address, and names that stay as they are.
      const words = m[1]!.replace(/^https?:\/\/\S*/, "").replace(/\\\((?:[^()]|\((?:[^()]|\([^()]*\))*\))*\)|\$\{[^}]*\}|\$\w+/g, "").replace(/\\./g, "");
      const line = text.slice(0, m.index).split("\n").length;
      const own = text.split("\n")[line - 1] ?? "";
      if (/\p{L}{2}/u.test(words) && !own.includes("// not translated")) problems.push(`${file}:${line} has a text of its own: "${m[1]}"`);
    }

if (!isCheck || problems.length) for (const g of gaps) console.log(`· ${g}`);
console.log(`${texts.length} texts in ${languages.length} languages`);
const isNew = process.argv.includes("--lenient");
for (const p of problems) console.error(`✗ ${p}`);
process.exit((problems.length && !isNew) || (process.argv.includes("--release") && gaps.length) ? 1 : 0);
