#!/usr/bin/env python3
"""Baixa e extrai o pacote do acervo (ZIP da release) para a pasta acervo/.

Uso:
  python3 scripts/acervo/baixar_pacote.py                    # baixa a release de acervo/release.json
  python3 scripts/acervo/baixar_pacote.py --zip <arquivo>    # usa um ZIP local (montar o instalador ou testar)

Só biblioteca padrão. Confere tipos e formatos do manifesto e do release.json com as mesmas regras de caminho
do programa em Rust (ASCII seguro, nome reservado do Windows, pasta do acervo). Confere bytes e sha256 durante
o download; recusa entrada do ZIP que não esteja no manifesto (caminho absoluto, "..", barra invertida, link,
criptografia, método de compressão não suportado, nome repetido, pasta); extrai primeiro numa pasta temporária
nova e só copia para o destino quando tudo bateu, inclusive o sha256 de cada arquivo extraído. Antes de gravar,
confere com lstat cada pedaço do destino (link simbólico ou junction é recusado), e grava cada arquivo por um
temporário novo na mesma pasta, trocado no fim com os.replace.

Códigos de saída: 0 ok; 1 erro (download, ZIP, manifesto ou conferência), sempre com mensagem e sem traceback;
2 o acervo ainda não foi publicado (acervo/release.json não existe e não houve --zip).
"""

import argparse
import contextlib
import hashlib
import json
import os
import re
import secrets
import shutil
import stat
import sys
import tempfile
import urllib.request
import zipfile
from pathlib import Path

RAIZ = Path(__file__).resolve().parents[2]
PASTA_ACERVO = RAIZ / "acervo"
TAMANHO_BLOCO = 1024 * 1024
CODIGO_NAO_PUBLICADO = 2

# Os mesmos limites e regras de caminho do programa em Rust (crates/acervo/src/manifesto.rs).
TAMANHO_MAXIMO_ARQUIVO = 64 * 1024 * 1024
CAMINHO_MAXIMO_BYTES = 240
NOME_MAXIMO_BYTES = 200
PASTAS_DO_ACERVO = ("materiais", "ceus", "objetos", "valores")
NOME_SEGURO = re.compile(r"[A-Za-z0-9_.-]+")
SHA256_HEX = re.compile(r"[0-9a-f]{64}")
RESERVADOS_WINDOWS = frozenset(
    ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"]
    + [f"COM{n}" for n in range(10)]
    + [f"LPT{n}" for n in range(10)]
)
FLAG_CRIPTOGRAFIA = 0x1
METODOS_ACEITOS = (zipfile.ZIP_STORED, zipfile.ZIP_DEFLATED)
FILE_ATTRIBUTE_REPARSE_POINT = getattr(stat, "FILE_ATTRIBUTE_REPARSE_POINT", 0x400)


class ErroPacote(Exception):
    pass


def exigir(condicao, mensagem):
    if not condicao:
        raise ErroPacote(mensagem)


def eh_inteiro(valor):
    return isinstance(valor, int) and not isinstance(valor, bool)


def ler_json(caminho):
    try:
        with open(caminho, encoding="utf-8") as arquivo:
            return json.load(arquivo)
    except (OSError, ValueError) as erro:
        raise ErroPacote(f"não foi possível ler {caminho}: {erro}")


def validar_caminho_do_acervo(caminho):
    """Mesmas regras de caminho do Rust: ASCII seguro, nome reservado, pasta do acervo, tamanho."""
    exigir(isinstance(caminho, str) and caminho, f"caminho do manifesto inválido: {caminho!r}")
    exigir(
        len(caminho.encode("utf-8")) <= CAMINHO_MAXIMO_BYTES,
        f"caminho com mais de {CAMINHO_MAXIMO_BYTES} bytes: {caminho!r}",
    )
    partes = caminho.split("/")
    exigir(
        len(partes) >= 2 and partes[0] in PASTAS_DO_ACERVO,
        f"caminho fora das pastas do acervo ({', '.join(PASTAS_DO_ACERVO)}): {caminho!r}",
    )
    for parte in partes:
        exigir(parte not in ("", ".", ".."), f"caminho suspeito no manifesto: {caminho!r}")
        exigir(
            NOME_SEGURO.fullmatch(parte) is not None,
            f"nome fora do ASCII seguro (só A-Z, a-z, 0-9, _, . e -): {caminho!r}",
        )
        exigir(not parte.endswith("."), f"nome termina com ponto: {caminho!r}")
        exigir(
            len(parte.encode("utf-8")) <= NOME_MAXIMO_BYTES,
            f"nome com mais de {NOME_MAXIMO_BYTES} bytes: {caminho!r}",
        )
        exigir(
            parte.split(".")[0].upper() not in RESERVADOS_WINDOWS,
            f"nome reservado pelo Windows: {caminho!r}",
        )


