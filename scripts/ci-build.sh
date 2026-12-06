#!/bin/bash
# gangli's build for one OS, on a runner of this repository's GitHub Actions (.github/workflows/build.yml).
# usage: ci-build.sh linux | windows | macos | android   (env: GANGLI_BUILD = N of the version 0.0.N, 0 when not
# a release; android: ANDROID_KEYSTORE (base64) and ANDROID_KEYSTORE_PASSWORD, the app's signing key, if set)
# out/ci gets the binaries; ~/.gangli-ci keeps zig, cargo-zigbuild, the cargo registry and the target dir (cached
# between runs by the workflow).
set -e
OS="$1"
OUT="${OUT:-$PWD/out/ci}"; CACHE="${CACHE:-$HOME/.gangli-ci}"
mkdir -p "$CACHE" "$OUT"
export GANGLI_BUILD="${GANGLI_BUILD:-0}"
export CARGO_TARGET_DIR="$CACHE/target"
export CARGO_HOME="$CACHE/cargo-home"
export RUSTUP_HOME="${RUSTUP_HOME:-$HOME/.rustup}"
mkdir -p "$CARGO_HOME"
# the runner images ship rustup; reuse its binaries from the default CARGO_HOME
export PATH="$CARGO_HOME/bin:$HOME/.cargo/bin:$PATH"
command -v rustup > /dev/null || { curl -sSf https://sh.rustup.rs | sh -s -- -y --no-modify-path --profile minimal; }
rustup toolchain install stable --profile minimal > /dev/null
rustup default stable > /dev/null
rustc --version

case "$OS" in
linux)
  # zig as the C toolchain / linker; musl, statically linked: the binaries need nothing on the system
  [ -x "$CACHE/venv/bin/python3" ] || python3 -m venv "$CACHE/venv"
  "$CACHE/venv/bin/python3" -c 'import ziglang' 2> /dev/null || "$CACHE/venv/bin/pip" install -q 'ziglang<0.15'
  export PATH="$CACHE/venv/bin:$PATH"
  [ -x "$CACHE/tools/bin/cargo-zigbuild" ] || cargo install -q --locked --root "$CACHE/tools" cargo-zigbuild
  export PATH="$CACHE/tools/bin:$PATH"
  rustup target add x86_64-unknown-linux-musl aarch64-unknown-linux-musl > /dev/null
  cargo test --release
  for A in x86_64 aarch64; do
    cargo zigbuild --release --target "$A-unknown-linux-musl"
    cp "$CARGO_TARGET_DIR/$A-unknown-linux-musl/release/gangli" "$OUT/gangli-linux-$A"
    file "$OUT/gangli-linux-$A" || true
  done
  ;;
windows)
  export RUSTFLAGS="-C target-feature=+crt-static"
  cargo test --release --target x86_64-pc-windows-msvc
  cargo build --release --target x86_64-pc-windows-msvc
  cp "$CARGO_TARGET_DIR/x86_64-pc-windows-msvc/release/gangli.exe" "$OUT/gangli-windows-x86_64.exe"
  ;;
macos)
  rustup target add aarch64-apple-darwin x86_64-apple-darwin > /dev/null
  export MACOSX_DEPLOYMENT_TARGET=11.0
  cargo test --release
  for A in aarch64 x86_64; do cargo build --release --target "$A-apple-darwin"; done
  lipo -create -output "$OUT/gangli-macos-universal" \
    "$CARGO_TARGET_DIR/aarch64-apple-darwin/release/gangli" "$CARGO_TARGET_DIR/x86_64-apple-darwin/release/gangli"
  codesign --force -s - "$OUT/gangli-macos-universal"
  ;;
