#!/usr/bin/env python3
"""Relatório de licenças do axiordos-render no Linux (Debian/Ubuntu).

Uso: licencas_linux.py <binario> <pasta-do-cycles> --dir-proprio DIR [--dir-proprio DIR ...] [--pacote PASTA]
       (com --pacote, cada .so de PASTA/lib tem de ser o do ldd do binário ou o OIDN desta versão)
                       [--propria NOME=LICENCA ...] [--revisado BIBLIOTECA=MOTIVO ...] [--saida relatorio.md]

1. Lista as bibliotecas dinâmicas que o binário carrega (`ldd`) e, para cada uma que vem de um
   pacote do sistema, confere o arquivo `copyright` do pacote (`dpkg -S`).
2. Varre os identificadores SPDX do código do Cycles (src/ e third_party/), que vai estático
   dentro do binário.
3. Bibliotecas compiladas por nós entram por `--propria`, com a licença conferida à mão no código-fonte,
   e SÓ valem se o arquivo da biblioteca estiver dentro de um `--dir-proprio` (assim, uma biblioteca do
   sistema com o mesmo nome nunca é rotulada como "nossa").

É uma TRIAGEM, não parecer jurídico. Regras (de propósito, mais para o lado de acusar do que de calar):
- Arquivo `copyright` sem estrofes de licença reconhecíveis, ou que não existe: pendência.
- Menção a GPL/AGPL (sem contar LGPL), em qualquer estrofe, no nome da licença OU no texto: pendência,
  salvo se a estrofe só cobrir empacotamento, testes, docs, exemplos ou build (caminhos conhecidos), ou
  se a licença for dupla ("X or GPL") com uma permissiva (BSD, MIT, Zlib, Apache...).
- Arquivo `copyright` fora do formato Debian (sem `Files:`): qualquer menção a GPL é pendência.
- Uma pendência só some com `--revisado BIBLIOTECA=MOTIVO`, que entra no relatório com o motivo.

Sai com código 1 se sobrar pendência.
"""
import os
import re
import subprocess
import sys

# Núcleo do sistema (GPL/LGPL com exceção de runtime), por nome exato do arquivo.
SISTEMA = re.compile(
    r"^(linux-vdso\.so|ld-linux[-\w.]*\.so|libc\.so|libm\.so|libdl\.so|librt\.so|libpthread\.so|"
    r"libgcc_s\.so|libstdc\+\+\.so|libresolv\.so)"
)

# OpenImageDenoise 2.3.3 (Apache-2.0): baixado do site oficial e conferido pelo sha256 em construir_linux.sh.
# Só estes três nomes, nesta versão, passam por ele; outra versão ou outro nome segue a regra geral (pendência).
OIDN_VERSAO = "2.3.3"
OIDN_LICENCA = "Apache-2.0"
OIDN_ARQUIVOS = {
    "libOpenImageDenoise.so.2",
    "libOpenImageDenoise_core.so.2.3.3",
    "libOpenImageDenoise_device_cpu.so.2.3.3",
}


def licenca_oidn(nome):
    """Licença declarada do OIDN, pelo nome exato do arquivo, ou None se não for o OIDN desta versão."""
    if os.path.basename(nome) in OIDN_ARQUIVOS:
        return f"{OIDN_LICENCA} (OpenImageDenoise {OIDN_VERSAO})"
    return None


def conferir_pacote(pasta_lib, auditados):
    """Cada .so da pasta do pacote tem de ter sido auditado pelo ldd do binário ou ser o OIDN desta versão.
    O dispositivo de CPU do OIDN é carregado em tempo de execução, e o ldd não o vê. Devolve os nomes que sobram."""
    return [
        nome
        for nome in sorted(os.listdir(pasta_lib))
        if ".so" in nome and nome not in auditados and licenca_oidn(nome) is None
    ]


OIDN_OBRIGATORIOS = (
    "libOpenImageDenoise.so.2",
    "libOpenImageDenoise_core.so.2.3.3",
    "libOpenImageDenoise_device_cpu.so.2.3.3",
)


def faltando_oidn(pasta_pacote):
    """O que falta do OIDN no pacote: as três bibliotecas de CPU em lib/ e a licença em licencas/oidn/LICENSE.txt."""
    falta = [f for f in OIDN_OBRIGATORIOS if not os.path.isfile(os.path.join(pasta_pacote, "lib", f))]
    if not os.path.isfile(os.path.join(pasta_pacote, "licencas", "oidn", "LICENSE.txt")):
        falta.append("licencas/oidn/LICENSE.txt")
    return falta


PERMISSIVAS = re.compile(
    r"^(bsd|mit|expat|zlib|apache|isc|x11|bsl|boost|pd|public|unlicense|libpng|openexr|hylafax)", re.I
)

