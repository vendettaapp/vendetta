import { expect, test } from "bun:test";
import { altstoreSource, plainNotes } from "./altstore";

test("the source has what AltStore checks in the app", () => {
  const app = altstoreSource("v1.2.3", 5, "Hi", "2026-01-01").apps[0]!;
  expect(app.versions[0]).toMatchObject({ version: "1.2.3", buildVersion: "1.2.3", size: 5, downloadURL: "https://github.com/vendettaapp/vendetta/releases/download/v1.2.3/Vendetta-v1.2.3.ipa" });
  expect(app.appPermissions.entitlements).toEqual(["com.apple.security.application-groups"]);
  expect(Object.keys(app.appPermissions.privacy)).toContain("NSFaceIDUsageDescription");
});

test("the notes have no Markdown and end before the files", () => {
  expect(plainNotes("Big.\n\n### ✨ New\n\n- **One:** [here](https://a.example)\n\n### 📦 Install\n\nfile")).toBe("Big.\n\n✨ New\n\n• One: here");
});
