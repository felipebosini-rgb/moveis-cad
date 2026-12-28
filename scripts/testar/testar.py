"""Roda só os testes dos pacotes do Rust que a mudança afeta, 4 programas por vez.

Uso, na raiz do repositório:
  python3 scripts/testar/testar.py [--tudo] [-p PACOTE]... [--base REF] [--listar] [--vez N]

Sem opção, testa os pacotes afetados pelos arquivos mudados em relação a --base (padrão origin/main):
os commits do ramo, o que está preparado e o que não está, e os arquivos novos. Com -p, só os pacotes
citados, sem os dependentes. Com --tudo, todos menos o openskp. --listar mostra os pacotes e sai.

Compila tudo de uma vez (cargo test --no-run), roda cada programa na pasta do pacote dele, --vez de
cada vez; os da lista SOZINHOS (que medem tempo com limite curto) rodam depois, um por vez; por fim os
testes de documentação. Só biblioteca padrão do Python.

Saída 0: tudo passou ou nenhum pacote foi afetado. Saída 1: algo falhou. Saída 2: erro de uso ou de
ambiente (sem git, base inexistente, pacote que não existe, nome da lista SOZINHOS ou PESADOS que não
existe mais no cargo metadata).
"""

import argparse
import concurrent.futures
import json
import os
import re
import subprocess
import sys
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
LINHAS_DO_LOG_NO_ERRO = 40
VARIAVEIS_DE_BUILD = {
    "CARGO_INCREMENTAL": "0",
    "CARGO_PROFILE_DEV_DEBUG": "0",
    "CARGO_PROFILE_TEST_DEBUG": "0",
}
NENHUM_AFETADO = "Nenhum pacote do Rust foi afetado."

# Medem tempo com limite de até 2 s, ou o tempo da placa de vídeo: com outros programas rodando ao lado, falhariam à toa.
SOZINHOS = {
    ("app", "axiordos-arq"),
    ("vista3d", "indireta_vista_gpu"), ("vista3d", "indireta_gpu"),
    ("cad2d", "exibicao_tempo"), ("cad2d", "indice_tempo"), ("cad2d", "revisao_pr18"),
    ("cad2d", "revisao_pr34_tempo"), ("cad2d", "vistas_capacidade_aberturas"),
    ("chapas", "revisao_motor"),
    ("croqui", "croqui"),
    ("editor", "ferragens_3d_geometria"), ("editor", "importacao"), ("editor", "leitura_de_modelo"),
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
    ("modelo_livre", "juntar"), ("modelo_livre", "peca_fechada"), ("modelo_livre", "puxar"),
    ("vista_corte", "corte"),
}
PESADOS = (
    ("vista3d", "pr4_gpu"), ("editor", "peso_do_projeto"),
    ("editor", "limite_do_skp"), ("preparar-objeto", "preparar"), ("editor", "imagens_maquete"),
    ("reconhecimento", "sinteticos"), ("croqui", "gestos"), ("modelo_livre", "transformar"),
)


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


def total_falharam(falhas_contadas, nomes, ok):
    """Testes que falharam. Programa que falhou sem nome de teste (caiu, passou do limite) conta 1."""
    return falhas_contadas + (0 if ok or nomes else 1)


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


@dataclass
class Contagem:
    passaram: int
    falharam: int
    ignorados: int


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
        alvos = tuple(Alvo(t["name"], tuple(t["kind"])) for t in p["targets"])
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
    (5) quem lê, pelo nome da pasta, um pacote com arquivo mudado na própria pasta entra, sem
    continuar a partir dele. O openskp só entra se um arquivo dele mudou.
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
    )


def nomes_que_falharam(saida):
    nomes = []
    for achado in re.finditer(r"^test (.+?) \.\.\. FAILED\s*$", saida, re.M):
        nomes.append(re.sub(r" - should panic$", "", achado.group(1)))
    return nomes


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


def comando_de_compilacao(escolhidos, tem_lib):
    comando = ["cargo", "test", "--no-run", "--locked"]
    if tem_lib:
        comando.append("--lib")
    comando += ["--bins", "--tests"]
    for nome in escolhidos:
        comando += ["-p", nome]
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


def _executar_capturando(comando, cwd, ambiente):
    """Roda o comando com stdout e stderr juntos. Passou do limite: mata e devolve estouro=True."""
    inicio = time.monotonic()
    try:
        processo = subprocess.Popen(
            comando,
            cwd=cwd,
            env=ambiente,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            text=True,
            encoding="utf-8",
            errors="replace",
        )
    except OSError as erro:
        return 127, f"não consegui rodar {comando[0]}: {erro}", False, time.monotonic() - inicio
    try:
        saida, _ = processo.communicate(timeout=TEMPO_LIMITE_SEGUNDOS)
        estouro = False
    except subprocess.TimeoutExpired:
        processo.kill()
        saida, _ = processo.communicate()
        estouro = True
    return processo.returncode, saida or "", estouro, time.monotonic() - inicio


def _resultado(titulo, codigo, saida, estouro, segundos, pasta_saida, arquivo_do_log, repetir_base):
    contagem = contar_resultados(saida)
    nomes = nomes_que_falharam(saida)
    log = pasta_saida / arquivo_do_log
    log.write_text(saida, encoding="utf-8")
    if estouro:
        motivo = "passou de 30 min"
    elif codigo != 0 and not nomes:
        motivo = f"terminou com código {codigo}"
    else:
        motivo = ""
    repetir = repetir_base + (f" -- {nomes[0]}" if nomes else "")
    return Resultado(
        rotulo=titulo,
        ok=codigo == 0 and not estouro,
        passaram=contagem.passaram,
        falharam=total_falharam(contagem.falharam, nomes, codigo == 0 and not estouro),
        ignorados=contagem.ignorados,
        nomes_que_falharam=nomes,
        motivo=motivo,
        log=log,
        segundos=segundos,
        ultimas_linhas="\n".join(saida.splitlines()[-LINHAS_DO_LOG_NO_ERRO:]),
        repetir=repetir,
    )


