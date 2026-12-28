import { expect, test } from "bun:test";
import { computerName, format, parse } from "./log-server";

test("entries are printed with their device once", () => {
  const entry = { device: "Vendetta 1 on a phone", at: new Date(2026, 0, 2, 3, 4, 5, 6).getTime(), level: "problem", area: "downloads", text: "It failed\nbecause" };
  expect(format(entry, undefined, false)).toBe(`== Vendetta 1 on a phone\n03:04:05.006 PROBLEM downloads     It failed\n${" ".repeat(35)}because`);
  expect(format({ ...entry, level: "normal", text: "x" }, entry.device, false)).toBe("03:04:05.006         downloads     x");
  expect(format({ device: entry.device, repeats: 2, count: 9, lastAt: entry.at }, entry.device, false)).toContain("the last 2 together ×9, last at 03:04:05.006");
});

test("what others send can't control the terminal or stop the server", () => {
  expect(format({ at: 0, level: "\x1b[2J", area: "x", text: "a\x1b]0;b\x07\rc" }, undefined, false)).not.toMatch(/[\x1b\x07\r]/);
  expect(parse('{"text":"a"}\nnothing\n[1]\nnull\n{"text":"b"}\n').map((line) => line.text)).toEqual(["a", "b"]);
});

test("the computer has a name that says nothing about it", () => {
  expect(computerName()).toMatch(/^[0-9a-f]{64}$/);
  expect(computerName()).toBe(computerName());
});
