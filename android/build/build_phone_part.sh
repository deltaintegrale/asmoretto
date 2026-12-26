#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-only
# Builds runtime/phone, the prebuilt files that port_to_apk.py puts into every APK.
# The required tools are listed in docs/BUILDING.md. They are searched in $ASMO_TOOLS (default: work/tc).
# The Android SDK and NDK are not needed.
set -e
cd "$(dirname "$0")/../.."
root="$(pwd -W 2>/dev/null || pwd)"
tc="${ASMO_TOOLS:-$root/work/tc}"; tc="${tc//\\//}"
if [ -d "$tc/rustup" ]; then export RUSTUP_HOME="$tc/rustup"; fi
if [ -d "$tc/cargo" ]; then export CARGO_HOME="$tc/cargo"; fi
export CARGO_TARGET_DIR="$tc/target"
sys="$(rustc --print sysroot)"; sys="${sys//\\//}"; host="$(rustc -vV | sed -n 's/^host: //p')"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$(ls "$sys/lib/rustlib/$host/bin/"rust-lld*)"
home="${CARGO_HOME:-$HOME/.cargo}"; command -v cygpath >/dev/null && home="$(cygpath -w "$home")"
libs=""; for l in c m dl log android EGL GLESv3 OpenSLES mediandk aaudio; do libs="$libs -C link-arg=-l$l"; done
# --remap-path-prefix keeps local paths out of the binary
export CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS="-C linker-flavor=ld.lld -L $tc/stub -C link-arg=-z -C link-arg=max-page-size=16384 -C link-arg=--no-as-needed$libs --remap-path-prefix=$home=/cargo --remap-path-prefix=$root=/asmoretto"
py="$(command -v py || command -v python3)"
[ -f "$tc/stub/libaaudio.so" ] || "$py" android/build/link.py "$CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER" "$tc/stub"
cargo rustc --lib --release --locked --target aarch64-linux-android --crate-type cdylib 2>&1 | tail -1
mkdir -p runtime/phone
cp "$tc/target/aarch64-linux-android/release/libplayer.so" runtime/phone/
shell="$tc/shell"; rm -rf "$shell/cls"; mkdir -p "$shell/cls"
java -jar "$tc/ecj.jar" -source 1.8 -target 1.8 -nowarn -cp "$tc/android-all.jar" -d "$shell/cls" android/java
java -cp "$tc/r8.jar" com.android.tools.r8.D8 --release --min-api 28 --lib "$tc/android-all.jar" --output "$shell" $(find "$shell/cls" -name "*.class")
aapt="$(ls "$tc"/aapt2.exe "$tc"/aapt2 2>/dev/null | head -1)"
"$aapt" compile --dir android/res -o "$shell/res.zip"
"$aapt" link -I "$tc/android-all.jar" --manifest android/AndroidManifest.xml -o "$shell/base.apk" "$shell/res.zip" --min-sdk-version 28 --target-sdk-version 34
cp "$shell/classes.dex" android/res/mipmap/icon.png runtime/phone/
"$py" -c "import sys, zipfile; z = zipfile.ZipFile(sys.argv[1]); [open('runtime/phone/' + n, 'wb').write(z.read(n)) for n in ('AndroidManifest.xml', 'resources.arsc')]" "$shell/base.apk"
"$py" tools/elfcheck.py runtime/phone/libplayer.so | head -1
