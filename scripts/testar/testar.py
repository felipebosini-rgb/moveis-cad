"""Roda só os testes dos pacotes do Rust que a mudança afeta, 4 programas por vez.

Uso, na raiz do repositório:
  python3 scripts/testar/testar.py [--tudo] [-p PACOTE]... [--base REF] [--listar] [--vez N] [--so-placa]

Com --so-placa, só os alvos de teste de editor e vista3d que pedem placa de vídeo (os que citam
request_adapter ou AXIORDOS_EXIGIR_GPU no arquivo principal): é o job de placa do wasm.yml. Não usa --tudo,
-p nem --base diferente do padrão, e não roda a documentação.

Sem opção, testa os pacotes afetados pelos arquivos mudados em relação a --base (padrão origin/main):
os commits do ramo, o que está preparado e o que não está, e os arquivos novos. Com -p, só os pacotes
citados, sem os dependentes. Com --tudo, todos menos o openskp. --listar mostra os pacotes e sai.

Compila tudo de uma vez (cargo test --no-run --tests), roda cada programa na pasta do pacote dele, --vez
de cada vez; os da lista SOZINHOS (que medem tempo com limite curto, ou o tempo da placa de vídeo) rodam
depois, um por vez; por fim os testes de documentação. Alvo de teste que não virou programa aparece como
NÃO COMPILOU (conta como falha) ou, se pede uma chave (required-features), como NÃO RODOU (não conta).
Só biblioteca padrão do Python.

Saída 0: tudo passou ou nenhum pacote foi afetado. Saída 1: algo falhou. Saída 2: erro de uso ou de
ambiente (sem git, base inexistente, pacote que não existe, nome da lista SOZINHOS ou PESADOS que não
existe mais no cargo metadata). Saída 130: interrompido com Ctrl+C (os programas abertos são mortos).
"""

import argparse
import concurrent.futures
import json
import os
import re
import shlex
import signal
import subprocess
import sys
import threading
import time
from dataclasses import dataclass
from pathlib import Path, PurePosixPath

RAIZ = Path(__file__).resolve().parents[2]
OPENSKP = "openskp"
PASTAS_GERAIS = ("docs", "scripts", ".github", ".claude")
ARQUIVOS_DA_RAIZ_DO_CARGO = ("Cargo.toml", "Cargo.lock")
TIPOS_DE_BIBLIOTECA = ("lib", "rlib", "cdylib")
TEMPO_LIMITE_SEGUNDOS = 1800
VEZ_MAXIMO_PADRAO = 4
PILHA_DO_GITHUB = "524288"
BASE_PADRAO = "origin/main"
# Job de placa (wasm.yml, vista3d-gpu): só os alvos de teste que pedem placa de vídeo.
PACOTES_DE_PLACA = ("editor", "vista3d")
# Em tests/ vale qualquer uma; em src/, só AXIORDOS_EXIGIR_GPU (request_adapter e wgpu são código de biblioteca).
PALAVRAS_DE_PLACA = ("request_adapter", "AXIORDOS_EXIGIR_GPU", "wgpu")
PALAVRAS_DE_PLACA_EM_SRC = ("AXIORDOS_EXIGIR_GPU",)
MINIMO_DE_ALVOS_DE_PLACA = 20
PREFIXO_DE_PILHA_NO_LINUX = 'CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUNNER="env RUST_MIN_STACK=524288" '
MAXIMO_NOMES_NO_COMANDO = 5
LINHAS_DO_LOG_NO_ERRO = 40
VARIAVEIS_DE_BUILD = {
    "CARGO_INCREMENTAL": "0",
    "CARGO_PROFILE_DEV_DEBUG": "0",
    "CARGO_PROFILE_TEST_DEBUG": "0",
}
NENHUM_AFETADO = "Nenhum pacote do Rust foi afetado."

# Medem tempo com limite de até 2 s, ou o tempo da placa de vídeo: com outros programas rodando ao lado, falhariam à toa.
SOZINHOS = {
    ("modelo", "sugestao_eletroduto"),
    ("app", "axiordos-arq"),
    ("vista3d", "indireta_vista_gpu"), ("vista3d", "indireta_gpu"),
    ("cad2d", "exibicao_tempo"), ("cad2d", "indice_tempo"), ("cad2d", "revisao_pr18"),
    ("cad2d", "revisao_pr34_tempo"), ("cad2d", "vistas_capacidade_aberturas"),
    ("cad2d", "cad2d"),  # biblioteca: tem o tempo de juntar_na_mesma_reta (cinco_mil_segmentos...)
    ("chapas", "revisao_motor"),
    ("croqui", "croqui"),
    ("editor", "ferragens_3d_geometria"), ("editor", "foto_360_tempo"), ("editor", "importacao"),
    ("editor", "leitura_de_modelo"),
    ("editor", "listas_da_prancha"), ("editor", "mover_livre"), ("editor", "trena_livre"),
    ("importador", "cena_montar"), ("importador", "corpos"), ("importador", "gltf_erros"),
    ("importador", "importador"), ("importador", "revisao_importacao"), ("importador", "revisao_leitores"),
    ("leitor_dwg", "achados"), ("leitor_dwg", "erros"),
    ("leitor_ifc", "cancelamento"), ("leitor_ifc", "cancelamento_aberturas"),
    ("leitor_ifc", "cancelamento_geometria"), ("leitor_ifc", "protecao"),
    ("leitor_ifc", "revisao_pr135"), ("leitor_ifc", "tempo_esgotado_arquivo_grande"),
    ("leitor_skp", "acompanhamento"), ("leitor_skp", "cancelamento"),
    ("leitor_skp", "descompressao"), ("leitor_skp", "protecao"),
    ("modelo_livre", "copiar"), ("modelo_livre", "correcoes"), ("modelo_livre", "dobra"),
    ("modelo_livre", "juntar"), ("modelo_livre", "juntar_curvas"), ("modelo_livre", "juntar_defeitos"), ("modelo_livre", "juntar_prazo"),
    ("modelo_livre", "peca_fechada"), ("modelo_livre", "puxar"),
    ("vista_corte", "corte"),
}
PESADOS = (
    ("vista3d", "pr4_gpu"), ("preparar-objeto", "preparar"), ("croqui", "gestos"),
    ("modelo_livre", "transformar"), ("editor", "caderno_moveis"),
)

