#!/usr/bin/env bun
// Generates code for the core and both apps from texts/*.toml. See docs/TEXTS.md.
//   bun scripts/texts.ts             writes the generated files and reports errors and missing translations
//   bun scripts/texts.ts --check     writes nothing and fails when a generated file is out of date
//   bun scripts/texts.ts --release   also fails when a translation is missing
//   bun scripts/texts.ts --lenient   reports errors without failing
//   bun scripts/texts.ts swift       checks the code of only one app for hardcoded texts, `swift` or `kotlin`
//   bun scripts/texts.ts --find "Crop Borders"   prints the keys whose text contains this
import { Glob } from "bun";
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";

const root = join(import.meta.dir, "..");
type Entry = string | Record<string, string>;
type Table = Record<string, Record<string, Entry>>;

/** The plural forms of each language, in the same order as in `form` in core/…/texts.rs. */
const FORMS: Record<string, string[]> = {
  en: ["one", "other"], de: ["one", "other"], es: ["one", "other"], it: ["one", "other"], fr: ["one", "other"], "pt-BR": ["one", "other"],
  ru: ["one", "few", "many"], uk: ["one", "few", "many"], pl: ["one", "few", "many"],
  ja: ["other"], ko: ["other"], "zh-Hans": ["other"], "zh-Hant": ["other"],
};
const FORM_SEPARATOR = "\u001f";

const problems: string[] = [], missingTexts: string[] = [];
const readTable = (language: string): Table => {
  try { return Bun.TOML.parse(readFileSync(join(root, `texts/${language}.toml`), "utf8")) as Table; }
  catch (e) { problems.push(`texts/${language}.toml can't be read: ${e}`); return {}; }
};
const files = [...new Glob("*.toml").scanSync(join(root, "texts"))].map((f) => f.slice(0, -5)).sort();
const languages = ["en", ...files.filter((f) => f !== "en")];
for (const l of languages) if (!FORMS[l]) problems.push(`${l} has no plural forms in scripts/texts.ts and texts.rs`);

const english = readTable("en");
/** The names of the placeholders in a text, such as `count` in "{count} chapters". */
const findPlaceholders = (e: Entry): string[] => [...new Set((typeof e === "string" ? [e] : Object.values(e)).flatMap((t) => [...t.matchAll(/\{(\w+)\}/g)].map((m) => m[1]!)))].sort();
type Text = { section: string; name: string; entry: Entry; placeholders: string[] };
const texts: Text[] = Object.entries(english).flatMap(([section, entries]) => Object.entries(entries).map(([name, entry]) => ({ section, name, entry, placeholders: findPlaceholders(entry) })));

if (process.argv.includes("--find")) {
  const query = process.argv[process.argv.indexOf("--find") + 1]!.toLowerCase();
  for (const t of texts) if (JSON.stringify(t.entry).toLowerCase().includes(query)) console.log(`${t.section}.${t.name} = ${JSON.stringify(t.entry)}`);
  process.exit();
}

/** Joins the plural forms of a text into one string, which `Text` in the core splits again. */
const joinForms = (language: string, key: string, entry: Entry): string => {
  if (typeof entry === "string") return entry;
  const forms = FORMS[language] ?? ["other"];
  for (const f of forms) if (!entry[f]) problems.push(`${language}: ${key} has no "${f}" form`);
  for (const f of Object.keys(entry)) if (!forms.includes(f)) problems.push(`${language}: ${key} has the form "${f}", which doesn't exist in this language`);
  return forms.map((f) => entry[f] ?? "").join(FORM_SEPARATOR);
};
const tables = languages.map((language) => {
  const translations = language === "en" ? english : readTable(language);
  let missing = 0;
  const list = texts.map(({ section, name, entry, placeholders: expected }) => {
    const key = `${section}.${name}`, translation = translations[section]?.[name];
    if (translation === undefined || translation === "") { missing++; return undefined; }
    if (typeof translation !== typeof entry) { problems.push(`${language}: ${key} should ${typeof entry === "string" ? "be a single text" : "have plural forms"}`); return undefined; }
    // A single form may leave out a placeholder, as in "One chapter", so all forms are checked together.
    const actual = findPlaceholders(translation);
    if (actual.join() !== expected.join()) problems.push(`${language}: ${key} has the placeholders {${actual.join("}, {")}}, but English has {${expected.join("}, {")}}`);
    return joinForms(language, key, translation);
  });
  for (const [section, entries] of Object.entries(translations)) for (const name of Object.keys(entries)) if (!english[section]?.[name]) problems.push(`${language}: ${section}.${name} is missing from en.toml`);
  if (missing) missingTexts.push(`${language} lacks ${missing} of ${texts.length} texts`);
  return { language, list };
});