# Estrofes de GPL que só cobrem empacotamento, testes, docs, exemplos ou scripts de build.
INOFENSIVO = re.compile(
    r"^(debian|doc|docs|test|tests|testing|examples?|m4|cmake|build-aux|contrib|man|\.github|bazel|autoconf)(/|$)"
    r"|(^|/)(configure|config\.(guess|sub)|ltmain\.sh|install-sh|depcomp|missing|compile|Makefile.*|"
    r".*\.m4|.*\.(txt|md|1|3|html))$"
)

RE_GPL = re.compile(r"(?<![A-Za-z])A?GPL(?![A-Za-z])|General Public Licen[sc]e", re.I)
RE_LGPL = re.compile(r"Lesser General Public Licen[sc]e|Library General Public Licen[sc]e|(?<![A-Za-z])LGPL", re.I)


def menciona_gpl(texto):
    """GPL/AGPL no texto, sem contar as menções a LGPL."""
    return bool(RE_GPL.search(RE_LGPL.sub(" ", texto)))


def estrofes(texto):
    """Estrofes de um arquivo copyright: (lista de Files, linha License, texto da estrofe)."""
    for bloco in re.split(r"\n\s*\n", texto):
        arq = re.search(r"^Files:\s*(.+?)(?=^\S|\Z)", bloco, re.M | re.S)
        lic = re.search(r"^License:\s*([^\n]*)", bloco, re.M)
        yield (arq.group(1).split() if arq else None), (lic.group(1).strip() if lic else ""), bloco


def licenca_dupla_permissiva(linha):
    partes = [p.strip() for p in re.split(r"\s+or\s+|,\s*", linha, flags=re.I) if p.strip()]
    return len(partes) > 1 and " or " in f" {linha.lower()} " and any(PERMISSIVAS.match(p) for p in partes)


def analisar_pacote(pacote):
    """Devolve (licenças vistas, pendências, caminho do copyright). Pendências = lista de textos."""
    caminho = f"/usr/share/doc/{pacote}/copyright"
    if not os.path.exists(caminho):
        return None, ["sem arquivo copyright"], caminho
    texto = open(caminho, encoding="utf-8", errors="replace").read()
    ids, pendencias, tem_files = set(), [], False
    for arquivos, linha, bloco in estrofes(texto):
        if linha:
            ids.update(t for t in re.split(r"[\s,]+", linha) if t and t.lower() not in ("and", "or", "with"))
        if arquivos is None:
            continue  # estrofe sem Files: só define o texto de uma licença
        tem_files = True
        if not menciona_gpl(bloco):
            continue
        if licenca_dupla_permissiva(linha):
            continue
        if arquivos and all(INOFENSIVO.search(a) for a in arquivos):
            continue
        pendencias.append(f"GPL em {' '.join(arquivos[:6]) or '*'} ({linha or 'sem linha License'})")
    if not tem_files:
        if not ids:
            pendencias.append("copyright sem estrofes de licença reconhecíveis (revisar à mão)")
        elif menciona_gpl(texto):
            pendencias.append("copyright fora do formato Debian que menciona GPL (revisar à mão)")
    return sorted(ids), pendencias, caminho


