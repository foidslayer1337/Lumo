#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
BT="${BUILD_TOOLS:-${ANDROID_HOME:-}/build-tools/35.0.0}"
SDK="${ANDROID_JAR:-${ANDROID_HOME:-}/platforms/android-35/android.jar}"
BUILD="$PWD/build"
mkdir -p "$BUILD"
ZX="$BUILD/zxing-core.jar"
if ! test -s "$ZX"; then
    curl -fsSL --retry 3 https://repo.maven.apache.org/maven2/com/google/zxing/core/3.5.3/core-3.5.3.jar -o "$ZX"
fi
echo "8d8064c1636fdaef7189dd9055c7d59950a8940a12f2293956446ec3c109fd82  $ZX" | sha256sum --check
rm -rf "$BUILD/classes" "$BUILD/dex" "$BUILD/generated"
mkdir -p "$BUILD"/{classes,dex,generated}
"$BT/aapt2" compile --dir res -o "$BUILD/res.zip"
"$BT/aapt2" link -A assets -I "$SDK" --manifest AndroidManifest.xml --java "$BUILD/generated" -o "$BUILD/unsigned.apk" "$BUILD/res.zip"
javac --release 11 -encoding UTF-8 -cp "$SDK:$ZX" -d "$BUILD/classes" "$BUILD/generated/dev/lumo/R.java" src/dev/lumo/*.java
jar cf "$BUILD/code.jar" -C "$BUILD/classes" .
"$BT/d8" --release --min-api 29 --lib "$SDK" --output "$BUILD/dex" "$BUILD/code.jar" "$ZX"
(cd "$BUILD/dex" && zip -q -0 ../unsigned.apk classes*.dex)
"$BT/zipalign" -f -p 4 "$BUILD/unsigned.apk" "$BUILD/aligned.apk"
if test -z "${LUMO_KEYSTORE:-}"; then
    LUMO_KEYSTORE="$BUILD/debug.p12"
    export LUMO_PASSWORD=android
    if ! test -e "$LUMO_KEYSTORE"; then
        keytool -genkeypair -keystore "$LUMO_KEYSTORE" -storepass:env LUMO_PASSWORD -keyalg RSA -keysize 3072 -validity 3650 -alias lumo -dname "CN=Lumo Local Test"
    fi
fi
"$BT/apksigner" sign --ks "$LUMO_KEYSTORE" --ks-pass env:LUMO_PASSWORD --out "$BUILD/Lumo.apk" "$BUILD/aligned.apk"
"$BT/apksigner" verify --verbose "$BUILD/Lumo.apk"
