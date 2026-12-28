#!/bin/bash
# Compila o cdylib Rust (apps/lightcraft-android) para arm64 e monta o APK
# debug. Toolchain local em ~/workspace/toolchains (nada global).
# Uso: packaging/android/build-apk.sh [debug|release]
set -euo pipefail

TC="${TOOLCHAINS:-$HOME/workspace/toolchains}"
REPO="$(cd "$(dirname "$0")/../.." && pwd)"
MODE="${1:-debug}"
NDK="$TC/android-sdk/ndk/27.2.12479018"
LLVM="$NDK/toolchains/llvm/prebuilt/linux-x86_64/bin"
API=26

export RUSTUP_HOME="$TC/rustup" CARGO_HOME="$TC/cargo"
export JAVA_HOME="$TC/jdk" ANDROID_HOME="$TC/android-sdk" ANDROID_NDK_HOME="$NDK"
export PATH="$TC/cargo/bin:$JAVA_HOME/bin:$PATH"
# Linker e compilador C do NDK para o alvo; alinhamento de pagina de 16 KB
# (Android 15+) via flag do linker.
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$LLVM/aarch64-linux-android${API}-clang"
export CC_aarch64_linux_android="$LLVM/aarch64-linux-android${API}-clang"
export CXX_aarch64_linux_android="$LLVM/aarch64-linux-android${API}-clang++"
export AR_aarch64_linux_android="$LLVM/llvm-ar"
export RUSTFLAGS="${RUSTFLAGS:-} -C link-arg=-Wl,-z,max-page-size=16384 -C force-unwind-tables=no -C link-arg=-Wl,--no-eh-frame-hdr"

cd "$REPO"
if [ "$MODE" = "release" ]; then
    # Perfil android: copia do perfil web medido (ver Cargo.toml raiz).
    cargo build --profile android -p lightcraft-android \
        --target aarch64-linux-android -j "${CARGO_BUILD_JOBS:-2}"
    SO="target/aarch64-linux-android/android/liblightcraft_android.so"
else
    cargo build -p lightcraft-android \
        --target aarch64-linux-android -j "${CARGO_BUILD_JOBS:-2}"
    SO="target/aarch64-linux-android/debug/liblightcraft_android.so"
fi

JNILIBS="packaging/android/app/src/main/jniLibs/arm64-v8a"
mkdir -p "$JNILIBS"
cp "$SO" "$JNILIBS/"

cd packaging/android
"$TC/gradle/bin/gradle" --no-daemon "assemble$(echo "$MODE" | sed 's/./\U&/')"
echo "APK: packaging/android/app/build/outputs/apk/$MODE/"
ls -lh "app/build/outputs/apk/$MODE/"
