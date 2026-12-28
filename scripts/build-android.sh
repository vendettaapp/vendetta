#!/usr/bin/env bash
# Builds android/app/build/outputs/apk/*/*.apk from a clean checkout. Requires macOS or Linux with JDK 21, Bun and clang.
#   CONFIGURATION=debug scripts/build-android.sh   builds the debug version instead of the release version
#   ABIS=x86_64 scripts/build-android.sh           builds only for the emulator on a PC, which is faster. Phones and the emulator on a Mac use arm64-v8a.
# The Android SDK, its NDK and Rust are installed in the folder TOOLS. They need about 6 GB. Installing them accepts Google's SDK licences.
# Release builds are signed with this computer's debug key unless VENDETTA_KEYSTORE is set, see docs/RELEASE.md.
set -euo pipefail
cd "$(dirname "$0")/.."
root=$PWD
. scripts/common.sh
require_plugins
export PATH="$HOME/.bun/bin:$PATH"
configuration=${CONFIGURATION:-release}
case $configuration in release) task=assembleRelease tests=testReleaseUnitTest ;; debug) task=assembleDebug tests=testDebugUnitTest ;; *) fail "CONFIGURATION must be release or debug" ;; esac
tools=${TOOLS:-$HOME/.cache/vendetta-build/android}
abis=${ABIS:-arm64-v8a armeabi-v7a x86_64}
api=26
ndk_version=30.0.16248370
mkdir -p "$tools/download"

require bun "See https://bun.sh"
require unzip "Install it with your system's package manager."
setup_java
case "$(uname -s) $(uname -m)" in
  "Darwin arm64") archive=commandlinetools-mac_arm64-17093898_latest.zip sum=5b48dd166df0f8c1fd468a2420f1b763df069a9c host=darwin-x86_64 ;;
  "Darwin x86_64") archive=commandlinetools-mac_x86_64-17093898_latest.zip sum=cb496b3939f2e07eb999cf766d5201641c485d2f host=darwin-x86_64 ;;
  "Linux x86_64") archive=commandlinetools-linux-17093898_latest.zip sum=004febf4fc1c08a429c3a8bb9811ce5b48c69652 host=linux-x86_64 ;;
  *) fail "There is no Android NDK for this kind of computer." ;;
esac
if is_macos; then
  xcode-select -p >/dev/null 2>&1 || fail "Apple's command line tools are missing. Install them with: xcode-select --install"
fi

# The old name of ANDROID_HOME. Gradle fails when both are set to different folders.
unset ANDROID_SDK_ROOT
export ANDROID_HOME="$tools/sdk" ANDROID_USER_HOME="$tools/user" GRADLE_USER_HOME="$tools/gradle"
if [ ! -d "$ANDROID_HOME/ndk/$ndk_version" ]; then
  echo "== Android SDK"
  download "https://dl.google.com/android/repository/$archive" "$tools/download/$archive"
  [ "$(sha1 "$tools/download/$archive")" = $sum ] || fail "The checksum of the Android tools is wrong."
  mkdir -p "$ANDROID_HOME/cmdline-tools"
  rm -rf "$ANDROID_HOME/cmdline-tools/latest" "$ANDROID_HOME/cmdline-tools/cmdline-tools"
  unzip -q "$tools/download/$archive" -d "$ANDROID_HOME/cmdline-tools"
  mv "$ANDROID_HOME/cmdline-tools/cmdline-tools" "$ANDROID_HOME/cmdline-tools/latest"
  manager="$ANDROID_HOME/cmdline-tools/latest/bin/sdkmanager"
  yes 2>/dev/null | "$manager" --licenses >/dev/null || true
  "$manager" --install platforms/android-37.2 build-tools/37.0.0 platform-tools "ndk/$ndk_version"