# Processos vivos, para o Ctrl+C matar antes de sair.
_VIVOS = set()
_TRAVA_DOS_VIVOS = threading.Lock()


def sufixo_do_tipo(tipos):
    """Diferencia a biblioteca e o binário de mesmo nome no pacote; os de tests/ não ganham sufixo."""
    if set(tipos) & set(TIPOS_DE_BIBLIOTECA):
        return "lib"
    if "bin" in tipos:
        return "bin"
    return ""


def rotulo(pacote, alvo, tipos):
    sufixo = sufixo_do_tipo(tipos)
    return f"{pacote}::{alvo}" + (f" ({sufixo})" if sufixo else "")


def nome_do_log(pacote, alvo, tipos):
    sufixo = sufixo_do_tipo(tipos)
    return f"{pacote}__{alvo}" + (f"__{sufixo}" if sufixo else "") + ".log"


def total_falharam(falhas_contadas, ok):
    """Testes que falharam. Programa que falhou com a contagem do libtest zerada conta 1."""
    if ok:
        return 0
    return falhas_contadas if falhas_contadas else 1


def preparar_saida(fluxo):
    """Com a saída indo para arquivo, o Python guarda o texto; isto faz cada linha sair logo."""
    if hasattr(fluxo, "reconfigure"):
        fluxo.reconfigure(line_buffering=True)


class ErroDeTestes(Exception):
    """Motivo claro para quem roda o script. Vira mensagem na saída de erro, com saída 2."""


@dataclass(frozen=True)
class Alvo:
    nome: str
    tipos: tuple
    testa: bool = True
    documenta: bool = True
    exige: tuple = ()  # required-features: sem elas o alvo não é compilado
    caminho: str = ""  # src_path do cargo metadata: o arquivo principal do alvo


@dataclass(frozen=True)
class Pacote:
    nome: str
    pasta: str  # relativa à raiz do repositório, com "/"; "" se for a própria raiz
    versao: str = "0.0.0"
    dependencias: tuple = ()  # (nome do pacote, "normal" ou "dev")
    alvos: tuple = ()
    manifesto: str = ""


@dataclass(frozen=True)
class Programa:
    pacote: str
    alvo: str
    tipos: tuple
    executavel: str
    pasta: str  # caminho absoluto da pasta do pacote
    versao: str

    @property
    def chave(self):
        return rotulo(self.pacote, self.alvo, self.tipos)


@dataclass
class Resultado:
    rotulo: str
    ok: bool
    passaram: int
    falharam: int
    ignorados: int
    nomes_que_falharam: list
    motivo: str
    log: Path
    segundos: float
    ultimas_linhas: str
    repetir: str
    aviso: str = ""


@dataclass
class Contagem:
    passaram: int
    falharam: int
    ignorados: int
    achou: bool = False  # houve pelo menos uma linha `test result:`


# ---------- Leitura do cargo metadata ----------


def pacotes_do_metadata(meta, raiz):
    """Lista de Pacote a partir do `cargo metadata --no-deps`. Só as dependências internas (com path),
    cada uma como "normal" (kind None ou build) ou "dev". Dependência de um pacote nele mesmo não conta."""
    nomes = {p["name"] for p in meta["packages"]}
    pacotes = []
    for p in meta["packages"]:
        pasta = Path(p["manifest_path"]).parent.relative_to(raiz).as_posix()
        if pasta == ".":
            pasta = ""
        dependencias = {}
        for d in p.get("dependencies", []):
            if not d.get("path") or d["name"] not in nomes or d["name"] == p["name"]:
                continue
            tipo = "dev" if d.get("kind") == "dev" else "normal"
            if dependencias.get(d["name"]) != "normal":
                dependencias[d["name"]] = tipo
        alvos = tuple(
            Alvo(
                nome=t["name"],
                tipos=tuple(t["kind"]),
                testa=t.get("test", True),
                documenta=t.get("doctest", True),
                exige=tuple(t.get("required-features") or ()),
                caminho=t.get("src_path", ""),
            )
            for t in p["targets"]
        )
        pacotes.append(
            Pacote(
                nome=p["name"],
                pasta=pasta,
                versao=p["version"],
                dependencias=tuple(sorted(dependencias.items())),
                alvos=alvos,
                manifesto=p["manifest_path"],
            )
        )
    return sorted(pacotes, key=lambda pacote: pacote.nome)


def conferir_listas(pacotes):
    """Erro se SOZINHOS ou PESADOS citar um alvo que não existe mais (renomeado ou apagado)."""
    existentes = {(p.nome, a.nome) for p in pacotes for a in p.alvos}
    for nome_da_lista, lista in (("SOZINHOS", SOZINHOS), ("PESADOS", PESADOS)):
        for pacote, alvo in sorted(lista):
            if (pacote, alvo) not in existentes:
                raise ErroDeTestes(
                    f"{nome_da_lista} cita {pacote}::{alvo}, que não existe no cargo metadata; "
                    "confira o nome em scripts/testar/testar.py"
                )


