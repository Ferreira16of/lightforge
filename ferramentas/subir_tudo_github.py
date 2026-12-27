#!/usr/bin/env python3
"""Primeiro push do Lightforge: sobe TODOS os arquivos do fork num commit só.

Uso: python3 ferramentas/subir_tudo_github.py "mensagem do commit em português"

Cria um blob por arquivo pela API personalizada do Anthony (paralelo, com
retomada: SHAs já criados ficam em logs fora do repo), monta a árvore
completa, cria o commit raiz e a ref main. Sem toolchain, target/, build,
keystore, segredo ou modelo: só o que o git enxerga (tracked + untracked
não ignorados).
"""
import base64
import json
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

sys.path.insert(
    0, "/home/hatch/workspace/custom-connectors/custom.github-api/bin")
from client import request  # noqa: E402

REPO = "/repos/Ferreira16of/lightforge"
RAIZ = Path(__file__).resolve().parent.parent
CACHE = RAIZ.parent / "logs" / "blobs-lightforge.json"


def arquivos():
    saida = subprocess.run(
        ["git", "-C", str(RAIZ), "ls-files", "--cached", "--others",
         "--exclude-standard"], capture_output=True, text=True,
        check=True).stdout
    return [c for c in saida.splitlines() if (RAIZ / c).is_file()]


def subir_blob(caminho, cache):
    if caminho in cache:
        return caminho, cache[caminho]
    dados = (RAIZ / caminho).read_bytes()
    status, blob = request("POST", f"{REPO}/git/blobs", {
        "content": base64.b64encode(dados).decode(),
        "encoding": "base64",
    })
    assert status == 201, f"blob {caminho}: HTTP {status} {blob}"
    return caminho, blob["sha"]


def main():
    mensagem = sys.argv[1] if len(sys.argv) > 1 else "Lightforge: primeiro checkpoint"
    cache = json.loads(CACHE.read_text()) if CACHE.exists() else {}
    lista = arquivos()
    print(f"{len(lista)} arquivos; {len(cache)} blobs em cache", flush=True)
    feitos = 0
    with ThreadPoolExecutor(max_workers=6) as pool:
        for caminho, sha in pool.map(lambda c: subir_blob(c, cache), lista):
            cache[caminho] = sha
            feitos += 1
            if feitos % 100 == 0:
                CACHE.write_text(json.dumps(cache))
                print(f"  {feitos}/{len(lista)}", flush=True)
    CACHE.write_text(json.dumps(cache))

    arvore = [{"path": c, "mode": "100644", "type": "blob", "sha": cache[c]}
              for c in lista]
    # Head atual (o commit inicial do README): a arvore completa entra por
    # cima dele, sem base_tree, para o repo ficar igual ao fork local.
    status, ref = request("GET", f"{REPO}/git/ref/heads/main")
    assert status == 200, f"ref main: HTTP {status} {ref}"
    head = ref["object"]["sha"]

    status, nova_arvore = request("POST", f"{REPO}/git/trees", {"tree": arvore})
    assert status == 201, f"árvore: HTTP {status} {nova_arvore}"

    status, commit = request("POST", f"{REPO}/git/commits", {
        "message": mensagem, "tree": nova_arvore["sha"], "parents": [head]})
    assert status == 201, f"commit: HTTP {status} {commit}"

    status, ref = request("PATCH", f"{REPO}/git/refs/heads/main", {
        "sha": commit["sha"], "force": False})
    assert status == 200, f"ref: HTTP {status} {ref}"
    print(f"publicado: {commit['sha']} ({len(lista)} arquivos)")


if __name__ == "__main__":
    main()
