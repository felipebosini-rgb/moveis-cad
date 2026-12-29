"""Gera o LICENCAS-DE-TERCEIROS.txt: os avisos de licença das bibliotecas que vão dentro do programa.

Uso, na raiz do repositório:
  python scripts/licencas/gerar.py --saida <arquivo> [--com-leitor-de-revit]

O --com-leitor-de-revit é só do instalador de teste: o programa compilado com a chave rvt.

Roda o cargo-about 0.9.3 (configurado em about.toml, com o modelo about.hbs) para o programa
(crates/app) e para o instalador (crates/instalador), e junta o resultado com os textos fixos
(avisos-fixos.txt), as fontes, as licenças de third_party e a biblioteca padrão do Rust. Só
biblioteca padrão do Python.

Os comandos vêm de variáveis de ambiente. CARGO (por exemplo, "cargo +1.100") e RUSTC (por exemplo,
"rustc +1.100") são separados por espaços; se o valor for um arquivo que existe, ele é usado inteiro.
Sem a variável, usa "cargo" e "rustc".
"""

import argparse
import concurrent.futures
import html.parser
import os
import re
import subprocess
import sys
import tempfile
import tomllib
from pathlib import Path

RAIZ = Path(__file__).resolve().parents[2]
PASTA_LICENCAS = Path(__file__).resolve().parent
AVISOS_FIXOS = PASTA_LICENCAS / "avisos-fixos.txt"
CONFIGURACAO = RAIZ / "about.toml"
MODELO = RAIZ / "about.hbs"
CARGO_LOCK = RAIZ / "Cargo.lock"

VERSAO_CARGO_ABOUT = "0.9.3"
TIMEOUT_SEGUNDOS = 600

# Cada lista de bibliotecas: o título na saída, o Cargo.toml de origem e o nome do arquivo temporário.
TITULO_PROGRAMA = "Bibliotecas do programa"
MANIFESTOS = (
    (TITULO_PROGRAMA, RAIZ / "crates" / "app" / "Cargo.toml", "programa.txt"),
    ("Bibliotecas do instalador", RAIZ / "crates" / "instalador" / "Cargo.toml", "instalador.txt"),
)

# Fontes (tipos de letra) com licença SIL OFL, que vão no programa.
FONTES = (
    RAIZ / "crates" / "app" / "fontes",
    RAIZ / "crates" / "cad2d" / "assets" / "LiberationSans-OFL.txt",
)

# Licenças MIT das partes de terceiros copiadas para o repositório.
TEXTOS_DE_TERCEIROS = (
    ("OpenSKP (leitura de .skp), licença MIT", RAIZ / "third_party" / "openskp" / "LICENSE"),
    (
        "SketchCraft (vista 2D do corte 3D), licença MIT",
        RAIZ / "third_party" / "sketchcraft-core" / "LICENSE",
    ),
)

# Só com o leitor de .rvt (--com-leitor-de-revit): a chave do crates/app, os textos da rvt e o nome dela na lista
# de bibliotecas do programa. A Apache-2.0 pede o NOTICE junto.
CHAVE_DO_REVIT = "rvt"
TEXTOS_DO_REVIT = (
    (
        "rvt (leitura de .rvt), licença Apache-2.0",
        RAIZ / "crates" / "leitor_rvt" / "licencas" / "LICENSE-rvt.txt",
    ),
    ("rvt (leitura de .rvt), NOTICE", RAIZ / "crates" / "leitor_rvt" / "licencas" / "NOTICE-rvt.txt"),
)

# Bibliotecas que o programa traz: cada uma tem de aparecer como item da lista "Bibliotecas do
# programa", gerada pelo cargo-about (não basta citar o nome em outro lugar do arquivo).
NOMES_NO_PROGRAMA = (
    "acadrust",
    "ifc-lite-core",
    "ifc-lite-geometry",
    "ufbx",
    "wgpu",
    "serde_json",
    "cavalier_contours",
    "manifold-rust",
    "clipper2-rust",
    "bin-packing",
)

