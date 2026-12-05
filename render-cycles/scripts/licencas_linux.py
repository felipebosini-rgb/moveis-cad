#!/usr/bin/env python3
"""Relatório de licenças do axiordos-render no Linux (Debian/Ubuntu).

Uso: licencas_linux.py <binario> <pasta-do-cycles> [--propria NOME=LICENCA ...] [--saida relatorio.md]

1. Lista as bibliotecas dinâmicas que o binário carrega (`ldd`) e, para cada uma que vem de um
   pacote do sistema, as licenças declaradas no arquivo `copyright` do pacote (`dpkg -S`).
2. Varre os identificadores SPDX do código do Cycles (src/ e third_party/), que vai estático
   dentro do binário.
3. Bibliotecas que não vêm de pacote (compiladas por nós, como a OpenImageIO) entram por
   `--propria`, com a licença conferida à mão no código-fonte.

Sai com código 1 se achar licença GPL ou AGPL (LGPL não conta: biblioteca dinâmica sob LGPL é
permitida, com as obrigações listadas no relatório) ou uma biblioteca sem licença conhecida.
"""
import os
import re
import subprocess
import sys

# Núcleo do sistema, sempre presente em qualquer Linux (GPL/LGPL com exceção de runtime).
SISTEMA = re.compile(r"^(linux-vdso|ld-linux|libc|libm|libdl|librt|libpthread|libgcc_s|libstdc\+\+|libresolv)\b")


def estrofes(texto):
    """Divide um arquivo copyright (formato Debian) em (arquivos, licença) por estrofe."""
    for bloco in re.split(r"\n\s*\n", texto):
        arq = re.search(r"^Files:\s*(.+?)(?=^\S|\Z)", bloco, re.M | re.S)
        lic = re.search(r"^License:\s*([^\n]+)", bloco, re.M)
        if lic:
            yield (arq.group(1).split() if arq else []), lic.group(1).strip()


# Estrofes de GPL que só cobrem empacotamento, testes, documentação ou scripts de build, que não
# vão dentro da biblioteca. Qualquer outra estrofe de GPL é "real" e precisa de revisão humana.
INOFENSIVO = re.compile(r"^(debian|doc|docs|test|tests|testing|examples?|m4|cmake|build-aux|config|contrib|programs?|man|tools?|scripts?|\.github|python|bazel|autoconf)(/|$)|(^|/)(configure|config\.(guess|sub)|ltmain\.sh|install-sh|depcomp|missing|compile|Makefile.*|.*\.m4|libtool\.m4|.*\.(txt|md|1|3|html))$")


def licencas_do_pacote(pacote):
    """Devolve (todas as licenças, estrofes de GPL reais, caminho do copyright)."""
    caminho = f"/usr/share/doc/{pacote}/copyright"
    if not os.path.exists(caminho):
        return None, [], caminho
    texto = open(caminho, encoding="utf-8", errors="replace").read()
    ids, reais = set(), []
    for arquivos, lic in estrofes(texto):
        for t in re.split(r"[\s,]+", lic):
            if t and t.lower() not in ("and", "or"):
                ids.add(t)
        # Estrofe sem `Files:` só define o texto de uma licença; quem manda é a estrofe com `Files:`.
        if eh_gpl(lic) and not ("or" in lic.lower() and re.search(r"bsd|mit|expat|zlib|apache|public|pd\b", lic, re.I)):
            if arquivos and not all(INOFENSIVO.search(a) for a in arquivos):
                reais.append((arquivos[:6], lic))
    return sorted(ids), reais, caminho


def eh_gpl(identificador):
    u = identificador.upper()
    return "GPL" in u and "LGPL" not in u


def main():
    args = sys.argv[1:]
    saida = None
    proprias = {}
    posicionais = []
    i = 0
    while i < len(args):
        if args[i] == "--saida":
            saida = args[i + 1]
            i += 2
        elif args[i] == "--propria":
            nome, lic = args[i + 1].split("=", 1)
            proprias[nome] = lic
            i += 2
        else:
            posicionais.append(args[i])
            i += 1
    if len(posicionais) != 2:
        raise SystemExit(__doc__)
    binario, cycles = posicionais

    linhas = ["# Licenças do axiordos-render (Linux)\n"]
    problemas = []

    linhas.append("## Bibliotecas dinâmicas (ldd)\n")
    linhas.append("| Biblioteca | Pacote | Licenças declaradas |\n|---|---|---|")
    saida_ldd = subprocess.run(["ldd", binario], capture_output=True, text=True, check=True).stdout
    for linha in sorted(saida_ldd.splitlines()):
        partes = linha.split()
        if not partes:
            continue
        nome = partes[0]
        caminho = partes[2] if len(partes) >= 3 and partes[1] == "=>" else nome
        if SISTEMA.match(os.path.basename(nome)):
            continue
        base = re.sub(r"\.so.*", "", nome)
        achou = next((v for k, v in proprias.items() if base.startswith(k) or nome.startswith(k)), None)
        if achou:
            linhas.append(f"| {nome} | (compilada por nós) | {achou} |")
            if eh_gpl(achou):
                problemas.append(f"{nome}: {achou}")
            continue
        pac = subprocess.run(["dpkg", "-S", os.path.realpath(caminho)], capture_output=True, text=True)
        if pac.returncode != 0:
            linhas.append(f"| {nome} | ? | **desconhecida** |")
            problemas.append(f"{nome}: sem pacote e sem --propria")
            continue
        pacote = pac.stdout.split(":")[0]
        ids, reais, doc = licencas_do_pacote(pacote)
        if ids is None:
            linhas.append(f"| {nome} | {pacote} | **sem arquivo copyright** |")
            problemas.append(f"{nome}: pacote {pacote} sem copyright")
            continue
        marca = ""
        if any(eh_gpl(x) for x in ids) and not reais:
            marca = " (GPL só em empacotamento, testes, docs ou build, fora da biblioteca)"
        for arquivos, lic in reais:
            marca += f" **(GPL em {' '.join(arquivos) or '*'}: {lic})**"
            problemas.append(f"{nome} ({pacote}): {lic} em {' '.join(arquivos) or '*'}")
        linhas.append(f"| {nome} | {pacote} | {', '.join(ids)}{marca} |")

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
        marca = "  **GPL!**" if eh_gpl(lic) else ""
        linhas.append(f"- {lic}: {n} arquivos{marca}")
        if eh_gpl(lic):
            problemas.append(f"Cycles: {lic} ({n} arquivos)")

    linhas.append("\n## Resultado\n")
    if problemas:
        linhas.append("**Pendências para revisão humana:**\n")
        linhas += [f"- {p}" for p in problemas]
    else:
        linhas.append("Nenhuma licença GPL/AGPL e nenhuma biblioteca sem licença conhecida.")
    texto = "\n".join(linhas) + "\n"
    print(texto)
    if saida:
        open(saida, "w", encoding="utf-8").write(texto)
    sys.exit(1 if problemas else 0)


if __name__ == "__main__":
    main()
