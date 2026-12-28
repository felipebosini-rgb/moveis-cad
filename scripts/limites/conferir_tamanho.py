#!/usr/bin/env python3
"""Confere o teto de tamanho de arquivo e de função dos crates (.rs e .slint).

Arquivo com mais de 1500 linhas e função com mais de 200 linhas precisam estar
em scripts/limites/tamanho.txt, com um teto. O teto só pode descer.

Uso:
  python3 scripts/limites/conferir_tamanho.py             confere (saída 1 se falhar)
  python3 scripts/limites/conferir_tamanho.py --apertar   baixa tetos e tira o que já coube
  python3 scripts/limites/conferir_tamanho.py --criar     cria a lista (recusa se já existe)

Só biblioteca padrão. Funciona de qualquer pasta: a raiz é a do próprio arquivo.
"""

import argparse
import posixpath
import re
import subprocess
import sys
from pathlib import Path

LIMITE_ARQUIVO = 1500
LIMITE_FUNCAO = 200
FOLGA_PERCENTUAL = 5
LISTA = "scripts/limites/tamanho.txt"

PASTAS_DE_TESTE = ("/tests/", "/testes/", "/benches/", "/examples/")
NOMES_DE_TESTE = ("testes.rs", "teste.rs")

CABECALHO = [
    "# Arquivos e funções acima do limite de tamanho (contrato 4).",
    f"# Limites: arquivo {LIMITE_ARQUIVO} linhas, função {LIMITE_FUNCAO} linhas. Cada linha: teto<TAB>chave.",
    "# Chave de arquivo: caminho. Chave de função: caminho::nome.",
    "# O teto só desce: --apertar baixa o que diminuiu e tira o que já coube.",
    "# Não suba um teto sem o ok do Felipe.",
]

ORIENTACAO = (
    "Saídas, nesta ordem: 1) mover o código para um arquivo próprio, sem mudar comportamento; "
    "2) se só mudou de lugar, trocar o caminho na lista e manter o número; "
    "3) para subir o número, pedir o ok do Felipe. Não suba o número sozinho."
)

RE_FN = re.compile(
    r"^(\s*)(?:(?:pub(?:\([^)]*\))?|const|async|unsafe|default|extern(?:\s+\"[^\"]*\")?)\s+)*fn\s+(\w+)"
)
RE_CFG_TESTE = "#[cfg(test)]"
RE_ATRIBUTO_PATH = re.compile(r'^\s*#\[\s*path\s*=\s*"([^"]*)"\s*\]\s*$')
RE_MOD_SEM_CORPO = re.compile(r"^\s*(?:pub(?:\([^)]*\))?\s+)?mod\s+(\w+)\s*;\s*$")
RE_MOD_COM_CORPO = re.compile(r"^\s*(?:pub(?:\([^)]*\))?\s+)?mod\s+\w+\s*\{")
RE_NUMERO = re.compile(r"-?[0-9]+")


class ErroDeUso(Exception):
    """Problema que o usuário precisa ver e corrigir: lista ruim, arquivo fora do UTF-8, etc."""


def limite_de(tipo):
    return LIMITE_ARQUIVO if tipo == "arquivo" else LIMITE_FUNCAO


def teto_de(tamanho):
    """Tamanho mais 5%, arredondado para cima: 4000 vira 4200, 201 vira 212."""
    return (tamanho * (100 + FOLGA_PERCENTUAL) + 99) // 100


def _indentacao(linha):
    return linha[: len(linha) - len(linha.lstrip())]


def _primeira_linha_que_fecha(linhas, inicio, indent):
    """Índice da primeira linha a partir de inicio que começa com '}' na indentação indent."""
    for k in range(inicio, len(linhas)):
        if linhas[k].startswith(indent + "}"):
            return k
    return None


def _pula_atributos(linhas, i):
    """Pula as linhas de atributo a partir de i. Devolve (próxima linha, caminho de #[path] ou None)."""
    caminho = None
    while i < len(linhas) and linhas[i].lstrip().startswith("#["):
        m = RE_ATRIBUTO_PATH.match(linhas[i])
        if m:
            caminho = m.group(1)
        i += 1
    return i, caminho


