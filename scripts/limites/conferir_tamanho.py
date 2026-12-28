#!/usr/bin/env python3
"""Confere o teto de tamanho de arquivo e de função dos crates (.rs e .slint).

Arquivo com mais de 1500 linhas e função com mais de 200 linhas precisam estar
em scripts/limites/tamanho.txt, com um teto. O teto só pode descer.

Um item acima do teto (ou novo acima do limite) só é erro se for maior que na base
de comparação ou se não existir lá. Se já estava acima na base com tamanho igual ou
maior, vira aviso. A base é --base REF; sem ela, o merge-base com origin/main; sem
nenhum dos dois, a conferência é absoluta e a saída diz isso.

Uso:
  python3 scripts/limites/conferir_tamanho.py                     confere (saída 1 se falhar)
  python3 scripts/limites/conferir_tamanho.py --base REF          confere contra REF
  python3 scripts/limites/conferir_tamanho.py --so-avisar         mesmo relatório, saída 0
  python3 scripts/limites/conferir_tamanho.py --apertar [CHAVE..] baixa tetos (só as chaves dadas)
  python3 scripts/limites/conferir_tamanho.py --criar             cria a lista (recusa se já existe)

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
FOLGA_PERCENTUAL = 15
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
    """Problema que o usuário precisa ver e corrigir: lista ruim, base inexistente, git falhou, etc."""


def limite_de(tipo):
    return LIMITE_ARQUIVO if tipo == "arquivo" else LIMITE_FUNCAO


def teto_de(tamanho):
    """Tamanho mais 15%, arredondado para cima: 4000 vira 4600, 201 vira 232."""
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


def _decodificar(dados, caminho):
    try:
        return dados.decode("utf-8")
    except UnicodeDecodeError:
        raise ErroDeUso(f"{caminho}: não está em UTF-8")


def _separar_linhas(texto):
    linhas = texto.split("\n")
    if linhas[-1] == "":
        linhas.pop()
    return linhas


def ler_linhas(raiz, rel):
    try:
        dados = (Path(raiz) / rel).read_bytes()
    except OSError as erro:
        raise ErroDeUso(f"{rel}: listado pelo git, mas não consegui ler ({erro.strerror})")
    return _separar_linhas(_decodificar(dados, rel))


def medir_texto(linhas, rel, avisos):
    """Devolve (linhas do arquivo sem blocos de teste, {nome: tamanho} das funções).

    Para .slint, só as linhas; não há função nem bloco de teste.
    """
    if not rel.endswith(".rs"):
        return len(linhas), {}
    mascara = [False] * len(linhas)
    for ini, fim in blocos_de_teste(linhas, rel):
        for k in range(ini, fim + 1):
            mascara[k] = True
    funcoes = {}
    for nome, tamanho in funcoes_de(linhas, mascara, rel, avisos):
        funcoes[nome] = max(funcoes.get(nome, 0), tamanho)
    return sum(1 for m in mascara if not m), funcoes


def coletar(raiz, avisos=None):
    """Devolve {chave: (tipo, tamanho)} de tudo que conta. Tipo: 'arquivo' ou 'funcao'.

    Arquivo listado pelo git e sumido do disco, e função sem fechamento, vão para avisos.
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
        tamanho, funcoes = medir_texto(linhas_de[rel], rel, avisos)
        itens[rel] = ("arquivo", tamanho)
        for nome, t in funcoes.items():
            itens[f"{rel}::{nome}"] = ("funcao", t)
    return itens


def _git_saida(raiz, args):
    """Saída do git sem a quebra final, ou None se o comando falhou ou não tem saída."""
    resultado = subprocess.run(["git", "-C", str(raiz)] + args, capture_output=True, text=True, check=False)
    if resultado.returncode != 0:
        return None
    return resultado.stdout.strip() or None


def resolver_base(raiz, ref):
    """Devolve (sha da base ou None, aviso que diz qual base vale)."""
    if ref is not None:
        sha = _git_saida(raiz, ["rev-parse", "--verify", "-q", ref + "^{commit}"])
        if sha is None:
            raise ErroDeUso(f"base não encontrada: {ref}")
        return sha, f"aviso: base de comparação: {sha[:12]} ({ref})"
    if _git_saida(raiz, ["rev-parse", "--verify", "-q", "origin/main^{commit}"]) is None:
        return None, "aviso: sem origin/main; conferência absoluta"
    sha = _git_saida(raiz, ["merge-base", "origin/main", "HEAD"])
    if sha is None:
        return None, "aviso: sem merge-base com origin/main; conferência absoluta"
    return sha, f"aviso: base de comparação: {sha[:12]} (merge-base com origin/main)"


