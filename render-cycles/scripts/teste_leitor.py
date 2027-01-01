#!/usr/bin/env python3
"""Testa o leitor do axiordos-render com arquivos estragados, só com a biblioteca padrão.

Gera numa pasta temporária uma cena mínima (JSON, .glb com UV e um PNG 8x8) e a estraga de 33 jeitos (13 no .glb e no PNG, 20 na cena e no .hdr do céu)
(uri fora da pasta, caminho absoluto, data:, arquivo que falta, PNG cortado, TEXCOORD_0 com contagem
diferente, com NaN, índice de textura fora da lista, source fora da lista e wrap diferente de repetir).
Cada estrago tem de dar código 1 e, no stderr, "axiordos-render: erro:" seguido do trecho da mensagem
que o leitor dá para ele (o trecho fica em ESTRAGOS). Sem passar de 60 s. O caso certo tem de dar 0.

Uso: teste_leitor.py CAMINHO_DO_BINARIO
Também confere o --andamento (linhas de progresso, crescentes, até 1,000, 5 por segundo no máximo, e
"limpando" uma vez) e o --sair-com-o-pai (stdin fechado no meio do render sai com 3 em menos de 2 s, sem
imagem nem .parcial; com o stdin aberto, termina com 0).
Sai com 1 se algum caso falhar.
"""
import copy
import json
import os
import re
import struct
import subprocess
import sys
import tempfile
import time
import zlib

TEMPO_LIMITE = 60  # segundos por caso

NOME_CEU = "ceu_0123456789abcdef.hdr"
# .hdr plano de 8 x 4 (RGBE, sem compressão), com 1,0 em cada canal de cada pixel.
HDR_VALIDO_CABECALHO = b"#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n-Y 4 +X 8\n"
HDR_VALIDO = HDR_VALIDO_CABECALHO + b"\x80\x80\x80\x81" * 32


def png_rgb(largura, altura, pixel):
    """PNG RGB de 8 bits, sem entrelaçamento; pixel(x, y) devolve (r, g, b)."""

    def bloco(tipo, corpo):
        return struct.pack(">I", len(corpo)) + tipo + corpo + struct.pack(">I", zlib.crc32(tipo + corpo) & 0xFFFFFFFF)

    linhas = b"".join(
        b"\x00" + bytes(c for x in range(largura) for c in pixel(x, y)) for y in range(altura)
    )
    return (
        b"\x89PNG\r\n\x1a\n"
        + bloco(b"IHDR", struct.pack(">IIBBBBB", largura, altura, 8, 2, 0, 0, 0))
        + bloco(b"IDAT", zlib.compress(linhas))
        + bloco(b"IEND", b"")
    )


def cena_minima():
    """(JSON da cena, JSON do glTF, binário do glTF, PNG da textura)."""
    posicoes = struct.pack("<9f", -0.5, -0.5, 0.0, 0.5, -0.5, 0.0, 0.0, 0.5, 0.0)
    uvs = struct.pack("<6f", 0.0, 1.0, 1.0, 1.0, 0.5, 0.0)
    indices = struct.pack("<3I", 0, 1, 2)
    binario = posicoes + uvs + indices
    gltf = {
        "asset": {"version": "2.0", "generator": "teste_leitor"},
        "scene": 0,
        "scenes": [{"nodes": [0]}],
        "nodes": [{"mesh": 0}],
        "meshes": [{"primitives": [{
            "attributes": {"POSITION": 0, "TEXCOORD_0": 1},
            "indices": 2,
            "material": 0,
            "mode": 4,
        }]}],
        "materials": [{
            "doubleSided": True,
            "pbrMetallicRoughness": {
                "baseColorFactor": [1.0, 1.0, 1.0, 1.0],
                "baseColorTexture": {"index": 0},
                "metallicFactor": 0.0,
                "roughnessFactor": 0.55,
            },
        }],
        "textures": [{"source": 0, "sampler": 0}],
        "images": [{"uri": "cor.png"}],
        "samplers": [{"wrapS": 10497, "wrapT": 10497, "magFilter": 9729, "minFilter": 9987}],
        "accessors": [
            {"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3",
             "min": [-0.5, -0.5, 0.0], "max": [0.5, 0.5, 0.0]},
            {"bufferView": 1, "componentType": 5126, "count": 3, "type": "VEC2"},
            {"bufferView": 2, "componentType": 5125, "count": 3, "type": "SCALAR"},
        ],
        "bufferViews": [
            {"buffer": 0, "byteLength": 36, "byteOffset": 0, "target": 34962},
            {"buffer": 0, "byteLength": 24, "byteOffset": 36, "target": 34962},
            {"buffer": 0, "byteLength": 12, "byteOffset": 60, "target": 34963},
        ],
        "buffers": [{"byteLength": len(binario)}],
    }
    cena = {
        "versao": 5,
        "modelo": "cena.glb",
        "saida": {"largura": 8, "altura": 8, "amostras": 1, "semente": 1, "limpar_ruido": False},
        "camera": {"olho": [0.0, 0.0, 2.0], "alvo": [0.0, 0.0, 0.0], "cima": [0.0, 1.0, 0.0],
                   "projecao": {"tipo": "perspectiva", "campo_de_visao_graus": 40.0}, "exposicao_ev": 13.0},
        "sol": {"direcao": [0.5, 0.5, 0.7], "lux": [1000.0, 1000.0, 1000.0], "tamanho_graus": 0.8},
        "ceu": {"tipo": "imagem", "arquivo": NOME_CEU},
    }
    png = png_rgb(8, 8, lambda x, y: (200, 30, 30) if x < 4 else (30, 200, 30))
    return cena, gltf, binario, png


