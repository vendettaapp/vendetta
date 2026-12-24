# Extension runtime

Runs extensions made for [Mihon](https://mihon.app) inside the app, without a server. None are included, and neither is an address of any. Extensions are Java programs, so this is
Java for iPhones plus a small host program that loads them and gives them the Android classes they expect.

The app works without it: build with `EXTENSIONS=0 scripts/build-ios.sh`, and reading needs a server of one's own.

## Parts

| Folder | What it is |
| --- | --- |
| `shared` | What the iPhone's host and the Android app both have; the Android app takes it as a folder of its own code. `Requests` answers what the app asks, with `Items`, `Filters` and `SourceSettings`; `Failure` says what went wrong. The interceptors are ones that extensions look for by name. |
| `host/src/vendetta` | The host. `Host.call` takes a request in JSON and returns JSON or an image. `Package` checks an extension's signature before anything in it runs. |
| `host/src/vendetta/WebPages.kt` | Android's web view. Behind it is a hidden page in the app, see `HiddenPages.swift`. `ScriptObjects` are what its scripts may call. |
| `host/src/vendetta/Cookies.kt` | The one store for cookies: requests, Android's `CookieManager` and hidden pages use it. `PageCookies` keeps it and WebKit's in line. |
| `host/src/{eu,okhttp3,tachiyomi,xyz}` | Replacements for classes of the Android layer: site checks go to the app instead of a hidden web view. |
| `host/java` | Android's bitmaps and canvas without a desktop's drawing libraries. The app reads and writes the image files. |
| `host/logging` | A silent `java.util.logging`, because the phone's Java has only the base module. |
| `host/check` | Tries the host inside the app, see below. |
| `java` | What turns the OpenJDK archive into a framework. |
| `upstream.sh` | Fetches M-Extension-Server at the one commit that both apps are built with. |
| `build-host.sh` | Makes `out/host.jar`, `libraries.jar`, `logging.jar` and `check.jar`. Needs JDK 21. |
| `build-java.sh` | Makes `out/OpenJDKRuntime.xcframework` with the first three inside, on a Mac or Linux. `scripts/build-ios.sh` calls it. |

Android has Java and the real classes already, so besides `shared` its app only takes the classes that Mihon's extensions expect
besides Android's own. `scripts/build-android.sh` picks them. Its `ExtensionHost.kt` loads the extensions' Android packages.

On the app's side, `core/crates/vendetta-core/src/sources/extensions.rs` keeps repositories and installed extensions, and
`ios/Sources/JavaBridge` with `ExtensionHost.swift` starts Java and carries the requests.

## Trying it on a computer

`vendetta-cli device` installs a real extension and reads with it. It needs a program in `VENDETTA_HOST` that runs the
host in the folder it is given, such as this one. `--limit-modules` gives it only what the phone has. Extensions are
other people's code, so run it in a sandbox.

    java --limit-modules java.base -Xbootclasspath/a:out/logging.jar -cp out/host.jar:out/libraries.jar \
      -Djava.io.tmpdir="$1" -Duser.home="$1" vendetta.Host "$1"

## Trying it on a phone

Pictures and web pages only work inside the app. Build it with `CHECK=1 scripts/build-ios.sh`, or as the debug version, and
start it with `VENDETTA_CHECK` set. It tries both and prints lines that begin with `CHECK`. The version to use doesn't have this.

## Known gaps

- Pages in an extension's web view load by themselves. Extensions can answer the page itself and `fetch`, but only
  hear about scripts, pictures and older requests afterwards, so they can't hold those back.
- Cookies are only kept until the app ends, except those that WebKit keeps for hidden pages.
- Drawing covers pictures: copying, turning, scaling, blending. Text and shapes fail with a clear message.
- Month names are English only, so some sources in other languages show no dates.
- Repositories have to offer `.jar` files beside the Android packages.

## Where it comes from

| Part | Licence | Source |
| --- | --- | --- |
| OpenJDK Mobile | GPL 2 with the Classpath Exception | [openjdk/mobile at fc10224](https://github.com/openjdk/mobile/tree/fc10224720ee1c109b1207daeba8878822bb5363), built with [these instructions and patches](https://github.com/1Selxo/Mangatan/tree/8b516608909295b9f9fddc667a88a96c2ebf146c/tool/openjdk) |
| M-Extension-Server: the Android layer and Mihon's source interface | MPL 2.0 | [1Selxo/M-Extension-Server at c482b09](https://github.com/1Selxo/M-Extension-Server/tree/c482b09e43b6e6c35a21a7896b2646a59195fd6d) |
| `CompressionInterceptor`, from OkHttp | Apache 2.0 | [square/okhttp](https://github.com/square/okhttp) |
| `ChapterNumber`, after Mihon's | Apache 2.0 | [mihonapp/mihon](https://github.com/mihonapp/mihon) |

The licences of the other libraries are inside `libraries.jar`. NewPipe, which M-Extension-Server also uses, is left
out because it is under the GPL.
