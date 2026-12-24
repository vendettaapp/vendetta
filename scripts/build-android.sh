#!/usr/bin/env bash
# Builds android/app/build/outputs/apk/*/*.apk from a clean checkout. Runs on a Mac or Linux with JDK 21, bun and clang.
#   CONFIGURATION=debug scripts/build-android.sh   instead of the version to use
#   ABIS=x86_64 scripts/build-android.sh           only for the emulator, which is quicker. ABIS=arm64-v8a is for new phones and Macs.
# TOOLS is where the Android SDK, its NDK and Rust go. They need about 6 GB, and fetching them accepts Google's SDK licences.
# The version to use is signed with this computer's own key, unless VENDETTA_KEYSTORE names another, see docs/RELEASE.md.
set -euo pipefail
cd "$(dirname "$0")/.."
root=$PWD
. scripts/common.sh
need_plugins
export PATH="$HOME/.bun/bin:$PATH"
configuration=${CONFIGURATION:-release}
case $configuration in release) task=assembleRelease ;; debug) task=assembleDebug ;; *) fail "CONFIGURATION is release or debug" ;; esac
tools=${TOOLS:-$HOME/.cache/vendetta-build/android}
abis=${ABIS:-arm64-v8a armeabi-v7a x86_64}
api=26
ndk_version=30.0.16248370
mkdir -p "$tools/download"

need bun "See https://bun.sh"
need unzip "Install it with your system's package manager."
use_java
case "$(uname -s) $(uname -m)" in
  "Darwin arm64") archive=commandlinetools-mac_arm64-17093898_latest.zip sum=5b48dd166df0f8c1fd468a2420f1b763df069a9c host=darwin-x86_64 ;;
  "Darwin x86_64") archive=commandlinetools-mac_x86_64-17093898_latest.zip sum=cb496b3939f2e07eb999cf766d5201641c485d2f host=darwin-x86_64 ;;
  "Linux x86_64") archive=commandlinetools-linux-17093898_latest.zip sum=004febf4fc1c08a429c3a8bb9811ce5b48c69652 host=linux-x86_64 ;;
  *) fail "Google has no Android NDK for this kind of computer." ;;
esac
if on_mac; then
  xcode-select -p >/dev/null 2>&1 || fail "Apple's command line tools are missing. Get them with: xcode-select --install"
fi

# The old name of ANDROID_HOME. Gradle refuses to build when the two differ, and some computers set it.
unset ANDROID_SDK_ROOT
export ANDROID_HOME="$tools/sdk" ANDROID_USER_HOME="$tools/user" GRADLE_USER_HOME="$tools/gradle"
if [ ! -d "$ANDROID_HOME/ndk/$ndk_version" ]; then
  echo "== Android SDK"
  download "https://dl.google.com/android/repository/$archive" "$tools/download/$archive"
  [ "$(sha1 "$tools/download/$archive")" = $sum ] || fail "The Android tools came damaged."
  mkdir -p "$ANDROID_HOME/cmdline-tools"
  rm -rf "$ANDROID_HOME/cmdline-tools/latest" "$ANDROID_HOME/cmdline-tools/cmdline-tools"
  unzip -q "$tools/download/$archive" -d "$ANDROID_HOME/cmdline-tools"
  mv "$ANDROID_HOME/cmdline-tools/cmdline-tools" "$ANDROID_HOME/cmdline-tools/latest"
  manager="$ANDROID_HOME/cmdline-tools/latest/bin/sdkmanager"
  yes 2>/dev/null | "$manager" --licenses >/dev/null || true
  "$manager" --install platforms/android-37.2 build-tools/37.0.0 platform-tools "ndk/$ndk_version"
fi
llvm="$ANDROID_HOME/ndk/$ndk_version/toolchains/llvm/prebuilt/$host"
# What reads the C headers for Rust. On Linux it is the system's clang.
if on_mac; then export LIBCLANG_PATH="${LIBCLANG_PATH:-$(xcode-select -p)/Toolchains/XcodeDefault.xctoolchain/usr/lib}"; [ -d "$LIBCLANG_PATH" ] || LIBCLANG_PATH="$(xcode-select -p)/usr/lib"; fi

use_rust "$tools/rust" aarch64-linux-android armv7-linux-androideabi x86_64-linux-android

echo "== Same features on both platforms"
bun "$root/scripts/parity.ts" android
bun "$root/scripts/texts.ts" kotlin

echo "== Rust core"
cd "$root/core"
made="$root/android/app/made"
cargo build --quiet -p vendetta-core --features bindgen-cli
for abi in $abis; do
  case $abi in arm64-v8a) target=aarch64-linux-android ;; armeabi-v7a) target=armv7-linux-androideabi ;; x86_64) target=x86_64-linux-android ;; *) fail "unknown ABI $abi" ;; esac
  name=${target//-/_}
  loud=$(printf %s "$name" | tr '[:lower:]' '[:upper:]')
  # The compiler has another name for it.
  clang=${target/armv7-/armv7a-}
  env "CC_$name=$llvm/bin/$clang$api-clang" "AR_$name=$llvm/bin/llvm-ar" "CARGO_TARGET_${loud}_LINKER=$llvm/bin/$clang$api-clang" \
    "BINDGEN_EXTRA_CLANG_ARGS_$name=--target=$clang$api --sysroot=$llvm/sysroot" \
    cargo rustc --quiet -p vendetta-core --lib --release --target $target --crate-type cdylib
  put "target/$target/release/libvendetta_core.so" "$made/jniLibs/$abi/libvendetta_core.so"
done

echo "== Kotlin bindings"
gen=target/kotlin
rm -rf $gen
target/debug/uniffi-bindgen generate "$(host_core)" --no-format --language kotlin --config "$root/android/uniffi.toml" --out-dir $gen
put $gen/party/cleo/vendetta/core/vendetta_core.kt "$made/kotlin/party/cleo/vendetta/core/vendetta_core.kt"

echo "== Bundled trackers"
cd "$root/plugins"
bun build.ts
rm -rf "$made/assets/trackers"
mkdir -p "$made/assets"
cp -r dist "$made/assets/trackers"

echo "== Classes that sources expect"
# From where the iPhone's runtime has them. What it needs instead of Android stays out, and what is ours in runtime/shared
# is a source folder of the app.
upstream="$tools/extension-classes"
"$root/runtime/upstream.sh" "$upstream"
rm -rf "$made/extensions"
mkdir -p "$made/extensions"
(cd "$upstream/server/src/main/kotlin" && tar -cf - eu/kanade/tachiyomi/{AppInfo,AppModule}.kt \
  eu/kanade/tachiyomi/network/{JavaScriptEngine,OkHttpExtensions,ProgressListener,Requests}.kt \
  eu/kanade/tachiyomi/network/interceptor/{IgnoreGzip,RateLimit,SpecificHostRateLimit}Interceptor.kt \
  eu/kanade/tachiyomi/source/{CatalogueSource,ConfigurableSource,Source,SourceFactory,UnmeteredSource}.kt \
  eu/kanade/tachiyomi/source/{model,online}/*.kt eu/kanade/tachiyomi/util/*.kt eu/kanade/tachiyomi/util/lang/*.kt \
  mextensionserver/util/UrlWithoutDomain.kt) | tar -xf - -C "$made/extensions"

echo "== App ($configuration)"
cd "$root/android"
./gradlew --console=plain --quiet ":app:$task" "-Pabis=${abis// /,}"
ls -1 "$root"/android/app/build/outputs/apk/"$configuration"/*.apk
