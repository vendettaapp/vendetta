# Texts and languages

Everything the app says is in `texts/`, one file for each language. English is the first; the others have the same keys.
Both apps and the core get their texts from there, so a text is changed once.

What a website says, such as the names of its sections and genres, belongs to the tracker's plugin and stays as the site
has it. Plugins learn the language of the app as `ctx.locale`.

## Changing a text

Change it in `texts/en.toml` and in the other languages, then run

    bun scripts/texts.ts

which writes `t.rs`, `T.swift` and `T.kt`. Every build runs it too. The key says what a text is for and stays the same.
`bun scripts/texts.ts --find "Crop Borders"` says which keys have a text.

## A new text

1. Look with `--find` whether there is one already that means the same *in the same place*. "Read" on a button and
   "Read" as a state are two texts, because most languages have two words for them.
2. Add it to the section of its screen in `texts/en.toml`:

       # Read out by a screen reader: this chapter has been read.
       is_read = "Read"
       back_to = "Back to {chapter}"
       more_answers = { one = "{count} more answer", other = "{count} more answers" }

   - A comment above it is for whoever translates it. Write one when a word alone doesn't say what it is.
   - Put whole sentences here, never parts that the code glues together. Other languages have another order.
   - Whatever depends on a number needs `{count}` and the forms, also when they are the same in English ("3 selected").
3. Use it:

   | | plain | with values | with a number |
   |---|---|---|---|
   | Swift | `T.chapters.isRead` | `T.reader.backTo(chapter: name)` | `T.comments.moreAnswers(3)` |
   | Kotlin | `T.chapters.isRead` | `T.reader.backTo(chapter = name)` | `T.comments.moreAnswers(3)` |
   | Rust | `t::chapters::IS_READ.get()` | `t::reader::back_to(name)` | `t::comments::more_answers(3)` |

   Several values go in the order of the alphabet, with the number first in the apps.
   In Rust, `t::chapters::IS_READ` itself is a `Text`, for tables that are made before the language is known. Never keep
   the words in a `static`, and never compare with them.

Dates, amounts and names of languages go through `Texts` (`Texts.locale`, `Texts.number`, `Texts.list`), so that they are in
the language of the app and not in that of the device.

The script fails for a text that nothing uses, for wrong values or forms, and for words written straight into the code.
`// not translated` at the end of a line allows one, such as a name.

## A new language

1. Copy `texts/en.toml` to `texts/<tag>.toml`, such as `sv.toml`, and translate it. `language_name` is what the language
   calls itself.
2. Unless it has the same forms for numbers as one that is there, add them to `FORMS` in `scripts/texts.ts` and to `form` in
   `texts.rs`, in the same order: `one`, `few`, `many`, `other`.
3. Run the script. It lists what lacks. A missing text shows in English.

The language is then in Settings › General, and devices that use it start with it.

Only add a language that someone who speaks it well has read.

## How it should sound

Vendetta is an app to keep track of manga, manhwa and manhua and to read them. It speaks briefly, plainly and calmly, like
a well-made app of the system. Translate what a text means, not its words: someone who grew up with the language should
not notice that it was English once.

- Use the words that Apple and Google use in that language for things of the system (Done, Cancel, Settings, Face ID, App
  Switcher, "Hold", "Swipe"), and those that manga readers use for the rest: Mihon, AniList and the sites of that language
  show which. Where readers say "manga", "webtoon" or "scanlation" as is, so do we.
- English writes Buttons Like This. Only do so where the language does.
- Address the reader the way that iOS does in that language, the same everywhere (German: du; French: vous; Russian: вы in
  lower case; Ukrainian: ви; Japanese: です・ます in sentences, short nouns on buttons; Korean: 하세요 style). Where it
  can be avoided, don't address at all. Avoid words that take the reader to be a man or a woman.
- Short stays short. Tabs, buttons of the reader and rows of settings have as much room as in English, about 1.3 times that
  at most. Explanations can be as long as they need.
- One word for one thing, everywhere: series, chapter, volume, library, tracker, source, repository, cover, strip, page,
  section, backup. Decide these first. "Source" is a place to read chapters from, never an "extension".
- A title that ends with … opens something; keep it (Japanese and Chinese also write …). Keep `{names}` as they are, but
  put them where the sentence needs them. Names in {…} can't be inflected, so build the sentence so that they don't have to
  ("Series with {genre}" → "Серії з жанром «{genre}»").
- Punctuation and quotation marks are those of the language: „…“, « … », «…», 「…」, “…”.
