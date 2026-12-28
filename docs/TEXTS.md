# Texts and languages

All texts of the apps are in `texts/`, with one file for each language. English is the main language, and the other files have the same
keys. Both apps and the core use these files, so you only change a text once.

Texts that come from a website, such as the names of its sections and genres, belong to the tracker plugin and are shown in the language
of the website. Plugins can read the language of the app from `ctx.locale`.

## Changing a text

Change the text in `texts/en.toml` and in the other languages, then run

    bun scripts/texts.ts

This generates `t.rs`, `T.swift` and `T.kt`. These files aren't in git, and every build generates them again. The key describes the purpose
of a text and doesn't change. To find the key of a text, run `bun scripts/texts.ts --find "Crop Borders"`.

## Adding a text

1. Use `--find` to check whether the same text already exists *with the same meaning*. "Read" on a button and "Read" as a status are two
   texts, because most languages use different words for them.
2. Add the text to the section of its screen in `texts/en.toml`:

       # Read out by a screen reader: this chapter has been read.
       is_read = "Read"
       back_to = "Back to {chapter}"
       more_answers = { one = "{count} more answer", other = "{count} more answers" }

   - Comments are for translators. Add one if the text is ambiguous without context.
   - Write complete sentences. Don't join parts of a sentence in the code, because the word order differs between languages.
   - A text that contains a number needs `{count}` and plural forms, even if they are the same in English ("3 selected").
3. Use the text:

   | | Text | With placeholders | With a number |
   |---|---|---|---|
   | Swift | `T.chapters.isRead` | `T.reader.backTo(chapter: name)` | `T.comments.moreAnswers(3)` |
   | Kotlin | `T.chapters.isRead` | `T.reader.backTo(chapter = name)` | `T.comments.moreAnswers(3)` |
   | Rust | `t::chapters::IS_READ.get()` | `t::reader::back_to(name)` | `t::comments::more_answers(3)` |

   Several placeholders are passed in alphabetical order. In the apps, the number comes first.
   In Rust, `t::chapters::IS_READ` is a `Text`, which can be used in constants before the language is known. Never store the result of
   `get()` in a `static`, and never compare it with other strings.

Use `Texts` to format dates, numbers and the names of languages (`Texts.locale`, `Texts.number`, `Texts.list`), so that they appear in the
language of the app instead of the language of the device.

The script fails if a text is unused, if placeholders or plural forms are wrong, and if the code of an app contains a hardcoded text. Add
`// not translated` at the end of a line to allow a hardcoded text, such as a name.

## Adding a language

1. Copy `texts/en.toml` to `texts/<tag>.toml`, for example `sv.toml`, and translate it. `language_name` is the name of the language in the
   language itself.
2. Add the plural forms of the language to `FORMS` in `scripts/texts.ts` and to `form` in `texts.rs`, in the same order: `one`, `few`,
   `many`, `other`.
3. Run the script. It lists missing translations. The app shows them in English.

The language then appears in Settings › General, and is the default on devices that use it.

Only add a language if a fluent speaker has reviewed the translation.

## Style

Vendetta is an app to track and read manga, manhwa and manhua. Its texts are short, clear and calm, like those of a well-made system app.
Translate the meaning of a text instead of its words, so that it doesn't read like a translation.

- For system features, use the terms that Apple and Google use in the language (Done, Cancel, Settings, Face ID, App Switcher, "Hold",
  "Swipe"). For everything else, use the terms of manga readers, as in Mihon, on AniList and on websites in the language. Keep words such as
  "manga", "webtoon" or "scanlation" if readers use them untranslated.
- Only capitalize Titles and Buttons Like This in English, or if it is usual in the language.
- Address the user the way iOS does in the language, and do so consistently (German: du; French: vous; Russian: вы in lower case;
  Ukrainian: ви; Japanese: です・ます in sentences, short nouns on buttons; Korean: 하세요 style). Avoid addressing the user where possible,
  and avoid words that assume a gender.
- Keep short texts short. Tabs, buttons in the reader and rows in the settings can be at most about 1.3 times as long as in English.
  Explanations can be longer.
- Use one term for each concept everywhere: series, chapter, volume, library, tracker, source, repository, cover, strip, page, section,
  backup. Decide on these terms first. A "source" is where chapters come from. Never call it an "extension".
- Titles that end with … open something. Keep the … (also in Japanese and Chinese). Don't change `{names}`, but move them to the right
  position in the sentence. Placeholders can't be inflected, so phrase the sentence to avoid it ("Series with {genre}" → "Серії з жанром
  «{genre}»").
- Use the punctuation and quotation marks of the language: „…“, « … », «…», 「…」, “…”.