android)
  # The gangli app (android/): gangli as a library (src/lib.rs + src/android.rs, loaded by the app) for arm64
  # and armv7 (Fire TVs run 32-bit), built with the runner's NDK, in an APK put together without Gradle
  # (aapt2, javac, d8, zipalign, apksigner of the SDK).
  SDK="${ANDROID_HOME:-$ANDROID_SDK_ROOT}"; NDK="${ANDROID_NDK_LATEST_HOME:-$ANDROID_NDK_HOME}"
  BT="$(ls -d "$SDK"/build-tools/[0-9]* | sort -V | tail -1)"
  PLAT="$(ls -d "$SDK"/platforms/android-[0-9]* | grep -E "/android-[0-9.]+$" | sort -V | tail -1)"  # stable ones, no betas
  TC="$NDK/toolchains/llvm/prebuilt/linux-x86_64/bin"
  API=26
  echo "sdk $BT $PLAT, ndk $NDK"
  rustup target add aarch64-linux-android armv7-linux-androideabi > /dev/null
  W="$CACHE/apk"; rm -rf "$W"; mkdir -p "$W/gen" "$W/classes" "$W/dex" "$W/apk"
  for T in aarch64-linux-android:arm64-v8a:aarch64-linux-android armv7-linux-androideabi:armeabi-v7a:armv7a-linux-androideabi; do
    IFS=: read -r RT ABI CC_PREFIX <<< "$T"
    U="$(echo "$RT" | tr 'a-z-' 'A-Z_')"; L="$(echo "$RT" | tr '-' '_')"
    export "CARGO_TARGET_${U}_LINKER=$TC/$CC_PREFIX$API-clang" "CC_$L=$TC/$CC_PREFIX$API-clang" "AR_$L=$TC/llvm-ar"
    cargo rustc --release --lib --crate-type cdylib --target "$RT"
    mkdir -p "$W/apk/lib/$ABI"
    cp "$CARGO_TARGET_DIR/$RT/release/libgangli.so" "$W/apk/lib/$ABI/libgangli.so"
  done
  VC=$(( GANGLI_BUILD > 0 ? GANGLI_BUILD : 1 ))
  "$BT/aapt2" compile --dir android/res -o "$W/res.zip"
  "$BT/aapt2" link -o "$W/base.apk" -I "$PLAT/android.jar" --manifest android/AndroidManifest.xml -R "$W/res.zip" \
    --java "$W/gen" --min-sdk-version $API --target-sdk-version 35 --version-code $VC --version-name "0.0.$GANGLI_BUILD"
  # java.* from the JDK's own Java 8 (android.jar's has no LambdaMetafactory for javac), android.* from the SDK
  javac --release 8 -nowarn -encoding UTF-8 -classpath "$PLAT/android.jar" -d "$W/classes" \
    $(find android/src "$W/gen" -name '*.java')
  "$BT/d8" --release --min-api $API --lib "$PLAT/android.jar" --output "$W/dex" $(find "$W/classes" -name '*.class')
  cp "$W/base.apk" "$W/unsigned.apk"
  (cd "$W/dex" && zip -q "$W/unsigned.apk" classes.dex)
  (cd "$W/apk" && zip -q -r "$W/unsigned.apk" lib)
  "$BT/zipalign" -f -p 4 "$W/unsigned.apk" "$W/aligned.apk"
  # Android takes an update only with the same signing key: the repository's secret when it is set, else a
  # test key kept in the runner cache (installs of a later build may need the app uninstalled first).
  if [ -n "$ANDROID_KEYSTORE" ]; then
    echo "$ANDROID_KEYSTORE" | base64 -d > "$W/release.keystore"; KS="$W/release.keystore"
    export KS_PASS="$ANDROID_KEYSTORE_PASSWORD"
  else
    KS="$CACHE/android-test.keystore"; export KS_PASS=gangli-test
    [ -f "$KS" ] || keytool -genkeypair -keystore "$KS" -storetype PKCS12 -storepass "$KS_PASS" -alias gangli \
      -keyalg RSA -keysize 3072 -validity 10000 -dname "CN=gangli test key" > /dev/null
    echo "warning: signed with the test key of the runner cache (no ANDROID_KEYSTORE secret)"
  fi
  "$BT/apksigner" sign --v4-signing-enabled false --ks "$KS" --ks-pass env:KS_PASS --out "$OUT/gangli-android.apk" "$W/aligned.apk"
  "$BT/apksigner" verify --print-certs "$OUT/gangli-android.apk" | grep -i 'SHA-256' || true
  ;;
*) echo "usage: ci-build.sh linux | windows | macos | android"; exit 2;;
esac
ls -la "$OUT"
