#!/bin/bash
# Monta o APK release (assinado com a chave DEBUG, so para medir/testar)
# sem Gradle: aapt2 + javac/d8 + zip + zipalign + apksigner, com a
# toolchain local em ~/workspace/toolchains. Existe porque o daemon do
# Gradle nao responde nesta VM (ate projeto vazio); a rota oficial
# continua build-apk.sh/Gradle numa maquina normal, com o mesmo
# empacotamento (ver useLegacyPackaging em app/build.gradle).
#
# Empacotamento COMPRIMIDO (meta de tamanho do APK, rodada 3):
# o .so entra DEFLATED no zip e o manifest declara
# android:extractNativeLibs="true": o Android extrai o .so na
# instalacao. APK de download ~28 MB em vez de ~70 MB stored; o preco
# e disco instalado maior (APK + .so extraido) e instalacao um pouco
# mais lenta. A alternativa moderna (extractNativeLibs=false, .so
# stored/alinhado e mmap direto) so fecha a meta via AAB/Play, que
# comprime na entrega; canal/chave release ainda nao decididos, entao
# nada disso muda aqui. NUNCA zip -0 no .so neste script.
#
# Uso: packaging/android/montar-apk-manual.sh [caminho-do-.so] [apk-saida]
# Padrao: target/aarch64-linux-android/android/liblightcraft_android.so
#         -> app/build/manual-release/lightforge-release-debugsigned.apk
# Chave: $KEYSTORE (padrao ~/workspace/toolchains/debug.keystore,
# senha "android"); nenhuma chave/segredo mora no repo.
set -euo pipefail

TC="${TOOLCHAINS:-$HOME/workspace/toolchains}"
BT="$TC/android-sdk/build-tools/35.0.0"
REPO="$(cd "$(dirname "$0")/../.." && pwd)"
SO="${1:-$REPO/target/aarch64-linux-android/android/liblightcraft_android.so}"
OUT_DIR="$REPO/packaging/android/app/build/manual-release"
APK="${2:-$OUT_DIR/lightforge-release-debugsigned.apk}"
KEYSTORE="${KEYSTORE:-$TC/debug.keystore}"
export JAVA_HOME="${JAVA_HOME:-$TC/jdk}"
export PATH="$JAVA_HOME/bin:$PATH"

for f in "$SO" "$KEYSTORE" "$BT/aapt2" "$BT/d8" "$BT/zipalign" "$BT/apksigner" \
         "$TC/android-sdk/platforms/android-35/android.jar"; do
    [ -f "$f" ] || { echo "ausente: $f" >&2; exit 1; }
done
# Licencas canonicas: APK sem licenca nao sai em silencio (mesma regra
# da tarefa copiarLicencas do Gradle).
for f in NOTICE LICENSE-MIT LICENSE-APACHE assets/ATTRIBUTION.md \
         assets/fonts/OFL-Inter.txt assets/licenses/ISC-Lucide.txt; do
    [ -f "$REPO/$f" ] || { echo "licenca canonica ausente: $f" >&2; exit 1; }
done

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
mkdir -p "$OUT_DIR" "$WORK/lib/arm64-v8a" "$WORK/assets/licenses" "$WORK/classes"
cp "$SO" "$WORK/lib/arm64-v8a/liblightcraft_android.so"
cp "$REPO/NOTICE" "$REPO/LICENSE-MIT" "$REPO/LICENSE-APACHE" \
   "$REPO/assets/ATTRIBUTION.md" "$REPO/assets/fonts/OFL-Inter.txt" \
   "$REPO/assets/licenses/ISC-Lucide.txt" "$WORK/assets/licenses/"

# Manifest fonte (o mesmo do Gradle, com LightforgeActivity/share/
# provider); o aapt2 manual precisa do package que o Gradle injeta
# pelo namespace.
sed 's|<manifest |<manifest package="br.ferreira.lightforge" |' \
    "$REPO/packaging/android/app/src/main/AndroidManifest.xml" \
    > "$WORK/AndroidManifest.xml"
grep -q 'android:extractNativeLibs="true"' "$WORK/AndroidManifest.xml" || {
    echo 'manifest sem extractNativeLibs=true: .so comprimido nao instalaria' >&2
    exit 1
}

# Java -> dex (LightforgeActivity/LightforgeFileProvider). Sem dex o
# APK abre a NativeActivity pura e perde picker/share/MediaStore.
javac -source 17 -target 17 -encoding UTF-8 \
    -classpath "$TC/android-sdk/platforms/android-35/android.jar" \
    -d "$WORK/classes" \
    "$REPO"/packaging/android/app/src/main/java/br/ferreira/lightforge/*.java
"$BT/d8" --min-api 26 --lib "$TC/android-sdk/platforms/android-35/android.jar" \
    --output "$WORK" "$WORK"/classes/br/ferreira/lightforge/*.class
[ -f "$WORK/classes.dex" ] || { echo "d8 nao gerou classes.dex" >&2; exit 1; }

"$BT/aapt2" compile --dir "$REPO/packaging/android/app/src/main/res" \
    -o "$WORK/compiled.zip"
"$BT/aapt2" link -o "$WORK/unsigned.apk" \
    -I "$TC/android-sdk/platforms/android-35/android.jar" \
    --manifest "$WORK/AndroidManifest.xml" \
    --min-sdk-version 26 --target-sdk-version 35 \
    --version-code 1 --version-name 0.24.0-lightforge.1 \
    "$WORK/compiled.zip"

# .so, dex e licencas DEFLATED (-9). As entradas do aapt2 (resources.arsc
# stored/alinhado, PNGs) ficam como estao: recomprimir o APK inteiro
# quebra a instalacao em Android novo.
(cd "$WORK" && zip -9 -q unsigned.apk \
    lib/arm64-v8a/liblightcraft_android.so classes.dex \
    assets/licenses/NOTICE assets/licenses/LICENSE-MIT \
    assets/licenses/LICENSE-APACHE assets/licenses/ATTRIBUTION.md \
    assets/licenses/OFL-Inter.txt assets/licenses/ISC-Lucide.txt)

# -P 16: alinhamento de pagina de 16 KB das entradas stored (Android
# 15+); o .so comprimido e extraido, e o alinhamento de 16 KB dele
# mesmo vem do link Rust (-z max-page-size=16384, ver build-apk.sh).
"$BT/zipalign" -f -P 16 4 "$WORK/unsigned.apk" "$WORK/aligned.apk"
"$BT/apksigner" sign --ks "$KEYSTORE" --ks-pass pass:android \
    --key-pass pass:android --out "$APK" "$WORK/aligned.apk"

"$BT/apksigner" verify --verbose "$APK" | head -5
"$BT/zipalign" -c -P 16 4 "$APK" && echo "zipalign -P 16: OK"
echo ".so: $(stat -c%s "$SO") bytes"
echo "APK: $APK ($(stat -c%s "$APK") bytes)"
python3 - "$APK" <<'PY'
import sys, zipfile
z = zipfile.ZipFile(sys.argv[1])
for i in sorted(z.infolist(), key=lambda x: -x.compress_size)[:5]:
    print(f"  {i.compress_size:>10} comprimido / {i.file_size:>10} cru"
          f"  metodo={i.compress_type}  {i.filename}")
PY