# Textos fixos que têm de estar no arquivo inteiro.
NOMES_NO_ARQUIVO = (
    "ACadSharp",
    "Slint",
    "OpenSKP",
    "SketchCraft",
    "SIL OPEN FONT LICENSE",
    "Chromium",
    "Independent JPEG Group",
    "Microsoft",
    "W3C",
    "Anthony Dekker",
    "Tomek Czajka",
    "SunPro",
)

# Bibliotecas cujo texto de copyright o cargo-about traz genérico ("<copyright holders>"). Só elas
# podem sair assim; o aviso verdadeiro delas está no avisos-fixos.txt. Outra biblioteca nessa
# situação faz o script falhar.
COBERTAS_NOS_AVISOS_FIXOS = ("dpi", "i_key_sort", "libm", "taffy")
LINHA_DE_AVISO_FIXO = "Aviso de copyright destas bibliotecas: ver a seção Avisos fixos"
MARCAS_DE_COPYRIGHT_GENERICO = ("<copyright holders>", "<year>")

# Bibliotecas cujas versões o avisos-fixos.txt cita: a versão citada tem de existir no Cargo.lock
# (sem diferenciar maiúscula). Se a versão mudar, o script manda rever o aviso.
BIBLIOTECAS_COM_VERSAO_CITADA = (
    "acadrust",
    "ifc-lite-core",
    "ifc-lite-geometry",
    "slint",
    "taffy",
    "i_key_sort",
    "libm",
    "dpi",
    "glam",
    "image",
    "winit",
    "cursor-icon",
    "accesskit",
    "accesskit_consumer",
    "accesskit_atspi_common",
    "accesskit_windows",
    "accesskit_macos",
    "color_quant",
    "dashu-int",
    "manifold-rust",
)
PADRAO_VERSAO_CITADA = re.compile(
    r"\b(" + "|".join(re.escape(nome) for nome in BIBLIOTECAS_COM_VERSAO_CITADA) + r")\s+(\d+\.\d+\.\d+)\b",
    re.IGNORECASE,
)

# Texto que o cargo-about põe quando o pacote não traz o nome dos autores do copyright.
COPYRIGHT_VAZIO = "Copyright (c) <year> <copyright holders>"

# Biblioteca padrão do Rust: o aviso de copyright dela vem da própria toolchain.
ARQUIVO_COPYRIGHT_RUST = Path("share") / "doc" / "rust" / "COPYRIGHT-library.html"

TAGS_DE_BLOCO = ("p", "div", "li", "tr", "h1", "h2", "h3", "h4", "h5", "h6", "pre", "summary")


class ErroDeLicencas(Exception):
    """Motivo claro para quem roda o script. Vira mensagem na saída de erro, sem traceback."""


def ler_texto(caminho):
    try:
        return Path(caminho).read_text(encoding="utf-8")
    except FileNotFoundError:
        raise ErroDeLicencas(f"falta o arquivo {caminho}")
    except (OSError, ValueError) as erro:
        raise ErroDeLicencas(f"não consegui ler {caminho}: {erro}")


def comando_da_variavel(nome, padrao):
    """O comando da variável de ambiente, ou o padrão. Se o valor for um arquivo que existe, ele
    vai inteiro (pode ter espaços no caminho); senão, é separado por espaços (ex.: "cargo +1.100")."""
    valor = os.environ.get(nome, "").strip()
    if not valor:
        return [padrao]
    if os.path.isfile(valor):
        return [valor]
    return valor.split()


def comando_cargo():
    return comando_da_variavel("CARGO", "cargo")


def comando_rustc():
    """O comando do RUSTC. Sem ele, usa o +toolchain do CARGO: "cargo +1.100" vira "rustc +1.100"."""
    if os.environ.get("RUSTC", "").strip():
        return comando_da_variavel("RUSTC", "rustc")
    toolchains = [pedaco for pedaco in comando_cargo()[1:] if pedaco.startswith("+")]
    return ["rustc"] + toolchains[:1]


