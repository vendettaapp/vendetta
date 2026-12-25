# Making a release

1. Raise `version` in `core/Cargo.toml`. Both apps take it from there.
2. `bun scripts/parity.ts --release` and `bun scripts/texts.ts --release` have to pass.
3. Write what is new in `docs/releases/v0.1.0.md`, with the version in its name. It becomes the text of the release.
4. Push a tag with that version: `git tag v0.1.0 && git push origin v0.1.0`. With a dash, such as `v0.2.0-beta.1`, it counts as a test version.
5. GitHub builds both apps and drafts a release. Try the files on a phone and publish it.
   The apps show that text to everyone with an older version, up to the heading that has "Install" in it. Versions marked as
   pre-release are only offered to people who have a test version.

## The Android key

Android only updates an app that is signed with the same key, so everyone who installs a release depends on this one. **If it is lost,
people have to remove the app and lose what is in it.** Keep a copy somewhere safe, and never in this repository.

Make it once:

```bash
keytool -genkeypair -keystore vendetta.keystore -alias vendetta -keyalg RSA -keysize 4096 -validity 10000 -dname CN=Vendetta
```

Then add two secrets to the repository, under Settings › Secrets and variables › Actions:

| Secret | What |
|---|---|
| `ANDROID_KEYSTORE` | The file as text: `base64 < vendetta.keystore` |
| `ANDROID_KEYSTORE_PASSWORD` | Its password |

To sign on your own computer, set `VENDETTA_KEYSTORE` to the file and `VENDETTA_KEYSTORE_PASSWORD` before `scripts/build-android.sh`.
Builds without them have the key of the computer they were made on. Don't hand those out.

## The iPhone app

`Vendetta.ipa` isn't signed. AltStore, SideStore and the like sign it with the Apple ID of whoever installs it.

For TestFlight or the App Store, build with `EXTENSIONS=0`: Apple doesn't let apps run programs they download that change what the app does
(guideline 2.5.2), and this leaves out the part that runs sources. Trackers and reading from a server of one's own stay. Plugins that
people add are small scripts that only return data; Apple decides about those, and whether to leave them out as well is open.
The description and pictures there should only show what the app has when it is installed.
