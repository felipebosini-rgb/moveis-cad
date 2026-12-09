#!/usr/bin/env python3
"""Baixa e extrai o pacote do acervo (ZIP da release) para a pasta acervo/.

Uso:
  python3 scripts/acervo/baixar_pacote.py                    # baixa a release de acervo/release.json
  python3 scripts/acervo/baixar_pacote.py --zip <arquivo>    # usa um ZIP local (montar o instalador ou testar)

Só biblioteca padrão. Confere bytes e sha256 durante o download; recusa entrada do ZIP que não esteja
na lista do manifesto (caminho absoluto, "..", barra invertida, link, nome repetido, pasta); extrai
primeiro numa pasta temporária nova e só copia para o destino quando tudo bateu, inclusive o sha256
de cada arquivo extraído.

Códigos de saída: 0 ok; 1 erro (download, ZIP ou conferência); 2 o acervo ainda não foi publicado
(acervo/release.json não existe e não houve --zip).
"""

import argparse
import hashlib
import json
import shutil
import sys
import tempfile
import urllib.request
import zipfile
from pathlib import Path

RAIZ = Path(__file__).resolve().parents[2]
PASTA_ACERVO = RAIZ / "acervo"
TAMANHO_BLOCO = 1024 * 1024
CODIGO_NAO_PUBLICADO = 2


class ErroPacote(Exception):
    pass


def ler_json(caminho):
    try:
        with open(caminho, encoding="utf-8") as arquivo:
            return json.load(arquivo)
    except (OSError, ValueError) as erro:
        raise ErroPacote(f"não foi possível ler {caminho}: {erro}")


def registro_do_manifesto(manifesto):
    """Caminho -> (bytes, sha256) de cada arquivo que deve estar no ZIP. Recusa caminho suspeito."""
    registro = {}
    for item in manifesto.get("itens", []):
        for arquivo in item.get("arquivos", []):
            caminho = arquivo["caminho"]
            partes = caminho.split("/")
            if caminho.startswith("/") or "\\" in caminho or any(p in ("", ".", "..") for p in partes):
                raise ErroPacote(f"caminho suspeito no manifesto: {caminho!r}")
            if caminho in registro:
                raise ErroPacote(f"caminho repetido no manifesto: {caminho}")
            registro[caminho] = (arquivo["bytes"], arquivo["sha256"])
    if not registro:
        raise ErroPacote("o manifesto não lista nenhum arquivo")
    return registro


def ler_release(caminho):
    release = ler_json(caminho)
    for campo in ("versao", "arquivo", "url", "sha256", "bytes"):
        if campo not in release:
            raise ErroPacote(f"release.json sem o campo {campo!r}")
    if not str(release["url"]).startswith("https://"):
        raise ErroPacote("a url da release não é https")
    return release


def conferir_zip_contra_release(caminho_zip, release):
    tamanho = caminho_zip.stat().st_size
    if tamanho != release["bytes"]:
        raise ErroPacote(f"o ZIP tem {tamanho} bytes; a release diz {release['bytes']}")
    if sha256_de_arquivo(caminho_zip) != release["sha256"]:
        raise ErroPacote("sha256 do ZIP não confere com release.json")


def sha256_de_arquivo(caminho):
    digest = hashlib.sha256()
    with open(caminho, "rb") as arquivo:
        for bloco in iter(lambda: arquivo.read(TAMANHO_BLOCO), b""):
            digest.update(bloco)
    return digest.hexdigest()


def baixar(url, bytes_esperados, sha_esperado, destino):
    """Baixa para `destino` sem passar de `bytes_esperados` bytes e confere o sha256 no fim."""
    digest = hashlib.sha256()
    total = 0
    with urllib.request.urlopen(url, timeout=120) as resposta, open(destino, "wb") as saida:
        while True:
            bloco = resposta.read(min(TAMANHO_BLOCO, bytes_esperados + 1 - total))
            if not bloco:
                break
            total += len(bloco)
            if total > bytes_esperados:
                raise ErroPacote(f"o download passou de {bytes_esperados} bytes")
            digest.update(bloco)
            saida.write(bloco)
    if total != bytes_esperados:
        raise ErroPacote(f"o download tem {total} bytes; a release diz {bytes_esperados}")
    if digest.hexdigest() != sha_esperado:
        raise ErroPacote("sha256 do download não confere com release.json")


