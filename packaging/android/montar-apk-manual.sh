#!/bin/bash
# Monta o APK release (assinado com a chave DEBUG, so para medir/testar)
# sem Gradle: aapt2 + javac/d8 + zip + zipalign + apksigner, com a
# toolchain local em ~/workspace/toolchains. Existe porque o daemon do
# Gradle nao responde nesta VM (ate projeto vazio); a rota oficial
# continua build-apk.sh/Gradle numa maquina normal, com o mesmo
# empacotamento (ver useLegacyPackaging em app/build.gradle).
#
# Empacotamento STORED (instalacao rapida, desde a v3/2026-12-28):
# o .so entra SEM compressao (zip -0), alinhado a 16 KB pelo
# zipalign -P 16, e o manifest declara extractNativeLibs="false":
# o Android faz mmap do .so direto dentro do APK, sem extrair nada
# na instalacao. Motivo: com .so DEFLATED (85 MB crus -> 33,5 MB) +
# extractNativeLibs=true, o Galaxy A32 do Anthony ficou "instalando"
# infinito na v1 E na v2 (versionCode corrigido nao resolveu) —
# extrair/descomprimir 85 MB no instalador de aparelho fraco trava.
# Preco: APK ~85 MB contra ~34 MB deflated (meta 35-60 estoura no
# APK direto; so fecha via AAB/Play, que comprime na entrega, canal
# ainda nao decidido). Instalado ocupa MENOS: sem copia extraida.
# NUNCA voltar pra zip -9 no .so sem prova em aparelho fraco.
#
# Uso: packaging/android/montar-apk-manual.sh [caminho-do-.so] [apk-saida]
# Padrao: target/aarch64-linux-android/android/liblightcraft_android.so
#         -> app/build/manual-release/lightforge-release-debugsigned.apk
# Chave: $KEYSTORE (padrao ~/workspace/toolchains/debug.keystore,
# senha "android"); nenhuma chave/segredo mora no repo.
#
# REGRA PERMANENTE DE ATUALIZACAO (Anthony, 2026-12-28): todo APK
# entregue tem que atualizar POR CIMA do instalado, sem desinstalar.
# Isso exige, sem excecao: (1) MESMA chave de assinatura sempre
# (debug.keystore acima; trocar a chave = instalador recusa update);
# (2) versionCode SEMPRE MAIOR a cada APK entregue (lido de
# app/build.gradle abaixo, fonte unica; nunca hardcodar aqui — foi
# isso que travou o "atualizar" em 2026-12-28, script em 1 com o
# gradle ja mandando subir); (3) mesmo applicationId
# br.ferreira.lightforge. Antes de entregar: conferir os tres no APK
# final com aapt2 dump badging + apksigner verify --print-certs.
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
    echo 'manifest sem extractNativeLibs=true: v4 volta ao formato do primeiro APK que instalou' >&2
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
# versionCode/versionName: fonte unica em app/build.gradle (regra de
# atualizacao acima). Se nao ler, aborta em vez de chutar numero.
GRADLE="$REPO/packaging/android/app/build.gradle"
VERSION_CODE="$(sed -n 's/^[[:space:]]*versionCode[[:space:]]*\([0-9][0-9]*\).*/\1/p' "$GRADLE" | head -1)"
VERSION_NAME="$(sed -n "s/^[[:space:]]*versionName[[:space:]]*'\([^']*\)'.*/\1/p" "$GRADLE" | head -1)"
[ -n "$VERSION_CODE" ] && [ -n "$VERSION_NAME" ] || {
    echo "versionCode/versionName nao lidos de $GRADLE" >&2; exit 1; }
echo "versao: code=$VERSION_CODE name=$VERSION_NAME (de app/build.gradle)"
"$BT/aapt2" link -o "$WORK/unsigned.apk" \
    -I "$TC/android-sdk/platforms/android-35/android.jar" \
    --manifest "$WORK/AndroidManifest.xml" \
    --min-sdk-version 26 --target-sdk-version 35 \
    --version-code "$VERSION_CODE" --version-name "$VERSION_NAME" \
    "$WORK/compiled.zip"

# .so STORED (-0, mmap direto, extractNativeLibs=false); dex e
# licencas DEFLATED (-9, sao pequenos). As entradas do aapt2
# (resources.arsc stored/alinhado, PNGs) ficam como estao:
# recomprimir o APK inteiro quebra a instalacao em Android novo.
(cd "$WORK" && zip -9 -q unsigned.apk \
    lib/arm64-v8a/liblightcraft_android.so)
(cd "$WORK" && zip -9 -q unsigned.apk \
    classes.dex \
    assets/licenses/NOTICE assets/licenses/LICENSE-MIT \
    assets/licenses/LICENSE-APACHE assets/licenses/ATTRIBUTION.md \
    assets/licenses/OFL-Inter.txt assets/licenses/ISC-Lucide.txt)

# -P 16: alinhamento de pagina de 16 KB das entradas stored — o .so
# stored PRECISA comecar alinhado pra mmap (extractNativeLibs=false);
# o alinhamento interno dele vem do link Rust (-z max-page-size=16384,
# ver build-apk.sh, LOAD align 0x4000).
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