const toCamelCase = (name: string) => name.replace(/_(\w)/g, (_, l: string) => l.toUpperCase());
const quoteForKotlin = (text: string) => JSON.stringify(text).replaceAll(FORM_SEPARATOR, "\\u001f");
const quoteForRust = (text: string) => JSON.stringify(text).replace(/\\u([0-9a-f]{4})/g, "\\u{$1}").replaceAll(FORM_SEPARATOR, "\\u{1f}");
const quoteForSwift = (text: string) => quoteForKotlin(text).replace(/\\u([0-9a-f]{4})/g, "\\u{$1}");
/** The English text on one line, for the doc comment of the generated code. */
const describeText = (e: Entry) => (typeof e === "string" ? e : e.other ?? "").replace(/\s*\n\s*/g, " ");
const isPlural = (t: Text) => typeof t.entry !== "string";
/** The parameters of the generated function. Plural texts always need `count` to select the form, even if they don't show it. */
const parametersOf = (t: Text) => (isPlural(t) && !t.placeholders.includes("count") ? ["count", ...t.placeholders] : t.placeholders);
const RUST_KEYWORDS = new Set("as break const continue else enum extern false fn for if impl in let loop match mod move mut pub ref return self static struct super trait true type unsafe use where while async await dyn box try yield final abstract virtual override macro".split(" "));
const SWIFT_KEYWORDS = new Set("as associatedtype break case catch class continue default defer deinit do else enum extension false fileprivate for func guard if import in init inout internal is let nil open operator private protocol public repeat rethrows return self static struct subscript super switch throw throws true try typealias var where while Any Self Type".split(" "));
const KOTLIN_KEYWORDS = new Set("as break class continue do else false for fun if in interface is null object package return super this throw true try typealias typeof val var when while".split(" "));
/** Puts a name in backticks if it is a keyword. */
const escapeName = (keywords: Set<string>, name: string) => (keywords.has(name) ? `\`${name}\`` : name);
const sections = [...new Set(texts.map((t) => t.section))].map((s) => ({ section: s, entries: texts.map((t, i) => ({ ...t, i })).filter((t) => t.section === s) }));
const NOTE = "Made by scripts/texts.ts from texts/*.toml. Don't edit it.";

