# Functions for the build scripts. macOS has bash 3.2, so these files can't use newer features.
# shellcheck shell=bash

is_macos() { [ "$(uname -s)" = Darwin ]; }
fail() { echo "error: $*" >&2; exit 1; }

# require PROGRAM INSTALL_HINT
require() { command -v "$1" >/dev/null || fail "$1 is missing. $2"; }

# Prints the SHA-256 of a file or of the standard input. macOS has no sha256sum.
sha256() { if command -v sha256sum >/dev/null; then sha256sum "$@"; else shasum -a 256 "$@"; fi | cut -d ' ' -f 1; }
sha1() { if command -v sha1sum >/dev/null; then sha1sum "$@"; else shasum "$@"; fi | cut -d ' ' -f 1; }

# download URL FILE: FILE only exists once the download is complete.
download() { curl -fsSL --retry 3 "$1" -o "$2.part" && mv "$2.part" "$2"; }

# copy_if_changed FROM TO: keeps the modification time of unchanged files, so that Swift and Gradle don't rebuild them.
copy_if_changed() { mkdir -p "$(dirname "$2")" && { cmp -s "$1" "$2" || cp "$1" "$2"; }; }

require_plugins() { [ -f plugins/build.ts ] || fail "The trackers are missing. Get them with: git submodule update --init"; }

# setup_rust FOLDER TARGET...: installs Rust in FOLDER, because Rust from package managers lacks the targets for phones.
setup_rust() {
  local folder=$1 host installer
  shift
  export RUSTUP_HOME="$folder/rustup" CARGO_HOME="$folder/cargo" RUSTUP_INIT_SKIP_PATH_CHECK=yes
  if [ ! -x "$CARGO_HOME/bin/cargo" ]; then
    case "$(uname -s) $(uname -m)" in
      "Darwin arm64") host=aarch64-apple-darwin ;;
      "Darwin x86_64") host=x86_64-apple-darwin ;;
      "Linux x86_64") host=x86_64-unknown-linux-gnu ;;
      "Linux aarch64") host=aarch64-unknown-linux-gnu ;;
      *) fail "Rust can't be installed automatically on this kind of computer." ;;
    esac
    installer="$folder/rustup-init"
    mkdir -p "$folder"
    download "https://static.rust-lang.org/rustup/dist/$host/rustup-init" "$installer"
    download "https://static.rust-lang.org/rustup/dist/$host/rustup-init.sha256" "$installer.sha256"
    [ "$(sha256 "$installer")" = "$(cut -d ' ' -f 1 "$installer.sha256")" ] || fail "The checksum of the Rust installer is wrong."
    chmod +x "$installer"
    "$installer" -y --no-modify-path --profile minimal --default-toolchain none
  fi
  export PATH="$CARGO_HOME/bin:$PATH"
  # Installs the version in rust-toolchain.toml.
  rustc --version >/dev/null 2>&1 || rustup toolchain install
  local target
  for target in "$@"; do
    rustup target list --installed | grep -qx "$target" || rustup target add "$target"
  done
}

# Finds JDK 21 and sets JAVA_HOME, unless it is already set.
setup_java() {
  if [ -z "${JAVA_HOME:-}" ]; then
    local candidate
    for candidate in "$(is_macos && /usr/libexec/java_home -F -v 21 2>/dev/null)" /opt/homebrew/opt/openjdk@21 /usr/local/opt/openjdk@21 \
      /usr/lib/jvm/java-21-openjdk /usr/lib/jvm/java-21-openjdk-amd64; do
      if [ -n "$candidate" ] && [ -x "$candidate/bin/javac" ]; then export JAVA_HOME="$candidate"; break; fi
    done
  fi
  if [ -n "${JAVA_HOME:-}" ]; then export PATH="$JAVA_HOME/bin:$PATH"; fi
  javac -version >/dev/null 2>&1 || fail "JDK 21 is missing. On a Mac: brew install openjdk@21. If you have it, set JAVA_HOME."
}

# Prints the path of the iOS SDK: Xcode's on macOS, and the one that xtool installed on Linux.
ios_sdk_path() {
  if is_macos; then xcrun --sdk iphoneos --show-sdk-path
  else echo "$HOME/.swiftpm/swift-sdks/darwin.artifactbundle/Developer/Platforms/iPhoneOS.platform/Developer/SDKs/iPhoneOS.sdk"; fi
}

# Prints the path of the core built for this computer, from which UniFFI generates the bindings. Relative to core/.
host_library() { if is_macos; then echo target/debug/libvendetta_core.dylib; else echo target/debug/libvendetta_core.so; fi; }
