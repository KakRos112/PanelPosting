#!/bin/sh
# Bangun ulang reader.jar setelah Reader.java diubah. Butuh JDK dan Android SDK (platform 31, build-tools 35).
set -e
cd "$(dirname "$0")"
SDK="${ANDROID_HOME:-$LOCALAPPDATA/Android/Sdk}"
OUT="$(mktemp -d)"
"$JAVA_HOME/bin/javac" -source 8 -target 8 -nowarn -cp "$SDK/platforms/android-31/android.jar" -d "$OUT" Reader.java
"$JAVA_HOME/bin/java" -cp "$SDK/build-tools/35.0.0/lib/d8.jar" com.android.tools.r8.D8 --release --min-api 26 --lib "$SDK/platforms/android-31/android.jar" --output reader.jar "$OUT/Reader.class"
