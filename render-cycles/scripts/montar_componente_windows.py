#!/usr/bin/env python3
"""Monta o componente do motor da foto final (Cycles) para o Windows, no formato que o instalador espera.

Uso:
  montar_componente_windows.py --bin <pasta do exe e das DLLs> --vcpkg <vcpkg_installed/x64-windows-release>
      --cycles <fonte do Cycles> --oidn <pasta oidn> --runtime <pasta Microsoft.VC143.CRT>
      --build <pasta do ninja> --saida <pasta nova>

Saída (pasta nova, que não pode existir com conteúdo): axiordos-render.exe, as DLLs de que ele depende e
licencas/LICENCAS-DA-FOTO-FINAL.txt. Nada é gravado se alguma conferência falhar.

Regra das DLLs: parte do axiordos-render.exe e do OpenImageDenoise_device_cpu.dll (carregada por nome, não
aparece nas importações). Lê a tabela de importação e a atrasada de cada PE, direta e indiretamente, e copia
só o que achar em --bin. O runtime do Visual C++ sai de --runtime, nunca de System32. DLL do próprio Windows
(api-ms-win-*, ext-ms-* e DO_WINDOWS) não é copiada. Qualquer outra DLL sem origem é erro, com todos os nomes
de uma vez. Só biblioteca padrão: rode com python3 -I.
"""

import argparse
import fnmatch
import importlib.util
import os
import re
import shutil
import struct
import sys

PASTA_DESTE_SCRIPT = os.path.dirname(os.path.abspath(__file__))
RENDER_CYCLES = os.path.dirname(PASTA_DESTE_SCRIPT)
PASTA_PATCHES = os.path.join(RENDER_CYCLES, "patches")

EXE = "axiordos-render.exe"
DEVICE_CPU = "OpenImageDenoise_device_cpu.dll"
PASTA_LICENCAS = "licencas"
ARQUIVO_LICENCAS = "LICENCAS-DA-FOTO-FINAL.txt"
VERSAO_CYCLES = "4.5.0"
SPDX_APACHE = "SPDX-License-Identifier: Apache-2.0"
FRASE_IJG = "This software is based in part on the work of the Independent JPEG Group."
# Texto da nota que vem antes dos avisos do OIDN (A11): o pacote oficial traz avisos de partes que não entram aqui.
NOTA_OIDN = ("Estes avisos são os do pacote oficial do Open Image Denoise, copiados inteiros. Incluem avisos de "
             "partes que não vão neste programa (o TBB do pacote dele, os dispositivos de placa de vídeo).")
NOTA_EMBREE = ("Estes avisos vêm do código-fonte do Embree, copiados inteiros. Incluem avisos de partes que não vão "
               "neste programa: o contorno para a libstdc++ (biblioteca do GCC), citado no arquivo do TBB, que não entra "
               "na compilação com o Visual C++, e os componentes DPC++, de placa de vídeo.")
# Runtime que sempre vai junto (o OpenImageDenoise_core.dll depende dele).
RUNTIME_SEMPRE = ("vcruntime140.dll", "vcruntime140_1.dll", "msvcp140.dll")
# Qualquer DLL pedida com um destes prefixos sai de --runtime.
PREFIXOS_RUNTIME = ("vcruntime140", "msvcp140", "concrt140", "vcomp140")
# DLLs do próprio Windows: aceitas sem copiar (sem a extensão, em minúsculas).
DO_WINDOWS = frozenset({
    "kernel32", "user32", "advapi32", "shell32", "ole32", "oleaut32", "ws2_32", "bcrypt", "crypt32",
    "dbghelp", "shlwapi", "psapi", "version", "winmm", "gdi32", "ntdll", "rpcrt4", "secur32", "userenv",
    "ucrtbase",
})
LIMITE_TABELA = 10000


class ErroComponente(Exception):
    """Para a montagem. A mensagem vai para quem roda o script; nada parcial fica na pasta de saída."""


def carregar(nome):
    """Importa um script irmão pelo caminho (a pasta scripts/ não é pacote)."""
    caminho = os.path.join(PASTA_DESTE_SCRIPT, nome + ".py")
    spec = importlib.util.spec_from_file_location(nome, caminho)
    modulo = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(modulo)
    return modulo