fi
llvm="$ANDROID_HOME/ndk/$ndk_version/toolchains/llvm/prebuilt/$host"
# bindgen reads C headers with libclang. On Linux it finds the system's own.
if is_macos; then export LIBCLANG_PATH="${LIBCLANG_PATH:-$(xcode-select -p)/Toolchains/XcodeDefault.xctoolchain/usr/lib}"; [ -d "$LIBCLANG_PATH" ] || LIBCLANG_PATH="$(xcode-select -p)/usr/lib"; fi

setup_rust "$tools/rust" aarch64-linux-android armv7-linux-androideabi x86_64-linux-android

echo "== Feature and text checks"
bun "$root/scripts/parity.ts" android
bun "$root/scripts/texts.ts" kotlin

echo "== Rust core"
cd "$root/core"
generated="$root/android/app/generated"
cargo build --locked --quiet -p vendetta-core --features bindgen-cli
for abi in $abis; do
  case $abi in arm64-v8a) target=aarch64-linux-android ;; armeabi-v7a) target=armv7-linux-androideabi ;; x86_64) target=x86_64-linux-android ;; *) fail "unknown ABI $abi" ;; esac
  name=${target//-/_}
  env_name=$(printf %s "$name" | tr '[:lower:]' '[:upper:]')
  # The NDK's clang uses another name for this target.
  clang=${target/armv7-/armv7a-}
  env "CC_$name=$llvm/bin/$clang$api-clang" "AR_$name=$llvm/bin/llvm-ar" "CARGO_TARGET_${env_name}_LINKER=$llvm/bin/$clang$api-clang" \
    "BINDGEN_EXTRA_CLANG_ARGS_$name=--target=$clang$api --sysroot=$llvm/sysroot" \
    cargo rustc --locked --quiet -p vendetta-core --lib --release --target $target --crate-type cdylib
  copy_if_changed "target/$target/release/libvendetta_core.so" "$generated/jniLibs/$abi/libvendetta_core.so"
done

echo "== Kotlin bindings"
gen=target/kotlin
rm -rf $gen
target/debug/uniffi-bindgen generate "$(host_library)" --no-format --language kotlin --config "$root/android/uniffi.toml" --out-dir $gen
copy_if_changed $gen/party/cleo/vendetta/core/vendetta_core.kt "$generated/kotlin/party/cleo/vendetta/core/vendetta_core.kt"

echo "== Bundled trackers"
cd "$root/plugins"
bun build.ts
rm -rf "$generated/assets/trackers"
mkdir -p "$generated/assets"
cp -r dist "$generated/assets/trackers"

echo "== Classes for extensions"
# Copies the classes of Mihon's interface from the same upstream as the iPhone's runtime, without its replacements for Android's own classes.
# The code in runtime/shared is a source folder of the app.
upstream="$tools/extension-classes"
"$root/runtime/upstream.sh" "$upstream"
rm -rf "$generated/extensions"
mkdir -p "$generated/extensions"
(cd "$upstream/server/src/main/kotlin" && tar -cf - eu/kanade/tachiyomi/{AppInfo,AppModule}.kt \
  eu/kanade/tachiyomi/network/{JavaScriptEngine,OkHttpExtensions,ProgressListener,Requests}.kt \
  eu/kanade/tachiyomi/network/interceptor/{IgnoreGzip,RateLimit,SpecificHostRateLimit}Interceptor.kt \
  eu/kanade/tachiyomi/source/{CatalogueSource,ConfigurableSource,Source,SourceFactory,UnmeteredSource}.kt \
  eu/kanade/tachiyomi/source/{model,online}/*.kt eu/kanade/tachiyomi/util/*.kt eu/kanade/tachiyomi/util/lang/*.kt \
  mextensionserver/util/UrlWithoutDomain.kt) | tar -xf - -C "$generated/extensions"

echo "== App ($configuration)"
cd "$root/android"
./gradlew --console=plain --quiet ":app:$task" ":app:$tests" "-Pabis=${abis// /,}" "-Ptested=$configuration"
ls -1 "$root"/android/app/build/outputs/apk/"$configuration"/*.apk
