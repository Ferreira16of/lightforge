#!/usr/bin/env python3
"""Publica o fork Android no GitHub pela API personalizada do Anthony.

Uso: python3 ferramentas/publicar_github.py "mensagem do commit em português"

Sobe os arquivos alterados do checkpoint num commit só sobre a head atual da
main do repo do fork. Nenhum token aparece aqui: a credencial registrada
custom.github-api entra como substituto pelo cofre.

O nome final do repo depende da marca própria em definição; ajuste REPO
quando o Anthony escolher. Nunca sobe toolchain, target/, build, keystore,
segredo, modelo de IA ou cache (ver .gitignore e a lista de exclusões).
"""
import subprocess
import sys
from pathlib import Path

sys.path.insert(
    0, "/home/hatch/workspace/custom-connectors/custom.github-api/bin")
from client import request  # noqa: E402

# Repo do Anthony: Ferreira16of/lightforge (público).
REPO = "/repos/Ferreira16of/lightforge"
RAIZ = Path(__file__).resolve().parent.parent
EXCLUIR_PARTES = {"target", ".git", "build", ".gradle", "jniLibs"}
EXCLUIR_SUFIXOS = {".jks", ".keystore", ".onnx", ".safetensors", ".so", ".apk", ".aab"}


def arquivos_alterados():
    """Arquivos do último commit local (o checkpoint), sem os proibidos."""
    saida = subprocess.run(
        ["git", "-C", str(RAIZ), "diff-tree", "--no-commit-id", "--name-only",
         "-r", "HEAD"], capture_output=True, text=True, check=True).stdout
    lista = []
    for caminho in saida.splitlines():
        partes = set(Path(caminho).parts)
        if partes & EXCLUIR_PARTES or Path(caminho).suffix in EXCLUIR_SUFIXOS:
            continue
        if (RAIZ / caminho).is_file():
            lista.append(caminho)
    return lista


def main():
    mensagem = sys.argv[1] if len(sys.argv) > 1 else "Atualiza o fork Android"

    status, ref = request("GET", f"{REPO}/git/ref/heads/main")
    assert status == 200, f"ref main: HTTP {status} {ref}"
    head = ref["object"]["sha"]

    status, commit = request("GET", f"{REPO}/git/commits/{head}")
    assert status == 200, f"commit head: HTTP {status}"
    base_tree = commit["tree"]["sha"]

    lista = arquivos_alterados()
    arvore = [{
        "path": caminho,
        "mode": "100644",
        "type": "blob",
        "content": (RAIZ / caminho).read_text(encoding="utf-8"),
    } for caminho in lista]
    status, nova_arvore = request(
        "POST", f"{REPO}/git/trees",
        {"base_tree": base_tree, "tree": arvore})
    assert status == 201, f"árvore: HTTP {status} {nova_arvore}"

    status, novo_commit = request(
        "POST", f"{REPO}/git/commits",
        {"message": mensagem, "tree": nova_arvore["sha"], "parents": [head]})
    assert status == 201, f"commit: HTTP {status} {novo_commit}"

    status, _ = request(
        "PATCH", f"{REPO}/git/refs/heads/main",
        {"sha": novo_commit["sha"], "force": False})
    assert status == 200, f"mover ref: HTTP {status}"

    print(f"publicado: {novo_commit['sha']} ({len(lista)} arquivos)")


if __name__ == "__main__":
    main()
