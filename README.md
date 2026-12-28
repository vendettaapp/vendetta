<img src="assets/icon.svg" width="64" height="64" alt="">

# Vendetta

A native manga tracker and reader for iPhone (iOS 17 or later) and Android (8 or later). It is built around **trackers**:
the home page, search and library come from the tracker you use, each in its own style.

[![Join the Discord](https://img.shields.io/badge/Discord-Join-5865F2?style=for-the-badge&logo=discord&logoColor=white)](https://discord.gg/kZCwnaUakW)

<p align="center">
  <img src="assets/screenshots/trackers.webp" alt="The home page, a series page and the search of eight trackers, each in its own theme">
</p>
<p align="center">
  <img src="assets/screenshots/platforms.webp" width="75%" alt="The same screens on iPhone and Android, side by side">
</p>
<table>
<tr>
<td align="center" width="33%"><img src="assets/screenshots/library.webp" alt="The library, with the number of new chapters on each cover"><br><b>Library</b><br><sub>Comick, Gray theme · iPhone</sub></td>
<td align="center" width="33%"><img src="assets/screenshots/browse.webp" alt="The browse page of MangaBaka"><br><b>Browse</b><br><sub>MangaBaka, Dark theme · iPhone</sub></td>
<td align="center" width="33%"><img src="assets/screenshots/series.webp" alt="The page of a series on Comick"><br><b>Series</b><br><sub>Comick, Gray theme · Android</sub></td>
</tr>
<tr>
<td align="center" width="33%"><img src="assets/screenshots/themes.webp" alt="The list of themes"><br><b>Themes</b><br><sub>Comick, Gray theme · iPhone</sub></td>
<td align="center" width="33%"><img src="assets/screenshots/styles.webp" alt="The settings for styles and corners"><br><b>Styles and corners</b><br><sub>Comick, Gray theme · iPhone</sub></td>
<td align="center" width="33%"><img src="assets/screenshots/language.webp" alt="The page of a series on Hikka, in Ukrainian"><br><b>Ukrainian</b><br><sub>Hikka, Dark theme · Android</sub></td>
</tr>
</table>

- **Trackers:** Comick, MangaBaka, AniList, MyAnimeList, Kitsu, MangaUpdates, Hikka, Bangumi and Shikimori. The status of each one is listed in
  [vendetta-plugins](https://github.com/vendettaapp/vendetta-plugins). You can also write your own.
- **Customizable:** change the tabs, the sections of a page, themes and styles, or write the code of a section yourself.
- **Private:** no ads, no analytics, no Vendetta account and no Vendetta server. The app only connects to the services you add.
- **Full reader** with downloads, history and statistics.
- **Local files and servers:** read CBZ and ZIP files, or connect a [Komga](https://komga.org) or [Kavita](https://www.kavitareader.com) server.
- **Import** your library from Mihon, Aidoku and Paperback.

See the [full list of features and settings](spec/FEATURES.md).

Opus 5.6 wrote much of the code for this project. The plans and testing were done by a person (in addition to many, many automated physical device tests). If you choose to write off the project based on this, I respect that decision wholeheartedly.

## Install

Vendetta is in beta. You can download it under [Releases](https://github.com/vendettaapp/vendetta/releases).

- **Android:** open the `.apk` on your phone.
- **iPhone:** the `.ipa` isn't signed. Install it with [AltStore](https://altstore.io), [SideStore](https://sidestore.io) or
  [LiveContainer](https://github.com/LiveContainer/LiveContainer). To use the widgets, keep the app extension when AltStore or SideStore
  asks. LiveContainer doesn't support widgets.
  To get updates in AltStore or SideStore, add this source there:
  `https://github.com/vendettaapp/vendetta/releases/latest/download/altstore.json`
- **Updates on Android:** the app says when there is a new version. [Obtainium](https://github.com/ImranR98/Obtainium) works too, with
  the address of this page.

To report a bug or request a feature, [open an issue](https://github.com/vendettaapp/vendetta/issues/new/choose).

## Sources

**Vendetta includes no sources and hosts no content.** The app doesn't name, link to or recommend any sources. The sources that users
add are made by third parties and aren't affiliated with this project, so we offer no support for them. Please support the authors
and use official releases when you can.

## Get the code

The trackers are in a separate repository, which is included as the submodule `plugins`:

```bash
git clone --recurse-submodules https://github.com/vendettaapp/vendetta
```

## Build

### iPhone

On a Mac, install [Xcode](https://apps.apple.com/app/xcode/id497799835), open it once to install the iOS SDK, and run:

```bash
brew install xtool-org/tap/xtool oven-sh/bun/bun openjdk@21
scripts/build-ios.sh
```

The script creates the unsigned `ios/xtool/Vendetta.ipa`. There is no Xcode project, because the app is built with
[xtool](https://github.com/xtool-org/xtool). The widgets require xtool 1.26 or later.

<details><summary>On Linux</summary>

You need a copy of Xcode (`Xcode.xip`), downloaded from Apple with your Apple ID, to install the iOS SDK.
[xtool's guide](https://github.com/xtool-org/xtool) explains how. You also need clang, lld, llvm, Bun and JDK 21.

</details>

### Android

On a Mac or on Linux (x86_64), install [Bun](https://bun.sh), JDK 21 and clang (on a Mac: `xcode-select --install`), and run:

```bash
scripts/build-android.sh
```

The script creates `android/app/build/outputs/apk/release/app-release.apk`. The first build downloads the Android SDK, about 6 GB.

### Options

Both scripts install the required Rust version. Set these environment variables to change the build:

| Variable | Effect |
|---|---|
| `CONFIGURATION=debug` | Creates a debug build |
| `ABIS=arm64-v8a` | Builds the Android app for only one architecture, which is faster. Use `x86_64` for the emulator on a PC |
| `TOOLS=FOLDER` | Installs the Android SDK in this folder instead of `~/.cache/vendetta-build` |
| `EXTENSIONS=0` | Builds the iPhone app without the extension runtime. Sources can then only be used through a server. Doesn't require a JDK |

The version number of both apps is in `core/Cargo.toml`. See [Releases](docs/RELEASE.md) for how to publish a version.

## Project structure

| Folder | Contents |
|---|---|
| `core` | The shared code of both apps, in Rust: logic, storage, settings, plugins and syncing |
| `ios`, `android` | The apps, written in SwiftUI, and in Kotlin with Compose. `ios/Sources/VendettaWidgets` contains [the iPhone widgets](docs/RELEASE.md#iphone-widgets) |
| `runtime` | [The extension runtime](runtime/README.md), which runs the sources that users add |
| `plugins` | The tracker and comment plugins, from [vendetta-plugins](https://github.com/vendettaapp/vendetta-plugins) |
| `texts` | All texts of the apps, [in 13 languages](docs/TEXTS.md) |
| `spec` | The features and sizes that both apps must have |
| `scripts` | Build scripts and checks |

## Development

```bash
bun scripts/parity.ts      # checks that both apps have the same features and sizes
bun scripts/texts.ts       # generates the code for all texts; required before the first `cargo test`
bun test ./scripts         # tests the scripts
(cd plugins && bun test && bun build.ts)
(cd core && cargo test)    # tests the core, also with the plugins built above
bun scripts/walk.ts        # opens all screens of the Android app on a connected phone or emulator; needs a built APK
```

`scripts/build-android.sh` also runs the unit tests of the Android app.

- [Feature parity](docs/PARITY.md): how to add a feature to both apps. Read this first.
- [Names and comments](docs/CODE_STYLE.md)
- [Texts and languages](docs/TEXTS.md): how to change a text or correct a translation
- [Storage](docs/STORAGE.md): the database and how it is used
- [The log](docs/LOG.md): what belongs in it, and how to watch it on a computer
- [Testing animations](docs/MOTION.md)
- [Contributing](CONTRIBUTING.md)
- [Releases](docs/RELEASE.md)
- [Writing a tracker plugin](https://github.com/vendettaapp/vendetta-plugins/blob/main/docs/GUIDE.md)

To try the apps without an account, open Settings › Debug › Show the Demo, which doesn't change your library. `scripts/demo.ts` creates
the demo library. You can also create a backup with sample data, which both apps can restore:

```bash
bun plugins/build.ts && cd core && cargo run -p vendetta-cli -- ../plugins/dist org.mangabaka demo FILE
```

## License

[Mozilla Public License 2.0](LICENSE). Third-party code keeps its own license, which the app lists under Settings › About.
The sample chapters in the demo are [Pepper&Carrot](https://www.peppercarrot.com) by David Revoy, [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/), loaded from its website.

Vendetta isn't affiliated with or endorsed by any of the trackers, apps or companies named here. Names, logos and covers belong to
their respective owners. The covers in the screenshots are provided by the trackers.