def _medido_na_base(raiz, sha, rel, cache):
    """(tamanho do arquivo, funções) de rel na base, ou None se o arquivo não existe lá."""
    if rel not in cache:
        resultado = subprocess.run(
            ["git", "-C", str(raiz), "show", f"{sha}:{rel}"], capture_output=True, check=False
        )
        if resultado.returncode != 0:
            cache[rel] = None
        else:
            linhas = _separar_linhas(_decodificar(resultado.stdout, f"{rel} na base"))
            cache[rel] = medir_texto(linhas, rel, [])
    return cache[rel]


def tamanho_na_base(raiz, sha, chave, cache):
    """Tamanho da chave na base, ou None se ela não existe lá."""
    rel, separador, nome = chave.partition("::")
    medido = _medido_na_base(raiz, sha, rel, cache)
    if medido is None:
        return None
    tamanho_arquivo, funcoes = medido
    if not separador:
        return tamanho_arquivo
    return funcoes.get(nome)


def _ler_tetos(texto, origem):
    """Devolve {chave: teto} do texto de uma lista. origem entra nas mensagens de erro."""
    tetos = {}
    for numero, linha in enumerate(texto.split("\n"), start=1):
        if linha == "" or linha.startswith("#"):
            continue
        partes = linha.split("\t")
        if len(partes) != 2 or partes[1] == "":
            raise ErroDeUso(f"{origem}, linha {numero}: linha malformada, esperado 'teto<TAB>chave'")
        teto_texto, chave = partes
        if not RE_NUMERO.fullmatch(teto_texto):
            raise ErroDeUso(f"{origem}, linha {numero}: teto malformado: {teto_texto!r}")
        teto = int(teto_texto)
        if teto <= 0:
            raise ErroDeUso(f"{origem}, linha {numero}: número não positivo: {teto}")
        if chave in tetos:
            raise ErroDeUso(f"{origem}, linha {numero}: chave repetida: {chave}")
        tetos[chave] = teto
    return tetos


def ler_lista(caminho):
    """Devolve {chave: teto}. Linha malformada, número não positivo ou chave repetida dão erro com o número da linha."""
    if not caminho.exists():
        raise ErroDeUso(f"a lista {LISTA} não existe; crie com --criar")
    return _ler_tetos(_decodificar(caminho.read_bytes(), LISTA), LISTA)


def _lista_na_base(raiz, sha):
    """Tetos da lista na base, ou None se a lista não existe lá (é este ramo que a cria)."""
    resultado = subprocess.run(
        ["git", "-C", str(raiz), "show", f"{sha}:{LISTA}"], capture_output=True, check=False
    )
    if resultado.returncode != 0:
        return None
    return _ler_tetos(_decodificar(resultado.stdout, f"{LISTA} na base"), f"{LISTA} na base")


def _nome_de(chave):
    """(tipo, nome) para comparar troca de caminho: nome da função, ou o nome do arquivo sem a pasta."""
    rel, separador, nome = chave.partition("::")
    if separador:
        return "funcao", nome
    return "arquivo", posixpath.basename(rel)


def _troca_de_caminho(chave, teto, saiu, tetos_da_base):
    """Item novo que tomou o lugar de um que saiu da lista, com o mesmo nome e teto igual ou menor."""
    tipo, nome = _nome_de(chave)
    return any(
        _nome_de(velha) == (tipo, nome) and teto <= tetos_da_base[velha] for velha in saiu
    )


def escrever_lista(caminho, tetos):
    linhas = list(CABECALHO) + [f"{tetos[chave]}\t{chave}" for chave in sorted(tetos)]
    caminho.parent.mkdir(parents=True, exist_ok=True)
    caminho.write_bytes(("\n".join(linhas) + "\n").encode("utf-8"))


def _detalhe_do_tamanho(tamanho, antes):
    """Texto do tamanho com a base, quando ela existe: '1900 na base, 1901 agora'."""
    if antes is None:
        return f"não estava na base, {tamanho} agora"
    return f"{antes} na base, {tamanho} agora"