# ---------- Arquivos mudados (git) ----------


def _nomes_do_git(argumentos, raiz):
    try:
        resultado = subprocess.run(
            ["git", *argumentos],
            cwd=raiz,
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
        )
    except OSError as erro:
        raise ErroDeTestes(f"não consegui rodar o git: {erro}")
    if resultado.returncode != 0:
        raise ErroDeTestes(f"git {argumentos[0]} falhou: {resultado.stderr.strip()}")
    return [nome for nome in resultado.stdout.split("\0") if nome]


def arquivos_mudados(base, raiz):
    """Arquivos do commit do ramo, preparados, não preparados e novos, em relação ao merge-base com `base`."""
    try:
        resultado = subprocess.run(
            ["git", "merge-base", base, "HEAD"],
            cwd=raiz,
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
        )
    except OSError as erro:
        raise ErroDeTestes(f"não consegui rodar o git: {erro}")
    if resultado.returncode != 0 or not resultado.stdout.strip():
        raise ErroDeTestes(f"não achei {base}; rode git fetch origin main")
    ancestral = resultado.stdout.strip()
    mudados = _nomes_do_git(["diff", "--name-only", "-z", "--no-renames", ancestral], raiz)
    novos = _nomes_do_git(["ls-files", "--others", "--exclude-standard", "-z"], raiz)
    return list(dict.fromkeys(mudados + novos))


def sem_comentarios(texto):
    """O texto sem as linhas que começam com `//` (depois de tirar os espaços): comentário não é leitura."""
    return "\n".join(linha for linha in texto.splitlines() if not linha.strip().startswith("//"))


def _textos_do_pacote(pacote, raiz):
    nomes = _nomes_do_git(
        ["ls-files", "-z", "--cached", "--others", "--exclude-standard", "--", pacote.pasta or "."],
        raiz,
    )
    partes = []
    for nome in sorted(set(nomes)):
        arquivo = raiz / nome
        if not nome.endswith(".rs") or not arquivo.is_file():
            continue
        partes.append(sem_comentarios(arquivo.read_text(encoding="utf-8", errors="replace")))
    return "\n".join(partes)


def leitor_de_textos(pacotes, raiz):
    """Função `le_texto(nome)`: o texto dos .rs do pacote (rastreados e novos), sem comentários. Guarda em cache."""
    por_nome = {p.nome: p for p in pacotes}
    cache = {}

    def le_texto(nome):
        if nome not in cache:
            cache[nome] = _textos_do_pacote(por_nome[nome], raiz)
        return cache[nome]

    return le_texto


# ---------- Pacotes afetados (função pura) ----------


def _muda_tudo(arquivo):
    if arquivo in ARQUIVOS_DA_RAIZ_DO_CARGO or arquivo.startswith(".cargo/"):
        return True
    return "/" not in arquivo and arquivo.startswith("rust-toolchain")


def _pacote_dono(arquivo, pacotes):
    dono = None
    for pacote in pacotes:
        if pacote.pasta == "" or arquivo.startswith(pacote.pasta + "/"):
            if dono is None or len(pacote.pasta) > len(dono.pasta):
                dono = pacote
    return dono


def afetados(arquivos, pacotes, le_texto):
    """Nomes, em ordem alfabética, dos pacotes afetados pelos arquivos mudados.

    Regras: (1) raiz do cargo ou rust-toolchain muda tudo menos openskp; (2) arquivo na pasta de um
    pacote muda esse pacote; (3) arquivo fora de pacote muda os que citam o nome dele ou a primeira
    pasta; (4) fecho: quem depende (normal) entra, depois quem depende por dev, uma vez só;
    (5) quem lê, pelo nome da pasta, um pacote com arquivo mudado na própria pasta (regra 2) entra,
    sem continuar a partir dele. O openskp só entra se um arquivo dele mudou.
    """
    por_nome = {p.nome: p for p in pacotes}
    muda_tudo = False
    de_pasta = set()
    de_texto = set()
    for arquivo in arquivos:
        if _muda_tudo(arquivo):
            muda_tudo = True
            continue
        dono = _pacote_dono(arquivo, pacotes)
        if dono is not None:
            de_pasta.add(dono.nome)
            continue
        partes = arquivo.split("/")
        marcas = [PurePosixPath(arquivo).name]
        if len(partes) > 1 and partes[0] not in PASTAS_GERAIS:
            marcas.append(partes[0] + "/")
        for pacote in pacotes:
            if any(marca in le_texto(pacote.nome) for marca in marcas):
                de_texto.add(pacote.nome)

    permitidos = {p.nome for p in pacotes if p.nome != OPENSKP} | (de_pasta & {OPENSKP})
    direto = (de_pasta | de_texto) & permitidos
    if muda_tudo:
        direto |= permitidos

    conjunto = set(direto)
    cresceu = True
    while cresceu:
        cresceu = False
        for pacote in pacotes:
            if pacote.nome in conjunto or pacote.nome not in permitidos:
                continue
            if any(dep in conjunto and tipo == "normal" for dep, tipo in pacote.dependencias):
                conjunto.add(pacote.nome)
                cresceu = True

    normais = set(conjunto)
    for pacote in pacotes:
        if pacote.nome in conjunto or pacote.nome not in permitidos:
            continue
        if any(dep in normais and tipo == "dev" for dep, tipo in pacote.dependencias):
            conjunto.add(pacote.nome)

    for nome in sorted(de_pasta):
        ultima_pasta = por_nome[nome].pasta.rsplit("/", 1)[-1]
        if not ultima_pasta:
            continue
        marcas = (f"../{ultima_pasta}/", f"crates/{ultima_pasta}/")
        for pacote in pacotes:
            if pacote.nome in conjunto or pacote.nome not in permitidos:
                continue
            if any(marca in le_texto(pacote.nome) for marca in marcas):
                conjunto.add(pacote.nome)

    return sorted(conjunto)