def ambiente_do_cargo():
    """O ambiente do cargo-about. O cargo lê RUSTC como caminho de um executável, então RUSTC com
    um comando e um +toolchain ("rustc +1.100") quebra o 'cargo metadata'. Esse valor sai do ambiente;
    o +1.100 já chega ao cargo filho pelo rustup (RUSTUP_TOOLCHAIN). Um RUSTC que é arquivo fica."""
    ambiente = dict(os.environ)
    valor = ambiente.get("RUSTC", "").strip()
    if valor and not os.path.isfile(valor):
        ambiente.pop("RUSTC")
    return ambiente


def conferir_cargo_about(comando):
    try:
        resultado = subprocess.run(
            comando + ["about", "--version"],
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
            timeout=60,
            check=False,
        )
    except FileNotFoundError:
        raise ErroDeLicencas(f"não encontrei o cargo ({comando[0]}). Instale o Rust 1.100 ou defina CARGO")
    except subprocess.TimeoutExpired:
        raise ErroDeLicencas("o 'cargo about --version' não respondeu em 60 s")
    if resultado.returncode != 0 or resultado.stdout.split()[:2] != ["cargo-about", VERSAO_CARGO_ABOUT]:
        raise ErroDeLicencas(
            f"é preciso o cargo-about {VERSAO_CARGO_ABOUT}. Instale com: "
            f"cargo install --locked cargo-about@{VERSAO_CARGO_ABOUT} --features cli"
        )


def versoes_citadas(avisos):
    """Pares (biblioteca, versão) que o texto dos avisos fixos cita, com o nome em minúsculas."""
    citadas = {}
    for nome, versao in PADRAO_VERSAO_CITADA.findall(avisos):
        citadas.setdefault(nome.lower(), set()).add(versao)
    return citadas


def versoes_no_cargo_lock(texto_lock):
    """Versões de cada pacote do Cargo.lock, por nome (em minúsculas)."""
    try:
        dados = tomllib.loads(texto_lock)
    except tomllib.TOMLDecodeError as erro:
        raise ErroDeLicencas(f"o Cargo.lock não lê como TOML: {erro}")
    versoes = {}
    for pacote in dados.get("package", []):
        versoes.setdefault(pacote["name"].lower(), set()).add(pacote["version"])
    return versoes


def conferir_versoes(avisos, texto_lock):
    """Confere se as versões citadas nos avisos fixos são as do Cargo.lock."""
    citadas = versoes_citadas(avisos)
    no_lock = versoes_no_cargo_lock(texto_lock)
    for nome in BIBLIOTECAS_COM_VERSAO_CITADA:
        if nome.lower() not in citadas:
            raise ErroDeLicencas(f"o avisos-fixos.txt não cita a versão de {nome}")
    for nome, versoes in sorted(citadas.items()):
        for versao in sorted(versoes):
            if versao not in no_lock.get(nome, set()):
                encontradas = ", ".join(sorted(no_lock.get(nome, set()))) or "nenhuma"
                raise ErroDeLicencas(
                    f"o avisos-fixos.txt cita {nome} {versao}, mas o Cargo.lock tem {encontradas}"
                )


def conferir_nomes_no_arquivo(texto):
    faltam = [nome for nome in NOMES_NO_ARQUIVO if nome not in texto]
    if faltam:
        raise ErroDeLicencas("o resultado não cita: " + ", ".join(faltam))


def conferir_bibliotecas_do_programa(texto_programa, com_revit=False):
    """Cada biblioteca obrigatória tem de ser um item da lista do cargo-about ("- nome versão"). A rvt está nela
    se, e só se, o programa leva o leitor de .rvt."""

    def na_lista(nome):
        return re.search(rf"(?m)^- {re.escape(nome)} \S", texto_programa) is not None

    if na_lista(CHAVE_DO_REVIT) and not com_revit:
        raise ErroDeLicencas(
            f"a lista '{TITULO_PROGRAMA}' traz a rvt sem --com-leitor-de-revit: ela não vai ao programa de venda"
        )
    esperados = NOMES_NO_PROGRAMA + ((CHAVE_DO_REVIT,) if com_revit else ())
    faltam = [nome for nome in esperados if not na_lista(nome)]
    if faltam:
        raise ErroDeLicencas(
            f"a lista '{TITULO_PROGRAMA}' do cargo-about não traz: " + ", ".join(faltam)
        )