LICENCAS_VCPKG = carregar("licencas_vcpkg")
LICENCAS_FONTES = carregar("licencas_fontes")


# ---------------------------------------------------------------- PE: tabelas de importação

def _u(fmt, dados, pos):
    """struct.unpack_from com conferência de limite: fora do arquivo vira ValueError."""
    if pos < 0 or pos + struct.calcsize(fmt) > len(dados):
        raise ValueError("fora do arquivo")
    return struct.unpack_from(fmt, dados, pos)


def _texto_c(dados, pos):
    """Texto terminado em zero a partir de `pos`."""
    if pos < 0 or pos >= len(dados):
        raise ValueError("nome fora do arquivo")
    fim = dados.find(b"\0", pos)
    if fim < 0:
        raise ValueError("nome sem fim")
    return dados[pos:fim].decode("latin-1")


def _sem_repetir(nomes):
    """Sem repetir nome, sem diferenciar maiúsculas; fica o primeiro jeito de escrever."""
    vistos = {}
    for nome in nomes:
        vistos.setdefault(nome.lower(), nome)
    return list(vistos.values())


def _ler_pe(dados):
    """Importações normais e atrasadas de um PE32+. ValueError se não for PE de 64 bits."""
    if dados[:2] != b"MZ":
        raise ValueError("sem cabeçalho MZ")
    (lfanew,) = _u("<I", dados, 0x3C)
    if dados[lfanew:lfanew + 4] != b"PE\0\0":
        raise ValueError("sem assinatura PE")
    maquina, secoes, _t, _p, _n, tam_opcional, _c = _u("<HHIIIHH", dados, lfanew + 4)
    if maquina != 0x8664:
        raise ValueError(f"máquina 0x{maquina:04x}, não é x64 (0x8664)")
    opt = lfanew + 24
    (magia,) = _u("<H", dados, opt)
    if magia != 0x20B:
        raise ValueError("não é PE32+ (64 bits)")
    (base,) = _u("<Q", dados, opt + 24)
    (qtd_diretorios,) = _u("<I", dados, opt + 108)
    if qtd_diretorios < 14:
        raise ValueError("cabeçalho sem a tabela de importação atrasada")
    (rva_importacao, _tam_i) = _u("<II", dados, opt + 112 + 8)
    (rva_atrasada, _tam_a) = _u("<II", dados, opt + 112 + 8 * 13)
    secoes_pe = []
    inicio = opt + tam_opcional
    for i in range(secoes):
        _nome, tam_virtual, va, tam_bruto, ponteiro = _u("<8sIIII", dados, inicio + 40 * i)
        secoes_pe.append((va, max(tam_virtual, tam_bruto), ponteiro))

    def deslocamento(rva):
        for va, tam, ponteiro in secoes_pe:
            if va <= rva < va + tam:
                return rva - va + ponteiro
        return rva

    nomes = []
    if rva_importacao:
        pos = deslocamento(rva_importacao)
        for _ in range(LIMITE_TABELA):
            original, _ts, _fc, nome_rva, _ft = _u("<IIIII", dados, pos)
            if not any((original, _ts, _fc, nome_rva, _ft)):
                break
            nomes.append(_texto_c(dados, deslocamento(nome_rva)))
            pos += 20
        else:
            raise ValueError("tabela de importação sem fim")
    if rva_atrasada:
        pos = deslocamento(rva_atrasada)
        for _ in range(LIMITE_TABELA):
            campos = _u("<8I", dados, pos)
            if not any(campos):
                break
            atributos, nome = campos[0], campos[1]
            if not atributos & 1:  # sem o bit 0, o nome é endereço absoluto, não RVA
                nome -= base
            nomes.append(_texto_c(dados, deslocamento(nome)))
            pos += 32
        else:
            raise ValueError("tabela de importação atrasada sem fim")
    return _sem_repetir(nomes)


def ler_importacoes(caminho):
    """Nomes das DLLs que o PE importa (tabela normal e atrasada). Erro com o nome se não for PE de 64 bits."""
    with open(caminho, "rb") as f:
        dados = f.read()
    try:
        return _ler_pe(dados)
    except ValueError as erro:
        raise ErroComponente(f"não é um PE de 64 bits válido ({erro}): {caminho}") from erro


