#!/usr/bin/env python3
"""Baixa e extrai o pacote do acervo (ZIP da release) para a pasta acervo/.

Uso:
  GH_TOKEN=<token> python3 scripts/acervo/baixar_pacote.py   # baixa a release via API do GitHub
  python3 scripts/acervo/baixar_pacote.py --zip <arquivo>    # usa um ZIP local (montar o instalador ou testar)
  python3 scripts/acervo/baixar_pacote.py --pacote objetos --zip <arquivo>   # o pacote de objetos (acervo-objetos/)

Sem --pacote vale o principal (acervo/), como sempre. O pacote de objetos tem versão `acervo-objetos-…`, pasta
`acervo-objetos/` e as regras dele: só objeto, com subcategoria, apoio, medida e uma miniatura, GLB até 3 MiB e
teto de 400 MiB.

Só biblioteca padrão. Confere tipos e formatos do manifesto e do release.json com as mesmas regras de caminho
do programa em Rust (ASCII seguro, nome reservado do Windows, pasta do acervo). Lê o token apenas de variável
de ambiente (GH_TOKEN ou GITHUB_TOKEN), remove Authorization e Cookie ao seguir redirecionamentos da API e
nunca exibe o token em mensagens ou logs. Confere bytes e sha256 durante o download; recusa entrada do ZIP que
não esteja no manifesto (caminho absoluto, "..", barra invertida, link, criptografia, método de compressão não
suportado, nome repetido, pasta); extrai primeiro numa pasta temporária nova e só copia para o destino quando
tudo bateu, inclusive o sha256 de cada arquivo extraído. Antes de gravar, confere com lstat cada pedaço do
destino (link simbólico ou junction é recusado), e grava cada arquivo por um temporário novo na mesma pasta,
trocado no fim com os.replace.

Códigos de saída: 0 ok; 1 erro (download, autenticação, ZIP, manifesto ou conferência), sempre com mensagem e
sem traceback; 2 o acervo ainda não foi publicado (release.json do pacote não existe e não houve --zip).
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
import urllib.error
import urllib.parse
import urllib.request
import zipfile
from pathlib import Path

RAIZ = Path(__file__).resolve().parents[2]
PASTA_ACERVO = RAIZ / "acervo"
# Os pacotes do programa: o principal (acervo/), o de objetos (acervo-objetos/) e o extra (acervo-extra/,
# só CC-BY 4.0, com crédito). Cada um tem as pastas permitidas dentro dele; a versão diz de qual é
# (PREFIXO_VERSAO_OBJETOS e PREFIXO_VERSAO_EXTRA, como no Rust).
PACOTES = {
    "principal": {"pasta": RAIZ / "acervo", "pastas": ("materiais", "ceus", "objetos", "valores")},
    "objetos": {"pasta": RAIZ / "acervo-objetos", "pastas": ("objetos",)},
    "extra": {"pasta": RAIZ / "acervo-extra", "pastas": ("objetos",)},
}
PREFIXO_VERSAO_OBJETOS = "acervo-objetos-"
PREFIXO_VERSAO_EXTRA = "acervo-extra-"
TETO_OBJETOS_BYTES = 400 * 1024 * 1024
TETO_EXTRA_BYTES = 400 * 1024 * 1024
LICENCA_CC_BY = "CC-BY-4.0"
AUTORES_GENERICOS = (
    "desconhecido",
    "desconhecida",
    "vários",
    "vários autores",
    "varios",
    "varios autores",
    "anônimo",
    "anônima",
    "anonimo",
    "autor desconhecido",
    "unknown",
    "anonymous",
    "n/a",
)
GLB_OBJETO_MAXIMO_BYTES = 3 * 1024 * 1024
TAMANHO_BLOCO = 1024 * 1024
CODIGO_NAO_PUBLICADO = 2

API_GITHUB_PADRAO = "https://api.github.com"
VERSAO_API_GITHUB = "2022-11-28"
USER_AGENT = "axiordos-arq-acervo"
LIMITE_JSON_API = 4 * 1024 * 1024
HOSTS_LOCAIS = frozenset({"127.0.0.1", "localhost", "::1"})
CABECALHOS_SENSIVEIS = frozenset({"authorization", "proxy-authorization", "cookie"})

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


def coletar_segredos_ambiente(ambiente=None):
    """Coleta valores não vazios de GH_TOKEN e GITHUB_TOKEN apenas para sanitização de erros."""
    env = os.environ if ambiente is None else ambiente
    segredos = []
    for chave in ("GH_TOKEN", "GITHUB_TOKEN"):
        bruto = env.get(chave)
        if not bruto:
            continue
        limpo = bruto.strip()
        for candidato in (bruto, limpo):
            if candidato and candidato not in segredos:
                segredos.append(candidato)
    return tuple(segredos)


def sanitizar_segredo(texto, segredos):
    """Remove qualquer ocorrência de segredos conhecidos antes de exibir mensagens de erro."""
    resultado = str(texto)
    for segredo in segredos:
        if not segredo:
            continue
        resultado = resultado.replace(segredo, "[oculto]")
        codificado = urllib.parse.quote(segredo, safe="")
        if codificado != segredo:
            resultado = resultado.replace(codificado, "[oculto]")
    return resultado


def ler_token_github(ambiente=None):
    """Lê o token do GitHub de GH_TOKEN (prioridade) ou GITHUB_TOKEN (fallback), ignorando vazios."""
    env = os.environ if ambiente is None else ambiente
    for chave in ("GH_TOKEN", "GITHUB_TOKEN"):
        valor = env.get(chave)
        if valor is None:
            continue
        token = valor.strip()
        if not token:
            continue
        if any(ord(c) < 32 or ord(c) == 127 for c in token):
            raise ErroPacote(f"a variável {chave} contém caracteres de controle inválidos")
        return token
    return None


def validar_api_base(api_base):
    """Valida a URL base da API: exige https:// fora de localhost/127.0.0.1 (usado em testes)."""
    exigir(isinstance(api_base, str) and api_base.strip(), "URL base da API inválida")
    base = api_base.strip().rstrip("/")
    partes = urllib.parse.urlsplit(base)
    esquema = partes.scheme.lower()
    host = (partes.hostname or "").lower()
    if esquema == "https":
        exigir(bool(host), "URL base da API sem host")
        return base
    if esquema == "http" and host in HOSTS_LOCAIS:
        return base
    raise ErroPacote(
        "a URL base da API precisa usar https:// (http:// só é aceito em localhost para testes)"
    )