def _e_alvo_de_teste(tipos):
    return bool(set(tipos) & set(TIPOS_DE_BIBLIOTECA)) or "bin" in tipos or "test" in tipos


def alvos_que_faltaram(escolhidos, pacotes, programas, pedidos=None):
    """(sem_exige, com_exige): alvos dos pacotes escolhidos (biblioteca, bin ou test, com testa) que deviam
    ter programa e não têm. Cada um é (nome do pacote, Alvo). Com exige, é só falta de chave.
    Com `pedidos` (conjunto de (pacote, nome do alvo)), confere só esses alvos: o resto não foi pedido."""
    prontos = {(p.pacote, p.alvo, sufixo_do_tipo(p.tipos)) for p in programas}
    sem_exige, com_exige = [], []
    for pacote in pacotes:
        if pacote.nome not in escolhidos:
            continue
        for alvo in pacote.alvos:
            if not alvo.testa or not _e_alvo_de_teste(alvo.tipos):
                continue
            if pedidos is not None and (pacote.nome, alvo.nome) not in pedidos:
                continue
            if (pacote.nome, alvo.nome, sufixo_do_tipo(alvo.tipos)) in prontos:
                continue
            (com_exige if alvo.exige else sem_exige).append((pacote.nome, alvo))
    return sem_exige, com_exige


def linha_nao_compilou(titulo):
    return f"NÃO COMPILOU: {titulo}"


def linha_nao_rodou(titulo, exige):
    return f"NÃO RODOU: {titulo} (precisa de --features {','.join(exige)})"


# ---------- Job de placa (--so-placa) ----------


def le_arquivo_bruto(caminho):
    """Texto do arquivo como está, com comentários. Caminho vazio (alvo sem src_path) vira texto vazio."""
    if not caminho:
        return ""
    return Path(caminho).read_text(encoding="utf-8", errors="replace")


def alvos_de_placa(alvos, le_arquivo):
    """Pares (nome do pacote, nome do alvo) dos alvos de teste cujo arquivo principal contém uma palavra de placa.
    `alvos` são pares (nome do pacote, Alvo); `le_arquivo(caminho)` devolve o texto. Alvo que não é `test` fica fora."""
    achados = []
    for pacote, alvo in alvos:
        if "test" not in alvo.tipos:
            continue
        texto = le_arquivo(alvo.caminho)
        if any(palavra in texto for palavra in PALAVRAS_DE_PLACA):
            achados.append((pacote, alvo.nome))
    return sorted(achados)


def caminhos_dos_testes(alvos):
    """Caminhos (src_path) dos arquivos principais dos alvos de teste (`test` em tipos). Biblioteca e binário
    ficam fora: o arquivo principal deles é conferido como src/, não é teste de placa."""
    return {alvo.caminho for alvo in alvos if "test" in alvo.tipos and alvo.caminho}


def arquivos_de_placa_mal_colocados(arquivos, principais, le_arquivo):
    """(subpasta, caminho) dos .rs de src/ ou de tests/ que contêm uma palavra de placa, menos os arquivos
    principais dos alvos de teste (`principais`, de caminhos_dos_testes; esses passam por alvos_de_placa).
    Em src/, só AXIORDOS_EXIGIR_GPU conta (ver PALAVRAS_DE_PLACA_EM_SRC)."""
    erros = []
    for subpasta, caminho in arquivos:
        if caminho in principais:
            continue
        palavras = PALAVRAS_DE_PLACA_EM_SRC if subpasta == "src" else PALAVRAS_DE_PLACA
        if any(palavra in le_arquivo(caminho) for palavra in palavras):
            erros.append((subpasta, caminho))
    return erros


def mensagem_de_placa_mal_colocada(subpasta, caminho):
    relativo = Path(caminho).resolve().relative_to(RAIZ).as_posix()
    if subpasta == "src":
        return f"teste de placa em src/ não roda no job de placa; leve-o para tests/: {relativo}"
    return (
        "arquivo com palavra de placa em tests/ que não é alvo; o job de placa só roda os arquivos "
        f"principais dos alvos: {relativo}"
    )


def conferir_minimo_de_placa(quantidade):
    if quantidade < MINIMO_DE_ALVOS_DE_PLACA:
        raise ErroDeTestes(
            f"só achei {quantidade} alvos de placa; o mínimo é {MINIMO_DE_ALVOS_DE_PLACA}, para a busca "
            "não virar uma rodada vazia em silêncio"
        )


# ---------- Fila, tempos e formatação ----------


