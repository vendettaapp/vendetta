import { expect, test } from "bun:test";
import { findUnlabeledButtons } from "./buttons";

test("finds icons without a label in Swift", () => {
  expect(findUnlabeledButtons("ios", 'Button { go() } label: { Image(systemName: "xmark").frame(width: 44) }')).toEqual([1]);
  expect(findUnlabeledButtons("ios", '\nMenu { a } label: {\n  HStack { Image(systemName: "xmark") }\n}\n.buttonStyle(.plain)')).toEqual([2]);
  expect(findUnlabeledButtons("ios", 'Button { } label: { Image(systemName: "xmark") }\n    .font(.body)\n    .accessibilityLabel(T.common.close)')).toEqual([]);
  expect(findUnlabeledButtons("ios", 'Button { } label: { Image(systemName: "xmark").accessibilityLabel("(") }')).toEqual([]);
  expect(findUnlabeledButtons("ios", 'Button { } label: { Image(systemName: "plus"); Text(T.common.add) }')).toEqual([]);
  expect(findUnlabeledButtons("ios", "Button { } label: { cell(option) }")).toEqual([]);
});

test("finds icons without a label in Kotlin", () => {
  expect(findUnlabeledButtons("android", "IconButton({ go() }) { Symbol(R.drawable.ic_close) }")).toEqual([1]);
  expect(findUnlabeledButtons("android", "\nBox(Modifier.size(44.dp).clickable(onClick = go), Alignment.Center) { Symbol(icon(a), size = 20.dp) }")).toEqual([2]);
  expect(findUnlabeledButtons("android", "Box(Modifier.clickable { go(1) }) { Symbol(R.drawable.ic_close, tint = red) }")).toEqual([1]);
  expect(findUnlabeledButtons("android", "IconButton({ go() }) { Symbol(R.drawable.ic_close, T.common.close, size = 18.dp) }")).toEqual([]);
  expect(findUnlabeledButtons("android", "Row(Modifier.clickable { go() }) { Symbol(R.drawable.ic_add); Text(T.common.add) }")).toEqual([]);
  expect(findUnlabeledButtons("android", "Row(Modifier.clickable { go() }.semantics { contentDescription = name }) { Symbol(R.drawable.ic_add) }")).toEqual([]);
});