def blocos_de_teste(linhas, rel):
    """Índices (início, fim), inclusive, de cada '#[cfg(test)] mod x { ... }'."""
    blocos = []
    i = 0
    while i < len(linhas):
        if linhas[i].strip() != RE_CFG_TESTE:
            i += 1
            continue
        j, _ = _pula_atributos(linhas, i + 1)
        if j >= len(linhas) or not RE_MOD_COM_CORPO.match(linhas[j]):
            i += 1
            continue
        if linhas[j].rstrip().endswith("}"):
            fim = j
        else:
            fim = _primeira_linha_que_fecha(linhas, j + 1, _indentacao(linhas[j]))
            if fim is None:
                raise ErroDeUso(f"{rel}: bloco de teste da linha {i + 1} sem '}}' de fechamento")
        blocos.append((i, fim))
        i = fim + 1
    return blocos


def modulos_de_teste(linhas):
    """Lista (nome, caminho de #[path] ou None) de cada '#[cfg(test)]' seguido de 'mod nome;'."""
    achados = []
    for i, linha in enumerate(linhas):
        if linha.strip() != RE_CFG_TESTE:
            continue
        j, caminho = _pula_atributos(linhas, i + 1)
        m = RE_MOD_SEM_CORPO.match(linhas[j]) if j < len(linhas) else None
        if m:
            achados.append((m.group(1), caminho))
    return achados


def _fecha_na_mesma_linha(linha, pos):
    """Verdadeiro se o '{' da posição pos fecha na mesma linha (fn f() { 1 })."""
    profundidade = 0
    for c in linha[pos:]:
        if c == "{":
            profundidade += 1
        elif c == "}":
            profundidade -= 1
            if profundidade == 0:
                return True
    return False


def _fim_da_funcao(linhas, inicio, rel, avisos):
    """Última linha da função que começa em inicio. None se não tem corpo ou se não fecha (aviso)."""
    profundidade = 0
    for k in range(inicio, len(linhas)):
        linha = linhas[k]
        for pos, c in enumerate(linha):
            if c in "([":
                profundidade += 1
            elif c in ")]":
                profundidade -= 1
            elif profundidade <= 0 and c == ";":
                return None
            elif profundidade <= 0 and c == "{":
                if _fecha_na_mesma_linha(linha, pos):
                    return k
                fim = _primeira_linha_que_fecha(linhas, k + 1, _indentacao(linhas[inicio]))
                if fim is None:
                    avisos.append(
                        f"aviso: {rel}, linha {inicio + 1}: função sem '}}' com a mesma indentação; "
                        "não foi medida"
                    )
                return fim
    return None


def funcoes_de(linhas, mascara, rel, avisos):
    """Lista (nome, tamanho em linhas) das funções com corpo, fora dos blocos de teste."""
    achados = []
    for i, linha in enumerate(linhas):
        if mascara[i]:
            continue
        m = RE_FN.match(linha)
        if m is None:
            continue
        fim = _fim_da_funcao(linhas, i, rel, avisos)
        if fim is not None:
            achados.append((m.group(2), fim - i + 1))
    return achados


def fora_por_nome(rel):
    """Teste, exemplo ou medição pelo caminho ou pelo nome do arquivo."""
    if any(pasta in "/" + rel for pasta in PASTAS_DE_TESTE):
        return True
    if not rel.endswith(".rs"):
        return False
    nome = posixpath.basename(rel)
    if nome in NOMES_DE_TESTE:
        return True
    radical = nome[: -len(".rs")]
    return (
        radical.endswith("_teste")
        or radical.endswith("_testes")
        or radical.startswith("teste_")
        or radical.startswith("testes_")
    )


def pasta_filha(rel):
    """Pasta dos módulos filhos: 'a/x.rs' vira 'a/x/'; 'a/mod.rs' vira 'a/'."""
    pasta, nome = posixpath.split(rel)
    if nome == "mod.rs":
        return pasta + "/"
    return posixpath.splitext(rel)[0] + "/"


def alvos_do_modulo(rel, nome, caminho_atributo, existentes):
    """Arquivos que '#[cfg(test)] mod nome;' em rel declara, pelas regras do Rust."""
    pasta, base = posixpath.split(rel)
    if caminho_atributo is not None:
        candidatos = [posixpath.normpath(posixpath.join(pasta, caminho_atributo))]
    else:
        if base in ("main.rs", "lib.rs", "mod.rs"):
            onde = pasta
        else:
            onde = posixpath.splitext(rel)[0]
        candidatos = [posixpath.join(onde, nome + ".rs"), posixpath.join(onde, nome, "mod.rs")]
    return [c for c in candidatos if c in existentes]


