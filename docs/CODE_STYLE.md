# Names and comments

Code here should read like any other well-kept project in its language: someone who knows Rust, Swift or Kotlin, but not Vendetta,
should find their way without learning a private vocabulary.

## Names

- Use the word that programmers, or Mihon and Aidoku, already use for a thing. Don't describe it in a phrase or invent one:
  `custom_brightness`, not `own_brightness`; `undo`, not `take_back`; `is_expired`, not `is_old`; `fetch_series`, not `ask_for_series`.
- A function says what it does with a verb and, where that isn't obvious from its arguments, an object: `parse_date`, `mark_chapters_read`.
  Swift and Kotlin read the type of the receiver along, so `session.restore()` is enough there.
- A value says what it is: `cover_url`, `unread_count`, `retry_delay`. No bare `it`, `all`, `new`, `there`, `what`, `one` outside a line or two.
- Booleans start with `is`, `has`, `can`, `should`, or a verb such as `shows` and `allows`, and are never negated.
- One thing has one name in the core, both apps, the texts and the specification. These are settled:

  | Name | Not | What it is |
  |---|---|---|
  | `user` | reader, someone, they | whoever uses the app |
  | `reader` | | the screen that shows pages |
  | `custom…` | own | made or set by the user |
  | `default` | usual | what counts without a choice |
  | `restore`, `reset`, `undo` | give back, take back, go back | from a backup; to the default; the last change |
  | `long_strip` | strip | pages below each other without end, as in webtoons |
  | `fetch`, `load`, `read` | ask, get, look for | over the network; from the database or a file; plain access |
  | `cached`, `saved`, `stored` | kept, known, remembered | can be made again; the user wanted it; in the database |
  | `pending` | waiting | not sent or not done yet |
  | `extension` | | in code only, the installed package that provides a `source`. Texts always say "source" |
  | `site check`, `clearance` | pass | the page that asks whether you are human; the cookies it leaves |
  | `group` | | scanlation group |
  | `image`, `bitmap` | picture | |
  | `url` | address | except for the address of a server that the user types |
  | `request`, `response` | ask, answer | |
  | `generated` | made | written by a script |
  | `source`, `tracker`, `chapter`, `series`, `library` | | as in the texts |

- Code, comments and documentation use American spelling (`color`, `license`), like the platforms' own interfaces.
- What is stored or sent keeps its name: columns, JSON fields, settings' ids, plugin functions and their fields. Rename the code around it and
  leave the stored name in an attribute (`#[serde(rename = "…")]`).
- Tests say what they check: `restoring_keeps_newer_progress`, not `what_is_newer_stays_here`.

## Comments

- Say why, or what isn't visible: a limit, a bug in a system, an order that matters, a unit. If a better name makes a comment needless, rename.
- Write a plain sentence with a subject that names the thing. "Covers that no widget uses are deleted." and not "Those that nobody needs go."
  "The user" is the user, "the chapter" is the chapter. `it`, `one`, `that` only where the sentence before names it.
- Use the usual terms: cache, thread, lock, transaction, race, debounce, offset, index, callback, fallback, retry.
- A doc comment starts with what the item is or does, in one line. Types and exported functions have one unless the name says it all.
- No comment that repeats the code, tells its history, or is a riddle or a joke.
- Section comments (`// Chapters`) only in long files.

## Commits

The first line is an instruction of at most 72 characters: `Fix crash when a day repeats at the end of summer time`. Details go below, after an empty line.