def extrair_verificado(caminho_zip, registro, pasta_temporaria):
    """Extrai o ZIP para `pasta_temporaria`, conferindo cada entrada contra o registro do manifesto."""
    with zipfile.ZipFile(caminho_zip) as zf:
        infos = zf.infolist()
        nomes = set()
        for info in infos:
            nome = info.filename
            if info.is_dir():
                raise ErroPacote(f"o ZIP tem uma pasta que não está no manifesto: {nome}")
            if nome in nomes:
                raise ErroPacote(f"o ZIP repete a entrada {nome}")
            nomes.add(nome)
            partes = nome.split("/")
            if nome.startswith("/") or "\\" in nome or ":" in nome or any(p in ("", ".", "..") for p in partes):
                raise ErroPacote(f"entrada com caminho suspeito no ZIP: {nome!r}")
            if (info.external_attr >> 16) & 0o170000 == 0o120000:
                raise ErroPacote(f"o ZIP tem um link: {nome}")
            if nome not in registro:
                raise ErroPacote(f"entrada fora do manifesto: {nome}")
        faltando = sorted(set(registro) - nomes)
        if faltando:
            raise ErroPacote(f"faltam no ZIP: {', '.join(faltando[:5])}")

        for info in infos:
            nome = info.filename
            esperado_bytes, esperado_sha = registro[nome]
            alvo = pasta_temporaria / nome
            alvo.parent.mkdir(parents=True, exist_ok=True)
            digest = hashlib.sha256()
            total = 0
            with zf.open(info) as origem, open(alvo, "wb") as saida:
                for bloco in iter(lambda: origem.read(TAMANHO_BLOCO), b""):
                    total += len(bloco)
                    if total > esperado_bytes:
                        raise ErroPacote(f"{nome} é maior que o manifesto diz ({esperado_bytes} bytes)")
                    digest.update(bloco)
                    saida.write(bloco)
            if total != esperado_bytes:
                raise ErroPacote(f"{nome} tem {total} bytes; o manifesto diz {esperado_bytes}")
            if digest.hexdigest() != esperado_sha:
                raise ErroPacote(f"sha256 de {nome} não confere com o manifesto")


def instalar(pasta_temporaria, registro, destino):
    for nome in registro:
        origem = pasta_temporaria / nome
        alvo = destino / nome
        alvo.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(origem, alvo)


def principal(argv):
    parser = argparse.ArgumentParser(description="Baixa e extrai o pacote do acervo.")
    parser.add_argument("--zip", type=Path, help="usa este ZIP local em vez de baixar a release")
    parser.add_argument("--manifesto", type=Path, default=PASTA_ACERVO / "acervo.json")
    parser.add_argument("--release", type=Path, default=PASTA_ACERVO / "release.json")
    parser.add_argument("--destino", type=Path, default=PASTA_ACERVO)
    args = parser.parse_args(argv)

    if not args.manifesto.is_file():
        print(f"erro: manifesto não encontrado: {args.manifesto}", file=sys.stderr)
        return 1
    registro = registro_do_manifesto(ler_json(args.manifesto))

    release = None
    if args.release.is_file():
        release = ler_release(args.release)
    elif args.zip is None:
        print(
            "o acervo ainda não foi publicado: acervo/release.json não existe "
            "(rode com --zip <arquivo> para usar um ZIP local)",
            file=sys.stderr,
        )
        return CODIGO_NAO_PUBLICADO
    else:
        print("aviso: sem release.json, o ZIP local não é conferido contra uma release", file=sys.stderr)

    pasta_download = Path(tempfile.mkdtemp(prefix="acervo-download-"))
    pasta_extracao = Path(tempfile.mkdtemp(prefix="acervo-extracao-"))
    try:
        if args.zip is not None:
            caminho_zip = args.zip
            if release is not None:
                conferir_zip_contra_release(caminho_zip, release)
        else:
            caminho_zip = pasta_download / "acervo.zip"
            print(f"baixando {release['url']} ...")
            baixar(release["url"], release["bytes"], release["sha256"], caminho_zip)

        extrair_verificado(caminho_zip, registro, pasta_extracao)
        instalar(pasta_extracao, registro, args.destino)
    finally:
        shutil.rmtree(pasta_download, ignore_errors=True)
        shutil.rmtree(pasta_extracao, ignore_errors=True)

    print(f"acervo instalado em {args.destino} ({len(registro)} arquivos conferidos)")
    return 0


def main():
    try:
        return principal(sys.argv[1:])
    except (ErroPacote, OSError, zipfile.BadZipFile) as erro:
        print(f"erro: {erro}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())