def main():
    args = sys.argv[1:]
    saida, proprias, dirs, revisados, posicionais = None, {}, [], {}, []
    pasta_pacote = None
    i = 0
    while i < len(args):
        a = args[i]
        if a == "--saida":
            saida = args[i + 1]
            i += 2
        elif a == "--propria":
            nome, lic = args[i + 1].split("=", 1)
            proprias[nome] = lic
            i += 2
        elif a == "--dir-proprio":
            dirs.append(os.path.realpath(args[i + 1]))
            i += 2
        elif a == "--pacote":
            pasta_pacote = args[i + 1]
            i += 2
        elif a == "--revisado":
            nome, motivo = args[i + 1].split("=", 1)
            revisados[nome] = motivo
            i += 2
        else:
            posicionais.append(a)
            i += 1
    if len(posicionais) != 2:
        raise SystemExit(__doc__)
    binario, cycles = posicionais

    linhas = ["# Licenças do axiordos-render (Linux)\n"]
    problemas = []
    waivers = []

    def pendencia(nome, texto):
        base = next((k for k in revisados if nome.startswith(k)), None)
        if base:
            waivers.append(f"{nome}: {texto}. Revisado por humano: {revisados[base]}")
        else:
            problemas.append(f"{nome}: {texto}")

    linhas.append("## Bibliotecas dinâmicas (ldd)\n")
    linhas.append("| Biblioteca | Origem | Licenças declaradas |\n|---|---|---|")
    saida_ldd = subprocess.run(["ldd", binario], capture_output=True, text=True, check=True).stdout
    auditados = set()
    for linha in sorted(saida_ldd.splitlines()):
        partes = linha.split()
        if not partes:
            continue
        nome = partes[0]
        auditados.add(nome)
        caminho = partes[2] if len(partes) >= 3 and partes[1] == "=>" else nome
        if SISTEMA.match(os.path.basename(nome)):
            continue
        oidn = licenca_oidn(nome)
        if oidn:
            linhas.append(f"| {nome} | OpenImageDenoise oficial, sha256 conferido | {oidn} |")
            continue
        real = os.path.realpath(caminho)
        nossa = any(real == d or real.startswith(d + os.sep) for d in dirs)
        if nossa:
            lic = next((v for k, v in proprias.items() if os.path.basename(nome).startswith(k)), None)
            if lic is None:
                linhas.append(f"| {nome} | compilada por nós | **sem --propria** |")
                pendencia(nome, "biblioteca nossa sem licença declarada em --propria")
            else:
                linhas.append(f"| {nome} | compilada por nós | {lic} |")
                if menciona_gpl(lic):
                    pendencia(nome, f"licença declarada: {lic}")
            continue
        pac = subprocess.run(["dpkg", "-S", real], capture_output=True, text=True)
        if pac.returncode != 0:
            linhas.append(f"| {nome} | ? | **sem pacote** |")
            pendencia(nome, "fora de qualquer pacote e fora de --dir-proprio")
            continue
        pacote = pac.stdout.split(":")[0]
        ids, pends, _ = analisar_pacote(pacote)
        marca = ""
        if not pends and ids and any(menciona_gpl(x) for x in ids):
            marca = " (GPL só em empacotamento, testes, docs, build ou licença dupla com permissiva)"
        for p in pends:
            marca += f" **({p})**"
            pendencia(nome, f"{pacote}: {p}")
        linhas.append(f"| {nome} | pacote {pacote} | {', '.join(ids or [])}{marca} |")

    if pasta_pacote:
        for nome in faltando_oidn(pasta_pacote):
            pendencia(nome, "pacote sem o OIDN desta versão ou sem a licença dele")
        linhas.append("\n## Bibliotecas do pacote (lib/)\n")
        for nome in conferir_pacote(os.path.join(pasta_pacote, "lib"), auditados):
            pendencia(nome, "no pacote e fora da auditoria (biblioteca desconhecida)")
    linhas.append("\n## Código do Cycles (SPDX em src/ e third_party/)\n")
    contagem = {}
    for raiz in ("src", "third_party"):
        for dirpath, _, arquivos in os.walk(os.path.join(cycles, raiz)):
            for a in arquivos:
                if not a.endswith((".h", ".cpp", ".c", ".cu", ".hh", ".txt", ".cmake", ".py", ".glsl", ".metal")):
                    continue
                try:
                    topo = open(os.path.join(dirpath, a), encoding="utf-8", errors="replace").read(2000)
                except OSError:
                    continue
                for m in re.finditer(r"SPDX-License-Identifier:\s*([^\n*]+)", topo):
                    contagem[m.group(1).strip()] = contagem.get(m.group(1).strip(), 0) + 1
    for lic, n in sorted(contagem.items(), key=lambda t: -t[1]):
        marca = "  **GPL!**" if menciona_gpl(lic) else ""
        linhas.append(f"- {lic}: {n} arquivos{marca}")
        if menciona_gpl(lic):
            pendencia("Cycles", f"{lic} ({n} arquivos)")
    linhas.append(
        "\nAtenção: a varredura SPDX só vê arquivos com cabeçalho SPDX. Entram estáticos no binário sem "
        "cabeçalho: do `third_party/sky` só o `sky_model` (Hosek-Wilkie, BSD-3; o resto do sky não entra), "
        "o nlohmann/json (MIT) e `render-cycles/sem-gpl` (as operações atômicas, escritas por nós, no lugar do "
        "`third_party/atomic`). Os avisos do sky_model e do nlohmann precisam ir no instalador."
    )

    linhas.append("\n## Resultado\n")
    if waivers:
        linhas.append("**Pendências revisadas por um humano (ver motivo):**\n")
        linhas += [f"- {w}" for w in waivers]
        linhas.append("")
    if problemas:
        linhas.append("**Pendências para revisão humana:**\n")
        linhas += [f"- {p}" for p in problemas]
    else:
        linhas.append("Nenhuma pendência de GPL/AGPL e nenhuma biblioteca sem licença conhecida (triagem automática).")
    texto = "\n".join(linhas) + "\n"
    print(texto)
    if saida:
        open(saida, "w", encoding="utf-8").write(texto)
    sys.exit(1 if problemas else 0)


if __name__ == "__main__":
    main()