def conferir(raiz, base=None):
    """Devolve (erros, avisos, itens conferidos, itens na lista). base: REF, ou None para o padrão."""
    avisos = []
    itens = coletar(raiz, avisos)
    tetos = ler_lista(Path(raiz) / LISTA)
    sha, aviso_da_base = resolver_base(raiz, base)
    avisos.insert(0, aviso_da_base)
    com_base = sha is not None

    tetos_da_base = None
    if com_base:
        try:
            tetos_da_base = _lista_na_base(raiz, sha)
        except ErroDeUso as erro:
            avisos.append(f"aviso: lista da base malformada, não comparei os tetos: {erro}")
    if tetos_da_base is not None:
        saiu = [c for c in tetos_da_base if c not in tetos]
        for chave, teto in sorted(tetos.items()):
            if chave in tetos_da_base:
                if teto > tetos_da_base[chave]:
                    avisos.append(
                        f"aviso: {chave}: teto subiu de {tetos_da_base[chave]} para {teto}: precisa do ok do Felipe"
                    )
            elif not _troca_de_caminho(chave, teto, saiu, tetos_da_base):
                avisos.append(
                    f"aviso: {chave}: item novo na lista (teto {teto}): só vale para o que mudou de lugar "
                    "com o mesmo número; senão, precisa do ok do Felipe"
                )

    cache, erros = {}, []
    for chave, (tipo, tamanho) in sorted(itens.items()):
        limite = limite_de(tipo)
        if tamanho <= limite:
            continue
        antes = tamanho_na_base(raiz, sha, chave, cache) if com_base else None
        if chave not in tetos:
            if antes is not None and antes >= tamanho:
                avisos.append(
                    f"aviso: {chave}: já estava acima do teto antes deste ramo ({antes} na base, {tamanho} agora)"
                )
            elif com_base:
                erros.append(
                    f"erro: {chave}: {_detalhe_do_tamanho(tamanho, antes)}, limite {limite}, "
                    f"passou {tamanho - limite} do limite (fora da lista)"
                )
            else:
                erros.append(
                    f"erro: {chave}: tamanho {tamanho}, passou {tamanho - limite} do limite de {limite} "
                    "(fora da lista)"
                )
        elif tamanho > tetos[chave]:
            if antes is not None and antes >= tamanho:
                avisos.append(
                    f"aviso: {chave}: já estava acima do teto antes deste ramo ({antes} na base, {tamanho} agora)"
                )
            elif com_base:
                erros.append(
                    f"erro: {chave}: {_detalhe_do_tamanho(tamanho, antes)}, teto {tetos[chave]}, "
                    f"passou {tamanho - tetos[chave]} do teto"
                )
            else:
                erros.append(
                    f"erro: {chave}: tamanho {tamanho}, teto {tetos[chave]}, "
                    f"passou {tamanho - tetos[chave]} do teto"
                )
    for chave in sorted(tetos):
        if chave not in itens:
            avisos.append(f"aviso: {chave}: não existe mais; tire da lista")
            continue
        tipo, tamanho = itens[chave]
        limite = limite_de(tipo)
        if tamanho <= limite:
            avisos.append(f"aviso: {chave}: já cabe no limite ({tamanho} <= {limite}); tire da lista")
        elif tetos[chave] > teto_de(tamanho):
            avisos.append(
                f"aviso: {chave}: encolheu (teto {tetos[chave]}, tamanho {tamanho}); "
                f"aperte com --apertar {chave}"
            )
    if _git_saida(raiz, ["rev-parse", "-q", "--verify", "MERGE_HEAD"]) is not None:
        erros.append("Há uma junção sem commit: faça o commit dela antes de conferir.")
    return erros, avisos, len(itens), len(tetos)


def _conferir(raiz, base, so_avisar):
    erros, avisos, n_itens, n_lista = conferir(raiz, base)
    for aviso in avisos:
        print(aviso, file=sys.stderr)
    if erros:
        for erro in erros:
            print(erro, file=sys.stderr)
        print(ORIENTACAO, file=sys.stderr)
        if so_avisar:
            print("Modo --so-avisar: saída 0 mesmo com os erros acima.", file=sys.stderr)
            return 0
        return 1
    print(f"Passou: {n_itens} itens conferidos, {n_lista} na lista.")
    return 0


def _apertar(raiz, chaves):
    caminho = Path(raiz) / LISTA
    tetos = ler_lista(caminho)
    for chave in chaves:
        if chave not in tetos:
            raise ErroDeUso(f"{chave} não está na lista")
    escolhidas = set(chaves) if chaves else set(tetos)
    avisos = []
    itens = coletar(raiz, avisos)
    for aviso in avisos:
        print(aviso, file=sys.stderr)
    novos, tirados = {}, 0
    for chave, teto in tetos.items():
        if chave not in escolhidas:
            novos[chave] = teto
            continue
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
    grupo.add_argument(
        "--apertar",
        nargs="*",
        metavar="CHAVE",
        default=None,
        help="baixa os tetos: só das chaves dadas, ou de todas se nenhuma. Sem chave, use só em PR próprio.",
    )
    grupo.add_argument("--criar", action="store_true", help="cria a lista; recusa se ela já existe")
    parser.add_argument("--base", metavar="REF", default=None, help="base de comparação (só para conferir)")
    parser.add_argument("--so-avisar", action="store_true", help="mesmo relatório, mas saída 0 (só conferir)")
    args = parser.parse_args(argv)
    raiz = Path(raiz) if raiz is not None else Path(__file__).resolve().parents[2]
    try:
        if args.criar or args.apertar is not None:
            if args.base is not None or args.so_avisar:
                raise ErroDeUso("--base e --so-avisar só valem para conferir")
            if args.criar:
                return _criar(raiz)
            return _apertar(raiz, args.apertar)
        return _conferir(raiz, args.base, args.so_avisar)
    except ErroDeUso as erro:
        print(f"erro: {erro}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())