def registro_do_manifesto(manifesto):
    """Caminho -> (bytes, sha256) de cada arquivo que deve estar no ZIP. Recusa o que o Rust recusaria."""
    exigir(isinstance(manifesto, dict), "acervo.json não é um objeto JSON")
    itens = manifesto.get("itens")
    exigir(isinstance(itens, list), "acervo.json sem a lista de itens")
    registro = {}
    sem_caixa = set()
    for item in itens:
        exigir(isinstance(item, dict), "acervo.json: item que não é um objeto")
        arquivos = item.get("arquivos", [])
        exigir(isinstance(arquivos, list), "acervo.json: a lista de arquivos de um item não é lista")
        for arquivo in arquivos:
            exigir(isinstance(arquivo, dict), "acervo.json: arquivo que não é um objeto")
            caminho = arquivo.get("caminho")
            validar_caminho_do_acervo(caminho)
            tamanho = arquivo.get("bytes")
            sha = arquivo.get("sha256")
            exigir(
                eh_inteiro(tamanho) and 1 <= tamanho <= TAMANHO_MAXIMO_ARQUIVO,
                f"{caminho}: bytes precisa ser um inteiro de 1 a {TAMANHO_MAXIMO_ARQUIVO}",
            )
            exigir(
                isinstance(sha, str) and SHA256_HEX.fullmatch(sha) is not None,
                f"{caminho}: sha256 precisa ter 64 caracteres hexadecimais minúsculos",
            )
            exigir(caminho not in registro, f"caminho repetido no manifesto: {caminho}")
            exigir(
                caminho.lower() not in sem_caixa,
                f"caminho repetido no manifesto (sem diferenciar maiúsculas): {caminho}",
            )
            sem_caixa.add(caminho.lower())
            registro[caminho] = (tamanho, sha)
    exigir(registro, "o manifesto não lista nenhum arquivo")
    return registro


def ler_release(caminho, manifesto):
    release = ler_json(caminho)
    exigir(isinstance(release, dict), "release.json não é um objeto JSON")
    for campo in ("versao", "arquivo", "url", "sha256", "bytes"):
        exigir(campo in release, f"release.json sem o campo {campo!r}")
    exigir(isinstance(release["versao"], str), "release.json: versao precisa ser texto")
    exigir(isinstance(release["arquivo"], str), "release.json: arquivo precisa ser texto")
    exigir(
        isinstance(release["url"], str) and release["url"].startswith("https://"),
        "a url da release não é https",
    )
    exigir(
        isinstance(release["sha256"], str) and SHA256_HEX.fullmatch(release["sha256"]) is not None,
        "release.json: sha256 precisa ter 64 caracteres hexadecimais minúsculos",
    )
    exigir(
        eh_inteiro(release["bytes"]) and release["bytes"] >= 1,
        "release.json: bytes precisa ser um inteiro positivo",
    )
    exigir(
        release["versao"] == manifesto.get("versao"),
        f"release.json diz a versão {release['versao']!r}, e o acervo.json diz {manifesto.get('versao')!r}",
    )
    exigir(
        release["arquivo"] == f"{release['versao']}.zip",
        f"release.json: o arquivo devia ser {release['versao']}.zip",
    )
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
            if info.flag_bits & FLAG_CRIPTOGRAFIA:
                raise ErroPacote(f"o ZIP tem a entrada {nome} criptografada (não é aceita)")
            if info.compress_type not in METODOS_ACEITOS:
                raise ErroPacote(
                    f"a entrada {nome} usa um método de compressão não aceito (código {info.compress_type})"
                )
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


def e_junction(meta):
    """Junction ou outro ponto de reparo no Windows (`st_file_attributes`); no resto, sempre falso."""
    return bool(getattr(meta, "st_file_attributes", 0) & FILE_ATTRIBUTE_REPARSE_POINT)


def conferir_pedacos_do_destino(destino, nome):
    """Anda de `destino` até o arquivo `nome` com lstat. Link simbólico ou junction em qualquer pedaço,
    o próprio `destino` inclusive, é recusado. Pedaço que ainda não existe será criado como pasta real."""
    atual = destino
    for pedaco in [None, *nome.split("/")]:
        if pedaco is not None:
            atual = atual / pedaco
        try:
            meta = os.lstat(atual)
        except FileNotFoundError:
            return
        if stat.S_ISLNK(meta.st_mode) or e_junction(meta):
            raise ErroPacote(f"{atual}: link simbólico ou junction no destino (recusado)")


def gravar_atomico(origem, alvo):
    """Copia `origem` para `alvo` por um temporário novo na mesma pasta (O_EXCL, sem seguir link),
    trocado no fim com os.replace. Se algo falhar, o temporário é apagado."""
    temporario = alvo.with_name(f".{alvo.name}.{secrets.token_hex(8)}.tmp")
    flags = (
        os.O_WRONLY
        | os.O_CREAT
        | os.O_EXCL
        | getattr(os, "O_NOFOLLOW", 0)
        | getattr(os, "O_BINARY", 0)
    )
    fd = os.open(temporario, flags, 0o644)
    try:
        with os.fdopen(fd, "wb") as saida, open(origem, "rb") as entrada:
            shutil.copyfileobj(entrada, saida, TAMANHO_BLOCO)
        os.replace(temporario, alvo)
    except BaseException:
        with contextlib.suppress(OSError):
            os.unlink(temporario)
        raise


def instalar(pasta_temporaria, registro, destino):
    destino = Path(destino)
    # Primeiro confere o destino inteiro; só depois grava.
    for nome in registro:
        conferir_pedacos_do_destino(destino, nome)
    for nome in registro:
        origem = pasta_temporaria / nome
        alvo = destino / nome
        alvo.parent.mkdir(parents=True, exist_ok=True)
        gravar_atomico(origem, alvo)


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
    manifesto = ler_json(args.manifesto)
    registro = registro_do_manifesto(manifesto)

    release = None
    if args.release.is_file():
        release = ler_release(args.release, manifesto)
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
    except (RuntimeError, NotImplementedError, ValueError, KeyError, TypeError) as erro:
        # Defesa: um erro inesperado de ZIP ou de JSON vira mensagem, nunca traceback.
        print(f"erro: pacote recusado ({erro})", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())