# ---------------------------------------------------------------- DLLs: o que entra no componente

def _indice(pasta):
    """Nome em minúsculas -> caminho, só arquivos da pasta (o Windows não diferencia maiúsculas)."""
    if not os.path.isdir(pasta):
        raise ErroComponente(f"não achei a pasta {pasta}")
    return {
        n.lower(): os.path.join(pasta, n)
        for n in os.listdir(pasta)
        if os.path.isfile(os.path.join(pasta, n))
    }


def _base(nome):
    return nome[:-4] if nome.endswith(".dll") else nome


def _e_do_windows(nome):
    """nome em minúsculas: DLL do próprio Windows, que o cliente já tem."""
    return _base(nome) in DO_WINDOWS or nome.startswith(("api-ms-win-", "ext-ms-"))


def _classificar(nome, indice_bin, indice_rt):
    """Tipo e origem de uma DLL pedida: windows, runtime (caminho ou None), bin (caminho) ou falta."""
    if _e_do_windows(nome):
        return "windows", None
    if _base(nome).startswith(PREFIXOS_RUNTIME):
        return "runtime", indice_rt.get(nome)
    if nome in indice_bin:
        return "bin", indice_bin[nome]
    return "falta", None


def _mensagem_faltas(falta_bin, falta_rt):
    linhas = []
    if falta_bin:
        itens = "; ".join(f"{n} (pedida por {', '.join(sorted(q))})" for n, q in sorted(falta_bin.items()))
        linhas.append("DLL sem origem (não está em --bin, não é do runtime e não é do Windows): " + itens)
    if falta_rt:
        itens = "; ".join(f"{n} (pedida por {', '.join(sorted(q))})" for n, q in sorted(falta_rt.items()))
        linhas.append("falta em --runtime: " + itens)
    return "\n".join(linhas)


def achar_dlls(pasta_bin, pasta_runtime):
    """Lista (nome, origem, do_runtime) do que vai para o componente. Uma única mensagem com todas as faltas."""
    indice_bin = _indice(pasta_bin)
    indice_rt = _indice(pasta_runtime)
    exe = indice_bin.get(EXE.lower())
    device = indice_bin.get(DEVICE_CPU.lower())
    if exe is None:
        raise ErroComponente(f"falta no --bin: {EXE}")
    if device is None:
        raise ErroComponente(f"falta no --bin: {DEVICE_CPU} (carregada por nome, o pacote precisa dela)")
    copias = {}      # minúsculas -> (nome, origem, do_runtime)
    falta_bin = {}   # nome pedido sem origem -> quem pediu
    falta_rt = {}    # runtime pedido e ausente em --runtime -> quem pediu
    fila = [(exe, False), (device, False)]
    # tbbmalloc.dll é carregada por nome pela tbb12.dll (não aparece na tabela de importação): entra sempre que existir.
    tbbmalloc = indice_bin.get("tbbmalloc.dll")
    if tbbmalloc is not None:
        fila.append((tbbmalloc, False))
    for nome in RUNTIME_SEMPRE:
        caminho = indice_rt.get(nome.lower())
        if caminho is None:
            falta_rt.setdefault(nome, set()).add("o componente")
        else:
            fila.append((caminho, True))
    while fila:
        caminho, do_runtime = fila.pop(0)
        nome = os.path.basename(caminho)
        if nome.lower() in copias:
            continue
        copias[nome.lower()] = (nome, caminho, do_runtime)
        for pedida in ler_importacoes(caminho):
            tipo, origem = _classificar(pedida.lower(), indice_bin, indice_rt)
            if tipo == "windows":
                continue
            if tipo == "falta":
                falta_bin.setdefault(pedida, set()).add(nome)
            elif origem is None:
                falta_rt.setdefault(pedida, set()).add(nome)
            else:
                fila.append((origem, tipo == "runtime"))
    if falta_bin or falta_rt:
        raise ErroComponente(_mensagem_faltas(falta_bin, falta_rt))
    return sorted(copias.values(), key=lambda copia: copia[0].lower())


# ---------------------------------------------------------------- licenças: textos e avisos

