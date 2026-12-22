"""Gera o LICENCAS-DE-TERCEIROS.txt: os avisos de licença das bibliotecas que vão dentro do programa.

Uso, na raiz do repositório:
  python scripts/licencas/gerar.py --saida <arquivo>

Roda o cargo-about 0.9.3 (configurado em about.toml, com o modelo about.hbs) para o programa
(crates/app) e para o instalador (crates/instalador), e junta o resultado com os textos fixos
(avisos-fixos.txt), as fontes e as licenças de third_party. Só biblioteca padrão do Python.

O comando do cargo vem da variável CARGO (por exemplo, "cargo +1.97") ou, se ela não existir, de
"cargo".
"""

import argparse
import concurrent.futures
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
TIMEOUT_SEGUNDOS = 300

# Cada lista de bibliotecas: o título na saída, o Cargo.toml de origem e o nome do arquivo temporário.
MANIFESTOS = (
    ("Bibliotecas do programa", RAIZ / "crates" / "app" / "Cargo.toml", "programa.txt"),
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

# Nomes que têm de aparecer no resultado final. Se algum faltar, a lista está incompleta.
NOMES_OBRIGATORIOS = (
    "acadrust",
    "ACadSharp",
    "ifc-lite-core",
    "ifc-lite-geometry",
    "cavalier_contours",
    "ufbx",
    "wgpu",
    "serde_json",
    "Slint",
    "OpenSKP",
    "SketchCraft",
    "SIL OPEN FONT LICENSE",
)

# Bibliotecas cujas versões o avisos-fixos.txt cita: a versão citada tem de existir no Cargo.lock.
BIBLIOTECAS_COM_VERSAO_CITADA = ("acadrust", "ifc-lite-core", "ifc-lite-geometry")
PADRAO_VERSAO_CITADA = re.compile(
    r"\b(" + "|".join(BIBLIOTECAS_COM_VERSAO_CITADA) + r")\s+(\d+\.\d+\.\d+)\b"
)

# Texto que o cargo-about põe quando o pacote não traz o nome dos autores do copyright.
COPYRIGHT_VAZIO = "Copyright (c) <year> <copyright holders>"
COPYRIGHT_COM_AUTORES = "Copyright (c) os autores listados acima"


class ErroDeLicencas(Exception):
    """Motivo claro para quem roda o script. Vira mensagem na saída de erro, sem traceback."""


def ler_texto(caminho):
    try:
        return Path(caminho).read_text(encoding="utf-8")
    except FileNotFoundError:
        raise ErroDeLicencas(f"falta o arquivo {caminho}")
    except (OSError, ValueError) as erro:
        raise ErroDeLicencas(f"não consegui ler {caminho}: {erro}")


def comando_cargo():
    """O comando do cargo, da variável CARGO ou "cargo"; aceita "cargo +1.97" (separado por espaços)."""
    return (os.environ.get("CARGO", "").strip() or "cargo").split()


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
        raise ErroDeLicencas(f"não encontrei o cargo ({comando[0]}). Instale o Rust 1.97 ou defina CARGO")
    except subprocess.TimeoutExpired:
        raise ErroDeLicencas("o 'cargo about --version' não respondeu em 60 s")
    if resultado.returncode != 0 or resultado.stdout.split()[:2] != ["cargo-about", VERSAO_CARGO_ABOUT]:
        raise ErroDeLicencas(
            f"é preciso o cargo-about {VERSAO_CARGO_ABOUT}. Instale com: "
            f"cargo install --locked cargo-about@{VERSAO_CARGO_ABOUT} --features cli"
        )


def versoes_citadas(avisos):
    """Pares (biblioteca, versão) que o texto dos avisos fixos cita."""
    citadas = {}
    for nome, versao in PADRAO_VERSAO_CITADA.findall(avisos):
        citadas.setdefault(nome, set()).add(versao)
    return citadas


def versoes_no_cargo_lock(texto_lock):
    """Versões de cada pacote do Cargo.lock, por nome."""
    try:
        dados = tomllib.loads(texto_lock)
    except tomllib.TOMLDecodeError as erro:
        raise ErroDeLicencas(f"o Cargo.lock não lê como TOML: {erro}")
    versoes = {}
    for pacote in dados.get("package", []):
        versoes.setdefault(pacote["name"], set()).add(pacote["version"])
    return versoes


def conferir_versoes(avisos, texto_lock):
    """Confere se as versões citadas nos avisos fixos são as do Cargo.lock."""
    citadas = versoes_citadas(avisos)
    no_lock = versoes_no_cargo_lock(texto_lock)
    for nome in BIBLIOTECAS_COM_VERSAO_CITADA:
        if nome not in citadas:
            raise ErroDeLicencas(f"o avisos-fixos.txt não cita a versão de {nome}")
    for nome, versoes in sorted(citadas.items()):
        for versao in sorted(versoes):
            if versao not in no_lock.get(nome, set()):
                encontradas = ", ".join(sorted(no_lock.get(nome, set()))) or "nenhuma"
                raise ErroDeLicencas(
                    f"o avisos-fixos.txt cita {nome} {versao}, mas o Cargo.lock tem {encontradas}"
                )


def conferir_nomes(texto):
    faltam = [nome for nome in NOMES_OBRIGATORIOS if nome not in texto]
    if faltam:
        raise ErroDeLicencas("o resultado não cita: " + ", ".join(faltam))


def trocar_copyright(texto):
    return texto.replace(COPYRIGHT_VAZIO, COPYRIGHT_COM_AUTORES)


def secao(titulo, corpo):
    linha = "=" * 80
    return f"{linha}\n{titulo}\n{linha}\n\n{corpo.strip()}"


def bloco(titulo, texto):
    return f"--- {titulo} ---\n\n{texto.strip()}"


def montar_texto(partes):
    """Junta as partes (cada uma já pronta), separadas por uma linha em branco."""
    return "\n\n".join(parte.strip() for parte in partes if parte.strip()) + "\n"


def gerar_bibliotecas(comando, manifesto, nome_temporario, pasta_tmp):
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
    try:
        resultado = subprocess.run(
            cmd,
            cwd=RAIZ,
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
    return trocar_copyright(ler_texto(saida))


def gerar_todas_as_bibliotecas(comando):
    """Roda o cargo-about para o programa e para o instalador ao mesmo tempo, numa pasta temporária."""
    with tempfile.TemporaryDirectory(prefix="licencas-") as pasta:
        pasta_tmp = Path(pasta)
        with concurrent.futures.ThreadPoolExecutor(max_workers=len(MANIFESTOS)) as pool:
            futuros = [
                (titulo, pool.submit(gerar_bibliotecas, comando, manifesto, nome, pasta_tmp))
                for titulo, manifesto, nome in MANIFESTOS
            ]
            return [(titulo, futuro.result()) for titulo, futuro in futuros]


def montar_arquivo():
    comando = comando_cargo()
    conferir_cargo_about(comando)
    avisos = ler_texto(AVISOS_FIXOS)
    conferir_versoes(avisos, ler_texto(CARGO_LOCK))

    fontes = []
    for caminho in sorted(FONTES[0].glob("OFL-*.txt")):
        fontes.append(bloco(f"Arquivo {caminho.name}", ler_texto(caminho)))
    fontes.append(bloco(f"Arquivo {FONTES[1].name}", ler_texto(FONTES[1])))

    textos = [bloco(titulo, ler_texto(caminho)) for titulo, caminho in TEXTOS_DE_TERCEIROS]

    bibliotecas = gerar_todas_as_bibliotecas(comando)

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

    texto = montar_texto(partes)
    conferir_nomes(texto)
    return texto


def principal(argv=None):
    analisador = argparse.ArgumentParser(description="Gera o arquivo de licenças de terceiros do programa.")
    analisador.add_argument(
        "--saida",
        required=True,
        type=Path,
        help="arquivo de texto a gravar (ex.: dist\\programa\\LICENCAS-DE-TERCEIROS.txt)",
    )
    argumentos = analisador.parse_args(argv)
    try:
        texto = montar_arquivo()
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
