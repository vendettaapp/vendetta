#!/usr/bin/env bash
# Builds the extension host: runtime/out/host.jar, libraries.jar, logging.jar and check.jar.
# Requires JDK 21 and git, and a network connection for the first build.
#   runtime/build-host.sh [WORK_FOLDER]
#
# Leaves out the server and the video classes of M-Extension-Server, and NewPipe because of its licence (GPL).
set -euo pipefail
cd "$(dirname "$0")"
. ../scripts/common.sh
setup_java
here=$PWD
work=${1:-$HOME/.cache/vendetta-build/runtime}

stamp="$(cat build-host.sh upstream.sh $(find host shared -type f | sort) | sha256)"
is_up_to_date() { [ -f out/host.jar ] && [ -f out/libraries.jar ] && [ -f out/check.jar ] && [ "$(cat out/stamp 2>/dev/null)" = "$stamp" ]; }
if is_up_to_date; then exit 0; fi
# All checkouts share the work folder, so a lock allows only one build at a time. macOS has no flock.
mkdir -p "$(dirname "$work")"
if command -v flock >/dev/null; then exec 9>"$work.lock"; flock 9; fi

./upstream.sh "$work"
cd "$work"
rm -rf out

sources=server/src/main/kotlin
package=eu/kanade/tachiyomi
mv $sources/mextensionserver/util/UrlWithoutDomain.kt "$work/UrlWithoutDomain.kt"
rm -rf $sources/mextensionserver $sources/$package/{animesource,torrentutils} server/src/{test,perf,perfExtension,main/resources} \
  $sources/$package/network/interceptor/{WebViewCloudflareSolver,MegaPlayCompatInterceptor}.kt
mkdir -p $sources/mextensionserver/util
mv UrlWithoutDomain.kt $sources/mextensionserver/util/UrlWithoutDomain.kt
cp -r "$here/shared/." "$here/host/src/." $sources/
mkdir -p server/src/{check,main/java,main/resources}
cp "$here"/host/check/* server/src/check/
cp -r "$here/host/java/." server/src/main/java/
cp "$here"/host/resources/* server/src/main/resources/
cp "$here/host/build.gradle.kts" server/

# Closes the lock's file descriptor for Gradle, whose daemon keeps running and would hold the lock.
./gradlew --quiet --console=plain :server:jar :server:libraries :server:checkJar -PiosRuntime=true 9>&-
logging="$work/build/logging"
rm -rf "$logging"
javac --release 21 --patch-module "java.logging=$here/host/logging" -d "$logging" "$here"/host/logging/java/util/logging/*.java
jar --create --date=2024-01-01T00:00:00Z --file out/logging.jar -C "$logging" .
mkdir -p "$here/out"
cp out/{logging,host,libraries,check}.jar "$here/out/"
printf %s "$stamp" > "$here/out/stamp"
