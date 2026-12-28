# Security

Please don't open a public issue for a security vulnerability. [Report it privately](https://github.com/vendettaapp/vendetta/security/advisories/new)
instead, and include the steps to reproduce it and the version of the app. Only the latest version receives fixes.

The most important areas are plugins that can access logins, files or websites without permission, and malicious backups, themes or links
that a user opens in the app.

Plugins and sources from other repositories are third-party code. Report malicious code in one of them to its developer. Report it here
if the app gives a plugin or source more access than this document describes.

## Plugins

Tracker and comment plugins run in an isolated JavaScript environment. They have no access to files and can only connect to the websites
listed in their manifest, over HTTPS. They never have access to logins: the app adds the login to the requests that the manifest
specifies. If an update of a plugin would send the login to a different website, the app signs the user out. Custom code for a section can
use the data of the tracker, but its own network requests are sent without the login.

## Sources

Sources that run on the device are extensions made for a different app, and they are ordinary programs. **They run inside Vendetta without
a sandbox.** They can connect to any website and use everything that the app has access to, including its files, and on Android also its
logins. Only add repositories that you trust. The app checks the signature of a source before running it. The signature shows who
published the source, not that it is safe.

- On iPhone, logins are stored in the Keychain, and we know of no way to access it from Java. Sources can access the app's files.
- On Android, sources can access everything that the app can. The app has no permission to access the files of other apps.
- The app verifies the files of a tracker plugin against the installed version every time it loads them, so that a source can't modify the
  plugin to send its login elsewhere. This doesn't protect against a source that accesses the app's memory or database.

To avoid these risks, use a server. Sources then run on the server, and the app only receives pages from it.