def rodar_programa(programa, ambiente):
    """Roda o executável de teste na pasta do pacote. Devolve (código, saída, estouro, segundos)."""
    env = dict(ambiente)
    env["CARGO_MANIFEST_DIR"] = programa.pasta
    env["CARGO_PKG_NAME"] = programa.pacote
    env["CARGO_PKG_VERSION"] = programa.versao
    if programa.pacote != OPENSKP:
        env.setdefault("RUST_MIN_STACK", PILHA_DO_GITHUB)
    return _executar_capturando([programa.executavel], programa.pasta, env)


def linha_de_resultado(resultado):
    estado = "ok" if resultado.ok else "FALHOU"
    texto = (
        f"{estado:<7}{formatar_segundos(resultado.segundos)} s  {resultado.rotulo}  "
        f"({formatar_inteiro(resultado.passaram)} testes)"
    )
    if resultado.motivo:
        texto += f"  {resultado.motivo}"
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
    comando = ["cargo", "test", "--doc", "--locked"]
    for nome in pacotes:
        comando += ["-p", nome]
    codigo, saida, estouro, segundos = _executar_capturando(comando, RAIZ, ambiente)
    repetir_base = " ".join(comando)
    return _resultado("documentação", codigo, saida, estouro, segundos, pasta_saida, "doc.log", repetir_base)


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
    analisador.add_argument("--base", default="origin/main", metavar="REF", help="ramo de comparação")
    analisador.add_argument("--listar", action="store_true", help="mostra os pacotes e sai, sem compilar")
    analisador.add_argument(
        "--vez", type=int, default=None, metavar="N", help="programas ao mesmo tempo (padrão: 4 ou menos)"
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
    escolhidos = _escolher_pacotes(argumentos, pacotes)
    if not escolhidos:
        print(NENHUM_AFETADO)
        return 0
    if argumentos.listar:
        print("\n".join(escolhidos))
        return 0
    print(f"Pacotes afetados ({len(escolhidos)} de {len(pacotes)}): {', '.join(escolhidos)}")

    vez = argumentos.vez or max(1, min(VEZ_MAXIMO_PADRAO, os.cpu_count() or 1))
    escolhidos_set = set(escolhidos)
    tem_lib = any(
        set(alvo.tipos) & set(TIPOS_DE_BIBLIOTECA)
        for pacote in pacotes
        if pacote.nome in escolhidos_set
        for alvo in pacote.alvos
    )
    ambiente = ambiente_de_build()
    print("Compilando...")
    inicio_compilacao = time.monotonic()
    try:
        compilacao = subprocess.run(
            comando_de_compilacao(escolhidos, tem_lib),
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
        codigo, saida, estouro, segundos = execucao
        tempos[programa.chave] = segundos
        resultado = _resultado(
            programa.chave,
            codigo,
            saida,
            estouro,
            segundos,
            pasta_saida,
            nome_do_log(programa.pacote, programa.alvo, programa.tipos),
            comando_para_repetir(programa.pacote, programa.alvo, programa.tipos),
        )
        resultados.append(resultado)
        print(linha_de_resultado(resultado))

    with concurrent.futures.ThreadPoolExecutor(max_workers=vez) as piscina:
        futuros = {piscina.submit(rodar_programa, p, ambiente): p for p in fila}
        for futuro in concurrent.futures.as_completed(futuros):
            registrar(futuros[futuro], futuro.result())
    for programa in sozinhos:
        registrar(programa, rodar_programa(programa, ambiente))

    com_lib = sorted(
        pacote.nome
        for pacote in pacotes
        if pacote.nome in escolhidos_set and any(set(a.tipos) & set(TIPOS_DE_BIBLIOTECA) for a in pacote.alvos)
    )
    if com_lib:
        resultado = rodar_documentacao(com_lib, pasta_saida, ambiente)
        resultados.append(resultado)
        print(linha_de_resultado(resultado))

    arquivo_tempos.write_text(json.dumps(tempos, indent=2, sort_keys=True) + "\n", encoding="utf-8")

    falhas = [r for r in resultados if not r.ok]
    for resultado in falhas:
        imprimir_falha(resultado)
    total = time.monotonic() - inicio
    print(
        linha_final(
            sum(r.passaram for r in resultados),
            sum(r.falharam for r in resultados),
            sum(r.ignorados for r in resultados),
            segundos_compilar,
            max(0.0, total - segundos_compilar),
        )
    )
    return 1 if falhas else 0


def principal(argv=None):
    preparar_saida(sys.stdout)
    analisador = montar_analisador()
    argumentos = analisador.parse_args(argv)
    if argumentos.tudo and argumentos.pacote:
        analisador.error("--tudo não se usa com -p")
    if argumentos.vez is not None and argumentos.vez < 1:
        analisador.error("--vez precisa ser 1 ou mais")
    inicio = time.monotonic()
    try:
        return _executar(argumentos, inicio)
    except ErroDeTestes as erro:
        print(f"erro: {erro}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(principal())
