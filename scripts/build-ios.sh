#!/usr/bin/env bash
# Builds an unsigned ios/xtool/Vendetta.ipa from a clean checkout. Requires macOS with Xcode, xtool, Bun and JDK 21,
# or Linux with xtool and its iOS SDK, clang, llvm-ar, lld, Bun and JDK 21.
#   CONFIGURATION=debug scripts/build-ios.sh       builds the debug version instead of the release version
#   EXTENSIONS=0 scripts/build-ios.sh              leaves out the extension runtime, and doesn't need a JDK
#   CHECK=1 scripts/build-ios.sh                   includes the runtime's self-check, see runtime/README.md. Debug builds always include it.
set -euo pipefail
cd "$(dirname "$0")/.."
root=$PWD
. scripts/common.sh
require_plugins
export PATH="$HOME/.local/bin:$HOME/.bun/bin:$PATH"
configuration=${CONFIGURATION:-release}
extensions=${EXTENSIONS:-1}
target=aarch64-apple-ios

require bun "See https://bun.sh"
require python3 "It is part of Xcode's command line tools."
if is_macos; then
  sdk=$(ios_sdk_path 2>/dev/null) || fail "The iOS SDK is missing. Install Xcode, open it once, then: sudo xcode-select -s /Applications/Xcode.app"
  require xtool "Install it with: brew install xtool-org/tap/xtool"
  clang=$(xcrun -f clang) ar=$(xcrun -f ar)
  # bindgen reads C headers with libclang.
  export LIBCLANG_PATH="${LIBCLANG_PATH:-$(xcode-select -p)/Toolchains/XcodeDefault.xctoolchain/usr/lib}"
else
  sdk=$(ios_sdk_path)
  require xtool "See https://github.com/xtool-org/xtool"
  [ -d "$sdk" ] || fail "xtool has no iOS SDK yet. Run: xtool setup"
  clang=clang ar=llvm-ar
fi
if [ "$extensions" = 1 ]; then setup_java; fi
setup_rust "$HOME/.cache/vendetta-build/rust" $target

echo "== Feature and text checks"
bun "$root/scripts/parity.ts" ios
bun "$root/scripts/texts.ts" swift

echo "== Rust core"
cd "$root/core"
cargo build --locked --quiet -p vendetta-core --features bindgen-cli
# Not on macOS, where build scripts would be compiled with the iOS SDK instead of the one for macOS.
is_macos || export SDKROOT="$sdk"
# A dependency of the core also builds a dynamic library. Nothing uses it, but it has to link.
is_macos || export CARGO_TARGET_AARCH64_APPLE_IOS_LINKER="$clang" CARGO_TARGET_AARCH64_APPLE_IOS_RUSTFLAGS="-Clink-arg=-fuse-ld=lld"
env IPHONEOS_DEPLOYMENT_TARGET=17.0 "CC_aarch64_apple_ios=$clang" "AR_aarch64_apple_ios=$ar" \
  BINDGEN_EXTRA_CLANG_ARGS_aarch64_apple_ios="-isysroot $sdk" \
  cargo rustc --locked --quiet -p vendetta-core --lib --release --target $target --crate-type staticlib
unset SDKROOT

echo "== Swift bindings"
gen=target/swift
rm -rf $gen
target/debug/uniffi-bindgen generate --library "$(host_library)" --language swift --out-dir $gen 2>/dev/null
framework="$root/ios/VendettaFFI.xcframework"
copy_if_changed target/$target/release/libvendetta_core.a "$framework/ios-arm64/libvendetta_core.a"
copy_if_changed $gen/vendetta_coreFFI.h "$framework/ios-arm64/Headers/vendetta_coreFFI.h"
copy_if_changed $gen/vendetta_coreFFI.modulemap "$framework/ios-arm64/Headers/module.modulemap"
copy_if_changed $gen/vendetta_core.swift "$root/ios/Sources/VendettaCore/vendetta_core.swift"
copy_if_changed "$root/scripts/xcframework.plist" "$framework/Info.plist"

echo "== Bundled trackers"
cd "$root/plugins"
bun build.ts
trackers="$root/ios/Sources/Vendetta/Resources/Trackers"
rm -rf "$trackers"
mkdir -p "$(dirname "$trackers")"
cp -r dist "$trackers"

echo "== Extension runtime"
if [ "$extensions" = 1 ]; then SDK="$sdk" "$root/runtime/build-java.sh"; else rm -rf "$root/runtime/out/OpenJDKRuntime.xcframework" "$root/runtime/out/java-stamp"; fi

echo "== App ($configuration)"
cd "$root/ios"
xtool dev build --ipa --configuration "$configuration"
set -- xtool/Vendetta.ipa "$sdk"
if [ "$extensions" = 1 ] && { [ "$configuration" = debug ] || [ "${CHECK:-0}" = 1 ]; }; then set -- "$@" "$root/runtime/out/check.jar"; fi
python3 "$root/scripts/finish-ipa.py" "$@"
echo "$root/ios/xtool/Vendetta.ipa"
