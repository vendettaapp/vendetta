# Testing the app on simulated devices

`bun scripts/ui.ts` uses the app on iPhone and iPad simulators and on Android emulators with the same commands. It can take single steps, or run whole suites on several devices at once.

- **iOS:** [x86sim](https://github.com/x86sim/x86sim) on Linux. It installs the ipa that `scripts/build-ios.sh` makes. The app would think that it runs on an older iOS there, so the copy that gets installed is changed, see `ios-version.py`. Apple's license allows its simulators only on Apple computers, so whether to use it is your decision.
- **Android:** an emulator or a phone that adb knows. The apk needs `x86_64` for an emulator, which is the default.

Real devices are still needed for smoothness, vibration, e-ink and installing.

## Devices

`~/.config/vendetta/devices.toml` has one table for each device. It isn't part of the repository.

```toml
[iphone]
platform = "ios"
id = "phone"                      # its name in x86sim
command = ["x86sim"]

[android-tablet]
platform = "android"
id = "emulator-5554"              # its serial number in adb
command = ["adb"]
size = "2560x1600"                # optional: another screen on the same emulator
density = 320
```

`host = "user@computer"` runs the commands on another computer with ssh, and `folder` says where files to install go there. `start` and `stop` are shell commands for an emulator.

## Single steps

```bash
bun scripts/ui.ts install iphone ios/xtool/Vendetta.ipa --new
bun scripts/ui.ts open iphone
bun scripts/ui.ts tap iphone "Not Now"        # shows the next screen as text
bun scripts/ui.ts shot iphone screen.png
```

Without arguments it lists all commands. On Android, taps only happen while Vendetta is in front. `--new` deletes the app's library and refuses to on a phone.

## Suites

```bash
bun scripts/ui.ts suite quick --on iphone,android --app Vendetta.ipa,Vendetta.apk --out run
```

| Suite | Opens |
|---|---|
| `quick` | the tabs and the reader |
| `settings` | all pages of the settings |
| `reader` | pages, controls and sheets |
| `features` | a series with its menu, its chapters as a list and a grid, Compare Sources, shelves and categories, both statistics, Test Sources, Syncing and Updates, Last Checks, Backup Server |
| `looks` | dark, large text and landscape |
| `full` | all of them |

With `--app`, the app is installed anew and shows the demo, whose made-up sources work, answer slowly or fail. A suite fails when the app crashes, a screen is missing or empty, or a text is unfinished. The folder gets a screenshot of each screen and `result.json`, which lists the screens that look different from the last accepted run. `--accept` accepts this one.

A suite can't judge whether a screen looks right. Look at the new and changed ones.