const rust = [
  `//! ${NOTE}`, "#![allow(dead_code)]", "", "use std::fmt::Display;", "", "use crate::texts::{Text, fill};", "",
  `pub(crate) const COUNT: usize = ${texts.length};`,
  `pub(crate) static TABLES: &[(&str, [&str; COUNT])] = &[`,
  ...tables.map(({ language, list }) => `    ("${language}", [\n${list.map((t, i) => `        ${quoteForRust(t ?? tables[0]!.list[i]!)},`).join("\n")}\n    ]),`),
  "];",
  ...sections.flatMap(({ section, entries }) => [
    "", `pub(crate) mod ${RUST_KEYWORDS.has(section) ? `r#${section}` : section} {`, "    use super::*;",
    ...entries.flatMap((t) => {
      const doc = `    /// ${describeText(t.entry)}`;
      if (!parametersOf(t).length) return [doc, `    pub(crate) const ${t.name.toUpperCase()}: Text = Text(${t.i});`];
      const params = parametersOf(t).map((h) => (h === "count" ? "count: u64" : `${h}: impl Display`)).join(", ");
      return [doc, `    pub(crate) fn ${RUST_KEYWORDS.has(t.name) ? `r#${t.name}` : t.name}(${params}) -> String {`, `        fill(${t.i}, ${isPlural(t) ? "Some(count)" : "None"}, &[${t.placeholders.map((h) => `("${h}", &${h})`).join(", ")}])`, "    }"];
    }),
    "}",
  ]), "",
].join("\n");

const swift = [
  `// ${NOTE}`, "// swiftlint:disable all", "", "/// The texts of the app in the current language. The names are the same on Android and in the core.", "nonisolated enum T {",
  ...sections.flatMap(({ section, entries }) => [
    `    enum ${escapeName(SWIFT_KEYWORDS, toCamelCase(section))} {`,
    ...entries.map((t) => {
      const name = escapeName(SWIFT_KEYWORDS, toCamelCase(t.name)), doc = `        /// ${describeText(t.entry)}\n`;
      if (!parametersOf(t).length) return `${doc}        static var ${name}: String { Texts.get(${t.i}) }`;
      const params = [...parametersOf(t)].sort((a, b) => Number(b === "count") - Number(a === "count"));
      return `${doc}        static func ${name}(${params.map((h) => (h === "count" ? "_ count: some BinaryInteger" : `${toCamelCase(h)}: some CustomStringConvertible`)).join(", ")}) -> String { Texts.get(${t.i}, ${isPlural(t) ? "count" : "nil as Int?"}, [${params.map((h) => `"${h}": ${h === "count" ? "Texts.number(count)" : `${toCamelCase(h)}.description`}`).join(", ")}]) }`;
    }),
    "    }",
  ]), "}", "",
].join("\n");

const kotlin = [
  `// ${NOTE}`, `@file:Suppress("ClassName", "RemoveRedundantBackticks", "RedundantVisibilityModifier")`, "", "package party.cleo.vendetta.app", "",
  "/** The texts of the app in the current language. The names are the same on iOS and in the core. */", "object T {",
  ...sections.flatMap(({ section, entries }) => [
    `    object ${escapeName(KOTLIN_KEYWORDS, toCamelCase(section))} {`,
    ...entries.map((t) => {
      const name = escapeName(KOTLIN_KEYWORDS, toCamelCase(t.name)), doc = `        /** ${describeText(t.entry).replaceAll("*/", "* /")} */\n`;
      if (!parametersOf(t).length) return `${doc}        val ${name}: String get() = Texts.get(${t.i})`;
      const params = [...parametersOf(t)].sort((a, b) => Number(b === "count") - Number(a === "count"));
      return `${doc}        fun ${name}(${params.map((h) => (h === "count" ? "count: Number" : `${toCamelCase(h)}: Any`)).join(", ")}): String = Texts.get(${t.i}, ${isPlural(t) ? "count" : "null"}, ${params.map((h) => `"${h}" to ${h === "count" ? "Texts.number(count)" : `${toCamelCase(h)}.toString()`}`).join(", ")})`;
    }),
    "    }",
  ]), "}", "",
].join("\n");

const generatedFiles: [string, string][] = [
  ["core/crates/vendetta-core/src/texts/t.rs", rust],
  ["ios/Sources/Vendetta/App/T.swift", swift],
  ["android/app/src/main/kotlin/party/cleo/vendetta/app/T.kt", kotlin],
];
// The texts that iOS shows when it asks for a permission.
const PERMISSION_TEXTS: Record<string, string> = { local_network: "NSLocalNetworkUsageDescription", photos: "NSPhotoLibraryAddUsageDescription", face_id: "NSFaceIDUsageDescription", camera: "NSCameraUsageDescription" };
for (const { language, list } of tables) {
  const lines = texts.flatMap((t, i) => (t.section === "ios_asks" && PERMISSION_TEXTS[t.name] ? [`${PERMISSION_TEXTS[t.name]} = ${JSON.stringify(list[i] ?? tables[0]!.list[i]!)};`] : []));
  generatedFiles.push([`ios/Languages/${language}.lproj/InfoPlist.strings`, `/* ${NOTE} */\n${lines.join("\n")}\n`]);
}
// The app extensions on iOS are separate executables without the core, so they need their own strings.
const EXTENSION_TEXTS: Record<string, Record<string, string>> = {
  WidgetLanguages: { reading: "lists.continue_reading", new: "settings.new_chapters", open_app: "ios_widgets.open_app", not_shared: "ios_widgets.not_shared" },
  ShareLanguages: { open_yourself: "ios_share.open_yourself", copy: "common.copy", close: "common.close" },
};
for (const [folder, names] of Object.entries(EXTENSION_TEXTS)) for (const { language, list } of tables) {
  const lines = Object.entries(names).map(([id, key]) => {
    const i = texts.findIndex((t) => `${t.section}.${t.name}` === key);
    return `${id} = ${JSON.stringify(list[i] ?? tables[0]!.list[i]!)};`;
  });
  generatedFiles.push([`ios/${folder}/${language}.lproj/Localizable.strings`, `/* ${NOTE} */\n${lines.join("\n")}\n`]);
}
// The names of the widgets in the Android manifest, which Android shows in its widget picker.
const MANIFEST_TEXTS: Record<string, string> = { widget_reading: "lists.continue_reading", widget_new: "settings.new_chapters" };
for (const { language, list } of tables) {
  const [name, region] = language.split("-");
  const folder = language === "en" ? "values" : `values-${!region ? name : region.length === 2 ? `${name}-r${region}` : `b+${name}+${region}`}`;
  const lines = Object.entries(MANIFEST_TEXTS).map(([id, key]) => {
    const i = texts.findIndex((t) => `${t.section}.${t.name}` === key);
    return `    <string name="${id}">${String(list[i] ?? tables[0]!.list[i]!).replace(/'/g, "\\'")}</string>`;
  });
  generatedFiles.push([`android/app/src/main/res/${folder}/names.xml`, `<?xml version="1.0" encoding="utf-8"?>\n<!-- ${NOTE} -->\n<resources>\n${lines.join("\n")}\n</resources>\n`]);
}
const plist = readFileSync(join(root, "ios/Info.plist"), "utf8");
generatedFiles.push(["ios/Info.plist", plist.replace(/(CFBundleLocalizations<\/key><array>).*?(<\/array>)/, (_, a, b) => a + languages.map((l) => `<string>${l}</string>`).join("") + b)]);
const isCheck = process.argv.includes("--check");
for (const [file, code] of generatedFiles) {
  const path = join(root, file);
  if (existsSync(path) && readFileSync(path, "utf8") === code) continue;
  if (isCheck && !file.match(/\/[tT]\.(rs|swift|kt)$/)) problems.push(`${file} is out of date. Run bun scripts/texts.ts`);
  else if (!problems.length) { mkdirSync(dirname(path), { recursive: true }); writeFileSync(path, code); }
}

// Report unused texts, and texts that are hardcoded in the apps.
const readSources = (folder: string, files: string, skip: string) => existsSync(join(root, folder)) ? [...new Glob(files).scanSync(join(root, folder))].filter((f) => !`/${f}`.endsWith(skip)).map((f) => ({ file: f, text: readFileSync(join(root, folder, f), "utf8") })) : [];
const sources = { rust: readSources("core/crates/vendetta-core/src", "**/*.rs", "/t.rs"), swift: readSources("ios/Sources/Vendetta", "**/*.swift", "/T.swift"), kotlin: readSources("android/app/src/main/kotlin", "**/*.kt", "/T.kt") };
const joined = { rust: sources.rust.map((s) => s.text).join("\n"), apps: [...sources.swift, ...sources.kotlin].map((s) => s.text).join("\n").replaceAll("`", "") };
const usedInCore = new Set([...joined.rust.matchAll(/\bt::(?:r#)?([a-z_]+)::(?:r#)?([A-Za-z_0-9]+)/g)].map((m) => `${m[1]}.${m[2]!.toLowerCase()}`));
const usedInApps = new Set([...joined.apps.matchAll(/\bT\s*\.\s*(\w+)\s*\.\s*(\w+)/g)].map((m) => `${m[1]}.${m[2]}`));
for (const t of texts) if (!["ios_asks", "ios_widgets", "ios_share"].includes(t.section) && !usedInCore.has(`${t.section}.${t.name}`) && !usedInApps.has(`${toCamelCase(t.section)}.${toCamelCase(t.name)}`)) problems.push(`${t.section}.${t.name} is unused`);
const literal = {
  swift: /\b(?:(?:Text|Button|Label|Toggle|Section|Picker|Menu|TextField|SecureField|LabeledContent|ContentUnavailableView|navigationTitle|confirmationDialog|alert|accessibilityLabel|accessibilityHint|accessibilityValue|ProgressView|Link|NavigationLink|DisclosureGroup)\(|(?:title|subtitle|message|prompt|placeholder)\s*:)\s*"((?:[^"\\]|\\.)*)"/g,
  kotlin: /\b(?:Text|BasicText|showSnackbar|makeText\([^,"]*,|(?:contentDescription|label|title|subtitle|message|text|placeholder|supportingText)\s*=)\s*\(?\s*"((?:[^"\\\n]|\\.)*)"/g,
};
// The build of one app skips the code of the other one.
for (const kind of (["swift", "kotlin"] as const).filter((k) => !["swift", "kotlin"].some((o) => o !== k && process.argv.includes(o))))
  for (const { file, text } of sources[kind])
    for (const m of text.matchAll(literal[kind])) {
      // Only the literal words count, without URLs, interpolated values and escape sequences.
      const words = m[1]!.replace(/^https?:\/\/\S*/, "").replace(/\\\((?:[^()]|\((?:[^()]|\([^()]*\))*\))*\)|\$\{[^}]*\}|\$\w+/g, "").replace(/\\./g, "");
      const line = text.slice(0, m.index).split("\n").length;
      const sourceLine = text.split("\n")[line - 1] ?? "";
      if (/\p{L}{2}/u.test(words) && !sourceLine.includes("// not translated")) problems.push(`${file}:${line} has a hardcoded text: "${m[1]}"`);
    }

if (!isCheck || problems.length) for (const g of missingTexts) console.log(`· ${g}`);
console.log(`${texts.length} texts in ${languages.length} languages`);
const isLenient = process.argv.includes("--lenient");
for (const p of problems) console.error(`✗ ${p}`);
process.exit((problems.length && !isLenient) || (process.argv.includes("--release") && missingTexts.length) ? 1 : 0);
