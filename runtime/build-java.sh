#!/usr/bin/env bash
# Builds runtime/out/OpenJDKRuntime.xcframework: Java for iPhones, with the extension host inside it.
# Besides what build-host.sh needs, it takes Xcode on a Mac, and elsewhere clang, lld and an iOS SDK.
#   SDK=/path/to/iPhoneOS.sdk runtime/build-java.sh
#
# It is OpenJDK with only its interpreter, without anything that writes code while running, which iOS forbids.
set -euo pipefail
cd "$(dirname "$0")"
. ../scripts/common.sh
./build-host.sh
archives="$HOME/.cache/vendetta-build/openjdk"
release=https://github.com/1Selxo/Mangatan/releases/download/embedded-openjdk-ios13-v16
sdk=${SDK:-$(ios_sdk)}
if on_mac; then
  clang=$(xcrun -f clang++) lld=$(xcrun -f ld)
else
  clang=clang++ lld=$(command -v ld64.lld || echo "$HOME/.swiftpm/swift-sdks/darwin.artifactbundle/toolset/bin/ld64.lld")
fi

stamp="$(cat build-java.sh out/stamp java/* | sha256)"
result=out/OpenJDKRuntime.xcframework
if [ "$(cat out/java-stamp 2>/dev/null)" = "$stamp" ]; then exit 0; fi

mkdir -p "$archives"
fetch() { # name, SHA-256
  if [ ! -f "$archives/$1" ] || [ "$(sha256 "$archives/$1")" != "$2" ]; then
    download "$release/$1" "$archives/$1"
    [ "$(sha256 "$archives/$1")" = "$2" ] || fail "$1 isn't the file it should be."
  fi
}
fetch OpenJDK.xcframework.zip f21681caae40e508647e7f18c9082f27fa9aa67ee7f1376725eae528fa2d38cb
fetch java_bundle-device.zip 15369b9bb9dfdd400c18c56b30e2f6cf316b81d4e0bae5ddd6b1fe72355c4b0b

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
unzip -q "$archives/OpenJDK.xcframework.zip" -d "$work"
unzip -q "$archives/java_bundle-device.zip" -d "$work"

rm -rf "$result" out/java-stamp
framework="$result/ios-arm64/OpenJDKRuntime.framework"
mkdir -p "$framework/host" out/include
cp java/xcframework.plist "$result/Info.plist"
cp java/Info.plist "$framework/"
cp -r "$work/java_bundle-device" "$framework/lib"
cp out/{host,libraries,logging}.jar "$framework/host/"
cp "$work"/OpenJDK.xcframework/ios-arm64/Headers/jni*.h out/include/

"$clang" -target arm64-apple-ios17.0 -isysroot "$sdk" -c java/exports.cpp -o "$work/exports.o"
"$lld" -dylib -arch arm64 -platform_version ios 17.0 "$(sed -n 's/.*"Version":"\([^"]*\)".*/\1/p' "$sdk/SDKSettings.json" | head -1)" \
  -syslibroot "$sdk" -force_load "$work/OpenJDK.xcframework/ios-arm64/libdevice.a" "$work/exports.o" \
  -install_name @rpath/OpenJDKRuntime.framework/OpenJDKRuntime \
  -lz -lc++ -lSystem -framework Foundation -framework CoreFoundation -o "$framework/OpenJDKRuntime"
printf %s "$stamp" > out/java-stamp
