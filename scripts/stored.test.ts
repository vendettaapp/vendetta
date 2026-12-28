import { expect, test } from "bun:test";
import { listed, missing, namesNow } from "./stored";

test("every name that data is stored under is still read and written", () => {
  expect(missing(listed(), namesNow())).toEqual([]);
});

test("the list has every name", () => {
  expect(missing(namesNow(), listed())).toEqual([]);
});