def glb(gltf, binario):
    """Empacota o JSON e o binário num .glb (cabeçalho, bloco JSON com espaços, bloco BIN com zeros)."""
    jb = json.dumps(gltf, separators=(",", ":")).encode()
    jb += b" " * ((4 - len(jb) % 4) % 4)
    bb = bytes(binario) + b"\0" * ((4 - len(binario) % 4) % 4)
    total = 12 + 8 + len(jb) + 8 + len(bb)
    return (
        b"glTF" + struct.pack("<II", 2, total)
        + struct.pack("<II", len(jb), 0x4E4F534A) + jb
        + struct.pack("<II", len(bb), 0x004E4942) + bb
    )


def estragar(nome, gltf, binario, png):
    """Devolve (gltf, binário, png) estragados do jeito `nome`."""
    g = copy.deepcopy(gltf)
    b = bytearray(binario)
    if nome == "uri_pai":
        g["images"][0]["uri"] = "../x.png"
    elif nome == "uri_absoluto":
        g["images"][0]["uri"] = "/etc/x.png"
    elif nome == "uri_data":
        g["images"][0]["uri"] = "data:image/png;base64,iVBORw0KGgo="
    elif nome == "arquivo_que_falta":
        g["images"][0]["uri"] = "nao_existe.png"
    elif nome == "extensao_de_material_desconhecida":
        g["materials"][0]["extensions"] = {"KHR_materials_inventado": {}}
    elif nome == "png_cortado":
        png = png[: len(png) // 3]
    elif nome == "texcoord_contagem":
        g["accessors"][1]["count"] = 2
    elif nome == "texcoord_nan":
        b[36:40] = struct.pack("<I", 0x7FC00000)
    elif nome == "indice_textura_fora":
        g["materials"][0]["pbrMetallicRoughness"]["baseColorTexture"]["index"] = 99
    elif nome == "source_fora":
        g["textures"][0]["source"] = 99
    elif nome == "wrap_diferente":
        g["samplers"][0]["wrapS"] = 33071
    elif nome == "transmissao_1_5":
        g["extensionsUsed"] = ["KHR_materials_transmission"]
        g["materials"][0]["extensions"] = {"KHR_materials_transmission": {"transmissionFactor": 1.5}}
    elif nome == "so_para_a_camera_texto":
        # Extra de texto no nó: o leitor tem de recusar como recusa `sem_sombra` de texto.
        g["nodes"][0]["extras"] = {"so_para_a_camera": "sim"}
    elif nome == "emissao_negativa":
        g["extensionsUsed"] = ["KHR_materials_emissive_strength"]
        g["materials"][0]["emissiveFactor"] = [-0.1, 0.0, 0.0]
        g["materials"][0]["extensions"] = {"KHR_materials_emissive_strength": {"emissiveStrength": 100.0}}
    else:
        raise SystemExit("caso desconhecido: " + nome)
    return g, b, png


NOME_INVALIDO = "nome de imagem inválido"
ESTRAGOS = [
    ("uri_pai", NOME_INVALIDO),
    ("uri_absoluto", NOME_INVALIDO),
    ("uri_data", NOME_INVALIDO),
    ("arquivo_que_falta", "não consegui abrir a textura"),
    ("png_cortado", "não consegui abrir a textura"),
    ("texcoord_contagem", "TEXCOORD_0 tem contagem diferente de POSITION"),
    ("texcoord_nan", "TEXCOORD_0 com valor não finito"),
    ("indice_textura_fora", "'index' aponta para fora da lista"),
    ("source_fora", "'source' aponta para fora da lista"),
    ("wrap_diferente", "sampler com wrap diferente de repetir"),
    ("transmissao_1_5", "'transmissionFactor' fora de 0 a 1"),
    ("emissao_negativa", "'emissiveFactor' fora de 0 a 1"),
    ("so_para_a_camera_texto", "type must be boolean, but is string"),
    ("extensao_de_material_desconhecida", "extensão de material desconhecida"),
]


# Estragos do céu em .hdr (a cena tem o céu de imagem; a parte do glTF fica certa).
ESTRAGOS_CEU = [
    ("ceu_cortado", "arquivo cortado ou corrompido"),
    ("ceu_nome_de_pasta", "sem pasta"),
    ("versao_2", "versão da cena ausente ou não suportada"),
    ("versao_3", "versão da cena ausente ou não suportada"),
    ("versao_4", "versão da cena ausente ou não suportada"),
    ("projecao_desconhecida", "tipo de projeção desconhecido"),
    ("projecao_ausente", "'projecao' ausente ou não é objeto"),
    ("360_com_8x8", "a foto 360° precisa de largura igual ao dobro da altura"),
    ("360_32x16", "mínimo 64"),
    ("360_mesmo_prumo", "precisam estar afastados na horizontal"),
    ("projecao_sem_tipo", "'projecao' sem 'tipo' de texto"),
    ("lux_negativo", "'lux' fora de 0 a 1000000"),
    ("luz_tipo_desconhecido", "tipo de luz desconhecido"),
    ("spot_corte_maior", "'cos_corte' precisa ser menor que 'cos_interno'"),
    ("luzes_1025", "passa de 1024 luzes"),
    ("nits_acima_de_1e6", "'nits' fora de 0 a 1e6"),
    ("cor_da_luz_acima_de_100", "'cor' acima de 100"),
    ("pixel_do_ceu_acima_de_1e6", "acima de 1e6"),
    ("ceu_maior_que_4096", "fora de 8 a 4096 por 4 a 2048"),
    ("ceu_sem_prefixo", "precisa ser ceu_xxx.hdr"),
    ("saida_sem_limpar_ruido", "'limpar_ruido' ausente ou não é true/false"),
]


def estragar_ceu(nome, cena):
    """Devolve (cena, bytes do .hdr) estragados do jeito `nome`."""
    c = copy.deepcopy(cena)
    h = HDR_VALIDO
    if nome == "ceu_cortado":
        h = HDR_VALIDO[: len(HDR_VALIDO) - 40]
    elif nome == "ceu_nome_de_pasta":
        c["ceu"]["arquivo"] = "sub/" + NOME_CEU
    elif nome == "versao_2":
        c["versao"] = 2
    elif nome == "versao_3":
        c["versao"] = 3
    elif nome == "versao_4":
        c["versao"] = 4
    elif nome == "projecao_desconhecida":
        c["camera"]["projecao"] = {"tipo": "fisheye"}
    elif nome == "projecao_ausente":
        del c["camera"]["projecao"]
    elif nome == "360_com_8x8":
        c["camera"]["projecao"] = {"tipo": "equirretangular"}
    elif nome == "360_32x16":
        # 2:1, mas com 32 colunas: abaixo do mínimo de 64.
        c["saida"].update(largura=32, altura=16)
        c["camera"]["projecao"] = {"tipo": "equirretangular"}
    elif nome == "360_mesmo_prumo":
        # Olho e alvo na mesma vertical (mesmo X e Z no glTF, Y diferente): não há direção horizontal.
        c["saida"].update(largura=64, altura=32)
        c["camera"]["olho"] = [0.0, 2.0, 0.0]
        c["camera"]["alvo"] = [0.0, 0.0, 0.0]
        c["camera"]["projecao"] = {"tipo": "equirretangular"}
    elif nome == "projecao_sem_tipo":
        c["camera"]["projecao"] = {"campo_de_visao_graus": 40.0}
    elif nome == "lux_negativo":
        c["sol"]["lux"][0] = -1.0
    elif nome == "luz_tipo_desconhecido":
        c["luzes"] = [{"tipo": "laser", "posicao": [0.0, 1.0, 0.0], "lumens": 10.0, "cor": [1.0, 1.0, 1.0]}]
    elif nome == "spot_corte_maior":
        c["luzes"] = [{"tipo": "spot", "posicao": [0.0, 1.0, 0.0], "direcao": [0.0, -1.0, 0.0],
                       "candelas": 10.0, "cos_interno": 0.5, "cos_corte": 0.8, "cor": [1.0, 1.0, 1.0]}]
    elif nome == "nits_acima_de_1e6":
        c["ceu"] = {"tipo": "cor", "nits": [1.0e6 + 1.0, 1.0, 1.0]}
    elif nome == "cor_da_luz_acima_de_100":
        c["luzes"] = [{"tipo": "pontual", "posicao": [0.0, 1.0, 0.0], "lumens": 10.0,
                       "cor": [101.0, 1.0, 1.0]}]
    elif nome == "pixel_do_ceu_acima_de_1e6":
        h = HDR_VALIDO_CABECALHO + b"\x80\x80\x80\x96" * 32  # expoente 150: 2^22 vezes 0,5 em todo o céu
    elif nome == "ceu_maior_que_4096":
        h = b"#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n-Y 2050 +X 4100\n"
    elif nome == "saida_sem_limpar_ruido":
        del c["saida"]["limpar_ruido"]
    elif nome == "ceu_sem_prefixo":
        c["ceu"]["arquivo"] = "fundo_" + NOME_CEU[len("ceu_"):]
    elif nome == "luzes_1025":
        c["luzes"] = [{"tipo": "pontual", "posicao": [0.0, 1.0, 0.0], "lumens": 10.0,
                       "cor": [1.0, 1.0, 1.0]}] * 1025
    else:
        raise SystemExit("caso desconhecido: " + nome)
    return c, h


def rodar(binario_render, pasta, cena_json):
    """Roda o programa com o tempo-limite. Devolve (código, stderr inteiro) ou None se travou."""
    try:
        r = subprocess.run(
            [binario_render, cena_json, "--saida", os.path.join(pasta, "saida.png"), "--silencioso"],
            capture_output=True, encoding="utf-8", errors="replace", timeout=TEMPO_LIMITE,
        )
    except subprocess.TimeoutExpired:
        return None
    return r.returncode, r.stderr


def a_mensagem_certa(resultado, trecho):
    """Código 1, a marca do programa no stderr e o trecho esperado para este estrago."""
    codigo, stderr = resultado
    return codigo == 1 and "axiordos-render: erro:" in stderr and trecho in stderr


def ultima_linha(stderr):
    linhas = stderr.strip().splitlines()
    return linhas[-1] if linhas else "(sem stderr)"


def gravar(pasta, cena, gltf, binario, png, hdr=None):
    os.makedirs(pasta, exist_ok=True)
    with open(os.path.join(pasta, NOME_CEU), "wb") as f:
        f.write(HDR_VALIDO if hdr is None else hdr)
    with open(os.path.join(pasta, "cena.json"), "w", encoding="utf-8") as f:
        json.dump(cena, f)
    with open(os.path.join(pasta, "cena.glb"), "wb") as f:
        f.write(glb(gltf, binario))
    with open(os.path.join(pasta, "cor.png"), "wb") as f:
        f.write(png)
    return os.path.join(pasta, "cena.json")


# C5a: --andamento (progresso no stdout) e --sair-com-o-pai (o stdin fechado cancela o programa).
# A cena é a de cena_minima, com o tamanho, as amostras e a limpeza pedidos.
PRAZO_DO_CORTE = 2.0  # segundos entre fechar o stdin e o programa sair
AMOSTRAS_ANDAMENTO = 300  # render de alguns segundos, com linhas de andamento
AMOSTRAS_CORTE = 20000  # render longo (alguns segundos): o corte tem de cair no meio


def cena_com(largura, altura, amostras, limpar):
    cena, gltf, binario, png = cena_minima()
    cena["saida"] = {"largura": largura, "altura": altura, "amostras": amostras,
                     "semente": 1, "limpar_ruido": limpar}
    return cena, gltf, binario, png


def eventos_de_andamento(linhas):
    """Cada linha é 'andamento d.ddd' ou 'limpando'. Devolve [(tipo, milésimos ou None)]. Erro se a forma estiver errada."""
    eventos = []
    for linha in linhas:
        if linha == "limpando":
            eventos.append(("limpando", None))
        elif re.fullmatch(r"andamento [01]\.\d{3}", linha):
            eventos.append(("andamento", int(linha[len("andamento "):].replace(".", ""))))
        else:
            raise ValueError(linha)
    return eventos


def caso_sem_opcao(binario_render, raiz, falhas):
    pasta = os.path.join(raiz, "sem_opcao")
    cena, gltf, binario, png = cena_com(8, 8, 4, False)
    caminho = gravar(pasta, cena, gltf, binario, png)
    r = subprocess.run([binario_render, caminho, "--saida", os.path.join(pasta, "saida.png"), "--silencioso"],
                       stdin=subprocess.DEVNULL, capture_output=True, encoding="utf-8", errors="replace",
                       timeout=TEMPO_LIMITE)
    if r.returncode != 0 or r.stdout != "":
        falhas.append(f"sem a opção: código {r.returncode}, stdout {r.stdout[:80]!r}")
        print("sem a opção: FALHOU")
    else:
        print("sem a opção: código 0, stdout vazio")


def caso_andamento(binario_render, raiz, falhas, limpar):
    nome = "andamento com limpeza" if limpar else "andamento"
    pasta = os.path.join(raiz, "andamento_limpo" if limpar else "andamento")
    cena, gltf, binario, png = cena_com(256, 256, AMOSTRAS_ANDAMENTO, limpar)
    caminho = gravar(pasta, cena, gltf, binario, png)
    saida = os.path.join(pasta, "saida.png")
    inicio = time.monotonic()
    r = subprocess.run([binario_render, caminho, "--saida", saida, "--andamento", "--silencioso"],
                       stdin=subprocess.DEVNULL, capture_output=True, encoding="utf-8", errors="replace",
                       timeout=TEMPO_LIMITE)
    duracao = time.monotonic() - inicio
    if r.returncode != 0:
        falhas.append(f"{nome}: código {r.returncode}: {ultima_linha(r.stderr)}")
        print(f"{nome}: FALHOU (código {r.returncode})")
        return
    try:
        eventos = eventos_de_andamento(r.stdout.splitlines())
    except ValueError as e:
        falhas.append(f"{nome}: linha de andamento fora da forma: {e!r}")
        print(f"{nome}: FALHOU (forma da linha)")
        return
    valores = [v for t, v in eventos if t == "andamento"]
    erros = []
    if not valores or valores[0] != 0:
        erros.append("não começa em andamento 0.000")
    if not valores or valores[-1] != 1000:
        erros.append("não termina em andamento 1.000")
    if any(b <= a for a, b in zip(valores, valores[1:])):
        erros.append("o andamento não cresce sempre")
    if len(valores) > 5 * duracao + 2:
        erros.append(f"{len(valores)} linhas em {duracao:.1f} s (mais de 5 por segundo)")
    tipos = [t for t, _ in eventos]
    if limpar:
        if tipos.count("limpando") != 1 or tipos[-2:] != ["limpando", "andamento"] or eventos[-1] != ("andamento", 1000) or ("andamento", 1000) in eventos[:-1]:
            erros.append("'limpando' tem de vir uma vez, entre o andamento abaixo de 1 e o andamento 1.000 final")
    elif "limpando" in tipos:
        erros.append("'limpando' sem limpeza pedida")
    if not os.path.exists(saida):
        erros.append("sem imagem")
    if erros:
        falhas.append(f"{nome}: " + "; ".join(erros))
        print(f"{nome}: FALHOU ({'; '.join(erros)})")
    else:
        print(f"{nome}: {len(valores)} linhas em {duracao:.1f} s, cresce até 1.000"
              + (", 'limpando' uma vez no fim" if limpar else ""))


def caso_corte_no_meio(binario_render, raiz, falhas):
    pasta = os.path.join(raiz, "corte_no_meio")
    cena, gltf, binario, png = cena_com(512, 512, AMOSTRAS_CORTE, False)
    caminho = gravar(pasta, cena, gltf, binario, png)
    saida = os.path.join(pasta, "saida.png")
    parcial = os.path.join(pasta, "saida.parcial.png")
    with open(os.path.join(pasta, "stderr.txt"), "w", encoding="utf-8") as err:
        p = subprocess.Popen([binario_render, caminho, "--saida", saida, "--andamento", "--sair-com-o-pai",
                              "--silencioso"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=err,
                             encoding="utf-8", errors="replace")
    lidas = []
    chegou = False
    for linha in p.stdout:
        linha = linha.rstrip("\n")
        lidas.append(linha)
        if linha.startswith("andamento ") and 0 < float(linha[len("andamento "):]) < 1.0:
            chegou = True
            break
    if not chegou or p.poll() is not None:
        p.kill()
        p.wait()
        falhas.append("corte: o programa não estava no meio do render (aumente AMOSTRAS_CORTE)")
        print("corte no meio: FALHOU (o render acabou antes do corte)")
        return
    inicio = time.monotonic()
    p.stdin.close()
    try:
        codigo = p.wait(timeout=TEMPO_LIMITE)
    except subprocess.TimeoutExpired:
        p.kill()
        p.wait()
        codigo = None
    saiu_em = time.monotonic() - inicio
    resto = p.stdout.read()
    erros = []
    if codigo != 3:
        erros.append(f"código {codigo}, esperado 3")
    if saiu_em >= PRAZO_DO_CORTE:
        erros.append(f"saiu em {saiu_em:.2f} s (prazo {PRAZO_DO_CORTE} s)")
    if os.path.exists(saida) or os.path.exists(parcial):
        erros.append("ficou imagem ou .parcial")
    if "andamento 1.000" in lidas + resto.splitlines():
        erros.append("o render terminou antes do corte")
    if erros:
        falhas.append("corte no meio: " + "; ".join(erros))
        print("corte no meio: FALHOU (" + "; ".join(erros) + ")")
    else:
        print(f"corte no meio: código 3 em {saiu_em:.3f} s, sem imagem nem .parcial")


def caso_stdin_aberto(binario_render, raiz, falhas, limpar=False):
    pasta = os.path.join(raiz, "stdin_aberto_limpo" if limpar else "stdin_aberto")
    cena, gltf, binario, png = cena_com(256, 256, AMOSTRAS_ANDAMENTO, limpar)
    caminho = gravar(pasta, cena, gltf, binario, png)
    saida = os.path.join(pasta, "saida.png")
    with open(os.path.join(pasta, "stdout.txt"), "w", encoding="utf-8") as fo, \
            open(os.path.join(pasta, "stderr.txt"), "w", encoding="utf-8") as fe:
        p = subprocess.Popen([binario_render, caminho, "--saida", saida, "--andamento", "--sair-com-o-pai",
                              "--silencioso"], stdin=subprocess.PIPE, stdout=fo, stderr=fe)
        try:
            codigo = p.wait(timeout=TEMPO_LIMITE)
        except subprocess.TimeoutExpired:
            p.kill()
            p.wait()
            codigo = None
    p.stdin.close()
    with open(os.path.join(pasta, "stdout.txt"), encoding="utf-8") as f:
        linhas = f.read().splitlines()
    erros = []
    if codigo != 0:
        erros.append(f"código {codigo}, esperado 0 com o stdin aberto")
    if not os.path.exists(saida):
        erros.append("sem imagem")
    if not linhas or linhas[-1] != "andamento 1.000":
        erros.append("não terminou em andamento 1.000")
    if limpar and (len(linhas) < 2 or linhas[-2] != "limpando"):
        erros.append("sem 'limpando' logo antes do andamento 1.000 final")
    if erros:
        falhas.append("stdin aberto: " + "; ".join(erros))
        print("stdin aberto: FALHOU (" + "; ".join(erros) + ")")
    else:
        print("stdin aberto: código 0, imagem gravada, termina em andamento 1.000")


def testes_do_andamento(binario_render):
    """Os casos de --andamento e --sair-com-o-pai. Devolve a lista de falhas."""
    falhas = []
    with tempfile.TemporaryDirectory(prefix="teste_andamento_") as raiz:
        caso_sem_opcao(binario_render, raiz, falhas)
        caso_andamento(binario_render, raiz, falhas, limpar=False)
        caso_andamento(binario_render, raiz, falhas, limpar=True)
        caso_corte_no_meio(binario_render, raiz, falhas)
        caso_stdin_aberto(binario_render, raiz, falhas)
        caso_stdin_aberto(binario_render, raiz, falhas, limpar=True)
    return falhas


def caso_so_para_a_camera(binario_render, raiz, falhas):
    """O nó com `extras.so_para_a_camera: true` é um caso certo: o programa tem de dar código 0."""
    cena, gltf, binario, png = cena_minima()
    gltf["nodes"][0]["extras"] = {"so_para_a_camera": True}
    pasta = os.path.join(raiz, "so_para_a_camera")
    caminho = gravar(pasta, cena, gltf, binario, png)
    resultado = rodar(binario_render, pasta, caminho)
    if resultado is None:
        falhas.append("so_para_a_camera: caso certo travou")
        print("so_para_a_camera: TRAVOU")
    elif resultado[0] != 0:
        falhas.append(f"so_para_a_camera: caso certo deu código {resultado[0]}: {ultima_linha(resultado[1])}")
        print(f"so_para_a_camera: código {resultado[0]} ({ultima_linha(resultado[1])})")
    else:
        print("so_para_a_camera: código 0 (caso certo)")


def main():
    if len(sys.argv) != 2:
        raise SystemExit(__doc__)
    binario_render = sys.argv[1]
    falhas = []
    with tempfile.TemporaryDirectory(prefix="teste_leitor_") as raiz:
        cena, gltf, binario, png = cena_minima()
        caminho = gravar(os.path.join(raiz, "certo"), cena, gltf, binario, png)
        resultado = rodar(binario_render, os.path.join(raiz, "certo"), caminho)
        if resultado is None:
            falhas.append("caso certo: travou")
            print("caso certo: TRAVOU")
        elif resultado[0] != 0:
            falhas.append(f"caso certo: código {resultado[0]}: {ultima_linha(resultado[1])}")
            print(f"caso certo: código {resultado[0]} ({ultima_linha(resultado[1])})")
        else:
            print("caso certo: código 0")
        for nome, trecho in ESTRAGOS:
            pasta = os.path.join(raiz, nome)
            g, b, p = estragar(nome, gltf, binario, png)
            caminho = gravar(pasta, cena, g, b, p)
            resultado = rodar(binario_render, pasta, caminho)
            if resultado is None:
                falhas.append(f"{nome}: travou (mais de {TEMPO_LIMITE} s)")
                print(f"{nome}: TRAVOU")
            elif not a_mensagem_certa(resultado, trecho):
                falhas.append(f"{nome}: esperado código 1 com {trecho!r}; veio código {resultado[0]}: {ultima_linha(resultado[1])}")
                print(f"{nome}: FALHOU (código {resultado[0]}: {ultima_linha(resultado[1])})")
            else:
                print(f"{nome}: código 1 | {trecho}")
        for nome, trecho in ESTRAGOS_CEU:
            pasta = os.path.join(raiz, nome)
            c, h = estragar_ceu(nome, cena)
            caminho = gravar(pasta, c, gltf, binario, png, h)
            resultado = rodar(binario_render, pasta, caminho)
            if resultado is None:
                falhas.append(f"{nome}: travou (mais de {TEMPO_LIMITE} s)")
                print(f"{nome}: TRAVOU")
            elif not a_mensagem_certa(resultado, trecho):
                falhas.append(f"{nome}: esperado código 1 com {trecho!r}; veio código {resultado[0]}: {ultima_linha(resultado[1])}")
                print(f"{nome}: FALHOU (código {resultado[0]}: {ultima_linha(resultado[1])})")
            else:
                print(f"{nome}: código 1 | {trecho}")
        caso_so_para_a_camera(binario_render, raiz, falhas)
    falhas += testes_do_andamento(binario_render)
    if falhas:
        print("FALHOU:")
        for f in falhas:
            print("  " + f)
        sys.exit(1)
    total = len(ESTRAGOS) + len(ESTRAGOS_CEU)
    print(f"ok: o leitor recusa os {total} estragos com código 1 e mensagem, e aceita os casos certos")


if __name__ == "__main__":
    main()
