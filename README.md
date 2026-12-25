<img src="assets/icon.svg" width="64" height="64" alt="">

# Vendetta

A native manga tracker and reader for iPhone (iOS 17 and up) and Android (8 and up). Built around **trackers**:
your home page, search and library come from the one you use, each in its own style.

[![Join the Discord](https://img.shields.io/badge/Discord-Join-5865F2?style=for-the-badge&logo=discord&logoColor=white)](https://discord.gg/kZCwnaUakW)

<p align="center">
  <img src="assets/screenshots/trackers.webp" alt="The home page, a series and the search of eight trackers in turn, each in its own theme">
</p>
<p align="center">
  <img src="assets/screenshots/platforms.webp" width="75%" alt="The same screens on an iPhone and on Android, next to each other">
</p>
<table>
<tr>
<td align="center" width="33%"><img src="assets/screenshots/library.webp" alt="The library, with a count of new chapters on each cover"><br><b>Library</b><br><sub>Comick, Gray theme · iPhone</sub></td>
<td align="center" width="33%"><img src="assets/screenshots/browse.webp" alt="MangaBaka's page to browse"><br><b>Browse</b><br><sub>MangaBaka, Dark theme · iPhone</sub></td>
<td align="center" width="33%"><img src="assets/screenshots/series.webp" alt="A series on Comick"><br><b>A series</b><br><sub>Comick, Gray theme · Android</sub></td>
</tr>
<tr>
<td align="center" width="33%"><img src="assets/screenshots/themes.webp" alt="Themes to start from"><br><b>Themes</b><br><sub>Comick, Gray theme · iPhone</sub></td>
<td align="center" width="33%"><img src="assets/screenshots/styles.webp" alt="Styles and corners"><br><b>Styles and corners</b><br><sub>Comick, Gray theme · iPhone</sub></td>
<td align="center" width="33%"><img src="assets/screenshots/language.webp" alt="A series on Hikka, all in Ukrainian"><br><b>In Ukrainian</b><br><sub>Hikka, Dark theme · Android</sub></td>
</tr>
</table>

- **Trackers:** Comick, MangaBaka, AniList, Kitsu, MangaUpdates, Hikka, Bangumi and Shikimori. How far each one is stands in
  [vendetta-plugins](https://github.com/vendettaapp/vendetta-plugins), and you can write your own.
- **Yours to change:** tabs, sections of a page, themes and styles, down to the code of a section.
- **Private:** no server and no account of its own, no ads, nothing counted. It only talks to what you add.
- **A full reader** with downloads, history and statistics, for when you bring something to read.
- **Your own comics** as CBZ and ZIP files, or on a [Komga](https://komga.org) server.
- **Import** your library from Mihon, Aidoku and Paperback.

[Everything it has](spec/FEATURES.md) is one list, made from the code.

Opus 5.6 wrote much of the code for this project. The plans and testing were done by a person (in addition to many, many automated physical device tests). If you choose to write off the project based on this, I respect that decision wholeheartedly.

## Install

Vendetta is in testing. Downloads are under [Releases](https://github.com/vendettaapp/vendetta/releases).

- **Android:** open the `.apk` on your phone.
- **iPhone:** the `.ipa` is not signed, but it can be installed with [AltStore](https://altstore.io), [SideStore](https://sidestore.io) or
  [LiveContainer](https://github.com/LiveContainer/LiveContainer).

Something is wrong or missing? [Tell us](https://github.com/vendettaapp/vendetta/issues/new/choose).

## Sources

**Vendetta has no sources and hosts nothing to read.** None are included, and the app doesn't name, link to or suggest any. What
people add is theirs to choose, made by others and not connected to this project, so there is no help with it here. Please
support the authors, and read where they are paid when you can.

## Get the code

The trackers are a repository of their own, in the folder `plugins`:

```bash
git clone --recurse-submodules https://github.com/vendettaapp/vendetta
```

## Build

### iPhone

On a Mac, with [Xcode](https://apps.apple.com/app/xcode/id497799835) opened once so that it has the iOS SDK:

```bash
brew install xtool-org/tap/xtool oven-sh/bun/bun openjdk@21
scripts/build-ios.sh
```

That makes `ios/xtool/Vendetta.ipa`, not signed. There is no Xcode project; [xtool](https://github.com/xtool-org/xtool) builds the app.

<details><summary>On Linux</summary>

It works there too, but Apple's SDK has to come from a copy of Xcode (`Xcode.xip`) that you download from Apple with your own Apple ID.
[xtool's guide](https://github.com/xtool-org/xtool) says how. You also need clang, lld, llvm, Bun and JDK 21.

</details>

### Android

On a Mac or on Linux (x86_64), with [Bun](https://bun.sh), JDK 21 and clang, which a Mac has after `xcode-select --install`:

```bash
scripts/build-android.sh
```

That makes `android/app/build/outputs/apk/release/app-release.apk`. The first time it fetches the Android SDK, about 6 GB.

### Options

Both fetch their own Rust. Put these before the command:

| | |
|---|---|
| `CONFIGURATION=debug` | The version for developing |
| `ABIS=arm64-v8a` | Android for one kind of phone only, which is quicker. `x86_64` is for the emulator on a PC |
| `TOOLS=FOLDER` | Where the Android SDK goes, instead of `~/.cache/vendetta-build` |
| `EXTENSIONS=0` | The iPhone app without the part that runs sources, and without needing a JDK |

Both apps have the version number in `core/Cargo.toml`. [Making a release](docs/RELEASE.md) is explained separately.

## Folders

| Folder | What is in it |
|---|---|
| `core` | What both apps share, in Rust: rules, storage, settings, plugins and syncing |
| `ios`, `android` | The apps: SwiftUI, and Kotlin with Compose |
| `runtime` | [What runs sources that people add](runtime/README.md) |
| `plugins` | The trackers and comments, from [vendetta-plugins](https://github.com/vendettaapp/vendetta-plugins) |
| `texts` | Everything the apps say, [in 13 languages](docs/TEXTS.md) |
| `spec` | The features and sizes that both apps have to have |
| `scripts` | Builds and checks |

## Work on it

```bash
cd core && cargo test      # the core
bun scripts/parity.ts      # both apps have the same features and sizes
bun scripts/texts.ts       # every text, in every language
```

- [One app on two platforms](docs/PARITY.md): how a feature gets into both. Read this first.
- [Texts and languages](docs/TEXTS.md): how to change a text or correct a translation.
- [Testing animations](docs/MOTION.md)
- [Contributing](CONTRIBUTING.md) and [making a release](docs/RELEASE.md)
- [Making a tracker](https://github.com/vendettaapp/vendetta-plugins/blob/main/docs/GUIDE.md)

`bun plugins/build.ts && cd core && cargo run -p vendetta-cli -- ../plugins/dist org.mangabaka demo FILE` writes a backup with a made-up library. Either app can restore it, to try things
without an account. Settings › General › Show the Demo does the same without touching what is yours; `scripts/demo.ts` makes its library.

## Licence

[Mozilla Public License 2.0](LICENSE). Parts by others keep their own licences, which the app lists under Settings › About.
The demo's sample chapters are [Pepper&Carrot](https://www.peppercarrot.com) by David Revoy, [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/), loaded from its website.

Vendetta isn't affiliated with, or approved by, any of the trackers, apps or companies named here. Names, logos and covers belong to
their owners; the covers in the pictures above are shown by the trackers.
