# One app on two platforms

iPhone and Android should have the same features, in the same places, with the same words. This is how that stays true
without anyone having to remember it.

## Who decides what

| Decided in | What | How it stays the same |
|---|---|---|
| The core (Rust) | Data, rules and defaults: library, matching, filters, sorting, statistics, history, and every setting with its default | Both apps call the same code, so there is nothing to keep in step |
| Tracker plugins | What a tracker's pages contain, its filters and colours | Both apps draw the same data |
| `spec/design.json` | Sizes, gaps, corners and the order of things on a screen | Each app has these numbers in one place, called `Sizes`, and the check compares them |
| `spec/features.json` | Which features exist, and which platform has them | Checked against the code |
| Each app | How it's drawn, movement, and what the system brings | See "What may differ" |

**The rule for new code:** if both apps would need the same `if`, it belongs in the core. An app only decides how something
looks and moves.

## The check

`bun scripts/parity.ts` runs with every build of either app, and fails when:

- a feature counts as done on a platform, but no code there carries its mark (`// parity: reader.crop`), or the other way round;
- code carries a mark that the list doesn't have, so nothing gets built without being listed;
- the core offers a function that an app never calls, and the list doesn't say why;
- something counts as `native`, meaning the system does it or it makes no sense there, without a reason.

`--gaps` lists what one platform has and the other lacks. `--release` fails while there are any. The compiler does the rest:
a new setting, status or section type in the core is a new case in Swift's `switch` and Kotlin's `when`, and neither compiles
without handling it. So neither app may use `default` or `else` for the core's types.

## Adding a feature

1. Add it to `spec/features.json` as `todo` on both platforms.
2. Put its rules and settings into the core, with tests there.
3. Build it on one platform, then on the other, in the same place and with the same words.
4. Mark the code and set each platform to `done`.

Small things that belong to a feature go under its `details`. `spec/FEATURES.md` is the whole list for people, with every
setting. Settings are never written down by hand: a test of the core goes through all forms and writes `spec/settings.json`,
also for those that only show when another one is on.

A release needs `--release` to pass, so both come out with the same features. In between, one may be ahead.

## The same layout

Android isn't a design of its own. The iPhone app is the reference:

- The same screens, tabs and order of rows, buttons and menu entries, and the same size for the same kind of thing.
- The same words. Labels of settings and choices come from the core.
- Elements worth testing carry the same identifier on both (`accessibilityIdentifier`, `testTag`), named after the feature.
- Both can restore the same made-up library, see the README, so their screens can be compared side by side.

## What may differ

- Bars, sheets, menus, switches and pickers are the system's own: Liquid Glass on iPhone, Material 3 on Android.
- Moving back: the edge swipe on iPhone, the back gesture or button on Android.
- Extensions: the iPhone runs them in its own Java. Android loads Mihon's APK files itself, and its real web view does what
  `HiddenPages` does on iPhone.
- What only one system has, such as Android's volume keys or Dynamic Color. Those are in the list as `native` for the other.