def extrair_repo_da_release(release):
    """Extrai (dono, repo, tag) a partir da URL e da versão em release.json."""
    partes_url = urllib.parse.urlsplit(release["url"])
    segmentos = [s for s in partes_url.path.split("/") if s]
    exigir(
        partes_url.scheme == "https"
        and (partes_url.hostname or "").lower() == "github.com"
        and len(segmentos) == 6
        and segmentos[2] == "releases"
        and segmentos[3] == "download",
        "release.json: a url não segue o formato de release do GitHub "
        "(https://github.com/<dono>/<repo>/releases/download/<tag>/<arquivo>)",
    )
    dono, repo, _, _, tag, arquivo_url = segmentos
    exigir(
        dono not in (".", "..") and repo not in (".", "..") and tag not in (".", ".."),
        "release.json: dono, repositório e tag na url não podem ser '.' ou '..'",
    )
    exigir(
        tag == release["versao"],
        f"release.json: a tag na url ({tag!r}) difere da versao ({release['versao']!r})",
    )
    exigir(
        arquivo_url == release["arquivo"],
        f"release.json: o arquivo na url ({arquivo_url!r}) difere de arquivo ({release['arquivo']!r})",
    )
    return dono, repo, tag


def mensagem_sem_token(release, pacote="principal"):
    try:
        dono, repo, tag = extrair_repo_da_release(release)
        repo_alvo = f"{dono}/{repo}"
    except ErroPacote:
        repo_alvo = "felipebosini-rgb/moveis-cad"
        tag = release["versao"]
    arquivo = release["arquivo"]
    # O comando de instalação precisa do mesmo `--pacote` que o pedido (senão o ZIP de objetos é recusado
    # pelo principal). O principal é o padrão, então o comando dele não muda.
    escolha = "" if pacote == "principal" else f" --pacote {pacote}"
    return (
        "nenhum token do GitHub foi encontrado no ambiente "
        "(defina GH_TOKEN ou GITHUB_TOKEN).\n"
        "Você também pode baixar com o GitHub CLI e instalar pelo arquivo local:\n"
        f"  gh release download {tag} -R {repo_alvo} -p {arquivo} -D <pasta>\n"
        f"  python3 scripts/acervo/baixar_pacote.py{escolha} --zip <pasta>/{arquivo}"
    )