def nomes_das_bibliotecas(bloco):
    """Os pares (nome, versão) da lista 'Bibliotecas que usam esta licença' de um bloco do cargo-about."""
    inicio = bloco.find("Bibliotecas que usam esta licença:")
    fim = bloco.find("Texto da licença:")
    if inicio < 0 or fim < 0:
        return []
    return re.findall(r"(?m)^- (\S+) (\S+)\s*$", bloco[inicio:fim])


def conferir_copyright_generico(texto, titulo, versoes_citadas_nos_avisos):
    """Cada bloco de biblioteca coberta tem de trazer 'Copyright' (aviso esvaziado falha). Blocos com
    o copyright genérico do cargo-about só podem ser de bibliotecas cobertas pelo avisos-fixos.txt, e
    na versão que o avisos-fixos.txt cita (uma segunda versão, como libm 0.3.0, falha). Nesses, põe a
    linha que aponta para a seção Avisos fixos."""
    blocos = re.split(r"(?m)^(?=Licença: )", texto)
    saida = []
    for bloco in blocos:
        pares = nomes_das_bibliotecas(bloco)
        cobertas = sorted({nome for nome, _ in pares if nome in COBERTAS_NOS_AVISOS_FIXOS})
        if cobertas and "Copyright" not in bloco:
            raise ErroDeLicencas(
                f"em '{titulo}', o bloco de {', '.join(cobertas)} não traz 'Copyright': "
                "o aviso de copyright saiu vazio"
            )
        if not any(marca in bloco for marca in MARCAS_DE_COPYRIGHT_GENERICO):
            saida.append(bloco)
            continue
        fora = sorted({nome for nome, _ in pares if nome not in COBERTAS_NOS_AVISOS_FIXOS})
        if not pares or fora:
            quem = ", ".join(fora) if fora else "uma biblioteca sem lista de nomes"
            raise ErroDeLicencas(
                f"em '{titulo}', {quem} traz o copyright genérico do cargo-about e não tem aviso "
                "fixo no avisos-fixos.txt (inclua o aviso real dela e a acrescente em "
                "COBERTAS_NOS_AVISOS_FIXOS)"
            )
        sem_aviso = [f"{nome} {versao}" for nome, versao in pares
                     if versao not in versoes_citadas_nos_avisos.get(nome, set())]
        if sem_aviso:
            raise ErroDeLicencas(
                f"em '{titulo}', o copyright genérico do cargo-about está em {', '.join(sem_aviso)}, "
                "mas o avisos-fixos.txt não tem o aviso dessa versão (cite a versão e o aviso real dela)"
            )
        saida.append(
            re.sub(
                r"(?m)^Texto da licença:\n",
                lambda casamento: casamento.group(0) + "\n" + LINHA_DE_AVISO_FIXO + "\n",
                bloco,
                count=1,
            )
        )
    return "".join(saida)


class _TextoDeHtml(html.parser.HTMLParser):
    """Texto simples de um HTML: o conteúdo de <pre> fica como está; o resto tem espaços reduzidos."""

    def __init__(self):
        super().__init__(convert_charrefs=True)
        self.partes = []
        self.ignorando = 0
        self.em_pre = 0

    def handle_starttag(self, tag, attrs):
        if tag in ("script", "style", "title"):
            self.ignorando += 1
        elif tag == "pre":
            self.em_pre += 1
        if tag in TAGS_DE_BLOCO or tag == "br":
            self.partes.append("\n")

    def handle_endtag(self, tag):
        if tag in ("script", "style", "title") and self.ignorando:
            self.ignorando -= 1
        elif tag == "pre" and self.em_pre:
            self.em_pre -= 1
        if tag in TAGS_DE_BLOCO:
            self.partes.append("\n")

    def handle_data(self, dado):
        if self.ignorando:
            return
        if self.em_pre:
            self.partes.append(dado)
            return
        texto = re.sub(r"\s+", " ", dado)
        if not self.partes or self.partes[-1].endswith(("\n", " ")):
            texto = texto.lstrip()
        self.partes.append(texto)


