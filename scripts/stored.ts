#!/usr/bin/env bun
// Reads from the core's source under which names its types are stored and sent: in the database, backups, settings, and to plugins.
// spec/stored-names.json lists them, and `bun test ./scripts` fails when one of them is gone, as older data couldn't be read then.
//   bun scripts/stored.ts            adds new names to the list
//   bun scripts/stored.ts --replace  writes the list anew, for a name that really should go
import { Glob } from "bun";
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";

export type Names = Record<string, string[]>;
type Attributes = { serde: string; derives: string; end: number };

const root = join(import.meta.dir, "..");
const list = join(root, "spec/stored-names.json");
const TOKEN = /\/\/[^\n]*|\/\*[^]*?\*\/|b?r(#*)"[^]*?"\1|b?"(?:\\.|[^"\\])*"|b?'(?:\\.[^']*|[^'\\])'|'[A-Za-z_]\w*|[A-Za-z_]\w*|\d[\w.]*|::|->|=>|\S/g;
const CLOSE = ")]}";

const pascal = (name: string) => name.replace(/(?:^|_)(\w)/g, (_, letter: string) => letter.toUpperCase());
const camel = (name: string) => pascal(name).replace(/^\w/, (letter) => letter.toLowerCase());
/** What serde makes of a name of the code. */
function styled(name: string, style: string | undefined): string {
  if (style === undefined) return name;
  if (style === "camelCase") return camel(name);
  if (style === "PascalCase") return pascal(name);
  if (style === "lowercase") return name.toLowerCase();
  throw new Error(`stored.ts doesn't know the style ${style}`);
}
const value = (serde: string, key: string) => serde.match(new RegExp(`(?:^|[ ,(])${key} = "([^"]*)"`))?.[1];

function namesIn(code: string, found: (type: string, names: string[]) => void) {
  const tokens = [...code.matchAll(TOKEN)].map((m) => m[0]).filter((t) => !t.startsWith("//") && !t.startsWith("/*"));
  const after = (start: number) => {
    let depth = 0;
    for (let i = start; i < tokens.length; i++) {
      if ("([{".includes(tokens[i]!)) depth++;
      else if (CLOSE.includes(tokens[i]!) && --depth === 0) return i + 1;
    }
    return tokens.length;
  };
  const attributes = (i: number): Attributes => {
    const all = { serde: "", derives: "", end: i };
    while (tokens[all.end] === "#" && tokens[all.end + 1] === "[") {
      const end = after(all.end + 1);
      const text = tokens.slice(all.end + 3, end - 1).join(" ");
      if (tokens[all.end + 2] === "serde") all.serde += ` ${text}`;
      if (tokens[all.end + 2] === "derive") all.derives += text;
      all.end = end;
    }
    return all;
  };
  /** The stored names of `name: Type` or variants between two places. */
  const members = (start: number, end: number, style: string | undefined, fieldStyle: string | undefined): string[] => {
    const names: string[] = [];
    for (let i = start; i < end; ) {
      const { serde, end: from } = attributes(i);
      i = from;
      if (tokens[i] === "pub") i = tokens[i + 1] === "(" ? after(i + 1) : i + 1;
      if (i >= end) break;
      const name = value(serde, "rename") ?? styled(tokens[i]!, value(serde, "rename_all") ?? style);
      const isSkipped = /\bskip\b(?!_)/.test(serde);
      if (/\bflatten\b/.test(serde)) names.push(`(${name})`);
      else if (!isSkipped) names.push(name, ...[...serde.matchAll(/\balias = "([^"]*)"/g)].map((m) => m[1]!));
      if (tokens[i + 1] === "{") names.push(...members(i + 2, after(i + 1) - 1, fieldStyle, undefined).map((field) => `${name}.${field}`));
      for (let angles = 0; i < end && (tokens[i] !== "," || angles > 0); i++) {
        if ("([{".includes(tokens[i]!)) i = after(i) - 1;
        else if (tokens[i] === "<") angles++;
        else if (tokens[i] === ">") angles--;
      }
      i++;
    }
    return names;
  };
  const body = (name: string, open: number, serde: string) => {
    const [tag, content] = [value(serde, "tag"), value(serde, "content")];
    const names = members(open + 1, after(open) - 1, value(serde, "rename_all"), value(serde, "rename_all_fields"));
    found(name, [...(tag ? [`tag ${tag}`] : []), ...(content ? [`content ${content}`] : []), ...names]);
  };
  for (let i = 0; i < tokens.length; ) {
    // Macros that make enums of what stands in them, see `choices!` and `looks!`.
    if ((tokens[i] === "choices" || tokens[i] === "looks") && tokens[i + 1] === "!" && tokens[i + 2] === "{") {
      const serde = tokens[i] === "choices" ? 'rename_all = "camelCase"' : "";
      const end = after(i + 2) - 1;
      for (i += 3; i < end; ) {
        const { end: name } = attributes(i);
        body(tokens[name]!, name + 1, serde);
        i = after(name + 1);
      }
      continue;
    }
    const { serde, derives, end } = attributes(i);
    if (end === i) {
      i++;
      continue;
    }
    i = end;
    if (!/\b(Serialize|Deserialize)\b/.test(derives)) continue;
    if (tokens[i] === "pub") i = tokens[i + 1] === "(" ? after(i + 1) : i + 1;
    if (tokens[i] !== "struct" && tokens[i] !== "enum") continue;
    let open = i + 2;
    while (!"{(;".includes(tokens[open]!)) open++;
    if (tokens[open] === "{") body(tokens[i + 1]!, open, serde);
    i = open;
  }
}

export function namesNow(): Names {
  const names: Names = {};
  const folder = join(root, "core/crates/vendetta-core/src");
  for (const file of [...new Glob("**/*.rs").scanSync(folder)].sort())
    namesIn(readFileSync(join(folder, file), "utf8"), (type, own) => {
      if (type.includes("$")) return;
      names[type] = [...new Set([...(names[type] ?? []), ...own])].sort();
    });
  return Object.fromEntries(Object.entries(names).sort(([a], [b]) => (a < b ? -1 : 1)));
}
export const listed = (): Names => (existsSync(list) ? JSON.parse(readFileSync(list, "utf8")) : {});
/** What the list has and the code doesn't. */
export const missing = (names: Names, now: Names) => Object.entries(names).flatMap(([type, own]) => own.filter((name) => !now[type]?.includes(name)).map((name) => `${type}: ${name}`));

if (import.meta.main) {
  const [names, now] = [listed(), namesNow()];
  const gone = process.argv.includes("--replace") ? [] : missing(names, now);
  if (gone.length) {
    console.error(`These names of stored data are gone. Keep them with #[serde(rename = "…")]:\n${gone.join("\n")}`);
    process.exit(1);
  }
  writeFileSync(list, `${JSON.stringify(now, null, 2)}\n`);
}