class TratadorRedirecionamentoSeguro(urllib.request.HTTPRedirectHandler):
    """Remove Authorization e Cookie em qualquer redirecionamento (301/302/303/307/308)."""

    def redirect_request(self, req, fp, code, msg, headers, newurl):
        origem = urllib.parse.urlsplit(req.full_url)
        destino_resolvido = urllib.parse.urljoin(req.full_url, newurl)
        destino = urllib.parse.urlsplit(destino_resolvido)
        esquema_destino = destino.scheme.lower()
        if esquema_destino not in ("http", "https"):
            raise ErroPacote(f"redirecionamento para esquema não permitido: {esquema_destino!r}")
        if origem.scheme.lower() == "https" and esquema_destino != "https":
            raise ErroPacote("redirecionamento inseguro de https para http (recusado)")

        novo_req = super().redirect_request(req, fp, code, msg, headers, destino_resolvido)
        if novo_req is None:
            return None

        for mapa in (novo_req.headers, novo_req.unredirected_hdrs):
            for chave in list(mapa.keys()):
                if chave.lower() in CABECALHOS_SENSIVEIS:
                    del mapa[chave]
        return novo_req


if not hasattr(urllib.request.HTTPRedirectHandler, "http_error_308"):
    TratadorRedirecionamentoSeguro.http_error_308 = urllib.request.HTTPRedirectHandler.http_error_307


def criar_opener_seguro():
    return urllib.request.build_opener(TratadorRedirecionamentoSeguro())


def erro_http_amigavel(erro, segredos):
    codigo = getattr(erro, "code", None)
    if codigo == 401:
        return ErroPacote(
            "falha de autenticação na API do GitHub (HTTP 401): "
            "verifique se GH_TOKEN ou GITHUB_TOKEN é válido"
        )
    if codigo == 403:
        return ErroPacote(
            "acesso negado pela API do GitHub (HTTP 403): "
            "verifique as permissões de leitura do token (GH_TOKEN/GITHUB_TOKEN)"
        )
    if codigo == 404:
        return ErroPacote(
            "release ou arquivo não encontrado na API do GitHub (HTTP 404): "
            "verifique se a release existe e se o token tem acesso ao repositório"
        )
    razao = sanitizar_segredo(getattr(erro, "reason", ""), segredos)
    return ErroPacote(f"erro HTTP {codigo} ao acessar a API do GitHub ({razao})")


def erro_rede_amigavel(erro, segredos):
    razao = sanitizar_segredo(getattr(erro, "reason", erro), segredos)
    return ErroPacote(f"erro de rede ao baixar o acervo: {razao}")


