#!/usr/bin/env bun
// Writes the source that AltStore and SideStore read to install and update the app: altstore.ts TAG IPA NOTES > altstore.json
// Each release has it as a file, so https://github.com/vendettaapp/vendetta/releases/latest/download/altstore.json is always the newest.
import { readFileSync, statSync } from "node:fs";
import { join } from "node:path";

const root = join(import.meta.dir, "..");
const repository = "https://github.com/vendettaapp/vendetta";

/** The notes without Markdown, up to the part about installing. */
export function plainNotes(notes: string): string {
  return notes.split(/^#+ .*Install.*$/m)[0]!
    .replace(/\[([^\]]+)\]\([^)]*\)/g, "$1").replace(/\*\*|`/g, "").replace(/^#+ /gm, "").replace(/^- /gm, "• ").trim();
}

const strings = (xml: string) => [...xml.matchAll(/<key>(\w+UsageDescription)<\/key>\s*<string>([^<]*)<\/string>/g)].map(([, key, text]) => [key!, text!.replaceAll("&amp;", "&")]);

/** AltStore refuses an app that asks for more than its source says, so both lists come from the files that are in the app. */
export function altstoreSource(tag: string, size: number, notes: string, date: string) {
  const version = tag.replace(/^v/, "");
  const icon = `https://raw.githubusercontent.com/vendettaapp/vendetta/${tag}/ios/icon.png`;
  return {
    name: "Vendetta", subtitle: "A manga tracker and reader", website: repository, iconURL: icon, tintColor: "#DC2626",
    apps: [{
      name: "Vendetta", bundleIdentifier: "party.cleo.vendetta", developerName: "Cleover", subtitle: "A manga tracker and reader", iconURL: icon, tintColor: "#DC2626",
      category: "entertainment",
      localizedDescription: "Your manga library from the tracker you use, such as AniList, MyAnimeList, MangaBaka or Kitsu, each in its own style, with a full reader for your own files and servers. No ads, no analytics and no Vendetta account. Vendetta includes no sources and hosts no content.",
      versions: [{
        version, buildVersion: version, date, size, minOSVersion: "17.0", localizedDescription: plainNotes(notes),
        downloadURL: `${repository}/releases/download/${tag}/Vendetta-${tag}.ipa`,
      }],
      appPermissions: {
        entitlements: [...readFileSync(join(root, "ios/Vendetta.entitlements"), "utf8").matchAll(/<key>([^<]+)<\/key>/g)].map((key) => key[1]!),
        privacy: Object.fromEntries(strings(readFileSync(join(root, "ios/Info.plist"), "utf8"))),
      },
    }],
  };
}

if (import.meta.main) {
  const [tag, ipa, notes] = Bun.argv.slice(2);
  if (!tag || !ipa || !notes) throw new Error("altstore.ts TAG IPA NOTES");
  console.log(JSON.stringify(altstoreSource(tag, statSync(ipa).size, readFileSync(notes, "utf8"), new Date().toISOString()), null, 2));
}