def html_para_texto(html_texto):
    analisador = _TextoDeHtml()
    analisador.feed(html_texto)
    analisador.close()
    linhas = []
    vazia_anterior = True
    for linha in "".join(analisador.partes).split("\n"):
        linha = linha.rstrip()
        if not linha.strip():
            if not vazia_anterior:
                linhas.append("")
            vazia_anterior = True
            continue
        linhas.append(linha)
        vazia_anterior = False
    return "\n".join(linhas).strip()


def texto_da_biblioteca_padrao(comando):
    """O COPYRIGHT-library.html da toolchain do rustc, em texto simples."""
    try:
        resultado = subprocess.run(
            comando + ["--print", "sysroot"],
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
            timeout=60,
            check=False,
        )
    except FileNotFoundError:
        raise ErroDeLicencas(f"não encontrei o rustc ({comando[0]}). Defina RUSTC ou instale o Rust 1.100")
    except subprocess.TimeoutExpired:
        raise ErroDeLicencas("o 'rustc --print sysroot' não respondeu em 60 s")
    sysroot = resultado.stdout.strip()
    if resultado.returncode != 0 or not sysroot:
        raise ErroDeLicencas(f"o 'rustc --print sysroot' falhou (código {resultado.returncode})")
    caminho = Path(sysroot) / ARQUIVO_COPYRIGHT_RUST
    if not caminho.is_file():
        raise ErroDeLicencas(
            f"não achei {caminho}; a toolchain do rustc precisa trazer esse arquivo "
            "(ele vem no componente rustc)"
        )
    return html_para_texto(ler_texto(caminho))


def secao(titulo, corpo):
    linha = "=" * 80
    return f"{linha}\n{titulo}\n{linha}\n\n{corpo.strip()}"


def bloco(titulo, texto):
    return f"--- {titulo} ---\n\n{texto.strip()}"


def montar_texto(partes):
    """Junta as partes (cada uma já pronta), separadas por uma linha em branco."""
    return "\n\n".join(parte.strip() for parte in partes if parte.strip()) + "\n"


def gerar_bibliotecas(comando, manifesto, nome_temporario, pasta_tmp, chaves=()):
    saida = pasta_tmp / nome_temporario
    cmd = comando + [
        "about",
        "generate",
        "--locked",
        "--fail",
        "-m",
        str(manifesto),
        "-c",
        str(CONFIGURACAO),
        str(MODELO),
        "-o",
        str(saida),
    ]
    for chave in chaves:
        cmd += ["--features", chave]
    try:
        resultado = subprocess.run(
            cmd,
            cwd=RAIZ,
            env=ambiente_do_cargo(),
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
            timeout=TIMEOUT_SEGUNDOS,
            check=False,
        )
    except subprocess.TimeoutExpired:
        raise ErroDeLicencas(f"o cargo about de {manifesto.relative_to(RAIZ)} passou de {TIMEOUT_SEGUNDOS // 60} min")
    except OSError as erro:
        raise ErroDeLicencas(f"não consegui rodar o cargo about: {erro}")
    if resultado.returncode != 0:
        fim = "\n".join((resultado.stderr or resultado.stdout).strip().splitlines()[-15:])
        raise ErroDeLicencas(
            f"o cargo about falhou em {manifesto.relative_to(RAIZ)} (código {resultado.returncode}):\n{fim}"
        )
    return ler_texto(saida)


