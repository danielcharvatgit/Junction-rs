#!/bin/sh
# Runs inside the junction-rs-build-android container (see ../../build.py):
#   /src     a copy of the sources (read-only): Cargo.toml, Cargo.lock, src/,
#            core/, android/, data/icons/
#   /target  caches: cargo, Gradle, the debug signing key (volume)
#   /out     where junction-rs-<version>.apk is written
set -eu
VERSION=${VERSION:-$(sed -n 's/^version = "\(.*\)"/\1/p' /src/Cargo.toml | head -n1)}
export GRADLE_USER_HOME=/target/gradle-home
# Keep the debug signing key, so that new builds install over old ones.
# (Java takes the home directory from /etc/passwd, not from HOME.)
export HOME=/target/android-home
export ANDROID_USER_HOME="$HOME/.android"
mkdir -p "$ANDROID_USER_HOME"

# Gradle writes next to the sources: build from a copy.
WORK=/target/android-work
rm -rf "$WORK"
mkdir -p "$WORK"
cp -r /src/. "$WORK/"
rm -rf "$WORK/android/app/build" "$WORK/android/.gradle" "$WORK/android/rust/target" "$WORK/android/app/src/main/jniLibs"

# --- Launcher icons from the app's SVG ---------------------------------------------
for pair in mdpi:48 hdpi:72 xhdpi:96 xxhdpi:144 xxxhdpi:192; do
    dir="$WORK/android/app/src/main/res/mipmap-${pair%%:*}"
    mkdir -p "$dir"
    rsvg-convert -w "${pair##*:}" -h "${pair##*:}" "$WORK/data/icons/re.sonny.Junction.svg" -o "$dir/ic_launcher.png"
done

# --- Rust core: tests, then one library per ABI ---------------------------------
TOOLCHAIN="$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin"
API=24
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$TOOLCHAIN/aarch64-linux-android$API-clang"
export CARGO_TARGET_ARMV7_LINUX_ANDROIDEABI_LINKER="$TOOLCHAIN/armv7a-linux-androideabi$API-clang"
export CARGO_TARGET_X86_64_LINUX_ANDROID_LINKER="$TOOLCHAIN/x86_64-linux-android$API-clang"
# 16 KiB page alignment (Android 15+ devices with 16 KiB pages).
PAGES="-C link-arg=-Wl,-z,max-page-size=16384"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS="$PAGES"
export CARGO_TARGET_ARMV7_LINUX_ANDROIDEABI_RUSTFLAGS="$PAGES"
export CARGO_TARGET_X86_64_LINUX_ANDROID_RUSTFLAGS="$PAGES"
cd "$WORK"
cargo test --locked --quiet -p junction-core --target-dir /target/android-rust-host
# The JNI library in this container's JVM: the same calls the app makes.
cargo build --locked --quiet -p junction-android --target-dir /target/android-rust-host
JAVA="$WORK/android/app/src/main/java/re/sonny/junction"
mkdir -p "$WORK/core-test"
javac -encoding UTF-8 -d "$WORK/core-test" "$JAVA/Core.java" "$JAVA/Nav.java" \
    "$WORK/android/test/re/sonny/junction/CoreTest.java"
java -Djava.library.path=/target/android-rust-host/debug -cp "$WORK/core-test" re.sonny.junction.CoreTest "$VERSION"
for pair in aarch64-linux-android:arm64-v8a armv7-linux-androideabi:armeabi-v7a x86_64-linux-android:x86_64; do
    triple=${pair%%:*}
    abi=${pair##*:}
    cargo build --release --locked -p junction-android --target "$triple" --target-dir /target/android-rust
    mkdir -p "$WORK/android/app/src/main/jniLibs/$abi"
    cp "/target/android-rust/$triple/release/libjunction_android.so" "$WORK/android/app/src/main/jniLibs/$abi/"
done

# --- APK -------------------------------------------------------------------------
cd "$WORK/android"
gradle --no-daemon --quiet -PjunctionVersion="$VERSION" assembleRelease
cp app/build/outputs/apk/release/app-release.apk "/out/junction-rs-$VERSION.apk"
"$ANDROID_HOME/build-tools/35.0.0/apksigner" verify "/out/junction-rs-$VERSION.apk"
echo "dist/junction-rs-$VERSION.apk"
