#!/usr/bin/env bash
# Builds the extension host: runtime/out/host.jar, libraries.jar, logging.jar and check.jar. Needs JDK 21, git and a network the first time.
#   runtime/build-host.sh [WORK_FOLDER]
#
# M-Extension-Server's server, its video parts and NewPipe, which is under the GPL, are left out.
set -euo pipefail
cd "$(dirname "$0")"
. ../scripts/common.sh
use_java
here=$PWD
work=${1:-$HOME/.cache/vendetta-build/runtime}

stamp="$(cat build-host.sh upstream.sh $(find host shared -type f | sort) | sha256)"
if [ -f out/check.jar ] && [ "$(cat out/stamp 2>/dev/null)" = "$stamp" ]; then exit 0; fi

./upstream.sh "$work"
cd "$work"
rm -rf out

code=server/src/main/kotlin
main=eu/kanade/tachiyomi
mv $code/mextensionserver/util/UrlWithoutDomain.kt "$work/keep.kt"
rm -rf $code/mextensionserver $code/$main/{animesource,torrentutils} server/src/{test,perf,perfExtension,main/resources} \
  $code/$main/network/interceptor/{WebViewCloudflareSolver,MegaPlayCompatInterceptor}.kt
mkdir -p $code/mextensionserver/util
mv keep.kt $code/mextensionserver/util/UrlWithoutDomain.kt
cp -r "$here/shared/." "$here/host/src/." $code/
mkdir -p server/src/{check,main/java,main/resources}
cp "$here"/host/check/* server/src/check/
cp -r "$here/host/java/." server/src/main/java/
cp "$here"/host/resources/* server/src/main/resources/
cp "$here/host/build.gradle.kts" server/

./gradlew --quiet --console=plain :server:jar :server:libraries :server:checkJar -PiosRuntime=true
logging="$work/build/logging"
rm -rf "$logging"
javac --release 21 --patch-module "java.logging=$here/host/logging" -d "$logging" "$here"/host/logging/java/util/logging/*.java
jar --create --date=2024-01-01T00:00:00Z --file out/logging.jar -C "$logging" .
mkdir -p "$here/out"
cp out/{logging,host,libraries,check}.jar "$here/out/"
printf %s "$stamp" > "$here/out/stamp"