def arquivos_do_git(raiz):
    """Caminhos de 'git ls-files' em crates/ com .rs ou .slint."""
    try:
        resultado = subprocess.run(
            ["git", "-C", str(raiz), "ls-files", "-z"], capture_output=True, check=False
        )
    except OSError as erro:
        raise ErroDeUso(f"não consegui rodar o git: {erro}")
    if resultado.returncode != 0:
        raise ErroDeUso("git ls-files falhou: " + resultado.stderr.decode("utf-8", "replace").strip())
    nomes = resultado.stdout.decode("utf-8").split("\0")
    return sorted(n for n in nomes if n.startswith("crates/") and n.endswith((".rs", ".slint")))


def ler_linhas(raiz, rel):
    try:
        dados = (Path(raiz) / rel).read_bytes()
    except OSError as erro:
        raise ErroDeUso(f"{rel}: listado pelo git, mas não consegui ler ({erro.strerror})")
    try:
        texto = dados.decode("utf-8")
    except UnicodeDecodeError:
        raise ErroDeUso(f"{rel}: não está em UTF-8")
    linhas = texto.split("\n")
    if linhas[-1] == "":
        linhas.pop()
    return linhas


def coletar(raiz, avisos=None):
    """Devolve {chave: (tipo, tamanho)} de tudo que conta. Tipo: 'arquivo' ou 'funcao'.

    Avisos (arquivo listado pelo git e sumido do disco, função sem fechamento) vão para a lista avisos.
    """
    if avisos is None:
        avisos = []
    caminhos = []
    for rel in arquivos_do_git(raiz):
        if (Path(raiz) / rel).is_file():
            caminhos.append(rel)
        else:
            avisos.append(f"aviso: {rel}: listado pelo git, mas não existe no disco; ignorado")
    existentes = set(caminhos)
    linhas_de = {rel: ler_linhas(raiz, rel) for rel in caminhos}

    fora = {rel for rel in caminhos if fora_por_nome(rel)}
    for rel in caminhos:
        if rel.endswith(".rs"):
            for nome, caminho_atributo in modulos_de_teste(linhas_de[rel]):
                fora.update(alvos_do_modulo(rel, nome, caminho_atributo, existentes))
    pastas = [pasta_filha(rel) for rel in fora]
    fora.update(rel for rel in caminhos if any(rel.startswith(p) for p in pastas))

    itens = {}
    for rel in caminhos:
        if rel in fora:
            continue
        linhas = linhas_de[rel]
        if not rel.endswith(".rs"):
            itens[rel] = ("arquivo", len(linhas))
            continue
        mascara = [False] * len(linhas)
        for ini, fim in blocos_de_teste(linhas, rel):
            for k in range(ini, fim + 1):
                mascara[k] = True
        itens[rel] = ("arquivo", sum(1 for m in mascara if not m))
        for nome, tamanho in funcoes_de(linhas, mascara, rel, avisos):
            chave = f"{rel}::{nome}"
            atual = itens.get(chave, ("funcao", 0))[1]
            itens[chave] = ("funcao", max(atual, tamanho))
    return itens


def _decodificar(dados, caminho):
    try:
        return dados.decode("utf-8")
    except UnicodeDecodeError:
        raise ErroDeUso(f"{caminho}: não está em UTF-8")


def ler_lista(caminho):
    """Devolve {chave: teto}. Linha malformada, número não positivo ou chave repetida dão erro com o número da linha."""
    if not caminho.exists():
        raise ErroDeUso(f"a lista {LISTA} não existe; crie com --criar")
    tetos = {}
    texto = _decodificar(caminho.read_bytes(), LISTA)
    for numero, linha in enumerate(texto.split("\n"), start=1):
        if linha == "" or linha.startswith("#"):
            continue
        partes = linha.split("\t")
        if len(partes) != 2 or partes[1] == "":
            raise ErroDeUso(f"{LISTA}, linha {numero}: linha malformada, esperado 'teto<TAB>chave'")
        teto_texto, chave = partes
        if not RE_NUMERO.fullmatch(teto_texto):
            raise ErroDeUso(f"{LISTA}, linha {numero}: teto malformado: {teto_texto!r}")
        teto = int(teto_texto)
        if teto <= 0:
            raise ErroDeUso(f"{LISTA}, linha {numero}: número não positivo: {teto}")
        if chave in tetos:
            raise ErroDeUso(f"{LISTA}, linha {numero}: chave repetida: {chave}")
        tetos[chave] = teto
    return tetos


