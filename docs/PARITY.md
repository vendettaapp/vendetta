# Feature parity

The iPhone and Android apps should have the same features, in the same places, with the same texts. This page describes how the project
ensures that.

## Where things are defined

| Defined in | Contents | How both apps stay the same |
|---|---|---|
| The core (Rust) | Data, logic and defaults: library, matching, filters, sorting, statistics, history, and all settings with their defaults | Both apps call the same code |
| Tracker plugins | The content of a tracker's pages, its filters and colors | Both apps display the same data |
| `spec/design.json` | Sizes, spacing, corner radii and the order of elements on a screen | Each app defines these numbers in `Sizes`, and the parity check compares them |
| `spec/features.json` | The list of features, and the platforms that have them | The parity check compares the list with the code |
| Each app | Views, animations and system features | See [Allowed differences](#allowed-differences) |

**If both apps would need the same logic, put it into the core.** An app only decides how something looks and moves.

## The parity check

`bun scripts/parity.ts` runs in every build of both apps. It fails if:

- a feature is `done` on a platform, but no file there has its comment (`// parity: reader.crop`), or a feature is `todo` and a file has it;
- a comment has an ID that isn't in `spec/features.json`;
- an app never calls a function of the core, and the function isn't listed with a reason under `unusedCore`;
- a feature is `native` without a note. `native` means that the system provides the feature or that it doesn't apply to the platform.

`--gaps` lists the features that only one platform has, and `--release` also fails if there are any.

The compiler finds new settings, statuses and section types: each one is a new case in Swift's `switch` and Kotlin's `when`, which don't
compile until it is handled. For that reason, don't use `default` or `else` for types of the core.

## Adding a feature

1. Add it to `spec/features.json` as `todo` on both platforms.
2. Add its logic and settings to the core, with tests.
3. Implement it on one platform, then on the other, in the same place and with the same texts.
4. Add the `// parity:` comment to the code and set the platform to `done`.

List small parts of a feature under its `details`. `spec/FEATURES.md` is the readable list of all features and settings, and it is
generated. The settings in it come from a test of the core, which goes through all settings forms and writes `spec/settings.json`,
including settings that are only shown when another one is on.

A release requires `--release` to pass, so both apps are released with the same features. During development, one app may be ahead.

## Layout

The iPhone app is the reference for the layout of the Android app:

- Both apps have the same screens and tabs, the same order of rows, buttons and menu items, and the same sizes.
- Both apps use the same texts. The labels of settings and options come from the core.
- Elements that tests use have the same identifier in both apps (`accessibilityIdentifier`, `testTag`), named after the feature.
- Both apps can restore the same backup with sample data, see the [README](../README.md#development), to compare screens side by side.

## Allowed differences

- Bars, sheets, menus, switches and pickers are the native components: Liquid Glass on iPhone, Material 3 on Android.
- Back navigation uses the edge swipe on iPhone, and the back gesture or button on Android.
- The iPhone app runs extensions in its own Java runtime. The Android app loads Mihon's APK files directly, and uses a real web view in
  place of `SourceWebPage`.
- Features that only one system supports, such as the volume keys or Dynamic Color on Android, are `native` on the other platform.
