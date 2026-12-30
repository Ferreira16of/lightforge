#!/usr/bin/env python3
"""Publica release no GitHub com o APK anexado como asset.

Uso: python3 ferramentas/publicar_release.py v0.24.0-lightforge.16 \
         packaging/android/app/build/manual-release/lightforge-v16.apk \
         "notas do release"

Ordem do Anthony (2026-12-30): toda versão sai como release no
Ferreira16of/lightforge com APK asset e link direto
github.com/.../releases/download/... — nunca link muse.ai nem anexo
no chat. Credencial pela conexão custom.github-api (api.github.com +
uploads.github.com); nenhum token aparece aqui.

Idempotente: se o release já existe, reaproveita; se o asset já existe
com o mesmo nome, apaga e sobe de novo. No fim lê de volta release e
assets e imprime nome, tamanho e browser_download_url conferidos.
"""
import sys
from pathlib import Path

sys.path.insert(
    0, "/home/hatch/workspace/custom-connectors/custom.github-api/bin")
from client import request, upload_release_asset  # noqa: E402

REPO = "Ferreira16of/lightforge"


def main():
    tag, apk, notas = sys.argv[1], Path(sys.argv[2]), sys.argv[3]
    assert apk.is_file(), f"APK ausente: {apk}"
    tamanho = apk.stat().st_size

    status, release = request("GET", f"/repos/{REPO}/releases/tags/{tag}")
    if status == 404:
        status, release = request("POST", f"/repos/{REPO}/releases", {
            "tag_name": tag,
            "name": f"Lightforge {tag}",
            "body": notas,
            "draft": False,
            "prerelease": False,
        })
        assert status == 201, f"criar release: HTTP {status} {release}"
        print(f"release criado: {release['html_url']}")
    else:
        assert status == 200, f"ler release: HTTP {status} {release}"
        print(f"release já existia: {release['html_url']}")

    for asset in release.get("assets", []):
        if asset["name"] == apk.name:
            status, _ = request(
                "DELETE", f"/repos/{REPO}/releases/assets/{asset['id']}")
            assert status == 204, f"apagar asset antigo: HTTP {status}"
            print(f"asset antigo apagado: {asset['name']}")

    status, asset = upload_release_asset(REPO, release["id"], apk)
    assert status == 201, f"upload asset: HTTP {status} {asset}"
    print(f"asset subiu: {asset['name']} {asset['size']} bytes")

    # Lê de volta: nome, tamanho e link direto conferidos no servidor.
    status, release = request("GET", f"/repos/{REPO}/releases/tags/{tag}")
    assert status == 200, f"reler release: HTTP {status}"
    conferidos = [a for a in release["assets"] if a["name"] == apk.name]
    assert len(conferidos) == 1, f"assets com esse nome: {len(conferidos)}"
    asset = conferidos[0]
    assert asset["size"] == tamanho, \
        f"tamanho no servidor {asset['size']} != local {tamanho}"
    assert asset["state"] == "uploaded", f"state={asset['state']}"
    print(f"conferido: {asset['name']} {asset['size']} bytes "
          f"state={asset['state']}")
    print(f"release: {release['html_url']}")
    print(f"download direto: {asset['browser_download_url']}")


if __name__ == "__main__":
    main()