def _ler(caminho):
    """Texto do arquivo: UTF-8 (BOM tirado); se não for UTF-8, cp1252. \r\n e \r viram \n."""
    with open(caminho, "rb") as f:
        dados = f.read()
    try:
        texto = dados.decode("utf-8-sig")
    except UnicodeDecodeError:
        texto = dados.decode("cp1252", errors="replace")
    return texto.replace("\r\n", "\n").replace("\r", "\n")


def _nomes_com_padrao(pasta, padrao):
    """Arquivos de `pasta` que casam com `padrao`, em ordem. Nenhum é erro (o texto é obrigatório)."""
    if not os.path.isdir(pasta):
        raise ErroComponente(f"não achei a pasta {pasta}")
    nomes = sorted(
        n for n in os.listdir(pasta)
        if fnmatch.fnmatch(n, padrao) and os.path.isfile(os.path.join(pasta, n))
    )
    if not nomes:
        raise ErroComponente(f"não achei {padrao} em {pasta} (obrigatório)")
    return nomes


def _checar_copyleft(titulo, texto):
    """GPL, LGPL ou AGPL em texto de licença que vai para o pacote: erro."""
    m = LICENCAS_VCPKG.RE_COPYLEFT.search(texto)
    if m:
        raise ErroComponente(f"GPL/LGPL/AGPL em {titulo}: {m.group(0)!r}")


def _texto_de_terceiro(titulo, texto):
    """Texto de Embree/OIDN: não reprova, mas imprime cada linha com GPL para uma pessoa conferir."""
    for linha in texto.splitlines():
        if LICENCAS_VCPKG.RE_COPYLEFT.search(linha):
            print(f"CONFERIR, {titulo}: {linha.strip()}")
    return (titulo, texto)


def _limpa(linha):
    """Texto do comentário, sem /* */, //, * nem #."""
    s = linha.strip()
    if s.startswith("/*"):
        s = s[2:]
    if s.endswith("*/"):
        s = s[:-2]
    s = s.strip()
    for marca in ("//", "*", "#"):
        if s.startswith(marca):
            s = s[len(marca):]
            break
    return s.strip()


def _comentario_inicial(texto):
    """(blocos, linhas) do comentário antes da primeira linha de código.

    Blocos são os textos dos comentários (separados por linha em branco ou por fim de /* */); linhas são
    todas as linhas de comentário, já limpas, para conferir a linha exata do SPDX.
    """
    blocos, linhas, atual = [], [], []
    em_bloco = False

    def fechar():
        texto_bloco = "\n".join(atual).strip()
        if texto_bloco:
            blocos.append(texto_bloco)
        atual.clear()

    def guardar(bruta):
        linha = _limpa(bruta)
        atual.append(linha)
        linhas.append(linha)

    for bruta in texto.splitlines():
        s = bruta.strip()
        if em_bloco:
            guardar(bruta)
            if "*/" in s:
                em_bloco = False
                fechar()
        elif not s:
            fechar()
        elif s.startswith("/*"):
            fechar()
            guardar(bruta)
            if "*/" in s[2:]:
                fechar()
            else:
                em_bloco = True
        elif s.startswith("//") or s == "#" or s.startswith("# "):
            guardar(bruta)
        else:
            break
    fechar()
    return blocos, linhas


RE_SPDX = re.compile(r"SPDX-License-Identifier:\s*([A-Za-z0-9.+-]+)")
# "Copyright" como palavra: SPDX-FileCopyrightText (o cabeçalho Apache padrão do Blender) não conta.
RE_DIREITOS = re.compile(r"(?<![A-Za-z-])[Cc]opyright\b")


def _e_aviso(bloco):
    """Comentário de autoria ou de licença que não é só a Apache padrão: tem 'Copyright' ou SPDX diferente de Apache-2.0."""
    spdx = RE_SPDX.search(bloco)
    return bool(RE_DIREITOS.search(bloco)) or bool(spdx and spdx.group(1) != "Apache-2.0")


