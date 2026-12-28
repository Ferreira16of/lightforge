#!/usr/bin/env python3
"""Confere a ponte JNI Java -> Rust do Lightforge, nome a nome.

Nasceu do bug da v7 (Galaxy A32): símbolos `Java_*` existiam no .so e os
métodos `native` existiam no dex, mas ninguém tinha chamado
`System.loadLibrary` no Java — o NativeActivity abre o .so por dlopen e
isso não associa a biblioteca ao classloader do app, então toda chamada
Java -> Rust morria com UnsatisfiedLinkError. Este script reprova esse
estado e qualquer desencontro futuro entre os três lados da ponte:

  1. LightforgeActivity.java: loadLibrary presente + métodos `native`
     (nome e assinatura JNI derivados da declaração Java);
  2. ponte_android.rs: funções `Java_br_ferreira_...` e a tabela do
     RegisterNatives no JNI_OnLoad (nome + assinatura);
  3. opcional: símbolos exportados de um .so (--so) e strings de um
     classes.dex (--dex), para conferir o artefato que vai no APK.

Uso:
  verificar-ponte-jni.py [--so liblightcraft_android.so]
                         [--dex classes.dex] [--exigir-jni-onload]

Sai 0 só se tudo conferir; imprime a tabela método a método.
"""

import argparse
import pathlib
import re
import subprocess
import sys

RAIZ = pathlib.Path(__file__).resolve().parents[2]
JAVA = RAIZ / "packaging/android/app/src/main/java/br/ferreira/lightforge/LightforgeActivity.java"
RUST = RAIZ / "apps/lightcraft-android/src/ponte_android.rs"
CLASSE = "br_ferreira_lightforge_LightforgeActivity"

TIPOS_JNI = {
    "void": "V",
    "boolean": "Z",
    "byte": "B",
    "char": "C",
    "short": "S",
    "int": "I",
    "long": "J",
    "float": "F",
    "double": "D",
    "String": "Ljava/lang/String;",
}


def tipo_jni(tipo_java: str) -> str:
    tipo_java = tipo_java.strip()
    if tipo_java.endswith("[]"):
        return "[" + tipo_jni(tipo_java[:-2])
    if tipo_java in TIPOS_JNI:
        return TIPOS_JNI[tipo_java]
    raise ValueError(f"tipo Java sem mapeamento JNI neste script: {tipo_java}")


def metodos_java(fonte: str) -> dict:
    """nome -> assinatura JNI, a partir das declarações `native` do Java."""
    metodos = {}
    padrao = re.compile(
        r"(?:private|public|protected)\s+native\s+([\w\[\]]+)\s+(\w+)\s*\(([^)]*)\)\s*;"
    )
    for retorno, nome, params in padrao.findall(fonte):
        tipos = []
        for param in params.split(","):
            param = param.strip()
            if param:
                tipos.append(tipo_jni(param.rsplit(None, 1)[0]))
        metodos[nome] = f"({''.join(tipos)}){tipo_jni(retorno)}"
    return metodos


def simbolos_rust(fonte: str) -> set:
    return set(re.findall(r"pub extern \"system\" fn (Java_\w+)", fonte))


def tabela_register_natives(fonte: str) -> dict:
    """nome -> assinatura, da tabela do JNI_OnLoad (jni_str! nome, jni_str! sig)."""
    trecho = fonte.split("fn JNI_OnLoad", 1)[-1]
    pares = re.findall(
        r'NativeMethod::from_raw_parts\(\s*jni_str!\("(\w+)"\),\s*jni_str!\("([^"]+)"\)',
        trecho,
    )
    return dict(pares)


def simbolos_so(caminho: str) -> set:
    saida = subprocess.run(
        ["nm", "-D", "--defined-only", caminho],
        capture_output=True, text=True, check=True,
    ).stdout
    return {linha.split()[-1] for linha in saida.splitlines() if linha.split()}


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--so", help="liblightcraft_android.so para conferir símbolos")
    ap.add_argument("--dex", help="classes.dex para conferir loadLibrary no artefato")
    ap.add_argument("--exigir-jni-onload", action="store_true",
                    help="reprova se o .so não exportar JNI_OnLoad (build novo)")
    args = ap.parse_args()

    java = JAVA.read_text(encoding="utf-8")
    rust = RUST.read_text(encoding="utf-8")
    falhas = []

    if 'System.loadLibrary("lightcraft_android")' not in java:
        falhas.append(
            "LightforgeActivity.java SEM System.loadLibrary(\"lightcraft_android\"): "
            "o dlopen do NativeActivity não liga os métodos native (bug da v7)"
        )
    if "fn JNI_OnLoad" not in rust:
        falhas.append("ponte_android.rs sem JNI_OnLoad/RegisterNatives (reforço ausente)")

    metodos = metodos_java(java)
    if not metodos:
        falhas.append("nenhum método native achado no Java (regex quebrou?)")
    simbolos = simbolos_rust(rust)
    tabela = tabela_register_natives(rust)
    exportados = simbolos_so(args.so) if args.so else None

    print(f"{'método Java':<26} {'assinatura JNI':<58} símbolo Rust  RegisterNatives  .so")
    for nome, sig in sorted(metodos.items()):
        simbolo = f"Java_{CLASSE}_{nome}"
        tem_simbolo = simbolo in simbolos
        sig_tabela = tabela.get(nome)
        tem_tabela = sig_tabela == sig
        if exportados is None:
            tem_so = "—"
        else:
            tem_so = "ok" if simbolo in exportados else "FALTA"
            if simbolo not in exportados:
                falhas.append(f".so não exporta {simbolo}")
        if not tem_simbolo:
            falhas.append(f"Rust sem função {simbolo}")
        if sig_tabela is None:
            falhas.append(f"RegisterNatives sem entrada para {nome}")
        elif not tem_tabela:
            falhas.append(
                f"assinatura desencontrada em {nome}: Java {sig} != tabela {sig_tabela}"
            )
        print(f"{nome:<26} {sig:<58} {'ok' if tem_simbolo else 'FALTA':<13} "
              f"{'ok' if tem_tabela else 'FALTA/DIFERE':<16} {tem_so}")

    for nome in sorted(set(tabela) - set(metodos)):
        falhas.append(f"RegisterNatives registra {nome}, que não existe no Java")
    for simbolo in sorted(simbolos):
        if simbolo.removeprefix(f"Java_{CLASSE}_") not in metodos:
            falhas.append(f"Rust exporta {simbolo}, sem método native no Java")

    if exportados is not None:
        tem_onload = "JNI_OnLoad" in exportados
        print(f"JNI_OnLoad no .so: {'ok' if tem_onload else 'ausente'}")
        if args.exigir_jni_onload and not tem_onload:
            falhas.append(".so sem JNI_OnLoad exportado (build anterior à correção?)")
        if "ANativeActivity_onCreate" not in exportados:
            falhas.append(".so sem ANativeActivity_onCreate (NativeActivity não abre)")

    if args.dex:
        dex = pathlib.Path(args.dex).read_bytes()
        for texto in (b"loadLibrary", b"lightcraft_android"):
            presente = texto in dex
            print(f"dex contém {texto.decode()}: {'ok' if presente else 'FALTA'}")
            if not presente:
                falhas.append(f"classes.dex sem a string {texto.decode()}")

    if falhas:
        print("\nPONTE JNI REPROVADA:")
        for falha in falhas:
            print(f"  - {falha}")
        return 1
    print("\nPONTE JNI OK: loadLibrary presente, métodos, tabela e símbolos conferem.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