def escrever_lista(caminho, tetos):
    linhas = list(CABECALHO) + [f"{tetos[chave]}\t{chave}" for chave in sorted(tetos)]
    caminho.parent.mkdir(parents=True, exist_ok=True)
    caminho.write_bytes(("\n".join(linhas) + "\n").encode("utf-8"))


def conferir(raiz):
    """Devolve (erros, avisos, itens conferidos, itens na lista)."""
    avisos_da_coleta = []
    itens = coletar(raiz, avisos_da_coleta)
    tetos = ler_lista(Path(raiz) / LISTA)
    erros, avisos = [], list(avisos_da_coleta)
    for chave, (tipo, tamanho) in sorted(itens.items()):
        limite = limite_de(tipo)
        if tamanho <= limite:
            continue
        if chave not in tetos:
            erros.append(
                f"erro: {chave}: tamanho {tamanho}, passou {tamanho - limite} do limite de {limite} "
                "(fora da lista)"
            )
        elif tamanho > tetos[chave]:
            erros.append(
                f"erro: {chave}: tamanho {tamanho}, teto {tetos[chave]}, passou {tamanho - tetos[chave]} do teto"
            )
    for chave in sorted(tetos):
        if chave not in itens:
            avisos.append(f"aviso: {chave}: não existe mais; tire da lista")
            continue
        tipo, tamanho = itens[chave]
        if tamanho <= limite_de(tipo):
            avisos.append(
                f"aviso: {chave}: já cabe no limite ({tamanho} <= {limite_de(tipo)}); tire da lista"
            )
    return erros, avisos, len(itens), len(tetos)


def _conferir(raiz):
    erros, avisos, n_itens, n_lista = conferir(raiz)
    for aviso in avisos:
        print(aviso, file=sys.stderr)
    if erros:
        for erro in erros:
            print(erro, file=sys.stderr)
        print(ORIENTACAO, file=sys.stderr)
        return 1
    print(f"Passou: {n_itens} itens conferidos, {n_lista} na lista.")
    return 0


def _apertar(raiz):
    caminho = Path(raiz) / LISTA
    tetos = ler_lista(caminho)
    avisos = []
    itens = coletar(raiz, avisos)
    for aviso in avisos:
        print(aviso, file=sys.stderr)
    novos, tirados = {}, 0
    for chave, teto in tetos.items():
        if chave not in itens:
            tirados += 1
            continue
        tipo, tamanho = itens[chave]
        if tamanho <= limite_de(tipo):
            tirados += 1
            continue
        novos[chave] = min(teto, teto_de(tamanho))
    escrever_lista(caminho, novos)
    print(f"Lista apertada: {len(novos)} itens, {tirados} tirados.")
    return 0


def _criar(raiz):
    caminho = Path(raiz) / LISTA
    if caminho.exists():
        raise ErroDeUso(f"{LISTA} já existe; --criar não sobrescreve")
    avisos = []
    itens = coletar(raiz, avisos)
    for aviso in avisos:
        print(aviso, file=sys.stderr)
    tetos = {chave: teto_de(t) for chave, (tipo, t) in itens.items() if t > limite_de(tipo)}
    escrever_lista(caminho, tetos)
    print(f"Lista criada: {len(tetos)} itens em {LISTA}.")
    return 0


def main(argv=None, raiz=None):
    parser = argparse.ArgumentParser(description="Confere o limite de tamanho de arquivo e de função.")
    grupo = parser.add_mutually_exclusive_group()
    grupo.add_argument("--apertar", action="store_true", help="baixa os tetos e tira o que já coube")
    grupo.add_argument("--criar", action="store_true", help="cria a lista; recusa se ela já existe")
    args = parser.parse_args(argv)
    raiz = Path(raiz) if raiz is not None else Path(__file__).resolve().parents[2]
    try:
        if args.criar:
            return _criar(raiz)
        if args.apertar:
            return _apertar(raiz)
        return _conferir(raiz)
    except ErroDeUso as erro:
        print(f"erro: {erro}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())
