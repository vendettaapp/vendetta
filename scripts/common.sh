# What the build scripts share. Works with the bash 3.2 that Macs have, so nothing newer here or in them.
# shellcheck shell=bash

on_mac() { [ "$(uname -s)" = Darwin ]; }
fail() { echo "error: $*" >&2; exit 1; }

# need PROGRAM HOW_TO_GET_IT
need() { command -v "$1" >/dev/null || fail "$1 is missing. $2"; }

# Prints the SHA-256 of a file, or of what comes in. Macs have no sha256sum.
sha256() { if command -v sha256sum >/dev/null; then sha256sum "$@"; else shasum -a 256 "$@"; fi | cut -d ' ' -f 1; }
sha1() { if command -v sha1sum >/dev/null; then sha1sum "$@"; else shasum "$@"; fi | cut -d ' ' -f 1; }

# download ADDRESS FILE: the file only appears once it is complete.
download() { curl -fsSL --retry 3 "$1" -o "$2.part" && mv "$2.part" "$2"; }

# Copies only what changed, so that Swift and Gradle don't build again without need.
put() { mkdir -p "$(dirname "$2")" && { cmp -s "$1" "$2" || cp "$1" "$2"; }; }

need_plugins() { [ -f plugins/build.ts ] || fail "The trackers are missing. Get them with: git submodule update --init"; }

# use_rust FOLDER TARGET...: a Rust of our own, because packaged ones lack the targets for phones.
use_rust() {
  local folder=$1 host installer
  shift
  export RUSTUP_HOME="$folder/rustup" CARGO_HOME="$folder/cargo" RUSTUP_INIT_SKIP_PATH_CHECK=yes
  if [ ! -x "$CARGO_HOME/bin/cargo" ]; then
    case "$(uname -s) $(uname -m)" in
      "Darwin arm64") host=aarch64-apple-darwin ;;
      "Darwin x86_64") host=x86_64-apple-darwin ;;
      "Linux x86_64") host=x86_64-unknown-linux-gnu ;;
      "Linux aarch64") host=aarch64-unknown-linux-gnu ;;
      *) fail "No Rust for this kind of computer is known here." ;;
    esac
    installer="$folder/rustup-init"
    mkdir -p "$folder"
    download "https://static.rust-lang.org/rustup/dist/$host/rustup-init" "$installer"
    download "https://static.rust-lang.org/rustup/dist/$host/rustup-init.sha256" "$installer.sha256"
    [ "$(sha256 "$installer")" = "$(cut -d ' ' -f 1 "$installer.sha256")" ] || fail "The Rust installer came damaged."
    chmod +x "$installer"
    "$installer" -y --no-modify-path --profile minimal
  fi
  export PATH="$CARGO_HOME/bin:$PATH"
  local target
  for target in "$@"; do
    rustup target list --installed | grep -qx "$target" || rustup target add "$target"
  done
}

# Finds JDK 21 and sets JAVA_HOME, unless that is set already.
use_java() {
  if [ -z "${JAVA_HOME:-}" ]; then
    local place
    for place in "$(on_mac && /usr/libexec/java_home -F -v 21 2>/dev/null)" /opt/homebrew/opt/openjdk@21 /usr/local/opt/openjdk@21 \
      /usr/lib/jvm/java-21-openjdk /usr/lib/jvm/java-21-openjdk-amd64; do
      if [ -n "$place" ] && [ -x "$place/bin/javac" ]; then export JAVA_HOME="$place"; break; fi
    done
  fi
  if [ -n "${JAVA_HOME:-}" ]; then export PATH="$JAVA_HOME/bin:$PATH"; fi
  javac -version >/dev/null 2>&1 || fail "JDK 21 is missing. On a Mac: brew install openjdk@21. If you have it, set JAVA_HOME."
}

# Prints the iOS SDK: Xcode's on a Mac, elsewhere the one that xtool set up.
ios_sdk() {
  if on_mac; then xcrun --sdk iphoneos --show-sdk-path
  else echo "$HOME/.swiftpm/swift-sdks/darwin.artifactbundle/Developer/Platforms/iPhoneOS.platform/Developer/SDKs/iPhoneOS.sdk"; fi
}

# The core as a program for this computer writes the Swift and Kotlin that call it. Run in core/.
host_core() { if on_mac; then echo target/debug/libvendetta_core.dylib; else echo target/debug/libvendetta_core.so; fi; }
