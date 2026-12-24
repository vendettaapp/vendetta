#!/usr/bin/env bash
# Builds ios/xtool/Vendetta.ipa from a clean checkout, not signed. Best on a Mac with Xcode, xtool, bun and JDK 21.
#   CONFIGURATION=debug scripts/build-ios.sh       instead of the version to use
#   EXTENSIONS=0 scripts/build-ios.sh              without the part that runs sources on the phone, and without a JDK
#   CHECK=1 scripts/build-ios.sh                   adds what tries that part, see runtime/README.md. The debug version always has it.
# On Linux it needs xtool with its iOS SDK, clang, llvm-ar and lld instead of Xcode.
set -euo pipefail
cd "$(dirname "$0")/.."
root=$PWD
. scripts/common.sh
need_plugins
export PATH="$HOME/.local/bin:$HOME/.bun/bin:$PATH"
configuration=${CONFIGURATION:-release}
extensions=${EXTENSIONS:-1}
target=aarch64-apple-ios

need bun "See https://bun.sh"
need python3 "It comes with Xcode's command line tools."
if on_mac; then
  sdk=$(ios_sdk 2>/dev/null) || fail "The iOS SDK is missing. Install Xcode, open it once, then: sudo xcode-select -s /Applications/Xcode.app"
  need xtool "Get it with: brew install xtool-org/tap/xtool"
  clang=$(xcrun -f clang) ar=$(xcrun -f ar)
  # What reads the C headers for Rust.
  export LIBCLANG_PATH="${LIBCLANG_PATH:-$(xcode-select -p)/Toolchains/XcodeDefault.xctoolchain/usr/lib}"
else
  sdk=$(ios_sdk)
  need xtool "See https://github.com/xtool-org/xtool"
  [ -d "$sdk" ] || fail "xtool has no iOS SDK yet. Run: xtool setup"
  clang=clang ar=llvm-ar
fi
if [ "$extensions" = 1 ]; then use_java; fi
use_rust "$HOME/.cache/vendetta-build/rust" $target

echo "== Same features on both platforms"
bun "$root/scripts/parity.ts" ios
bun "$root/scripts/texts.ts" swift

echo "== Rust core"
cd "$root/core"
cargo build --quiet -p vendetta-core --features bindgen-cli
# Only on Linux: on a Mac, the parts that run while building would take the phone's SDK for the Mac's.
on_mac || export SDKROOT="$sdk"
env IPHONEOS_DEPLOYMENT_TARGET=17.0 "CC_aarch64_apple_ios=$clang" "AR_aarch64_apple_ios=$ar" \
  BINDGEN_EXTRA_CLANG_ARGS_aarch64_apple_ios="-isysroot $sdk" \
  cargo rustc --quiet -p vendetta-core --lib --release --target $target --crate-type staticlib
unset SDKROOT

echo "== Swift bindings"
gen=target/swift
rm -rf $gen
target/debug/uniffi-bindgen generate --library "$(host_core)" --language swift --out-dir $gen 2>/dev/null
framework="$root/ios/VendettaFFI.xcframework"
put target/$target/release/libvendetta_core.a "$framework/ios-arm64/libvendetta_core.a"
put $gen/vendetta_coreFFI.h "$framework/ios-arm64/Headers/vendetta_coreFFI.h"
put $gen/vendetta_coreFFI.modulemap "$framework/ios-arm64/Headers/module.modulemap"
put $gen/vendetta_core.swift "$root/ios/Sources/VendettaCore/vendetta_core.swift"
put "$root/scripts/xcframework.plist" "$framework/Info.plist"

echo "== Bundled trackers"
cd "$root/plugins"
bun build.ts
trackers="$root/ios/Sources/Vendetta/Resources/Trackers"
rm -rf "$trackers"
mkdir -p "$(dirname "$trackers")"
cp -r dist "$trackers"

echo "== What runs sources"
if [ "$extensions" = 1 ]; then SDK="$sdk" "$root/runtime/build-java.sh"; else rm -rf "$root/runtime/out/OpenJDKRuntime.xcframework" "$root/runtime/out/java-stamp"; fi

echo "== App ($configuration)"
cd "$root/ios"
xtool dev build --ipa --configuration "$configuration"
set -- xtool/Vendetta.ipa "$sdk"
if [ "$extensions" = 1 ] && { [ "$configuration" = debug ] || [ "${CHECK:-0}" = 1 ]; }; then set -- "$@" "$root/runtime/out/check.jar"; fi
python3 "$root/scripts/stamp-sdk.py" "$@"
echo "$root/ios/xtool/Vendetta.ipa"