def _avisos_do_corpo(texto):
    """Avisos no meio do arquivo: cada /* */ inteiro e cada sequência de linhas //, já sem as marcas."""
    brutos = [m.group(0) for m in re.finditer(r"/\*.*?\*/", texto, re.S)]
    barra = []
    for linha in texto.splitlines() + [""]:
        if linha.strip().startswith("//"):
            barra.append(linha)
        elif barra:
            brutos.append("\n".join(barra))
            barra = []
    textos = []
    for bruto in brutos:
        limpo = "\n".join(_limpa(linha) for linha in bruto.splitlines()).strip()
        if _e_aviso(limpo):
            textos.append(limpo)
    return textos


def _avisos_do_codigo(pasta_build, pasta_cycles):
    """Avisos dos fontes do Cycles que o executável usa (os nossos, de render-cycles/, ficam de fora).
    Todo aviso do arquivo entra, inclusive no meio dele e nos que têm o cabeçalho Apache.

    Devolve (avisos, sem_aviso): avisos é {texto normalizado: (texto, [arquivos])}; sem_aviso é a lista de
    arquivos sem comentário inicial. Arquivo com a linha SPDX-License-Identifier: Apache-2.0 exata não entra.
    """
    try:
        usados = LICENCAS_FONTES.arquivos_do_alvo(pasta_build)
    except LICENCAS_FONTES.ErroLicenca as erro:
        raise ErroComponente(str(erro)) from erro
    avisos, sem_aviso, gpl = {}, [], []
    conferidos = 0
    for caminho in sorted(usados):
        if LICENCAS_FONTES.dentro_de(caminho, pasta_build) or not LICENCAS_FONTES.dentro_de(caminho, pasta_cycles):
            continue
        conferidos += 1
        rel = os.path.relpath(caminho, pasta_cycles).replace(os.sep, "/")
        texto = _ler(caminho)
        blocos, linhas = _comentario_inicial(texto)
        if SPDX_APACHE in linhas:
            blocos = []  # cabeçalho Apache padrão não é aviso; entram só os avisos do corpo
        elif not blocos:
            sem_aviso.append(rel)
        vistos = {}
        for bloco in blocos + _avisos_do_corpo(texto):
            vistos.setdefault(" ".join(bloco.split()), bloco)
        for chave, bloco in vistos.items():
            m = LICENCAS_VCPKG.RE_COPYLEFT.search(bloco)
            if m:
                gpl.append(f"{rel}: {m.group(0)!r}")
            avisos.setdefault(chave, (bloco, []))[1].append(rel)
    if not conferidos:
        raise ErroComponente("nenhum arquivo da fonte do Cycles entrou no executável: confira --build e --cycles")
    if gpl:
        raise ErroComponente("GPL/LGPL/AGPL em aviso de fonte que entra no executável: " + "; ".join(gpl))
    return avisos, sem_aviso


def _texto_avisos(avisos):
    return "\n".join(
        f"{texto}\n\nArquivos: {', '.join(sorted(arquivos))}\n" for texto, arquivos in avisos.values()
    )


def _aviso_inicial():
    if not os.path.isdir(PASTA_PATCHES):
        raise ErroComponente(f"não achei a pasta de patches {PASTA_PATCHES}")
    patches = sorted(n for n in os.listdir(PASTA_PATCHES) if n.endswith(".patch"))
    return "\n".join([
        f"Este pacote usa o Cycles {VERSAO_CYCLES} com alterações nossas. Os arquivos de patch são:",
        *[f"- {n}" for n in patches],
        "",
        "A fonte do Cycles 4.5.0 está em github.com/blender/cycles (v4.5.0). As nossas alterações (os patches e a "
        "pasta sem-gpl) estão em github.com/felipebosini-rgb/moveis-cad, em render-cycles.",
    ])


