# Extension runtime

The extension runtime runs extensions made for [Mihon](https://mihon.app) in the app, without a server. It includes no extensions and no
repository URLs. Extensions are Java programs, so the runtime consists of a Java virtual machine for iOS and a host program that loads the
extensions and provides the Android classes they need.

The runtime is optional. With `EXTENSIONS=0 scripts/build-ios.sh`, the app is built without it, and sources can only be used through a
server.

## Structure

| Path | Contents |
| --- | --- |
| `shared` | Code used by both the iOS host and the Android app, which compiles this folder as part of its sources. `Requests` handles the requests of the app, with the help of `Items`, `Filters` and `SourceSettings`. `Failure` converts exceptions into errors for the app. The interceptors have fixed names, because extensions refer to them. |
| `host/src/vendetta` | The host. `Host.call` receives a request in JSON and returns JSON or an image. `ExtensionPackage` verifies the signature of an extension before any of its code runs. |
| `host/src/vendetta/WebPages.kt` | The implementation of Android's `WebView`. It uses a hidden web page in the app, see `SourceWebPage.swift`. `ScriptObjects` contains the objects that extensions expose to the scripts of a page. |
| `host/src/vendetta/Cookies.kt` | The cookie store, which is used by requests, Android's `CookieManager` and hidden web pages. `PageCookies` syncs it with WebKit. |
| `host/src/vendetta/Clearances.kt` | The cookies that a website sets after the user has passed its site check, such as the ones of Cloudflare, together with the user agent they are valid for. |
| `host/src/{eu,okhttp3,tachiyomi,xyz}` | Replacements for classes of the Android layer. For example, site checks are shown in the app instead of a hidden web view. |
| `host/java` | Android's `Bitmap` and `Canvas`, implemented without the desktop graphics libraries of Java. The app decodes and encodes the image files. |
| `host/logging` | A `java.util.logging` that discards all messages, because the Java runtime on iOS only contains the module `java.base`. |
| `host/check` | A self-check that runs inside the app, see [Testing on a device](#testing-on-a-device). |
| `java` | Code that packages the OpenJDK archive as a framework. |
| `upstream.sh` | Downloads the commit of M-Extension-Server that both apps are built with. |
| `build-host.sh` | Creates `out/host.jar`, `libraries.jar`, `logging.jar` and `check.jar`. Requires JDK 21. |
| `build-java.sh` | Creates `out/OpenJDKRuntime.xcframework`, which contains the first three, on a Mac or Linux. `scripts/build-ios.sh` runs it. |

Android already has Java and the real Android classes. Besides `shared`, the Android app only includes the additional classes that Mihon's
extensions need, which `scripts/build-android.sh` selects. `ExtensionHost.kt` loads the APK files of the extensions.

In the app, `core/crates/vendetta-core/src/sources/extensions.rs` manages repositories and installed extensions.
`ios/Sources/JavaBridge` and `ExtensionHost.swift` start Java and pass the requests to the host.

## Testing on a computer

`vendetta-cli device` installs an extension and loads chapters with it. Set `VENDETTA_HOST` to a program that runs the host in the folder it
receives as its argument, such as the one below. `--limit-modules` restricts Java to the modules that are available on iOS. Extensions are
third-party code, so run them in a sandbox.

    java --limit-modules java.base -Xbootclasspath/a:out/logging.jar -cp out/host.jar:out/libraries.jar \
      -Djava.io.tmpdir="$1" -Duser.home="$1" vendetta.Host "$1"

## Testing on a device

Images and web pages only work inside the app. Build the app with `CHECK=1 scripts/build-ios.sh`, or as a debug build, and start it with the
environment variable `VENDETTA_CHECK`. The self-check tests both and prints lines that start with `CHECK`. Release builds don't include it.

## Known limitations

- The web view of an extension loads its resources itself. Extensions can replace the response for the page and for `fetch`. For scripts,
  images and `XMLHttpRequest`, they are only notified after the request, so they can't block or change it.
- Cookies are only stored until the app is closed, except those that WebKit stores for hidden web pages.
- `Canvas` supports copying, rotating, scaling and blending images. Drawing text or shapes fails with an error message.
- The names of months are only available in English, so some sources in other languages show no dates.
- Repositories must provide `.jar` files in addition to the APK files.

## Third-party code

| Part | License | Source |
| --- | --- | --- |
| OpenJDK Mobile | GPL 2 with the Classpath Exception | [openjdk/mobile at fc10224](https://github.com/openjdk/mobile/tree/fc10224720ee1c109b1207daeba8878822bb5363), built with [these instructions and patches](https://github.com/1Selxo/Mangatan/tree/8b516608909295b9f9fddc667a88a96c2ebf146c/tool/openjdk) |
| M-Extension-Server: the Android layer and Mihon's source interface | MPL 2.0 | [1Selxo/M-Extension-Server at c482b09](https://github.com/1Selxo/M-Extension-Server/tree/c482b09e43b6e6c35a21a7896b2646a59195fd6d) |
| `CompressionInterceptor`, from OkHttp | Apache 2.0 | [square/okhttp](https://github.com/square/okhttp) |
| `ChapterNumber`, adapted from Mihon | Apache 2.0 | [mihonapp/mihon](https://github.com/mihonapp/mihon) |

The licenses of the other libraries are inside `libraries.jar`. NewPipe, which M-Extension-Server also
uses, isn't included because it is licensed under the GPL.
