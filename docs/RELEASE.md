# Releases

1. Increase `version` in `core/Cargo.toml`. Both apps use this version.
2. Make sure that `bun scripts/parity.ts --release` and `bun scripts/texts.ts --release` pass. GitHub runs them again, with all tests,
   before it builds the apps.
3. Write the release notes in `docs/releases/v0.1.0.md`, named after the version.
4. Push a tag with the version: `git tag v0.1.0 && git push origin v0.1.0`. A version with a dash, such as `v0.2.0-beta.1`, is a
   pre-release.
5. GitHub builds both apps and creates a draft release. Test the files on a phone, then publish the release.
   `altstore.json` in it is the source for AltStore and SideStore, made by `scripts/altstore.ts`. The newest published release counts.

The apps show the release notes to users of older versions, up to the first heading that contains "Install". Pre-releases are only
offered to users who already have one.

## The Android signing key

Android only installs an update that is signed with the same key as the installed app. **If the key is lost, users have to uninstall the
app and lose their data.** Keep a backup of the key in a safe place, and never add it to this repository.

Create the key once:

```bash
keytool -genkeypair -keystore vendetta.keystore -alias vendetta -keyalg RSA -keysize 4096 -validity 10000 -dname CN=Vendetta
```

Then add two secrets to the repository, under Settings › Secrets and variables › Actions:

| Secret | Value |
|---|---|
| `ANDROID_KEYSTORE` | The file in Base64: `base64 < vendetta.keystore` |
| `ANDROID_KEYSTORE_PASSWORD` | The password of the file |

To sign a build on your own computer, set `VENDETTA_KEYSTORE` to the path of the file and `VENDETTA_KEYSTORE_PASSWORD` to the password
before you run `scripts/build-android.sh`. Without them, the build is signed with the debug key of the computer. Don't distribute such
builds.

## Installing the iPhone app

`Vendetta.ipa` isn't signed. AltStore, SideStore and similar tools sign it with the Apple ID of the user.

### iPhone widgets

The widgets are an app extension, `PlugIns/VendettaWidgets.appex`. They don't include the core, because iOS limits the memory of widgets.
Instead, the app writes the data and small covers for the widgets into the shared folder of an app group whenever they change.

| Identifier | Value |
|---|---|
| App ID of the app | `party.cleo.vendetta` |
| App ID of the widgets | `party.cleo.vendetta.widgets` |
| App group of both, in `ios/Vendetta.entitlements` | `group.party.cleo.vendetta` |

AltStore and SideStore register these identifiers automatically, with a small change to their names. A free Apple ID is enough. To sign
the app with your own provisioning profiles, you need one profile for each app ID, both with the app group. The group can have a different
name if it contains `party.cleo.vendetta`, because the app and the widgets look it up in their profile (`WidgetFolder.swift`).

The app works normally without the app group or the widgets. Without the group, the widgets show that they aren't supported by this
installation. In LiveContainer, iOS doesn't detect the widgets.

### iPhone share sheet

The entry in the share sheet is an app extension, `PlugIns/VendettaShare.appex` with the App ID `party.cleo.vendetta.share`. It takes
one web address or text and opens the app with it, as `vendetta://open?text=…`. It has no entitlements and needs no app group, only a
provisioning profile for its app ID. Without it, the app works the same and is just missing from the share sheet for links and text.
Files such as backups don't depend on it, because the app itself opens them.

### Signing with a different app ID

If you only have a provisioning profile for a different app ID, you can sign the app with it, but without the widgets and the entry in the
share sheet. The app doesn't depend on its app ID: it uses fixed names for the keychain, sign-in, links and background tasks. There are two
differences:

- iOS treats it as a different app, so the library isn't transferred. Create a backup first.
- Downloads stop soon after the user leaves the app, and don't appear in the Dynamic Island, because iOS only allows this for tasks named
  after the app ID. This also applies to AltStore and SideStore. To avoid it, replace `party.cleo.vendetta.downloads` in
  `BGTaskSchedulerPermittedIdentifiers` in `Info.plist` with your app ID and `.downloads` before you sign the app.

Take care with a free Apple ID that has signed other apps. Tools that sign in with it, such as `xtool dev run` and `xtool install`, may
revoke its certificate, and those apps then stop opening. `scripts/build-ios.sh` never signs in.

### App stores

TestFlight and the App Store require a paid membership in the Apple Developer Program. Build for them with `EXTENSIONS=0`, which leaves
out the extension runtime, because guideline 2.5.2 doesn't allow apps to run downloaded code that changes their features. Trackers and
reading from a server still work. Tracker plugins that users add are small scripts that only return data. It is undecided whether they
have to be left out too. The description and screenshots in a store should only show the features that are available after installation.