def partes_do_cycles(pasta_cycles, pasta_build):
    """Partes (título, texto) do que vem do Cycles, na ordem do arquivo. Erro se algum texto tiver GPL."""
    licenca = os.path.join(pasta_cycles, "LICENSE")
    if not os.path.isfile(licenca):
        raise ErroComponente(f"falta a LICENSE do Cycles: {licenca}")
    partes = [("Aviso inicial", _aviso_inicial()), ("Cycles: LICENSE", _ler(licenca))]
    pasta_textos = os.path.join(pasta_cycles, "src", "doc", "license")
    for nome in _nomes_com_padrao(pasta_textos, "*-license.txt"):
        partes.append((f"Cycles: src/doc/license/{nome}", _ler(os.path.join(pasta_textos, nome))))
    for titulo, texto in partes[1:]:
        _checar_copyleft(titulo, texto)
    avisos, sem_aviso = _avisos_do_codigo(pasta_build, pasta_cycles)
    partes.append(("Avisos dos arquivos do Cycles", _texto_avisos(avisos)))
    if sem_aviso:
        partes.append(("Arquivos do Cycles sem aviso próprio (valem a LICENSE do Cycles)", "\n".join(sem_aviso)))
    return partes


def partes_do_vcpkg(pasta_vcpkg):
    """Uma parte por porta do vcpkg: a pasta share/<porta> com copyright ou vcpkg.spdx.json. As pastas do CMake
    (share/jpeg...) não são porta. Erro com GPL, com spdx sem copyright, ou sem nenhuma porta."""
    share = os.path.join(pasta_vcpkg, "share")
    if not os.path.isdir(share):
        raise ErroComponente(f"não achei a pasta {share}")
    partes = []
    for porta in sorted(os.listdir(share)):
        pasta = os.path.join(share, porta)
        if porta.startswith("vcpkg-cmake") or not os.path.isdir(pasta):
            continue
        caminho = os.path.join(pasta, "copyright")
        if not os.path.isfile(caminho):
            if os.path.isfile(os.path.join(pasta, "vcpkg.spdx.json")):
                raise ErroComponente(f"porta do vcpkg sem arquivo copyright: {porta}")
            continue
        texto = _ler(caminho)
        frase = LICENCAS_VCPKG.DUPLAS.get(porta)
        dupla = bool(frase) and frase in LICENCAS_VCPKG.normalizar(texto)
        if not dupla:
            _checar_copyleft(f"{porta} (vcpkg)", texto)
        partes.append((f"{porta} (vcpkg)", texto))
    if not partes:
        raise ErroComponente(f"nenhuma porta do vcpkg (share/<porta>/copyright) em {share}")
    return partes


def _avisos_do_embree(pasta_doc):
    """Caminhos (com / e relativos a pasta_doc) dos third-party-programs*.txt de pasta_doc e das subpastas.
    O portfile do vcpkg renomeia share/doc para share/embree/doc, e o CMake do Embree instala em embree4/.
    Nenhum achado é erro, com a mesma mensagem de antes."""
    if not os.path.isdir(pasta_doc):
        raise ErroComponente(f"não achei a pasta {pasta_doc}")
    achados = []
    for raiz, subpastas, nomes in os.walk(pasta_doc):
        subpastas.sort()
        for nome in nomes:
            caminho = os.path.join(raiz, nome)
            if fnmatch.fnmatch(nome, "third-party-programs*.txt") and os.path.isfile(caminho):
                achados.append(os.path.relpath(caminho, pasta_doc).replace(os.sep, "/"))
    if not achados:
        raise ErroComponente(f"não achei third-party-programs*.txt em {pasta_doc} (obrigatório)")
    return sorted(achados)


def partes_de_embree_e_oidn(pasta_vcpkg, pasta_oidn):
    """Avisos de terceiros do Embree (share/embree/doc e subpastas, como embree4/) e do OIDN (doc/ e LICENSE.txt),
    obrigatórios."""
    partes = [("Embree: nota sobre os avisos", NOTA_EMBREE)]
    pasta_embree = os.path.join(pasta_vcpkg, "share", "embree", "doc")
    for rel in _avisos_do_embree(pasta_embree):
        caminho = os.path.join(pasta_embree, *rel.split("/"))
        partes.append(_texto_de_terceiro(f"Embree: {rel}", _ler(caminho)))
    partes.append(("OpenImageDenoise: nota sobre os avisos", NOTA_OIDN))
    pasta_oidn_doc = os.path.join(pasta_oidn, "doc")
    for nome in _nomes_com_padrao(pasta_oidn_doc, "third-party-programs*.txt"):
        partes.append(_texto_de_terceiro(f"OpenImageDenoise: {nome}", _ler(os.path.join(pasta_oidn_doc, nome))))
    # No zip oficial do OpenImageDenoise 2.3.3 a LICENSE.txt fica em doc/, junto dos avisos de terceiros.
    licenca = os.path.join(pasta_oidn_doc, "LICENSE.txt")
    if not os.path.isfile(licenca):
        raise ErroComponente(f"falta o LICENSE.txt do OpenImageDenoise: {licenca}")
    partes.append(_texto_de_terceiro("OpenImageDenoise: LICENSE.txt", _ler(licenca)))
    return partes