def ler_tempos(caminho):
    """Tempos da última rodada (`pacote::alvo` -> segundos). Arquivo ausente ou inválido vira vazio."""
    try:
        dados = json.loads(Path(caminho).read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return {}
    if not isinstance(dados, dict):
        return {}
    return {
        chave: float(valor)
        for chave, valor in dados.items()
        if isinstance(chave, str) and isinstance(valor, (int, float)) and not isinstance(valor, bool)
    }


def ordenar_fila(programas, tempos, pesados):
    """Mais demorado da última rodada primeiro; sem registro conta como 0, e os de `pesados` vêm antes."""
    pesados = set(pesados)

    def chave(programa):
        pares = (programa.pacote, programa.alvo)
        return (-tempos.get(programa.chave, 0.0), 0 if pares in pesados else 1)

    return sorted(programas, key=chave)


def contar_resultados(saida):
    """Soma das linhas `test result:` do libtest (uma por alvo, ou só as de documentação)."""
    achados = re.findall(r"^test result: \w+\. (\d+) passed; (\d+) failed; (\d+) ignored", saida, re.M)
    return Contagem(
        passaram=sum(int(p) for p, _, _ in achados),
        falharam=sum(int(f) for _, f, _ in achados),
        ignorados=sum(int(i) for _, _, i in achados),
        achou=bool(achados),
    )


def _sem_should_panic(nome):
    return re.sub(r" - should panic$", "", nome)


def _nomes_do_ultimo_bloco_de_falhas(saida):
    """Nomes do último bloco `failures:` do libtest: linhas com 4 espaços, até a linha em branco."""
    linhas = saida.splitlines()
    inicio = None
    for i, linha in enumerate(linhas):
        if linha == "failures:":
            inicio = i
    if inicio is None:
        return []
    nomes = []
    for linha in linhas[inicio + 1:]:
        if not linha.startswith("    ") or not linha.strip():
            break
        nomes.append(_sem_should_panic(linha.strip()))
    return nomes


def nomes_que_falharam(saida):
    """Linhas `test NOME ... FAILED` e o último bloco `failures:`, sem repetir nomes."""
    nomes = [
        _sem_should_panic(achado.group(1))
        for achado in re.finditer(r"^test (.+?) \.\.\. FAILED\s*$", saida, re.M)
    ]
    nomes += _nomes_do_ultimo_bloco_de_falhas(saida)
    return list(dict.fromkeys(nomes))


def formatar_segundos(segundos):
    return f"{segundos:.1f}".replace(".", ",")


def formatar_minutos(segundos):
    return f"{segundos / 60:.1f} min".replace(".", ",")


def linha_final(passaram, falharam, ignorados, segundos_compilar, segundos_testar):
    return (
        f"{formatar_inteiro(passaram)} passaram, {formatar_inteiro(falharam)} falharam, "
        f"{formatar_inteiro(ignorados)} ignorados; compilar {formatar_minutos(segundos_compilar)}, "
        f"testar {formatar_minutos(segundos_testar)}"
    )


def formatar_inteiro(numero):
    return f"{numero:,}".replace(",", ".")


def comando_para_repetir(pacote, alvo, tipos):
    if set(tipos) & set(TIPOS_DE_BIBLIOTECA):
        escolha = "--lib"
    elif "bin" in tipos:
        escolha = f"--bin {alvo}"
    elif "example" in tipos:
        escolha = f"--example {alvo}"
    else:
        escolha = f"--test {alvo}"
    return f"cargo test -p {pacote} --locked {escolha}"


def prefixo_de_repetir():
    """No Linux, a pilha de 512 KiB vai pelo runner do cargo (a variável solta chegaria ao rustc)."""
    return PREFIXO_DE_PILHA_NO_LINUX if sys.platform == "linux" else ""


def prefixo_de_ambiente(ambiente):
    """`AXIORDOS_EXIGIR_GPU=valor ` na frente do comando de repetir, se a variável estiver no ambiente.
    O valor passa por shlex.quote, para o comando colado no terminal dar o mesmo resultado."""
    if "AXIORDOS_EXIGIR_GPU" not in ambiente:
        return ""
    return f"AXIORDOS_EXIGIR_GPU={shlex.quote(ambiente['AXIORDOS_EXIGIR_GPU'])} "


def texto_para_repetir_documentacao(comando, ambiente):
    return prefixo_de_ambiente(ambiente) + " ".join(comando)


def comando_de_repetir(base, nomes):
    if not nomes:
        return base
    return base + " -- " + " ".join(shlex.quote(nome) for nome in nomes[:MAXIMO_NOMES_NO_COMANDO])


def comando_de_compilacao(escolhidos):
    """Só `--tests`: já inclui a biblioteca e os binários como programas de teste, e não força `--lib`
    (que passaria por cima de `test = false`, como no openskp)."""
    comando = ["cargo", "test", "--no-run", "--locked", "--tests"]
    for nome in escolhidos:
        comando += ["-p", nome]
    comando += ["--message-format", "json-render-diagnostics"]
    return comando


def comando_de_compilacao_de_alvos(escolhidos, nomes_dos_alvos):
    """Só os alvos pedidos (`--test NOME`): sem --lib, --bins nem --tests, para não compilar o resto."""
    comando = ["cargo", "test", "--no-run", "--locked"]
    for nome in escolhidos:
        comando += ["-p", nome]
    for nome in sorted(set(nomes_dos_alvos)):
        comando += ["--test", nome]
    comando += ["--message-format", "json-render-diagnostics"]
    return comando


def programas_do_json(saida, por_manifesto):
    """Os executáveis de teste da saída `--message-format json`: um por alvo com profile.test."""
    programas = []
    for linha in saida.splitlines():
        linha = linha.strip()
        if not linha.startswith("{"):
            continue
        try:
            mensagem = json.loads(linha)
        except ValueError:
            continue
        if mensagem.get("reason") != "compiler-artifact":
            continue
        if not mensagem.get("profile", {}).get("test"):
            continue
        executavel = mensagem.get("executable")
        pacote = por_manifesto.get(str(Path(mensagem.get("manifest_path", "")).resolve()))
        if not executavel or pacote is None:
            continue
        alvo = mensagem["target"]
        programas.append(
            Programa(
                pacote=pacote.nome,
                alvo=alvo["name"],
                tipos=tuple(alvo["kind"]),
                executavel=executavel,
                pasta=str(RAIZ / pacote.pasta),
                versao=pacote.versao,
            )
        )
    return programas


# ---------- Rodar ----------


def ambiente_de_build():
    ambiente = dict(os.environ)
    for chave, valor in VARIAVEIS_DE_BUILD.items():
        ambiente.setdefault(chave, valor)
    return ambiente


def _matar(processo):
    """Mata o grupo do processo (no Linux, ele abre uma sessão própria); nos outros sistemas, só o processo."""
    if hasattr(os, "killpg"):
        try:
            os.killpg(processo.pid, signal.SIGKILL)
            return
        except (ProcessLookupError, PermissionError):
            pass
    try:
        processo.kill()
    except OSError:
        pass


def matar_vivos():
    with _TRAVA_DOS_VIVOS:
        vivos = list(_VIVOS)
    for processo in vivos:
        _matar(processo)


def _levantar_interrupcao(signum, quadro):
    raise KeyboardInterrupt()


def instalar_tratamento_de_sinais():
    """SIGTERM vale como Ctrl+C: quem for parado mata os grupos dos testes em andamento antes de sair."""
    signal.signal(signal.SIGTERM, _levantar_interrupcao)


def executar_com_limite(comando, cwd, ambiente, limite, caminho_log):
    """Roda o comando com stdout e stderr no arquivo `caminho_log`, sem pipe: um neto que herda a saída
    não segura a espera. Passou do limite: mata e devolve estouro=True. Devolve (código, estouro, segundos)."""
    inicio = time.monotonic()
    with open(caminho_log, "w", encoding="utf-8", errors="replace") as saida:
        try:
            processo = subprocess.Popen(
                comando,
                cwd=cwd,
                env=ambiente,
                stdout=saida,
                stderr=subprocess.STDOUT,
                start_new_session=hasattr(os, "killpg"),
            )
        except OSError as erro:
            saida.write(f"não consegui rodar {comando[0]}: {erro}\n")
            return 127, False, time.monotonic() - inicio
        with _TRAVA_DOS_VIVOS:
            _VIVOS.add(processo)
        try:
            try:
                processo.wait(timeout=limite)
                estouro = False
            except subprocess.TimeoutExpired:
                _matar(processo)
                processo.wait()
                estouro = True
            except KeyboardInterrupt:
                _matar(processo)
                processo.wait()
                raise
        finally:
            with _TRAVA_DOS_VIVOS:
                _VIVOS.discard(processo)
    return processo.returncode, estouro, time.monotonic() - inicio


def _resultado(titulo, codigo, saida, estouro, segundos, log, repetir_base, documentacao=False):
    contagem = contar_resultados(saida)
    nomes = nomes_que_falharam(saida)
    ok = codigo == 0 and not estouro and contagem.achou
    if estouro:
        motivo = "passou de 30 min"
    elif codigo != 0 and not nomes:
        motivo = f"terminou com código {codigo}"
    elif codigo == 0 and not contagem.achou:
        motivo = "não mostrou resultado de teste"
    else:
        motivo = ""
    aviso = ""
    if ok and not documentacao and contagem.passaram == contagem.falharam == contagem.ignorados == 0:
        aviso = "nenhum teste rodou"
    return Resultado(
        rotulo=titulo,
        ok=ok,
        passaram=contagem.passaram,
        falharam=total_falharam(contagem.falharam, ok),
        ignorados=contagem.ignorados,
        nomes_que_falharam=nomes,
        motivo=motivo,
        log=log,
        segundos=segundos,
        ultimas_linhas="\n".join(saida.splitlines()[-LINHAS_DO_LOG_NO_ERRO:]),
        repetir=comando_de_repetir(repetir_base, nomes),
        aviso=aviso,
    )


def rodar_programa(programa, ambiente, pasta_saida):
    """Roda o executável de teste na pasta do pacote. Devolve (código, estouro, segundos, caminho do log)."""
    env = dict(ambiente)
    env["CARGO_MANIFEST_DIR"] = programa.pasta
    env["CARGO_PKG_NAME"] = programa.pacote
    env["CARGO_PKG_VERSION"] = programa.versao
    if sys.platform == "linux" and programa.pacote != OPENSKP:
        env.setdefault("RUST_MIN_STACK", PILHA_DO_GITHUB)
    log = pasta_saida / nome_do_log(programa.pacote, programa.alvo, programa.tipos)
    codigo, estouro, segundos = executar_com_limite(
        [programa.executavel], programa.pasta, env, TEMPO_LIMITE_SEGUNDOS, log
    )
    return codigo, estouro, segundos, log


def linha_de_resultado(resultado):
    estado = "ok" if resultado.ok else "FALHOU"
    texto = (
        f"{estado:<7}{formatar_segundos(resultado.segundos)} s  {resultado.rotulo}  "
        f"({formatar_inteiro(resultado.passaram)} testes)"
    )
    if resultado.motivo:
        texto += f"  {resultado.motivo}"
    if resultado.aviso:
        texto += f"  {resultado.aviso}"
    return texto


def imprimir_falha(resultado):
    print(f"FALHOU {resultado.rotulo}")
    for nome in resultado.nomes_que_falharam:
        print(f"  teste que falhou: {nome}")
    print(f"  últimas {LINHAS_DO_LOG_NO_ERRO} linhas de {resultado.log}:")
    for linha in resultado.ultimas_linhas.splitlines():
        print(f"    {linha}")
    print(f"  para repetir só o que falhou: {resultado.repetir}")


def rodar_documentacao(pacotes, pasta_saida, ambiente):
    comando = ["cargo", "test", "--doc", "--locked", "--no-fail-fast"]
    for nome in pacotes:
        comando += ["-p", nome]
    log = pasta_saida / "doc.log"
    codigo, estouro, segundos = executar_com_limite(comando, RAIZ, ambiente, TEMPO_LIMITE_SEGUNDOS, log)
    saida = log.read_text(encoding="utf-8", errors="replace")
    return _resultado(
        "documentação",
        codigo,
        saida,
        estouro,
        segundos,
        log,
        texto_para_repetir_documentacao(comando, ambiente),
        documentacao=True,
    )


# ---------- Principal ----------


def montar_analisador():
    analisador = argparse.ArgumentParser(description="Roda os testes do Rust afetados pela mudança, 4 por vez.")
    analisador.add_argument("--tudo", action="store_true", help="roda todos os pacotes, menos o openskp")
    analisador.add_argument(
        "-p",
        "--pacote",
        action="append",
        metavar="PACOTE",
        help="roda só este pacote, sem os dependentes (pode repetir)",
    )
    analisador.add_argument("--base", default=BASE_PADRAO, metavar="REF", help="ramo de comparação")
    analisador.add_argument("--listar", action="store_true", help="mostra os pacotes e sai, sem compilar")
    analisador.add_argument(
        "--vez", type=int, default=None, metavar="N", help="programas ao mesmo tempo (padrão: 4 ou menos)"
    )
    analisador.add_argument(
        "--so-placa",
        action="store_true",
        help="só os alvos de teste de editor e vista3d que pedem placa de vídeo (job de placa)",
    )
    return analisador


def _escolher_pacotes(argumentos, pacotes):
    nomes = {p.nome for p in pacotes}
    for nome in argumentos.pacote or []:
        if nome not in nomes:
            raise ErroDeTestes(f"pacote não existe: {nome}")
    if argumentos.pacote:
        return sorted(set(argumentos.pacote))
    if argumentos.tudo:
        return sorted(nome for nome in nomes if nome != OPENSKP)
    arquivos = arquivos_mudados(argumentos.base, RAIZ)
    return afetados(arquivos, pacotes, leitor_de_textos(pacotes, RAIZ))


def _rs_de(pasta):
    if not pasta.is_dir():
        return []
    return [caminho for caminho in sorted(pasta.rglob("*.rs")) if caminho.is_file()]


def _alvos_de_placa_do_repo(pacotes):
    """Pares (pacote, nome do alvo) do job de placa. Erro com saída 2 se um .rs de src/ ou de tests/ tiver
    uma palavra de placa fora dos arquivos principais dos alvos de teste, ou se achar menos de
    MINIMO_DE_ALVOS_DE_PLACA."""
    de_placa = [p for p in pacotes if p.nome in PACOTES_DE_PLACA]
    principais = {str(Path(c).resolve()) for c in caminhos_dos_testes([a for p in de_placa for a in p.alvos])}
    arquivos = [
        (subpasta, str(caminho))
        for p in de_placa
        for subpasta in ("src", "tests")
        for caminho in _rs_de(RAIZ / p.pasta / subpasta)
    ]
    ruins = arquivos_de_placa_mal_colocados(arquivos, principais, le_arquivo_bruto)
    if ruins:
        raise ErroDeTestes("; ".join(mensagem_de_placa_mal_colocada(sub, caminho) for sub, caminho in ruins))
    achados = alvos_de_placa([(p.nome, a) for p in de_placa for a in p.alvos], le_arquivo_bruto)
    conferir_minimo_de_placa(len(achados))
    return achados


def _cargo_metadata():
    try:
        resultado = subprocess.run(
            ["cargo", "metadata", "--no-deps", "--format-version", "1", "--locked"],
            cwd=RAIZ,
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
        )
    except OSError as erro:
        raise ErroDeTestes(f"não consegui rodar o cargo: {erro}")
    if resultado.returncode != 0:
        raise ErroDeTestes(f"cargo metadata falhou: {resultado.stderr.strip()}")
    return json.loads(resultado.stdout)


def _executar(argumentos, inicio):
    meta = _cargo_metadata()
    pacotes = pacotes_do_metadata(meta, RAIZ)
    conferir_listas(pacotes)
    pedidos = None  # com --so-placa: pares (pacote, nome do alvo) pedidos
    if argumentos.so_placa:
        pedidos = _alvos_de_placa_do_repo(pacotes)
        escolhidos = list(PACOTES_DE_PLACA)
    else:
        escolhidos = _escolher_pacotes(argumentos, pacotes)
    if not escolhidos:
        print(NENHUM_AFETADO)
        return 0
    if argumentos.listar:
        if pedidos is not None:
            print("\n".join(f"{pacote}::{nome}" for pacote, nome in pedidos))
        else:
            print("\n".join(escolhidos))
        return 0
    if pedidos is not None:
        print(f"Alvos de placa ({len(pedidos)}): {', '.join(f'{p}::{n}' for p, n in pedidos)}")
    else:
        print(f"Pacotes afetados ({len(escolhidos)} de {len(pacotes)}): {', '.join(escolhidos)}")

    vez = argumentos.vez or max(1, min(VEZ_MAXIMO_PADRAO, os.cpu_count() or 1))
    escolhidos_set = set(escolhidos)
    ambiente = ambiente_de_build()
    print("Compilando...")
    inicio_compilacao = time.monotonic()
    if pedidos is not None:
        comando = comando_de_compilacao_de_alvos(escolhidos, [nome for _, nome in pedidos])
    else:
        comando = comando_de_compilacao(escolhidos)
    try:
        compilacao = subprocess.run(
            comando,
            cwd=RAIZ,
            env=ambiente,
            stdout=subprocess.PIPE,
            text=True,
            encoding="utf-8",
            errors="replace",
        )
    except OSError as erro:
        raise ErroDeTestes(f"não consegui rodar o cargo: {erro}")
    if compilacao.returncode != 0:
        print("Falhou ao compilar: nada foi rodado.", file=sys.stderr)
        return 1
    segundos_compilar = time.monotonic() - inicio_compilacao

    por_manifesto = {str(Path(p.manifesto).resolve()): p for p in pacotes if p.manifesto}
    programas = programas_do_json(compilacao.stdout, por_manifesto)
    pedidos_set = set(pedidos) if pedidos is not None else None
    if pedidos_set is not None:
        # Um `--test NOME` pode compilar o alvo de mesmo nome de outro pacote, que não foi pedido.
        programas = [p for p in programas if (p.pacote, p.alvo) in pedidos_set]
    sem_exige, com_exige = alvos_que_faltaram(escolhidos, pacotes, programas, pedidos_set)
    for pacote, alvo in sem_exige:
        print(linha_nao_compilou(rotulo(pacote, alvo.nome, alvo.tipos)))
    for pacote, alvo in com_exige:
        print(linha_nao_rodou(rotulo(pacote, alvo.nome, alvo.tipos), alvo.exige))
    if not programas and not sem_exige and not com_exige:
        print(f"Nenhum teste para rodar em: {', '.join(escolhidos)}.")
        return 0

    pasta_saida = Path(meta["target_directory"]) / "testar"
    pasta_saida.mkdir(parents=True, exist_ok=True)
    arquivo_tempos = pasta_saida / "tempos.json"
    tempos = ler_tempos(arquivo_tempos)

    sozinhos = sorted(
        (p for p in programas if (p.pacote, p.alvo) in SOZINHOS), key=lambda p: p.chave
    )
    fila = ordenar_fila([p for p in programas if (p.pacote, p.alvo) not in SOZINHOS], tempos, PESADOS)

    resultados = []

    def registrar(programa, execucao):
        codigo, estouro, segundos, log = execucao
        tempos[programa.chave] = segundos
        resultado = _resultado(
            programa.chave,
            codigo,
            log.read_text(encoding="utf-8", errors="replace"),
            estouro,
            segundos,
            log,
            prefixo_de_ambiente(ambiente) + prefixo_de_repetir() + comando_para_repetir(programa.pacote, programa.alvo, programa.tipos),
        )
        resultados.append(resultado)
        print(linha_de_resultado(resultado))

    with concurrent.futures.ThreadPoolExecutor(max_workers=vez) as piscina:
        futuros = {}
        try:
            futuros = {piscina.submit(rodar_programa, p, ambiente, pasta_saida): p for p in fila}
            for futuro in concurrent.futures.as_completed(futuros):
                registrar(futuros[futuro], futuro.result())
        except KeyboardInterrupt:
            piscina.shutdown(wait=False, cancel_futures=True)
            matar_vivos()
            raise
    for programa in sozinhos:
        registrar(programa, rodar_programa(programa, ambiente, pasta_saida))

    com_doc = sorted(
        pacote.nome
        for pacote in pacotes
        if pacote.nome in escolhidos_set
        and any(set(a.tipos) & set(TIPOS_DE_BIBLIOTECA) and a.documenta for a in pacote.alvos)
    )
    if pedidos is not None:
        com_doc = []  # o job de placa não roda a documentação
    if com_doc:
        resultado = rodar_documentacao(com_doc, pasta_saida, ambiente)
        resultados.append(resultado)
        print(linha_de_resultado(resultado))

    arquivo_tempos.write_text(json.dumps(tempos, indent=2, sort_keys=True) + "\n", encoding="utf-8")

    falhas = [r for r in resultados if not r.ok]
    for resultado in falhas:
        imprimir_falha(resultado)
    for pacote, alvo in sem_exige:
        print(linha_nao_compilou(rotulo(pacote, alvo.nome, alvo.tipos)))
    for pacote, alvo in com_exige:
        print(linha_nao_rodou(rotulo(pacote, alvo.nome, alvo.tipos), alvo.exige))
    total = time.monotonic() - inicio
    print(
        linha_final(
            sum(r.passaram for r in resultados),
            sum(r.falharam for r in resultados) + len(sem_exige),
            sum(r.ignorados for r in resultados),
            segundos_compilar,
            max(0.0, total - segundos_compilar),
        )
    )
    return 1 if falhas or sem_exige else 0


def principal(argv=None):
    preparar_saida(sys.stdout)
    analisador = montar_analisador()
    argumentos = analisador.parse_args(argv)
    if argumentos.tudo and argumentos.pacote:
        analisador.error("--tudo não se usa com -p")
    if argumentos.so_placa and (argumentos.tudo or argumentos.pacote or argumentos.base != BASE_PADRAO):
        analisador.error("--so-placa não se usa com --tudo, -p nem --base diferente do padrão")
    if argumentos.vez is not None and argumentos.vez < 1:
        analisador.error("--vez precisa ser 1 ou mais")
    inicio = time.monotonic()
    instalar_tratamento_de_sinais()
    try:
        return _executar(argumentos, inicio)
    except ErroDeTestes as erro:
        print(f"erro: {erro}", file=sys.stderr)
        return 2
    except KeyboardInterrupt:
        matar_vivos()
        print("interrompido", file=sys.stderr)
        return 130


if __name__ == "__main__":
    sys.exit(principal())
