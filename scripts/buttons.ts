// Finds buttons that show an icon without a label. Screen readers only announce "button" for them.

/** Returns the index after the bracket that closes the one at `start`. */
const indexAfterBlock = (code: string, start: number) => {
  let depth = 0;
  for (let i = start; i < code.length; i++) {
    if ("({".includes(code[i]!)) depth++;
    else if (")}".includes(code[i]!) && --depth === 0) return i + 1;
  }
  return code.length;
};
/** Blanks out string literals and comments, because they can contain brackets. All indices stay the same. */
const maskStringsAndComments = (code: string) => code.replace(/"(?:\\.|[^"\\\n])*"|\/\/.*/g, (match) => (match[0] === '"' ? `"${"_".repeat(match.length - 2)}"` : " ".repeat(match.length)));
const lineNumber = (code: string, index: number) => code.slice(0, index).split("\n").length;

/** Finds `Button { … } label: { Image(…) }` without a text or an accessibility label, inside or in the modifiers after it. */
const findInSwift = (code: string) =>
  [...code.matchAll(/label: \{/g)].filter(({ index }) => {
    const end = indexAfterBlock(code, index + 7);
    const content = code.slice(index + 7, end);
    const modifiers = /^(?:\s*\.\w+(?:\([^\n]*\)|[^\n]*)?)*/.exec(code.slice(end))![0];
    const otherContent = content.replace(/\b(Image|RoundLabel|HStack|VStack|ZStack|Color|Circle|Rectangle|RoundedRectangle|Group)\(/g, "");
    return /\b(Image|RoundLabel)\(/.test(content) && !/accessibilityLabel/.test(content + modifiers) && !/\b[A-Z]\w*\(|\b(text|label|title|name)\b|\b[a-z]\w*(?<!\.\w*)\((?!\w+:)/.test(otherContent);
  });

/** Finds clickable composables whose only content is a `Symbol` without a description. */
const findInKotlin = (code: string) =>
  [...code.matchAll(/\.(clickable|pressable|combinedClickable)\b|\bIconButton\(/g)].filter(({ index, 0: match }) => {
    // Find the opening bracket of the call: the one around the modifier, or the one of `IconButton(`.
    let start = index;
    if (match[0] === ".") for (let depth = 0; start > 0; start--) {
      if (")}".includes(code[start]!)) depth++;
      else if ("({".includes(code[start]!) && depth-- === 0) break;
    } else start += match.length - 1;
    let end = indexAfterBlock(code, start);
    const hasContentBlock = code.startsWith(" {", end);
    if (hasContentBlock) end = indexAfterBlock(code, end + 1);
    const call = code.slice(start, end);
    const hasUnlabeledSymbol = /\bSymbol\((?:[^(),]|\([^()]*\))+(?=\)|, (?:Modifier|modifier|size|tint)\b|, \d)/.test(call);
    const otherContent = call.replace(/\b(Symbol|Icon|IconButton|Box|Row|Column|Spacer|Modifier|Color|RoundedCornerShape|PaddingValues|Role)\(/g, "");
    return hasUnlabeledSymbol && !/\b[A-Z]\w*\(|contentDescription|\blabel\b/.test(otherContent);
  });

/** Returns the line numbers of the unlabeled buttons in a file. */
export const findUnlabeledButtons = (platform: "ios" | "android", text: string) => {
  const code = maskStringsAndComments(text);
  return (platform === "ios" ? findInSwift(code) : findInKotlin(code)).map((m) => lineNumber(code, m.index));
};