def parte_runtime(nomes):
    """Parte do runtime: nomes são as DLLs do runtime copiadas."""
    return (
        "Visual C++ Runtime (Microsoft)",
        "Os arquivos " + ", ".join(nomes)
        + " são da Microsoft e são distribuídos sem alteração, como código distribuível do Visual Studio 2022.",
    )


def montar_texto(partes):
    """Texto do LICENCAS: cada parte com título, em LF."""
    faixa = "=" * 70
    blocos = [f"{faixa}\n{titulo}\n{faixa}\n\n{texto.strip()}\n" for titulo, texto in partes]
    return "\n".join(blocos).replace("\r\n", "\n")


# ---------------------------------------------------------------- montagem

def _saida_livre(saida):
    if os.path.exists(saida) and (os.path.isfile(saida) or os.listdir(saida)):
        raise ErroComponente(f"--saida já existe e não está vazia: {saida}")


def _listar(saida):
    arquivos = []
    for raiz, _pastas, nomes in os.walk(saida):
        for nome in nomes:
            caminho = os.path.join(raiz, nome)
            arquivos.append((os.path.relpath(caminho, saida).replace(os.sep, "/"), os.path.getsize(caminho)))
    for rel, tamanho in sorted(arquivos):
        print(f"{rel}  {tamanho} bytes")
    total = sum(tamanho for _rel, tamanho in arquivos)
    print(f"Total: {len(arquivos)} arquivos, {total / 1e6:.2f} MB")


def montar(args):
    saida = os.path.abspath(args.saida)
    _saida_livre(saida)
    pasta_bin = os.path.abspath(args.bin)
    copias = achar_dlls(pasta_bin, os.path.abspath(args.runtime))
    cycles = os.path.abspath(args.cycles)
    build = os.path.abspath(args.build)
    partes = partes_do_cycles(cycles, build)
    partes += partes_do_vcpkg(os.path.abspath(args.vcpkg))
    partes += partes_de_embree_e_oidn(os.path.abspath(args.vcpkg), os.path.abspath(args.oidn))
    partes.append(("Independent JPEG Group (libjpeg-turbo)", FRASE_IJG))
    partes.append(parte_runtime([nome for nome, _origem, do_runtime in copias if do_runtime]))
    texto = montar_texto(partes)
    os.makedirs(os.path.join(saida, PASTA_LICENCAS))
    for nome, origem, _do_runtime in copias:
        shutil.copyfile(origem, os.path.join(saida, nome))
    with open(os.path.join(saida, PASTA_LICENCAS, ARQUIVO_LICENCAS), "w", encoding="utf-8", newline="\n") as f:
        f.write(texto)
    _listar(saida)


def _parser():
    p = argparse.ArgumentParser(description="Monta o componente do motor da foto final (Cycles) para o Windows.")
    p.add_argument("--bin", required=True, help="pasta do axiordos-render.exe e das DLLs")
    p.add_argument("--vcpkg", required=True, help="pasta vcpkg_installed/x64-windows-release (share/)")
    p.add_argument("--cycles", required=True, help="raiz da fonte do Cycles")
    p.add_argument("--oidn", required=True, help="pasta da instalação do OpenImageDenoise")
    p.add_argument("--runtime", required=True, help="pasta Microsoft.VC143.CRT do Visual Studio")
    p.add_argument("--build", required=True, help="pasta do build do ninja (onde está o build.ninja)")
    p.add_argument("--saida", required=True, help="pasta nova do componente")
    return p


def main(argv=None):
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    sys.stderr.reconfigure(encoding="utf-8", errors="replace")
    args = _parser().parse_args(argv)
    try:
        montar(args)
    except ErroComponente as erro:
        print(f"ERRO: {erro}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