def consultar_id_asset_github(opener, dono, repo, tag, nome_arquivo, token, api_base, segredos):
    """Consulta a release pela API do GitHub e retorna o ID numérico do asset correspondente."""
    url = (
        f"{api_base}/repos/"
        f"{urllib.parse.quote(dono, safe='')}/{urllib.parse.quote(repo, safe='')}"
        f"/releases/tags/{urllib.parse.quote(tag, safe='')}"
    )
    requisicao = urllib.request.Request(
        url,
        headers={
            "Authorization": f"Bearer {token}",
            "Accept": "application/vnd.github+json",
            "X-GitHub-Api-Version": VERSAO_API_GITHUB,
            "User-Agent": USER_AGENT,
        },
        method="GET",
    )
    try:
        with opener.open(requisicao, timeout=60) as resposta:
            bruto = resposta.read(LIMITE_JSON_API + 1)
    except urllib.error.HTTPError as erro:
        raise erro_http_amigavel(erro, segredos) from None
    except urllib.error.URLError as erro:
        raise erro_rede_amigavel(erro, segredos) from None
    except OSError as erro:
        raise erro_rede_amigavel(erro, segredos) from None

    exigir(len(bruto) <= LIMITE_JSON_API, "resposta da API do GitHub grande demais")
    try:
        dados = json.loads(bruto.decode("utf-8"))
    except (UnicodeDecodeError, ValueError):
        raise ErroPacote("resposta inválida da API do GitHub ao consultar a release") from None

    exigir(isinstance(dados, dict), "resposta da API do GitHub não é um objeto JSON")
    assets = dados.get("assets")
    exigir(isinstance(assets, list), "resposta da API do GitHub sem a lista de arquivos (assets)")
    for asset in assets:
        if isinstance(asset, dict) and asset.get("name") == nome_arquivo:
            asset_id = asset.get("id")
            exigir(
                eh_inteiro(asset_id) and asset_id > 0,
                f"ID inválido para o arquivo {nome_arquivo!r} na resposta da API do GitHub",
            )
            return asset_id
    raise ErroPacote(f"arquivo {nome_arquivo!r} não encontrado na release {tag!r} do GitHub")