def gerar_todas_as_bibliotecas(comando, com_revit=False):
    """Roda o cargo-about para o programa e para o instalador ao mesmo tempo, numa pasta temporária."""
    with tempfile.TemporaryDirectory(prefix="licencas-") as pasta:
        pasta_tmp = Path(pasta)
        with concurrent.futures.ThreadPoolExecutor(max_workers=len(MANIFESTOS)) as pool:
            futuros = [
                (
                    titulo,
                    pool.submit(
                        gerar_bibliotecas,
                        comando,
                        manifesto,
                        nome,
                        pasta_tmp,
                        (CHAVE_DO_REVIT,) if com_revit and titulo == TITULO_PROGRAMA else (),
                    ),
                )
                for titulo, manifesto, nome in MANIFESTOS
            ]
            return [(titulo, futuro.result()) for titulo, futuro in futuros]


def montar_arquivo(com_revit=False):
    comando = comando_cargo()
    conferir_cargo_about(comando)
    avisos = ler_texto(AVISOS_FIXOS)
    conferir_versoes(avisos, ler_texto(CARGO_LOCK))

    fontes = []
    for caminho in sorted(FONTES[0].glob("OFL-*.txt")):
        fontes.append(bloco(f"Arquivo {caminho.name}", ler_texto(caminho)))
    fontes.append(bloco(f"Arquivo {FONTES[1].name}", ler_texto(FONTES[1])))

    textos = [bloco(titulo, ler_texto(caminho)) for titulo, caminho in TEXTOS_DE_TERCEIROS]
    if com_revit:
        textos += [bloco(titulo, ler_texto(caminho)) for titulo, caminho in TEXTOS_DO_REVIT]

    bibliotecas = gerar_todas_as_bibliotecas(comando, com_revit)
    for titulo, texto in bibliotecas:
        if titulo == TITULO_PROGRAMA:
            conferir_bibliotecas_do_programa(texto, com_revit)
    citadas = versoes_citadas(avisos)
    bibliotecas = [
        (titulo, conferir_copyright_generico(texto, titulo, citadas)) for titulo, texto in bibliotecas
    ]

    rust = texto_da_biblioteca_padrao(comando_rustc())

    cabecalho = (
        "AXIORDOS ARQ: LICENÇAS DE TERCEIROS\n\n"
        "Este arquivo acompanha o programa. Traz o nome, a versão, o endereço e o texto da licença de\n"
        "cada biblioteca e fonte de terceiros que vai dentro dele, como as licenças delas exigem.\n"
        "Gerado por scripts/licencas/gerar.py a partir do Cargo.lock."
    )
    partes = [
        cabecalho,
        avisos,
        secao("FONTES (TIPOS DE LETRA)", "\n\n".join(fontes)),
        secao("TEXTOS DE LICENÇA DE TERCEIROS", "\n\n".join(textos)),
    ]
    for titulo, texto in bibliotecas:
        partes.append(secao(titulo.upper(), texto))
    partes.append(secao("BIBLIOTECA PADRÃO DO RUST", rust))

    texto = montar_texto(partes)
    conferir_nomes_no_arquivo(texto)
    return texto


def principal(argv=None):
    analisador = argparse.ArgumentParser(description="Gera o arquivo de licenças de terceiros do programa.")
    analisador.add_argument(
        "--saida",
        required=True,
        type=Path,
        help="arquivo de texto a gravar (ex.: dist\\programa\\LICENCAS-DE-TERCEIROS.txt)",
    )
    analisador.add_argument(
        "--com-leitor-de-revit",
        action="store_true",
        help="o programa foi compilado com a chave rvt (só o instalador de teste)",
    )
    argumentos = analisador.parse_args(argv)
    try:
        texto = montar_arquivo(argumentos.com_leitor_de_revit)
        argumentos.saida.parent.mkdir(parents=True, exist_ok=True)
        argumentos.saida.write_text(texto, encoding="utf-8")
    except ErroDeLicencas as erro:
        print(f"erro: {erro}", file=sys.stderr)
        return 1
    except OSError as erro:
        print(f"erro: não consegui gravar {argumentos.saida}: {erro}", file=sys.stderr)
        return 1
    print(f"Gerado {argumentos.saida} ({argumentos.saida.stat().st_size} bytes)")
    return 0


if __name__ == "__main__":
    sys.exit(principal())