def validar_caminho_do_acervo(caminho, pastas=PASTAS_DO_ACERVO):
    """Mesmas regras de caminho do Rust: ASCII seguro, nome reservado, pasta do acervo, tamanho."""
    exigir(isinstance(caminho, str) and caminho, f"caminho do manifesto inválido: {caminho!r}")
    exigir(
        len(caminho.encode("utf-8")) <= CAMINHO_MAXIMO_BYTES,
        f"caminho com mais de {CAMINHO_MAXIMO_BYTES} bytes: {caminho!r}",
    )
    partes = caminho.split("/")
    exigir(
        len(partes) >= 2 and partes[0] in pastas,
        f"caminho fora das pastas do acervo ({', '.join(pastas)}): {caminho!r}",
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


def registro_do_manifesto(manifesto, pacote="principal"):
    """Caminho -> (bytes, sha256) de cada arquivo que deve estar no ZIP. Recusa o que o Rust recusaria.

    `pacote` é "principal", "objetos" ou "extra". O manifesto tem de ser desse pacote (pela versão). Os de
    objetos e o extra têm as regras de objeto: só objeto, com subcategoria, apoio, medida e uma miniatura,
    GLB até 3 MiB e teto. O extra, além disso, só traz CC-BY 4.0 com crédito completo."""
    exigir(isinstance(manifesto, dict), "acervo.json não é um objeto JSON")
    exigir(pacote in PACOTES, f"pacote desconhecido: {pacote!r}")
    versao = manifesto.get("versao")
    if isinstance(versao, str) and versao.startswith(PREFIXO_VERSAO_EXTRA):
        do_manifesto = "extra"
    elif isinstance(versao, str) and versao.startswith(PREFIXO_VERSAO_OBJETOS):
        do_manifesto = "objetos"
    else:
        do_manifesto = "principal"
    nomes = {"principal": "principal", "objetos": "de objetos", "extra": "extra"}
    exigir(
        do_manifesto == pacote,
        f"o manifesto é do pacote {nomes[do_manifesto]} (versao {versao!r}), e o pedido é o pacote {pacote}",
    )
    pastas = PACOTES[pacote]["pastas"]
    itens = manifesto.get("itens")
    exigir(isinstance(itens, list), "acervo.json sem a lista de itens")
    registro = {}
    sem_caixa = set()
    total_objetos = 0
    for item in itens:
        exigir(isinstance(item, dict), "acervo.json: item que não é um objeto")
        arquivos = item.get("arquivos", [])
        exigir(isinstance(arquivos, list), "acervo.json: a lista de arquivos de um item não é lista")
        if pacote in ("objetos", "extra"):
            conferir_item_de_objetos(item)
        if pacote == "extra":
            conferir_item_cc_by(item)
        for arquivo in arquivos:
            exigir(isinstance(arquivo, dict), "acervo.json: arquivo que não é um objeto")
            caminho = arquivo.get("caminho")
            validar_caminho_do_acervo(caminho, pastas)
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
            if pacote in ("objetos", "extra"):
                if arquivo.get("papel") == "objeto":
                    exigir(
                        tamanho <= GLB_OBJETO_MAXIMO_BYTES,
                        f"{caminho}: o GLB de objeto passa de 3 MiB",
                    )
                total_objetos += tamanho
    teto = {"objetos": TETO_OBJETOS_BYTES, "extra": TETO_EXTRA_BYTES}.get(pacote)
    if teto is not None:
        exigir(
            total_objetos <= teto,
            f"a soma dos arquivos ({total_objetos} bytes) passa do teto de {teto} bytes",
        )
    exigir(registro, "o manifesto não lista nenhum arquivo")
    return registro


def e_formatacao_invisivel(caractere):
    """Marcas de direção (bidi), largura zero, separadores de linha e BOM: a mesma lista do Rust
    (`caractere_de_formatacao_invisivel` em crates/acervo/src/manifesto.rs)."""
    codigo = ord(caractere)
    return (
        codigo == 0x061C
        or 0x200B <= codigo <= 0x200F
        or 0x202A <= codigo <= 0x202E
        or codigo in (0x2028, 0x2029)
        or 0x2066 <= codigo <= 0x2069
        or codigo == 0xFEFF
    )


def texto_limpo(texto):
    """Texto que o Rust aceita (`validar_texto`): sem caractere de controle e sem marca de direção ou invisível."""
    return not any(
        ord(c) < 0x20 or 0x7F <= ord(c) <= 0x9F or e_formatacao_invisivel(c) for c in texto
    )


def url_sem_truque(url):
    """Sem `@` no servidor (`https://site@outro/` engana) e sem caractere de direção ou invisível: o que
    o Rust recusa na url da obra."""
    servidor = url[len("https://"):].split("/")[0]
    return "@" not in servidor and not any(e_formatacao_invisivel(c) for c in url)


def conferir_item_cc_by(item):
    """O crédito que a CC-BY 4.0 exige (o Rust confere o mesmo em `validar_item`): autor real, título da
    obra original, link https da obra e a descrição do que foi alterado."""
    exigir(item.get("licenca") == LICENCA_CC_BY, "o pacote extra só traz CC-BY-4.0 (exatamente assim)")
    autor = item.get("autor")
    exigir(isinstance(autor, str), "CC-BY-4.0 exige o autor da obra (texto)")
    autor_limpo = autor.strip().lower()
    fonte = str(item.get("fonte", "")).strip().lower()
    exigir(
        any(c.isalpha() for c in autor_limpo)
        and autor_limpo not in AUTORES_GENERICOS
        and autor_limpo != fonte,
        "CC-BY-4.0 exige o autor real da obra (não genérico e não igual à fonte)",
    )
    titulo = item.get("titulo_original")
    exigir(
        isinstance(titulo, str) and titulo.strip() != "" and texto_limpo(titulo),
        "CC-BY-4.0 exige titulo_original (o título da obra original, sem caractere de controle ou de direção)",
    )
    url = item.get("url")
    exigir(
        isinstance(url, str)
        and url.startswith("https://")
        and not any(c.isspace() for c in url)
        and url_sem_truque(url),
        "CC-BY-4.0 exige url https da obra, sem espaços, sem @ no servidor e sem caractere de direção",
    )
    alterado = item.get("alterado")
    exigir(
        isinstance(alterado, str) and any(c.isalpha() for c in alterado),
        "CC-BY-4.0 exige a descrição do que foi alterado",
    )
    aviso = item.get("aviso_do_licenciador")
    exigir(
        aviso is None or (isinstance(aviso, str) and texto_limpo(aviso)),
        "aviso_do_licenciador, se vier, é texto sem caractere de controle ou de direção",
    )


def conferir_item_de_objetos(item):
    """As regras do pacote de objetos para um item (o Rust confere o mesmo em `validar_manifesto`)."""
    exigir(item.get("categoria") == "objeto", "o pacote de objetos só traz objetos (categoria objeto)")
    for campo, nome in (("subcategoria", "subcategoria"), ("apoio", "apoio"), ("medida_mm", "medida_mm")):
        exigir(item.get(campo) is not None, f"objeto sem {nome} (obrigatória no pacote de objetos)")
    arquivos = item.get("arquivos", [])
    miniaturas = [a for a in arquivos if isinstance(a, dict) and a.get("papel") == "miniatura"]
    exigir(
        len(miniaturas) == 1,
        f"objeto precisa de exatamente 1 miniatura no pacote de objetos (tem {len(miniaturas)})",
    )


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


def baixar_requisicao(opener, requisicao, bytes_esperados, sha_esperado, destino, segredos=()):
    """Baixa para `destino` sem passar de `bytes_esperados` bytes e confere o sha256 no fim."""
    digest = hashlib.sha256()
    total = 0
    try:
        with opener.open(requisicao, timeout=120) as resposta, open(destino, "wb") as saida:
            while True:
                bloco = resposta.read(min(TAMANHO_BLOCO, bytes_esperados + 1 - total))
                if not bloco:
                    break
                total += len(bloco)
                if total > bytes_esperados:
                    raise ErroPacote(f"o download passou de {bytes_esperados} bytes")
                digest.update(bloco)
                saida.write(bloco)
    except urllib.error.HTTPError as erro:
        raise erro_http_amigavel(erro, segredos) from None
    except urllib.error.URLError as erro:
        raise erro_rede_amigavel(erro, segredos) from None
    except ErroPacote:
        raise
    except OSError as erro:
        raise erro_rede_amigavel(erro, segredos) from None
    if total != bytes_esperados:
        raise ErroPacote(f"o download tem {total} bytes; a release diz {bytes_esperados}")
    if digest.hexdigest() != sha_esperado:
        raise ErroPacote("sha256 do download não confere com release.json")


def baixar_release_github(release, token, destino, api_base=API_GITHUB_PADRAO):
    """Localiza o asset na API do GitHub e baixa com redirecionamento seguro sem repassar o token."""
    base = validar_api_base(api_base)
    dono, repo, tag = extrair_repo_da_release(release)
    segredos = (token,)
    opener = criar_opener_seguro()

    print(f"consultando release {tag} em {dono}/{repo} ...")
    asset_id = consultar_id_asset_github(
        opener, dono, repo, tag, release["arquivo"], token, base, segredos
    )

    url_asset = (
        f"{base}/repos/"
        f"{urllib.parse.quote(dono, safe='')}/{urllib.parse.quote(repo, safe='')}"
        f"/releases/assets/{asset_id}"
    )
    requisicao_asset = urllib.request.Request(
        url_asset,
        headers={
            "Authorization": f"Bearer {token}",
            "Accept": "application/octet-stream",
            "X-GitHub-Api-Version": VERSAO_API_GITHUB,
            "User-Agent": USER_AGENT,
        },
        method="GET",
    )
    print(f"baixando {release['arquivo']} ({release['bytes']} bytes) ...")
    baixar_requisicao(
        opener,
        requisicao_asset,
        release["bytes"],
        release["sha256"],
        destino,
        segredos=segredos,
    )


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
    parser.add_argument(
        "--pacote",
        choices=sorted(PACOTES),
        default="principal",
        help="qual pacote: principal (acervo/, padrão) ou objetos (acervo-objetos/)",
    )
    parser.add_argument("--zip", type=Path, help="usa este ZIP local em vez de baixar a release")
    parser.add_argument("--manifesto", type=Path, default=None)
    parser.add_argument("--release", type=Path, default=None)
    parser.add_argument("--destino", type=Path, default=None)
    parser.add_argument(
        "--api-base",
        default=API_GITHUB_PADRAO,
        help="URL base da API do GitHub (padrão: https://api.github.com)",
    )
    args = parser.parse_args(argv)

    pasta_do_pacote = PACOTES[args.pacote]["pasta"]
    args.manifesto = args.manifesto or pasta_do_pacote / "acervo.json"
    args.release = args.release or pasta_do_pacote / "release.json"
    args.destino = args.destino or pasta_do_pacote

    if not args.manifesto.is_file():
        print(f"erro: manifesto não encontrado: {args.manifesto}", file=sys.stderr)
        return 1
    manifesto = ler_json(args.manifesto)
    registro = registro_do_manifesto(manifesto, args.pacote)

    release = None
    if args.release.is_file():
        release = ler_release(args.release, manifesto)
    elif args.zip is None:
        print(
            f"o acervo ainda não foi publicado: {args.release} não existe "
            "(rode com --zip <arquivo> para usar um ZIP local)",
            file=sys.stderr,
        )
        return CODIGO_NAO_PUBLICADO
    else:
        print("aviso: sem release.json, o ZIP local não é conferido contra uma release", file=sys.stderr)

    token = None
    if args.zip is None:
        token = ler_token_github()
        if not token:
            raise ErroPacote(mensagem_sem_token(release, args.pacote))

    pasta_download = Path(tempfile.mkdtemp(prefix="acervo-download-"))
    pasta_extracao = Path(tempfile.mkdtemp(prefix="acervo-extracao-"))
    try:
        if args.zip is not None:
            caminho_zip = args.zip
            if release is not None:
                conferir_zip_contra_release(caminho_zip, release)
        else:
            caminho_zip = pasta_download / "acervo.zip"
            baixar_release_github(release, token, caminho_zip, api_base=args.api_base)

        extrair_verificado(caminho_zip, registro, pasta_extracao)
        instalar(pasta_extracao, registro, args.destino)
    finally:
        shutil.rmtree(pasta_download, ignore_errors=True)
        shutil.rmtree(pasta_extracao, ignore_errors=True)

    print(f"acervo instalado em {args.destino} ({len(registro)} arquivos conferidos)")
    return 0


def main():
    segredos = coletar_segredos_ambiente()
    try:
        return principal(sys.argv[1:])
    except (ErroPacote, OSError, zipfile.BadZipFile) as erro:
        print(f"erro: {sanitizar_segredo(erro, segredos)}", file=sys.stderr)
        return 1
    except (RuntimeError, NotImplementedError, ValueError, KeyError, TypeError) as erro:
        # Defesa: um erro inesperado de ZIP ou de JSON vira mensagem, nunca traceback.
        print(f"erro: pacote recusado ({sanitizar_segredo(erro, segredos)})", file=sys.stderr)
        return 1
    except Exception as erro:
        # Defesa final: nenhuma exceção inesperada pode expor traceback com token.
        print(f"erro: falha inesperada ({sanitizar_segredo(erro, segredos)})", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())
