#!/usr/bin/env python3
"""Confere as imagens da prova do Cycles, só com a biblioteca padrão do Python.

Uso:
  confere_imagem.py lateralidade imagem.png   # vermelho tem de ficar à direita do azul
  confere_imagem.py cozinha imagem.png        # a cozinha não pode sair vazia, chapada ou preta
  confere_imagem.py ceu para_o_sol.json oposto.json   # métricas: o céu é mais claro na direção do sol
  confere_imagem.py comparar a.png b.png      # Linux x Windows: média, pixels e blocos 16x16 dentro dos limites
  confere_imagem.py texturas imagem.png       # cena --texturas (640x360): cor de cada placa, relevo, rugosidade e valores medidos
  confere_imagem.py projeto imagem.png        # foto final do projeto (1280x720): portas e piso com textura visível
  confere_imagem.py seis-direcoes imagem.png y|x  # foto 360° (2:1) da cena --seis-direcoes: cores no lugar, sem espelho, sem emenda
  confere_imagem.py teto-360 com.m.json sem.m.json com.png sem.png  # foto 360° com e sem o teto só para a câmera (512x256)

Lê PNG 8 bits RGB (e, no modo `ceu`, o JSON de métricas) sem entrelaçamento (o que o axiordos-render grava). Sai com código 1 se falhar.
"""
import colorsys
import json
import struct
import math
import sys
import zlib

# Modo `comparar` (Linux x Windows). A semente é a mesma, então só arredondamento e versão de biblioteca
# mudam o resultado. Reprova só acima do limite: exatamente no limite passa.
# Medida real, 31/12/2026, run 53004758146: cozinha 1280x720 com 64 amostras, Linux x Windows: média 0,000,
# nenhum pixel acima do limiar e pior bloco 0,012. A folga acima dessa medida é para troca de versão de biblioteca.
LIMITE_DIFERENCA_MEDIA = 0.5  # média da diferença absoluta por canal, escala 0 a 255
LIMIAR_PIXEL = 24  # um pixel conta como diferente se algum canal difere mais que isso
LIMITE_FRACAO_PIXELS = 0.001  # fração máxima de pixels diferentes (0,1%)
# Por bloco: o ruído se espalha e se cancela na média do bloco; uma peça que sumiu se concentra.
LIMITE_BLOCO = 2.0  # diferença entre as médias de um bloco, por canal (vale o pior canal do pior bloco)
TAMANHO_BLOCO = 16  # lado do bloco em pixels; os da borda direita e de baixo podem ser menores


def ler_png(caminho):
    with open(caminho, "rb") as f:
        dados = f.read()
    if dados[:8] != b"\x89PNG\r\n\x1a\n":
        raise SystemExit(f"{caminho}: não é PNG")
    pos, idat, largura, altura = 8, b"", 0, 0
    while pos < len(dados):
        tam, tipo = struct.unpack(">I4s", dados[pos : pos + 8])
        corpo = dados[pos + 8 : pos + 8 + tam]
        if tipo == b"IHDR":
            largura, altura, prof, cor, _, _, entrelacado = struct.unpack(">IIBBBBB", corpo)
            if (prof, cor, entrelacado) != (8, 2, 0):
                raise SystemExit("só PNG RGB de 8 bits sem entrelaçamento é suportado")
        elif tipo == b"IDAT":
            idat += corpo
        pos += 12 + tam
    bruto = zlib.decompress(idat)
    passo = largura * 3
    linhas, anterior = [], bytearray(passo)
    for y in range(altura):
        base = y * (passo + 1)
        filtro, atual = bruto[base], bytearray(bruto[base + 1 : base + 1 + passo])
        for i in range(passo):
            a = atual[i - 3] if i >= 3 else 0
            b = anterior[i]
            c = anterior[i - 3] if i >= 3 else 0
            if filtro == 1:
                atual[i] = (atual[i] + a) & 255
            elif filtro == 2:
                atual[i] = (atual[i] + b) & 255
            elif filtro == 3:
                atual[i] = (atual[i] + ((a + b) >> 1)) & 255
            elif filtro == 4:
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                pred = a if pa <= pb and pa <= pc else (b if pb <= pc else c)
                atual[i] = (atual[i] + pred) & 255
            elif filtro != 0:
                raise SystemExit(f"filtro PNG desconhecido: {filtro}")
        linhas.append(atual)
        anterior = atual
    return largura, altura, linhas


def lateralidade(caminho):
    w, h, linhas = ler_png(caminho)
    xs_verm, xs_azul = [], []
    for y in range(h):
        linha = linhas[y]
        for x in range(w):
            r, g, b = linha[x * 3 : x * 3 + 3]
            if r > 120 and g < 60 and b < 60:
                xs_verm.append(x)
            elif b > 120 and r < 60 and g < 60:
                xs_azul.append(x)
    minimo = w * h // 200  # pelo menos 0,5% da imagem de cada cor
    if len(xs_verm) < minimo or len(xs_azul) < minimo:
        raise SystemExit(f"não achei as duas caixas (vermelho={len(xs_verm)}, azul={len(xs_azul)})")
    cv, ca = sum(xs_verm) / len(xs_verm), sum(xs_azul) / len(xs_azul)
    print(f"centro x do vermelho={cv:.0f}, do azul={ca:.0f}, largura={w}")
    if not cv > ca + w * 0.1:
        raise SystemExit("FALHOU: o vermelho (+X) não está à direita do azul (-X): imagem espelhada?")
    print("ok: a imagem não está espelhada")
    # De cabeça para baixo? O piso (cinza claro) se estende da base das caixas para perto da câmera,
    # logo o centro dele fica ABAIXO do centro das caixas.
    ys_caixas, ys_piso = [], []
    for y in range(h):
        linha = linhas[y]
        for x in range(w):
            r, g, b = linha[x * 3 : x * 3 + 3]
            if (r > 120 and g < 60 and b < 60) or (b > 120 and r < 60 and g < 60):
                ys_caixas.append(y)
            elif r > 150 and abs(r - g) < 12 and abs(g - b) < 12:
                ys_piso.append(y)
    if len(ys_piso) < w * h // 50:
        raise SystemExit("FALHOU: não achei o piso na imagem")
    cc, cp = sum(ys_caixas) / len(ys_caixas), sum(ys_piso) / len(ys_piso)
    print(f"centro y das caixas={cc:.0f}, do piso={cp:.0f}, altura={h}")
    if not cp > cc:
        raise SystemExit("FALHOU: o piso não está abaixo das caixas: imagem de cabeça para baixo?")
    print("ok: a imagem não está de cabeça para baixo")


def cozinha(caminho):
    w, h, linhas = ler_png(caminho)
    soma = soma2 = n = 0
    for linha in linhas:
        for i in range(0, w * 3, 3):
            v = (linha[i] * 299 + linha[i + 1] * 587 + linha[i + 2] * 114) // 1000
            soma += v
            soma2 += v * v
            n += 1
    media = soma / n
    desvio = (soma2 / n - media * media) ** 0.5
    print(f"{w}x{h}, luminância média={media:.1f}, desvio={desvio:.1f}")
    if not 40 <= media <= 235:
        raise SystemExit("FALHOU: imagem preta ou estourada")
    if desvio < 12:
        raise SystemExit("FALHOU: imagem chapada (sem formas)")
    print("ok: a cozinha tem formas e exposição plausíveis")


def ceu(metricas_sol, metricas_oposto):
    import json

    a = json.load(open(metricas_sol))["luminancia_media_linear"]
    b = json.load(open(metricas_oposto))["luminancia_media_linear"]
    print(f"luminância do céu olhando para o sol={a:.2f}, para o lado oposto={b:.2f}")
    if not a > b * 1.5:
        raise SystemExit("FALHOU: o céu não está mais claro na direção do sol: azimute do céu girado/espelhado?")
    print("ok: o céu acompanha a direção do sol")


def fotometria(metricas_sol, metricas_ceu):
    """O centro do piso fosco (cor linear 0,5) tem de sair nas contas do Realista, ±8%.

    Só sol (50.000 lux a 60 graus): 50.000 · sen 60° · 0,5 / π = 6.891,6 cd/m². Só céu de 1000 cd/m²
    (o céu cobre o hemisfério): 1000 · 0,5 = 500 cd/m². O valor medido é o do ponto --medir do centro.
    """
    import json
    import math

    esperado_sol = 50_000 * math.sin(math.radians(60)) * 0.5 / math.pi
    esperado_ceu = 1000 * 0.5
    for nome, caminho, esperado in (
        ("sol", metricas_sol, esperado_sol),
        ("céu", metricas_ceu, esperado_ceu),
    ):
        for canal, medido in zip("RGB", json.load(open(caminho))["pontos"][0]["cd_m2"]):
            erro = (medido - esperado) / esperado
            print(f"{nome}, canal {canal}: centro do piso={medido:.1f} cd/m², esperado={esperado:.1f}, erro={erro * 100:+.2f}%")
            if abs(erro) > 0.08:
                raise SystemExit(f"FALHOU: {nome}, canal {canal}, fora de ±8% do valor das contas")
    print("ok: o piso fosco sai com a luminância das contas, sol e céu")


def fotometria_vidro(metricas_liso, metricas_textura):
    """A placa de vidro da prova (sol a 60 graus, piso fosco), liso e textura, nos três canais.

    Pontos (640x360): 420,180 é o piso livre; 320,180 é o piso visto pela placa; 320,228 é a mancha da luz
    que passou pela placa. IOR 1,5; F é o Fresnel não polarizado, (rs² + rp²) / 2, a 30 e a 0 graus.
    Mancha/livre = (1 − F(30°))², ±2% e igual nos três canais (a sombra passa só com a perda do Fresnel).
    Pela placa/livre = (1 − F(0°))² · (cor linear · 0,8)², ±3% por canal (a cor linear de sRGB 200, 120, 60).
    """
    import json
    import math

    def fresnel(graus, n=1.5):
        ti = math.radians(graus)
        tt = math.asin(math.sin(ti) / n)
        ci, ct = math.cos(ti), math.cos(tt)
        rs = (ci - n * ct) / (ci + n * ct)
        rp = (n * ci - ct) / (n * ci + ct)
        return (rs * rs + rp * rp) / 2

    def linear(c):
        s = c / 255
        return s / 12.92 if s <= 0.04045 else ((s + 0.055) / 1.055) ** 2.4

    cor = [linear(c) for c in (200, 120, 60)]
    esperado_mancha = (1 - fresnel(30)) ** 2
    esperado_placa = [(1 - fresnel(0)) ** 2 * (c * 0.8) ** 2 for c in cor]
    falhas = []
    for nome, caminho in (("liso", metricas_liso), ("textura", metricas_textura)):
        pontos = {(p["x"], p["y"]): p["cd_m2"] for p in json.load(open(caminho))["pontos"]}
        livre, placa, mancha = pontos[(420, 180)], pontos[(320, 180)], pontos[(320, 228)]
        for k, canal in enumerate("RGB"):
            razao = mancha[k] / livre[k]
            erro = (razao - esperado_mancha) / esperado_mancha
            print(f"{nome}, mancha/livre, canal {canal}: {razao:.5f}, esperado {esperado_mancha:.5f}, erro={erro * 100:+.2f}%")
            if abs(erro) > 0.02:
                falhas.append(f"{nome}, mancha, canal {canal}, fora de ±2%")
            razao = placa[k] / livre[k]
            erro = (razao - esperado_placa[k]) / esperado_placa[k]
            print(f"{nome}, pela placa/livre, canal {canal}: {razao:.5f}, esperado {esperado_placa[k]:.5f}, erro={erro * 100:+.2f}%")
            if abs(erro) > 0.03:
                falhas.append(f"{nome}, pela placa, canal {canal}, fora de ±3%")
    if falhas:
        raise SystemExit("FALHOU: " + "; ".join(falhas))
    print("ok: a placa de vidro sai com as contas de Fresnel, liso e textura, nos três canais")


def fotometria_luzes(metricas_pontual, metricas_spot, metricas_fita):
    """Cada luz sozinha sobre o piso fosco (cor linear 0,5) tem de sair nas contas, ±5% (±10% fora do eixo).

    Pontual de 1000 lm a 2 m: E = 1000/(4π·2²) lux no centro. Spot de 1000 lm, 60 graus, suavidade 0,4, a 2 m:
    I = 1000/(2π(1 − cos 30°)) cd; no centro E = I/2²; a 30° do eixo (1,1547 m do centro), perfil 0,5 e
    E = 0,5 · I · cos³30° / 2². A pontual a 30° tem E = I · cos³30° / 2². Fita de 1 m com 1000 lm, a 2 m, emitindo para baixo: J0 = 1000/π cd/m e
    E = ∫ 4·J0/(4 + s²)² ds, de s = −0,5 a 0,5 m (integral numérica aqui). Luminância = E · 0,5/π cd/m².
    Os pontos da imagem: 0 é o centro do piso; 1 é o ponto de 30° (em 640x360 é o pixel 415,180).
    """
    import json
    import math

    def medido(caminho, indice):
        return json.load(open(caminho))["pontos"][indice]["cd_m2"]

    def luminancia(e_lux):
        return e_lux * 0.5 / math.pi

    i_pontual = 1000 / (4 * math.pi)
    e_pontual = i_pontual / 4
    cos30 = math.cos(math.radians(30))
    i_spot = 1000 / (2 * math.pi * (1 - cos30))
    e_spot_centro = i_spot / 4
    e_spot_30 = 0.5 * i_spot * cos30**3 / 4

    # Fita: integral numérica (regra do trapézio, 2000 passos) de 4·J0/(4 + s²)², com J0 = 1000/π.
    j0 = 1000 / math.pi
    passos = 2000
    h = 1.0 / passos
    soma = 0.0
    for k in range(passos + 1):
        s = -0.5 + k * h
        peso = 0.5 if k in (0, passos) else 1.0
        soma += peso * 4 * j0 / (4 + s * s) ** 2
    e_fita = soma * h

    casos = [
        ("pontual, centro", metricas_pontual, 0, luminancia(e_pontual), 0.05),
        ("pontual, 30 graus", metricas_pontual, 1, luminancia(i_pontual * cos30**3 / 4), 0.10),
        ("spot, centro", metricas_spot, 0, luminancia(e_spot_centro), 0.05),
        ("spot, 30 graus", metricas_spot, 1, luminancia(e_spot_30), 0.10),
        ("fita, centro", metricas_fita, 0, luminancia(e_fita), 0.05),
    ]
    for nome, caminho, indice, esperado, tolerancia in casos:
        for canal, valor in zip("RGB", medido(caminho, indice)):
            erro = (valor - esperado) / esperado
            print(f"{nome}, canal {canal}: medido={valor:.3f} cd/m², esperado={esperado:.3f}, erro={erro * 100:+.2f}%")
            if abs(erro) > tolerancia:
                raise SystemExit(f"FALHOU: {nome}, canal {canal}, fora de ±{tolerancia * 100:.0f}% das contas")
    print("ok: cada luz sai com a fotometria das contas (pontual, spot e fita)")


# Modo `noite` (C3b): a cena de noite da cozinha de teste (`--noite`). Os pontos são pixels fixos,
# calculados pela câmera do JSON; o modo `noite-pontos` imprime quais são, para o --medir.
def _vetor(a, b, op):
    return [op(x, y) for x, y in zip(a, b)]


def _produto_escalar(a, b):
    return sum(x * y for x, y in zip(a, b))


def _produto_vetorial(a, b):
    return [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]


def _unitario(v):
    n = sum(x * x for x in v) ** 0.5
    return [x / n for x in v]


def _pixel_da_camera(cena, ponto, largura, altura, dentro=True):
    """Pixel (x, y) de um ponto glTF pela câmera do JSON, ou None se fica fora do quadro.
    Com `dentro=False`, devolve o pixel (real) mesmo fora do quadro (só não atrás da câmera)."""
    import math

    cam = cena["camera"]
    f = _unitario(_vetor(cam["alvo"], cam["olho"], lambda a, b: a - b))
    r = _unitario(_produto_vetorial(f, cam["cima"]))
    u = _produto_vetorial(r, f)
    d = _vetor(ponto, cam["olho"], lambda a, b: a - b)
    z = _produto_escalar(d, f)
    if z <= 0:
        return None
    tg = math.tan(math.radians(cam["projecao"]["campo_de_visao_graus"]) / 2)
    x = _produto_escalar(d, r) / (z * tg * largura / altura)
    y = _produto_escalar(d, u) / (z * tg)
    if not dentro:
        return ((1 + x) / 2 * largura, (1 - y) / 2 * altura)
    px, py = int((1 + x) / 2 * largura), int((1 - y) / 2 * altura)
    return (px, py) if 0 <= px < largura and 0 <= py < altura else None


def _com_margem(p, largura, altura, margem=8):
    """A janela de 11 x 11 do --medir cabe no quadro com a margem dada (sem cortar a borda)."""
    return margem <= p[0] < largura - margem and margem <= p[1] < altura - margem


def _relativo(ponto, origem):
    """Ponto glTF menos a origem do modelo (o JSON da cena é relativo a ela)."""
    return [a - b for a, b in zip(ponto, origem)]


def noite_pontos(caminho_cena):
    """Os pixels fixos da conferência da noite, para o --medir do adaptador.

    Devolve um JSON com nome -> [x, y] (pixel) e, à parte, `direta_piso_globo` (cd/m², a luz direta
    da pontual de 800 lm no piso visível mais perto do globo). Medidas em glTF (metros), como em
    crates/render-cena/src/noite.rs: espelho em x = 0, z de -1,3 a -2,1 e y de 0,9 a 1,9; porta de
    vidro em z -1,208 a -1,2, x de 2,0 a 2,7, y de 0 a 2,1; globo centrado em (1,9; 2,3; -1,5).
    """
    import json
    import math

    cena = json.load(open(caminho_cena))
    largura, altura = cena["saida"]["largura"], cena["saida"]["altura"]
    # O JSON é relativo à origem do modelo: o alvo da câmera (700, 300, 1150) mm arredondado para
    # 1000 mm em cada eixo, (1; 1; 0) m em glTF.
    origem = [1.0, 1.0, 0.0]
    cam = cena["camera"]["olho"]  # relativo à origem

    def px(ponto):
        return _pixel_da_camera(cena, _relativo(ponto, origem), largura, altura)

    alvos = {
        "espelho": [0.003, 1.4, -1.7],
        "parede_espelho": [0.003, 1.4, -2.5],
    }
    pontos = {}
    for nome, ponto in alvos.items():
        p = px(ponto)
        if p is None:
            raise SystemExit(f"FALHOU: {nome} fora do quadro")
        pontos[nome] = list(p)
    # Parede sob a fita, fora da caixa projetada da porta de vidro (que a taparia nas duas imagens).
    vidro = []
    for i in range(0, 11):
        for j in range(0, 11):
            q = _pixel_da_camera(cena, _relativo([2.0 + 0.07 * i, 2.1 * j / 10, -1.204], origem), largura, altura, dentro=False)
            if q is not None:
                vidro.append(q)
    if not vidro:
        raise SystemExit("FALHOU: a porta de vidro não aparece no quadro")
    x0v, x1v = min(v[0] for v in vidro), max(v[0] for v in vidro)
    y0v, y1v = min(v[1] for v in vidro), max(v[1] for v in vidro)
    melhor = None
    for i in range(0, 17):
        for j in range(0, 9):
            ponto = [0.92 + 0.05 * i, 1.0 + 0.075 * j, 0.0]
            p = px(ponto)
            if p is None or not _com_margem(p, largura, altura):
                continue
            if x0v - 3 <= p[0] <= x1v + 3 and y0v - 3 <= p[1] <= y1v + 3:
                continue
            alvo = px([1.3, 1.2, 0.0])
            dist = (p[0] - alvo[0]) ** 2 + (p[1] - alvo[1]) ** 2 if alvo else 0
            if melhor is None or dist < melhor[0]:
                melhor = (dist, p)
    if melhor is None:
        # Com a câmera do contrato, a parede sob a fita fica atrás da porta de vidro (ver c3b-testes.txt):
        # o ponto é o da fita, e a conferência usa a luminância com o vidro.
        alvo = px([1.3, 1.2, 0.0])
        if alvo is None:
            raise SystemExit("FALHOU: a parede sob a fita não aparece no quadro")
        melhor = (0, alvo)
    pontos["parede_fita"] = list(melhor[1])

    # Piso sob o globo: o piso visível mais perto do pé do globo (1,9; 0; -1,5).
    pe = [1.9, 0.0, -1.5]
    melhor = None
    for i in range(0, 73):
        for j in range(0, 61):
            ponto = [0.0 + 0.05 * i, 0.0, -0.05 * j]
            p = px(ponto)
            if p is None or not _com_margem(p, largura, altura):
                continue
            r = math.hypot(ponto[0] - pe[0], ponto[2] - pe[2])
            if melhor is None or r < melhor[0]:
                melhor = (r, p, ponto)
    if melhor is None:
        raise SystemExit("FALHOU: nenhum piso perto do globo aparece no quadro")
    pontos["piso_globo"] = list(melhor[1])
    r, h = melhor[0], 2.3
    d2 = h * h + r * r
    intensidade = 800 / (4 * math.pi)  # 800 lm, luz pontual: I = Φ/4π
    pontos["direta_piso_globo"] = intensidade * h / d2**1.5 * 0.5 / math.pi

    # Piso atrás do vidro: o piso cujo raio da câmera cruza a porta (plano z -1,204; x de 2,0 a
    # 2,7 e y de 0 a 2,1, em glTF) e que aparece mais perto do centro da porta. Mesmo pixel com e
    # sem vidro.
    zg = -1.204
    centro_da_porta = px([2.35, 1.05, zg])
    melhor = None
    for i in range(0, 181):
        x = 0.02 * i
        for j in range(0, 151):
            z = -0.02 * j
            if z <= zg:
                continue
            t = (zg - cam[2]) / (z - cam[2])
            if not (0 < t < 1):
                continue
            xc = cam[0] + t * (x - origem[0] - cam[0])
            yc = cam[1] + t * (0.0 - origem[1] - cam[1])
            if not (2.0 <= xc + origem[0] <= 2.7 and 0.0 <= yc + origem[1] <= 2.1):
                continue
            p = px([x, 0.0, z])
            if p is None or not _com_margem(p, largura, altura):
                continue
            dist = (p[0] - centro_da_porta[0]) ** 2 + (p[1] - centro_da_porta[1]) ** 2
            if melhor is None or dist < melhor[0]:
                melhor = (dist, p)
    if melhor is None:
        raise SystemExit("FALHOU: nenhum piso atrás da porta aparece no quadro")
    pontos["piso_atras_vidro"] = list(melhor[1])
    # Reflexo no espelho: a parede clara em (455,150) e a janela escura em (505,150), em 640x360.
    # Em outro tamanho, escala pela largura.
    escala = largura / 640
    pontos["reflexo_parede"] = [round(455 * escala), round(150 * escala)]
    pontos["reflexo_janela"] = [round(505 * escala), round(150 * escala)]
    pontos["porta_no_espelho"] = [round(485 * escala), round(130 * escala)]
    return pontos


def _media_e_desvio_luma(linhas, cx, cy, meia):
    valores = []
    for y in range(cy - meia, cy + meia + 1):
        linha = linhas[y]
        for x in range(cx - meia, cx + meia + 1):
            r, g, b = linha[x * 3], linha[x * 3 + 1], linha[x * 3 + 2]
            valores.append(0.2126 * r + 0.7152 * g + 0.0722 * b)
    media = sum(valores) / len(valores)
    desvio = (sum((v - media) ** 2 for v in valores) / len(valores)) ** 0.5
    return media, desvio


# Valores medidos da cena de noite (31/12/2026, 640x360, 64 amostras, EV 7, cena de
# `cena_do_projeto_de_exemplo`, vidro com a cor [204, 226, 235]), em cd/m². O fator de tolerância
# é de ±10%. Medidos depois de olhar a imagem (ver c3b-testes.txt).
# Remedidos em 31/12/2026 com o adaptador do commit 78cfcd8 (vidro com a cor da luz pelo caminho,
# que deixa a luz passar pelo vidro na sombra). Antes (adaptador anterior): piso do globo 36,2,
# razão do vidro 0,446, diferença do globo 4,858. Motivo: a sombra do vidro agora é só a perda do
# Fresnel, então entra mais luz pela porta e pelos rebatimentos.
# A parede da fita é medida nos três canais (RGB), porque a fita é de 4000 K. Medida em 31/12/2026
# (640x360, 64 amostras, EV 7), com o vidro novo (cor do adaptador de 31/12/2026, commit 78cfcd8).
NOITE_MEDIDO = {
    "parede_fita": [82.967, 78.676, 48.655],
    "piso_globo": 37.1,
}
# Razão do piso atrás da porta, com e sem o vidro (mesmo pixel), medida em 31/12/2026 com a regra nova do vidro: 0,470.
# A razão é medida, com tolerância de ±10%, e tem de ficar entre 0,3 e 0,95.
VIDRO_MEDIDO_RAZAO = 0.470
# Diferença do piso do globo, com e sem a sombra, medida em 31/12/2026 com a regra nova do vidro:
# 5,050 cd/m² (direta 1,849). Tolerância de ±15%.
GLOBO_MEDIDO_DIFERENCA = 5.050


# Porta de vidro refletida no espelho (pixel 485,130 em 640x360, janela 11x11): a faixa azulada. Medida
# em 31/12/2026 com a regra nova do vidro, semente 0 (1,946) e semente 7 (1,872): média 1,909. A razão é
# (azul/vermelho da porta refletida) ÷ (azul/vermelho da parede refletida, em 455,150). Tolerância ±10%.
PORTA_NO_ESPELHO_MEDIDO = 1.909


def porta_no_espelho(caminho_pontos, base):
    import json

    pontos = json.load(open(caminho_pontos))

    def canais(nome):
        x, y = pontos[nome]
        for p in json.load(open(base))["pontos"]:
            if p["x"] == x and p["y"] == y:
                return p["cd_m2"]
        raise SystemExit(f"FALHOU: {nome} não está em {base}")

    porta = canais("porta_no_espelho")
    parede = canais("reflexo_parede")
    razao = (porta[2] / porta[0]) / (parede[2] / parede[0])
    erro = (razao - PORTA_NO_ESPELHO_MEDIDO) / PORTA_NO_ESPELHO_MEDIDO
    print(f"espelho, porta refletida: azul/vermelho ÷ parede refletida = {razao:.3f} "
          f"(medido {PORTA_NO_ESPELHO_MEDIDO:.3f}, erro={erro * 100:+.2f}%)")
    if abs(erro) > 0.10:
        return ["espelho: a porta refletida fora de ±10% do valor medido (a faixa azul sumiu?)"]
    return []


def noite(caminho_pontos, base, sem_vidro, globo_sombra, caminho_png, limpa=False):
    import json

    pontos = json.load(open(caminho_pontos))

    def medido(caminho, nome):
        x, y = pontos[nome]
        for p in json.load(open(caminho))["pontos"]:
            if p["x"] == x and p["y"] == y:
                return p["cd_m2"][1]
        raise SystemExit(f"FALHOU: {nome} não está em {caminho}")

    def medido_canais(caminho, nome):
        x, y = pontos[nome]
        for p in json.load(open(caminho))["pontos"]:
            if p["x"] == x and p["y"] == y:
                return p["cd_m2"]
        raise SystemExit(f"FALHOU: {nome} não está em {caminho}")

    falhas = []
    for nome, referencia in NOITE_MEDIDO.items():
        if referencia is None:
            continue
        if isinstance(referencia, list):
            canais, refs, valores = "RGB", referencia, medido_canais(base, nome)
        else:
            canais, refs, valores = "G", [referencia], [medido_canais(base, nome)[1]]
        for canal, valor, ref in zip(canais, valores, refs):
            erro = (valor - ref) / ref
            print(f"{nome}, canal {canal}: medido={valor:.3f} cd/m², referência={ref:.3f}, erro={erro * 100:+.2f}%")
            if abs(erro) > 0.10:
                falhas.append(f"{nome}, canal {canal}, fora de ±10% da referência")
    # Vidro: o piso atrás da porta, com e sem o vidro (mesmo pixel). A razão tem de ficar entre 0,3
    # e 0,95 e no valor medido ±10%.
    razao = medido(base, "piso_atras_vidro") / medido(sem_vidro, "piso_atras_vidro")
    erro_vidro = (razao - VIDRO_MEDIDO_RAZAO) / VIDRO_MEDIDO_RAZAO
    print(f"vidro: piso atrás da porta com/sem = {razao:.3f} (medido {VIDRO_MEDIDO_RAZAO:.3f}, "
          f"erro={erro_vidro * 100:+.2f}%)")
    if not 0.3 <= razao <= 0.95:
        falhas.append("vidro: razão fora de 0,30 a 0,95")
    if abs(erro_vidro) > 0.10:
        falhas.append("vidro: razão fora de ±10% do valor medido")
    # Espelho: a média do espelho chega a 5% da parede ao lado, e a imagem tem desvio (não é lisa).
    espelho = medido(base, "espelho")
    parede = medido(base, "parede_espelho")
    print(f"espelho: {espelho:.3f} cd/m² contra parede {parede:.3f} ({espelho / parede * 100:.1f}%)")
    if espelho < 0.05 * parede:
        falhas.append("espelho: menos de 5% da parede ao lado")
    largura, altura, linhas = ler_png(caminho_png)
    ex, ey = pontos["espelho"]
    media, desvio = _media_e_desvio_luma(linhas, ex, ey, 5)
    print(f"espelho na imagem: luma média={media:.1f}, desvio={desvio:.1f}")
    # Com limpeza (--limpa) a superfície fica lisa de fato: o teste de janela lisa só vale para a imagem ruidosa.
    if desvio < 3.0 and not limpa:
        falhas.append("espelho: a janela é lisa (sem imagem)")
    # Espelho com rugosidade 1 vira borrão: o reflexo da parede clara tem de ser pelo menos 3 vezes
    # o reflexo da janela escura (com rugosidade 0 as duas ficam bem separadas).
    refletida_parede = medido(base, "reflexo_parede")
    refletida_janela = medido(base, "reflexo_janela")
    print(f"espelho refletido: parede {refletida_parede:.3f}, janela {refletida_janela:.3f} "
          f"({refletida_parede / refletida_janela:.2f} vez)")
    if refletida_parede < 3 * refletida_janela:
        falhas.append("espelho: o reflexo da parede não é 3 vezes o da janela (rugosidade?)")
    # Prova de "Is Singular Ray": o vidro tem de estar tingido no reflexo perfeito. Sem o ponto em
    # noite-pontos, a conferência reprova (não pula).
    if "porta_no_espelho" not in pontos:
        falhas.append("espelho: falta o ponto da porta refletida em noite-pontos")
    else:
        falhas += porta_no_espelho(caminho_pontos, base)
    # Globo: tirar a sombra devolve a luz direta da pontual (`direta_piso_globo`, em noite-pontos)
    # e também os rebatimentos dela nas paredes claras (ganho 1/(1−ρ), que passa de 3 numa sala
    # fechada com ρ perto de 0,7). Por isso a diferença não é só a direta: ela tem de ser pelo
    # menos 0,8 vez a direta (prova que a luz sai do globo) e ficar no valor medido ±15%.
    aceso = medido(base, "piso_globo")
    sombra = medido(globo_sombra, "piso_globo")
    direta = pontos["direta_piso_globo"]
    diferenca = aceso - sombra
    erro_globo = (diferenca - GLOBO_MEDIDO_DIFERENCA) / GLOBO_MEDIDO_DIFERENCA
    print(f"globo: sem sombra={aceso:.3f}, com sombra={sombra:.3f}, diferença={diferenca:.3f} "
          f"(medida {GLOBO_MEDIDO_DIFERENCA:.3f}, erro={erro_globo * 100:+.2f}%; "
          f"direta da pontual {direta:.3f}, razão {diferenca / direta:.2f})")
    if diferenca < 0.8 * direta:
        falhas.append("globo: a diferença com e sem sombra é menor que 0,8 vez a luz direta da pontual")
    if abs(erro_globo) > 0.15:
        falhas.append("globo: a diferença com e sem sombra fora de ±15% do valor medido")
    if falhas:
        raise SystemExit("FALHOU: " + "; ".join(falhas))
    print("ok: vidro, espelho e globo conferem na cena de noite")


# AgX e sRGB: cópia de `tom::agx` e `tom::codificar_srgb` (vista3d/src/realista/tom.rs), com as mesmas
# constantes e a mesma sequência. Serve para conferir o PNG do adaptador contra os `pontos` medidos.
AGX_INSET = [
    [0.842479062, 0.0784336, 0.079223745],
    [0.042328242, 0.87846864, 0.07916613],
    [0.042375654, 0.0784336, 0.879143],
]
AGX_OUTSET = [
    [1.196879, -0.09802088, -0.09902974],
    [-0.05289685, 1.1519031, -0.09896118],
    [-0.052971635, -0.09804345, 1.1510737],
]
AGX_EV_MINIMO = -12.47393
AGX_EV_MAXIMO = 4.026069


def _mat_vec(m, v):
    return [sum(m[i][k] * v[k] for k in range(3)) for i in range(3)]


def _contraste_agx(x):
    x2 = x * x
    x4 = x2 * x2
    return (15.5 * x4 * x2 - 40.14 * x4 * x + 31.96 * x4 - 6.868 * x2 * x + 0.4298 * x2
            + 0.1191 * x - 0.00232)


def agx(rgb):
    """Radiância já exposta (linear) para o linear de exibição, como tom::agx."""
    v = _mat_vec(AGX_INSET, rgb)
    c = []
    for k in range(3):
        x = math.log2(max(v[k], 1e-10))
        x = min(max(x, AGX_EV_MINIMO), AGX_EV_MAXIMO)
        c.append(_contraste_agx((x - AGX_EV_MINIMO) / (AGX_EV_MAXIMO - AGX_EV_MINIMO)))
    o = _mat_vec(AGX_OUTSET, c)
    return [min(max(q, 0.0) ** 2.2, 1.0) for q in o]


def srgb(x):
    x = min(max(x, 0.0), 1.0)
    return 12.92 * x if x <= 0.0031308 else 1.055 * x ** (1 / 2.4) - 0.055


def agx_confere(caminho_png, caminho_metricas, caminho_cena):
    """Os pixels do PNG nos pontos medidos batem com AgX(cd/m² · fator), em sRGB, ±2 níveis.

    O fator vem do EV da CENA (camera.exposicao_ev, lido do JSON), e não só das métricas: as métricas
    dividem pelo mesmo fator, então um EV errado no adaptador se cancelaria nelas e só apareceria
    aqui. A janela de 11x11 do ponto tem de cair numa região lisa (a placa de quadrantes, a cinza).
    """
    import json

    m = json.load(open(caminho_metricas))
    ev = json.load(open(caminho_cena))["camera"]["exposicao_ev"]
    fator = 1.0 / (1.2 * 2.0 ** ev)
    if abs(m["fator_de_exposicao"] - fator) > 1e-6 * fator:
        raise SystemExit(f"FALHOU: fator {m['fator_de_exposicao']} do adaptador não é o da cena (EV {ev}: {fator})")
    w, h, linhas = ler_png(caminho_png)
    falhas = []
    for ponto in m["pontos"]:
        x, y = ponto["x"], ponto["y"]
        esperado = [round(srgb(v) * 255) for v in agx([c * fator for c in ponto["cd_m2"]])]
        pixel = list(linhas[y][x * 3:x * 3 + 3])
        erro = max(abs(pixel[k] - esperado[k]) for k in range(3))
        print(f"ponto ({x},{y}): pixel={tuple(pixel)} AgX={tuple(esperado)} erro_max={erro}")
        if erro > 2:
            falhas.append(f"ponto ({x},{y}): pixel {tuple(pixel)} fora de {tuple(esperado)} ±2")
    if falhas:
        raise SystemExit("FALHOU: " + "; ".join(falhas))
    print("ok: a curva AgX do adaptador bate com a fórmula nos pontos medidos (±2 níveis)")


def medias_dos_blocos(linhas, w, h):
    """Média por canal (0 a 255) de cada bloco TAMANHO_BLOCO x TAMANHO_BLOCO: lista de (x, y, [r, g, b]).

    (x, y) é o canto do bloco em pixels. Soma fatias da linha com passo 3 (um canal por vez), o que é
    rápido em Python puro.
    """
    blocos = []
    for y0 in range(0, h, TAMANHO_BLOCO):
        linhas_do_bloco = linhas[y0 : y0 + TAMANHO_BLOCO]
        for x0 in range(0, w, TAMANHO_BLOCO):
            fim = min(x0 + TAMANHO_BLOCO, w)
            n = len(linhas_do_bloco) * (fim - x0)
            medias = [
                sum(sum(linha[x0 * 3 + k : fim * 3 : 3]) for linha in linhas_do_bloco) / n
                for k in range(3)
            ]
            blocos.append((x0, y0, medias))
    return blocos


def comparar(caminho_a, caminho_b):
    wa, ha, linhas_a = ler_png(caminho_a)
    wb, hb, linhas_b = ler_png(caminho_b)
    if (wa, ha) != (wb, hb):
        raise SystemExit(f"FALHOU: tamanhos diferentes ({wa}x{ha} e {wb}x{hb})")
    if wa * ha == 0:
        raise SystemExit("FALHOU: imagem vazia")
    soma = grandes = 0
    for la, lb in zip(linhas_a, linhas_b):
        for i in range(0, wa * 3, 3):
            difs = [abs(la[i + k] - lb[i + k]) for k in range(3)]
            soma += sum(difs)
            if max(difs) > LIMIAR_PIXEL:
                grandes += 1
    media = soma / (wa * ha * 3)
    fracao = grandes / (wa * ha)
    pior_bloco, canto = 0.0, (0, 0)
    blocos_b = medias_dos_blocos(linhas_b, wb, hb)
    for (x0, y0, ma), (_, _, mb) in zip(medias_dos_blocos(linhas_a, wa, ha), blocos_b):
        dif = max(abs(ma[k] - mb[k]) for k in range(3))
        if dif > pior_bloco:
            pior_bloco, canto = dif, (x0, y0)
    print(
        f"diferença média por canal={media:.3f} (limite {LIMITE_DIFERENCA_MEDIA}); "
        f"pixels com diferença acima de {LIMIAR_PIXEL}={fracao:.4%} (limite {LIMITE_FRACAO_PIXELS:.1%}); "
        f"pior bloco {TAMANHO_BLOCO}x{TAMANHO_BLOCO}={pior_bloco:.3f} (limite {LIMITE_BLOCO}) "
        f"no canto x={canto[0]}, y={canto[1]}"
    )
    if media > LIMITE_DIFERENCA_MEDIA:
        raise SystemExit("FALHOU: a diferença média entre o Linux e o Windows passou do limite")
    if fracao > LIMITE_FRACAO_PIXELS:
        raise SystemExit("FALHOU: pixels demais diferentes entre o Linux e o Windows")
    if pior_bloco > LIMITE_BLOCO:
        raise SystemExit(
            f"FALHOU: o bloco {TAMANHO_BLOCO}x{TAMANHO_BLOCO} no canto x={canto[0]}, y={canto[1]} "
            f"difere {pior_bloco:.3f} (limite {LIMITE_BLOCO})"
        )
    print("ok: o Windows e o Linux renderizam igual, dentro da tolerância")


# Modo `texturas`: a cena --texturas do exportador, 640x360. Mede a média de uma janela 21x21 no centro
# de cada ponto (x, y). Placa 1: quatro cores puras. Placa 2 (cinza, relevo): a metade de cima e a de
# baixo, com o lado esquerdo pelo menos 1,25 vez mais claro que o direito.
TAMANHO_TEXTURAS = (640, 360)
MEIA_JANELA_TEXTURAS = 10  # janela de 21x21: 10 pixels para cada lado do centro
PONTOS_PLACA_1 = {
    "cima-esquerda": (221, 155),
    "cima-direita": (271, 155),
    "baixo-esquerda": (221, 205),
    "baixo-direita": (271, 205),
}
PONTOS_PLACA_2 = {
    "cima-esquerda": (369, 155),
    "cima-direita": (419, 155),
    "baixo-esquerda": (369, 205),
    "baixo-direita": (419, 205),
}
# Valores medidos em 31/12/2026 com a cena --texturas (exposição 17 EV, 64 amostras, adaptador desta
# rodada; o EV é o menor da grade de 0,25 em que nenhum ponto passa de 245: 242,4 em 17,0, 247,9 em 16,5). Tolerância ±8 por canal, em todos os pontos. Quem muda a cena, a câmera ou a exposição mede de
# novo e atualiza estas constantes e a data.
TOLERANCIA_TEXTURAS = 8
MEDIDO_PLACA_1 = {
    "cima-esquerda": (95, 2, 2),
    "cima-direita": (2, 63, 1),
    "baixo-esquerda": (3, 2, 70),
    "baixo-direita": (91, 73, 5),
}
MEDIDO_PLACA_2_LUMA = {"cima-esquerda": 63, "cima-direita": 27, "baixo-esquerda": 63, "baixo-direita": 27}
# Placa 3 (metal, 300 mm, inclinada), janela 11x11 (meia janela 5). Os centros são a projeção, pela câmera
# da prova (olho (0, -2000, 0), alvo (0, 0, 0), Z para cima, 40 graus, 640x360), dos pontos u = 0,25 e
# u = 0,75 da placa, em v = 0,5: (-71,85; -21,5; -450) mm -> pixel (302,04; 292,48) -> (302, 292), e
# (71,85; 21,5; -450) mm -> pixel (337,58; 290,09) -> (338, 290).
PONTOS_PLACA_3 = {"esquerda": (302, 292), "direita": (338, 290)}
MEIA_JANELA_PLACA_3 = 5
MEDIDO_PLACA_3 = {"esquerda": (242, 201, 135), "direita": (86, 27, 2)}


def media_da_janela(linhas, cx, cy, meia=MEIA_JANELA_TEXTURAS):
    """Média por canal (0 a 255) da janela de 2 * meia + 1 pixels de lado em volta de (cx, cy)."""
    soma = [0, 0, 0]
    n = 0
    for y in range(cy - meia, cy + meia + 1):
        linha = linhas[y]
        for x in range(cx - meia, cx + meia + 1):
            for k in range(3):
                soma[k] += linha[x * 3 + k]
            n += 1
    return [s / n for s in soma]


def luma_cinza(cor):
    r, g, b = cor
    return (r * 299 + g * 587 + b * 114) / 1000


def texturas(caminho):
    w, h, linhas = ler_png(caminho)
    if (w, h) != TAMANHO_TEXTURAS:
        raise SystemExit(f"FALHOU: tamanho {w}x{h}; a cena de texturas sai em 640x360")
    placa1 = {}
    for nome, (x, y) in PONTOS_PLACA_1.items():
        placa1[nome] = media_da_janela(linhas, x, y)
        r, g, b = placa1[nome]
        print(f"placa 1 {nome} ({x},{y}): R={r:.1f} G={g:.1f} B={b:.1f}")
    placa2 = {}
    for nome, (x, y) in PONTOS_PLACA_2.items():
        placa2[nome] = luma_cinza(media_da_janela(linhas, x, y))
        print(f"placa 2 {nome} ({x},{y}): luma={placa2[nome]:.1f}")
    falhas = []
    cores = [
        ("placa 1 cima-esquerda deve ser vermelha", "cima-esquerda",
         lambda r, g, b: r > 1.5 * g and r > 1.5 * b),
        ("placa 1 cima-direita deve ser verde", "cima-direita",
         lambda r, g, b: g > 1.5 * r and g > 1.5 * b),
        ("placa 1 baixo-esquerda deve ser azul", "baixo-esquerda",
         lambda r, g, b: b > 1.5 * r and b > 1.5 * g),
        ("placa 1 baixo-direita deve ser amarela", "baixo-direita",
         lambda r, g, b: r > 1.5 * b and g > 1.5 * b),
    ]
    for texto, nome, ok in cores:
        r, g, b = placa1[nome]
        if not ok(r, g, b):
            falhas.append(f"{texto}: R={r:.1f} G={g:.1f} B={b:.1f}")
    if not placa2["cima-esquerda"] >= 1.25 * placa2["cima-direita"]:
        falhas.append(
            "placa 2 em cima: o lado esquerdo tem de ser pelo menos 1,25 vez o direito "
            f"(luma {placa2['cima-esquerda']:.1f} e {placa2['cima-direita']:.1f})"
        )
    if not placa2["baixo-esquerda"] >= 1.25 * placa2["baixo-direita"]:
        falhas.append(
            "placa 2 embaixo: o lado esquerdo tem de ser pelo menos 1,25 vez o direito "
            f"(luma {placa2['baixo-esquerda']:.1f} e {placa2['baixo-direita']:.1f})"
        )
    for nome, esperado in MEDIDO_PLACA_1.items():
        medido = placa1[nome]
        if not all(abs(medido[k] - esperado[k]) <= TOLERANCIA_TEXTURAS for k in range(3)):
            falhas.append(f"placa 1 {nome} fora de {esperado} ±{TOLERANCIA_TEXTURAS}: {tuple(round(v) for v in medido)}")
    for nome, esperado in MEDIDO_PLACA_2_LUMA.items():
        if abs(placa2[nome] - esperado) > TOLERANCIA_TEXTURAS:
            falhas.append(f"placa 2 {nome} fora de luma {esperado} ±{TOLERANCIA_TEXTURAS}: {placa2[nome]:.1f}")
    placa3 = {}
    for nome, (x, y) in PONTOS_PLACA_3.items():
        placa3[nome] = media_da_janela(linhas, x, y, MEIA_JANELA_PLACA_3)
        r, g, b = placa3[nome]
        print(f"placa 3 {nome} ({x},{y}): R={r:.1f} G={g:.1f} B={b:.1f} luma={luma_cinza(placa3[nome]):.1f}")
        esperado = MEDIDO_PLACA_3[nome]
        if not all(abs(placa3[nome][k] - esperado[k]) <= TOLERANCIA_TEXTURAS for k in range(3)):
            falhas.append(f"placa 3 {nome} fora de {esperado} ±{TOLERANCIA_TEXTURAS}: {tuple(round(v, 1) for v in placa3[nome])}")
    if not luma_cinza(placa3["esquerda"]) >= 1.25 * luma_cinza(placa3["direita"]):
        falhas.append(
            "placa 3: a metade esquerda (rugosidade 0,3) tem de ser pelo menos 1,25 vez mais clara que a direita "
            f"(luma {luma_cinza(placa3['esquerda']):.1f} e {luma_cinza(placa3['direita']):.1f})"
        )
    if falhas:
        raise SystemExit("FALHOU:\n  " + "\n  ".join(falhas))
    print("ok: as cores das placas, o relevo, a rugosidade e os valores medidos estão nos lugares certos")


# Modo `projeto`: a foto final (cena --projeto-exemplo, 1280x720, EV 13). Duas portas e o piso, em pontos
# fixos. Janelas com transparência 0,85 (crates/vista3d/src/cena/geometria_da_obra.rs:63): estes valores foram
# conferidos em 31/12/2026 com o vidro novo, no job Linux completo, e passaram sem mudar (c3c-testes.txt).
# Medido em 31/12/2026 com a cena certa e com a mesma cena com as texturas trocadas por cor lisa
# (o .glb sem texturas, cor média da madeira e da cerâmica). Porta: média por canal numa janela 21x21 (±10 do
# valor medido) e desvio-padrão da luma mínimo, que é o ponto médio entre a textura e a cor lisa. Piso: janela
# 41x41 e desvio-padrão dos blocos 4x4 (as juntas), também no ponto médio. Só a parte iluminada pelo sol.
TAMANHO_PROJETO = (1280, 720)
TOLERANCIA_PROJETO = 10  # por canal, na média das janelas
PORTAS_PROJETO = {"porta do aéreo": (465, 120), "porta do balcão": (735, 480)}
# Medido em 31/12/2026 com a cena --projeto-exemplo a 1280x720, 64 amostras, EV 13 (adaptador desta rodada).
MEDIDO_PORTAS = {"porta do aéreo": (216.8, 192.7, 158.6), "porta do balcão": (216.4, 190.5, 153.0)}
# Ponto médio de 31/12/2026: aéreo (4,77 com textura, 0,74 lisa) e balcão (3,79 e 0,87).
DESVIO_MINIMO_PORTAS = {"porta do aéreo": 2.76, "porta do balcão": 2.33}
PISO_PROJETO = (410, 660)
MEIA_JANELA_PISO = 20  # janela 41x41
MEDIDO_PISO = (171.3, 166.9, 162.7)
# Ponto médio de 31/12/2026: textura 3,24 e lisa 0,96.
DESVIO_BLOCOS_MINIMO_PISO = 2.10


def desvio_luma(linhas, cx, cy, meia):
    """Desvio-padrão da luma numa janela de 2 * meia + 1 pixels de lado."""
    valores = [
        luma_cinza(linhas[y][x * 3:x * 3 + 3])
        for y in range(cy - meia, cy + meia + 1)
        for x in range(cx - meia, cx + meia + 1)
    ]
    media = sum(valores) / len(valores)
    return (sum((v - media) ** 2 for v in valores) / len(valores)) ** 0.5


def desvio_dos_blocos(linhas, cx, cy, meia, bloco=4):
    """Desvio-padrão da luma média de cada bloco bloco x bloco dentro da janela (as juntas aparecem aqui)."""
    medias = []
    for by in range(cy - meia, cy + meia + 1 - bloco + 1, bloco):
        for bx in range(cx - meia, cx + meia + 1 - bloco + 1, bloco):
            valores = [
                luma_cinza(linhas[y][x * 3:x * 3 + 3])
                for y in range(by, by + bloco)
                for x in range(bx, bx + bloco)
            ]
            medias.append(sum(valores) / len(valores))
    media = sum(medias) / len(medias)
    return (sum((a - media) ** 2 for a in medias) / len(medias)) ** 0.5


# Parede lisa (1040,200), janela 21x21, medida em 1280x720 com 64 amostras (semente 77001): o desvio-padrão da
# luma da limpa é 0,0317 e o da ruidosa, 1,2356. O limite é o meio entre os dois: a limpeza tem de ter aparecido.
PAREDE_LISA_PROJETO = (1040, 200)
DESVIO_MAXIMO_PAREDE_LISA = 0.634


def projeto(caminho, metricas=None):
    w, h, linhas = ler_png(caminho)
    if (w, h) != TAMANHO_PROJETO:
        raise SystemExit(f"FALHOU: tamanho {w}x{h}; a foto final sai em 1280x720")
    falhas = []
    if metricas is not None:
        import json

        if json.load(open(metricas)).get("limpar_ruido") is not True:
            falhas.append("metricas: limpar_ruido não é true: a foto final saiu sem a limpeza")
    for nome, (x, y) in PORTAS_PROJETO.items():
        media = media_da_janela(linhas, x, y)
        desvio = desvio_luma(linhas, x, y, MEIA_JANELA_TEXTURAS)
        print(f"{nome} ({x},{y}): R={media[0]:.1f} G={media[1]:.1f} B={media[2]:.1f} desvio_luma={desvio:.2f}")
        esperado = MEDIDO_PORTAS[nome]
        if not all(abs(media[k] - esperado[k]) <= TOLERANCIA_PROJETO for k in range(3)):
            falhas.append(f"{nome}: média fora de {esperado} ±{TOLERANCIA_PROJETO}: {tuple(round(v, 1) for v in media)}")
        if desvio < DESVIO_MINIMO_PORTAS[nome]:
            falhas.append(f"{nome}: sem textura visível, desvio {desvio:.2f} < {DESVIO_MINIMO_PORTAS[nome]}")
    x, y = PAREDE_LISA_PROJETO
    desvio = desvio_luma(linhas, x, y, 10)
    print(f"parede lisa ({x},{y}) 21x21: desvio_luma={desvio:.4f} (máximo {DESVIO_MAXIMO_PAREDE_LISA})")
    if desvio > DESVIO_MAXIMO_PAREDE_LISA:
        falhas.append(f"parede lisa: desvio {desvio:.4f} acima de {DESVIO_MAXIMO_PAREDE_LISA}: a limpeza não apareceu")
    x, y = PISO_PROJETO
    media = media_da_janela(linhas, x, y, MEIA_JANELA_PISO)
    desvio = desvio_dos_blocos(linhas, x, y, MEIA_JANELA_PISO)
    print(f"piso ({x},{y}) 41x41: R={media[0]:.1f} G={media[1]:.1f} B={media[2]:.1f} desvio_blocos_4x4={desvio:.2f}")
    if not all(abs(media[k] - MEDIDO_PISO[k]) <= TOLERANCIA_PROJETO for k in range(3)):
        falhas.append(f"piso: média fora de {MEDIDO_PISO} ±{TOLERANCIA_PROJETO}: {tuple(round(v, 1) for v in media)}")
    if desvio < DESVIO_BLOCOS_MINIMO_PISO:
        falhas.append(f"piso: sem juntas visíveis, desvio dos blocos {desvio:.2f} < {DESVIO_BLOCOS_MINIMO_PISO}")
    if falhas:
        raise SystemExit("FALHOU:\n  " + "\n  ".join(falhas))
    print("ok: as portas e o piso têm a cor e a textura da foto final")


# Modo `limpeza` (prova do aceite do OIDN, C4b): a referência (2048 amostras sem limpeza), a ruidosa (256
# sem limpeza) e a limpa (64 com limpeza), 640x360. Não há leitor de EXR na biblioteca padrão: a comparação
# é no PNG, convertido para luz linear de exibição pela curva inversa do sRGB (o AgX já foi aplicado).
LIMPEZA_TAMANHO = (640, 360)
LIMPEZA_MEIA_JANELA = 10  # janela de 21x21, como nos outros modos
LIMPEZA_JANELAS = {
    "projeto": {"porta": (232, 60), "junta_piso": (205, 330), "borda_movel": (335, 215), "parede_lisa": (520, 100)},
    # (264,284) é o piso_atras_vidro do noite-pontos: no critério desde a revisão C4c (mínimo 0,8).
    "noite": {"porta_vidro_piso": (264, 284), "junta_pelo_vidro": (240, 318), "junta_piso": (400, 320),
              "borda_movel": (335, 215), "parede_lisa": (590, 250)},
}
# Contraste preservado mínimo, por janela de desenho: cov(limpa, referência) / cov(ruidosa, referência).
LIMPEZA_CONTRASTE_MINIMO = {"projeto": {"porta": 0.8},
                            "noite": {"porta_vidro_piso": 0.8, "junta_pelo_vidro": 0.8}}
LIMPEZA_SIGMAS = 3  # o desenho da janela tem de ser ao menos 3 erros-padrão da covariância
LIMPEZA_TOLERANCIA_MEDIA = 0.02  # média de cada janela da limpa, em relação à referência (2%)


def _linear_de_srgb(v):
    c = v / 255.0
    return c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4


def _imagem_linear(caminho):
    w, h, linhas = ler_png(caminho)
    if (w, h) != LIMPEZA_TAMANHO:
        raise SystemExit(f"FALHOU: {caminho} tem {w}x{h}; a prova do aceite é em 640x360")
    tabela = [_linear_de_srgb(v) for v in range(256)]
    pixels = []
    for linha in linhas:
        for x in range(w):
            pixels.append((tabela[linha[x * 3]], tabela[linha[x * 3 + 1]], tabela[linha[x * 3 + 2]]))
    return pixels


def _janela(pixels, cx, cy, meia=LIMPEZA_MEIA_JANELA):
    w = LIMPEZA_TAMANHO[0]
    return [pixels[y * w + x] for y in range(cy - meia, cy + meia + 1) for x in range(cx - meia, cx + meia + 1)]


def _erro_quadratico(a, b):
    """Erro médio quadrático, em luz linear, sobre os três canais."""
    return sum((p[k] - q[k]) ** 2 for p, q in zip(a, b) for k in range(3)) / (3 * len(a))


def _luma_lista(valores):
    return [0.2126 * r + 0.7152 * g + 0.0722 * b for r, g, b in valores]


def _media_e_desvio(xs):
    media = sum(xs) / len(xs)
    return media, (sum((v - media) ** 2 for v in xs) / len(xs)) ** 0.5


def _covariancia(xs, ys):
    mx, my = sum(xs) / len(xs), sum(ys) / len(ys)
    return sum((x - mx) * (y - my) for x, y in zip(xs, ys)) / len(xs)


def limpeza(cena, caminho_ref, caminho_ruidosa, caminho_limpa):
    """Os critérios do aceite. Sai com erro se algum falhar; os números saem sempre."""
    if cena not in LIMPEZA_JANELAS:
        raise SystemExit(f"FALHOU: cena desconhecida {cena!r}; use {' ou '.join(LIMPEZA_JANELAS)}")
    ref = _imagem_linear(caminho_ref)
    ruidosa = _imagem_linear(caminho_ruidosa)
    limpa = _imagem_linear(caminho_limpa)
    falhas = []
    # 1. Erro médio quadrático: a limpa com 64 não pode ser pior que a ruidosa com 256, na imagem toda e nas janelas.
    mse_r = _erro_quadratico(ruidosa, ref)
    mse_l = _erro_quadratico(limpa, ref)
    print(f"imagem toda: MSE ruidosa256={mse_r:.6g} limpa64={mse_l:.6g}")
    if mse_l > mse_r:
        falhas.append("imagem toda: a limpa com 64 tem erro maior que a ruidosa com 256")
    # Informação: variância do ruído da ruidosa (diferença para a referência) e o erro da limpa descontado dela / 8.
    diffs = [ruidosa[i][k] - ref[i][k] for i in range(len(ref)) for k in range(3)]
    media_d = sum(diffs) / len(diffs)
    var_ruido = sum((d - media_d) ** 2 for d in diffs) / len(diffs)
    print(f"ruído da ruidosa (variância da diferença para a referência): {var_ruido:.6g}")
    print(f"erro da limpa descontado o ruído da referência (MSE − variância do ruído da ruidosa/8): "
          f"{mse_l - var_ruido / 8:.6g} (ruidosa: {mse_r - var_ruido / 8:.6g})")
    for nome, (cx, cy) in LIMPEZA_JANELAS[cena].items():
        jr, jn, jl = _janela(ref, cx, cy), _janela(ruidosa, cx, cy), _janela(limpa, cx, cy)
        mse_jr, mse_jl = _erro_quadratico(jn, jr), _erro_quadratico(jl, jr)
        print(f"{nome} ({cx},{cy}): MSE ruidosa256={mse_jr:.6g} limpa64={mse_jl:.6g}")
        if mse_jl > mse_jr:
            falhas.append(f"{nome}: a limpa com 64 tem erro maior que a ruidosa com 256")
        # 3. Média de cada janela: não pode mudar mais de 2% em relação à referência (luma linear).
        m_ref, d_ref = _media_e_desvio(_luma_lista(jr))
        m_limpa, _ = _media_e_desvio(_luma_lista(jl))
        variacao = abs(m_limpa - m_ref) / m_ref
        print(f"  média ref={m_ref:.5f} limpa={m_limpa:.5f} (variação {variacao * 100:.2f}%)")
        if variacao > LIMPEZA_TOLERANCIA_MEDIA:
            falhas.append(f"{nome}: a média muda {variacao * 100:.2f}% (limite de 2%)")
        # 2. Contraste preservado: cov(limpa, referência) / cov(ruidosa, referência), luma linear da janela. O ruído
        # das três imagens é independente (sementes diferentes), então sai da covariância.
        sinal_r, sinal_n, sinal_l = _luma_lista(jr), _luma_lista(jn), _luma_lista(jl)
        n = len(sinal_r)
        cov_nr, cov_lr = _covariancia(sinal_n, sinal_r), _covariancia(sinal_l, sinal_r)
        # Erro-padrão de uma covariância: raiz[(var(a)·var(b) + cov²)/n], com a e b as duas séries.
        ep_nr = ((_covariancia(sinal_n, sinal_n) * _covariancia(sinal_r, sinal_r) + cov_nr ** 2) / n) ** 0.5
        ep_lr = ((_covariancia(sinal_l, sinal_l) * _covariancia(sinal_r, sinal_r) + cov_lr ** 2) / n) ** 0.5
        # Sinal: o desenho, cov(ruidosa, referência), tem de ser positivo e ao menos LIMPEZA_SIGMAS erros-padrão.
        mede = cov_nr > 0 and cov_nr >= LIMPEZA_SIGMAS * ep_nr
        vezes_ep = cov_nr / ep_nr if ep_nr > 0 else float("inf")
        contraste = cov_lr / cov_nr if cov_nr > 0 else float("nan")
        # Incerteza do contraste: propagação do erro relativo de cada covariância (a correlação entre elas é ignorada).
        incerteza = (abs(contraste) * ((ep_lr / cov_lr) ** 2 + (ep_nr / cov_nr) ** 2) ** 0.5
                     if cov_nr > 0 and cov_lr != 0 else float("nan"))
        minimo = LIMPEZA_CONTRASTE_MINIMO[cena].get(nome)
        rotulo = f"contraste preservado={contraste:.2f} ± {incerteza:.2f}; desenho = {vezes_ep:.1f} erros-padrão"
        if minimo is None:
            print(f"  {rotulo} (só informação, fora do critério): {'mede' if mede else 'não mede'}")
            continue
        print(f"  {rotulo} (mínimo {minimo})")
        if not mede:
            falhas.append(f"{nome}: janela sem desenho para medir (desenho {vezes_ep:.1f} erros-padrão, "
                          f"precisa de {LIMPEZA_SIGMAS})")
        elif contraste < minimo:
            falhas.append(f"{nome}: contraste achatado (preservado {contraste:.2f} ± {incerteza:.2f}, mínimo {minimo})")
    if falhas:
        raise SystemExit("FALHOU:\n  " + "\n  ".join(falhas))
    print("ok: a limpa com 64 amostras cumpre os critérios do aceite")


# Foto 360° (`seis-direcoes`): seis cubos de 400 mm, centro a 1000 mm do olho, um em cada direção.
# Cores: +X vermelho, -X azul, +Y verde, -Y amarelo, +Z magenta, -Z ciano. Fundo cinza, luz uniforme.
# Câmera virada para `y` (+Y) ou `x` (+X), nivelada. Um cubo de 400 mm a 1000 mm ocupa
# 2·atan(200/800) = 28,07° de 360° na horizontal (0,07798 da largura) e 28,07° de 180° na vertical.
SEIS_MATIZES = {0: "vermelho", 60: "amarelo", 120: "verde", 180: "ciano", 240: "azul", 300: "magenta"}
SEIS_FRACAO_DA_LARGURA = {
    "y": {120: 0.50, 0: 0.75, 240: 0.25, 60: 0.00},  # verde à frente; vermelho à direita; azul à esquerda; amarelo na emenda
    "x": {0: 0.50, 60: 0.75, 120: 0.25, 240: 0.00},  # vermelho à frente; amarelo à direita; verde à esquerda; azul na emenda
}
SEIS_EMENDA = {"y": 60, "x": 240}  # a cor da emenda (0,00): atrás da câmera, cortada ao meio pela borda
# Emenda: média de |coluna 0 - última| (níveis 0 a 255, todos os canais e linhas), no máximo 0,25 nível.
# Medido no P1b, com a sobra: cena de seis direções 0,07 (y) e 0,06 a 0,07 (x); cozinha 0,23. Sem a sobra (margem 0):
# 0,41 a 0,49 na cena de seis direções e 0,74 na cozinha. Um nível a mais numa coluna já reprova.
LIMITE_EMENDA = 0.25
SEIS_ALTURA_ESPERADA = 2 * math.atan(200 / 800) / math.pi  # fração da altura (28,07° de 180°)
SEIS_LARGURA_ESPERADA = 2 * math.atan(200 / 800) / (2 * math.pi)  # fração da largura (0,07798)


def _distancia_de_matiz(a, b):
    return min(abs(a - b), 360 - abs(a - b))


def _cor_do_pixel(linha, x):
    """Matiz (0, 60, ..., 300) de um pixel saturado (saturação HSV >= 0,35, até 25° do matiz), ou None."""
    r, g, b = linha[x * 3 : x * 3 + 3]
    matiz, saturacao, _ = colorsys.rgb_to_hsv(r / 255, g / 255, b / 255)
    if saturacao < 0.35:
        return None
    graus = matiz * 360
    for alvo in SEIS_MATIZES:
        if _distancia_de_matiz(graus, alvo) <= 25:
            return alvo
    return None


def seis_direcoes(caminho, direcao):
    """Foto 360° 2:1 da cena de seis cubos, com a câmera virada para `y` (+Y) ou `x` (+X).

    Confere: as quatro cores da linha do meio (frente, laterais e emenda) estão no lugar (centro a até 1% da
    largura); cada faixa tem 0,07798 da largura (tolerância 5%); na coluna do centro, frente e laterais têm
    28,07/180 da altura (tolerância 5%) com o centro no horizonte (a até 1% da altura); a linha a 3% do topo é
    magenta e a 97% é ciano (95% ou mais); a emenda (coluna 0 contra a última) tem diferença média de no máximo
    LIMITE_EMENDA níveis. Reprova espelhado, de cabeça para baixo, girado e emenda ou lateral fora do lugar.
    """
    if direcao not in SEIS_FRACAO_DA_LARGURA:
        raise SystemExit(f"FALHOU: direção {direcao!r}; use y ou x")
    w, h, linhas = ler_png(caminho)
    if w != 2 * h:
        raise SystemExit(f"FALHOU: imagem {w}x{h}; a foto 360° é 2:1")
    falhas = []
    esperado = SEIS_FRACAO_DA_LARGURA[direcao]
    meio = linhas[h // 2]
    # As quatro cores na linha do meio: o centro (média circular) a até 1% da largura de cada uma.
    # Centro e largura na horizontal: as quatro cores da linha do meio, a da emenda também.
    # Altura e horizonte: só nas três que não são da emenda (frente e laterais).
    for matiz, fracao_esperada in esperado.items():
        nome = SEIS_MATIZES[matiz]
        xs = [x for x in range(w) if _cor_do_pixel(meio, x) == matiz]
        if not xs:
            falhas.append(f"{nome}: não aparece na linha do meio")
            continue
        seno = sum(math.sin(2 * math.pi * (x + 0.5) / w) for x in xs)
        cosseno = sum(math.cos(2 * math.pi * (x + 0.5) / w) for x in xs)
        centro = (math.atan2(seno, cosseno) / (2 * math.pi)) % 1.0
        erro_centro = (centro - fracao_esperada + 0.5) % 1.0 - 0.5
        fracao = len(xs) / w
        print(f"{nome}: centro {centro:.4f} (esperado {fracao_esperada:.2f}), largura {fracao:.5f} (esperada {SEIS_LARGURA_ESPERADA:.5f})")
        if abs(erro_centro) > 0.01:
            falhas.append(f"{nome}: centro em {centro:.4f}, esperado {fracao_esperada:.2f} (a até 1% da largura)")
        if abs(fracao - SEIS_LARGURA_ESPERADA) > 0.05 * SEIS_LARGURA_ESPERADA:
            falhas.append(f"{nome}: largura {fracao:.5f}, esperada {SEIS_LARGURA_ESPERADA:.5f} (tolerância 5%)")
        if matiz == SEIS_EMENDA[direcao]:
            continue  # a emenda não tem coluna de altura para conferir: a borda a corta ao meio
        # Coluna do centro da faixa: a altura da faixa e o horizonte (o centro na metade da altura).
        coluna = int(round(centro * w)) % w
        ys = [y for y in range(h) if _cor_do_pixel(linhas[y], coluna) == matiz]
        if not ys:
            falhas.append(f"{nome}: não aparece na coluna {coluna}")
            continue
        altura_frac = len(ys) / h
        centro_y = (sum(y + 0.5 for y in ys) / len(ys)) / h
        print(f"{nome}: altura {altura_frac:.5f} (esperada {SEIS_ALTURA_ESPERADA:.5f}), centro y {centro_y:.4f}")
        if abs(altura_frac - SEIS_ALTURA_ESPERADA) > 0.05 * SEIS_ALTURA_ESPERADA:
            falhas.append(f"{nome}: altura {altura_frac:.5f}, esperada {SEIS_ALTURA_ESPERADA:.5f} (tolerância 5%)")
        if abs(centro_y - 0.5) > 0.01:
            falhas.append(f"{nome}: centro da faixa em {centro_y:.4f} da altura, não no horizonte (a até 1%)")
    # Polos: 3% do topo é +Z (magenta); 97% é -Z (ciano).
    for fracao_y, matiz in ((0.03, 300), (0.97, 180)):
        y = min(h - 1, int(fracao_y * h))
        linha = linhas[y]
        proporcao = sum(1 for x in range(w) if _cor_do_pixel(linha, x) == matiz) / w
        print(f"linha {y} ({fracao_y:.0%} do topo): {SEIS_MATIZES[matiz]} em {proporcao:.1%}")
        if proporcao < 0.95:
            falhas.append(f"linha {fracao_y:.0%} do topo: {SEIS_MATIZES[matiz]} em {proporcao:.1%} (95% ou mais)")
    # Emenda: a coluna 0 e a última são o mesmo lugar (atrás da câmera).
    soma_emenda = 0
    for linha in linhas:
        for c in range(3):
            soma_emenda += abs(linha[c] - linha[(w - 1) * 3 + c])
    n = h * 3
    emenda = soma_emenda / n
    print(f"emenda: média |col 0 - última| {emenda:.2f} (limite {LIMITE_EMENDA})")
    if emenda > LIMITE_EMENDA:
        falhas.append(f"emenda: média |col 0 - última| {emenda:.2f} (limite {LIMITE_EMENDA})")
    if falhas:
        raise SystemExit("FALHOU: " + "; ".join(falhas))
    print(f"ok: foto 360° {w}x{h} com a câmera em {direcao}: cores no lugar, sem espelho, nivelada e sem emenda")


# Foto 360° com e sem o teto marcado em `so_para_a_camera` (`--projeto-exemplo --panorama`, 512 x 256).
# Os sete pontos do `--medir`, nesta ordem: piso, três paredes, dois pontos do teto e o espelho
# (o ponto 6 é o espelho visto do olho: ele reflete o teto).
PONTOS_TETO_360 = [(220, 190), (310, 175), (115, 150), (425, 150), (260, 50), (130, 20), (305, 95)]
TAMANHO_TETO_360 = (512, 256)
TOLERANCIA_CENARIO_360 = 0.02  # luminância e R/B dos pontos 0 a 3: a foto com teto sai até 2% da sem teto
LIMITE_CEU_RB = 0.5  # razão R/B abaixo disso é céu (nos pontos 4 a 6 da foto sem teto)
LIMITE_BRANCO_RB = 0.8  # razão R/B acima disso é branco (nos pontos 4 a 6 da foto com teto)
FAIXA_CEU_360 = 0.20  # a faixa de céu vai da linha 0 até 20% da altura
AZUL_A_MAIS_CEU = 20  # pixel de céu: B maior que R em 20 níveis ou mais
FRACAO_CEU_MINIMA_SEM_TETO = 0.5  # a foto sem teto tem de ter céu em metade da faixa (prova que o detector vê)


def _medidas_do_teto(caminho, nome):
    """(luminância, R/B) de cada um dos sete pontos do --medir, em cd/m² lineares (0,2126 R + 0,7152 G + 0,0722 B)."""
    with open(caminho, encoding="utf-8") as f:
        pontos = json.load(f)["pontos"]
    if len(pontos) != len(PONTOS_TETO_360):
        raise SystemExit(f"FALHOU: {nome} tem {len(pontos)} ponto(s) de --medir; a conferência do teto quer 7")
    medidas = []
    for p, (x, y) in zip(pontos, PONTOS_TETO_360):
        if (p["x"], p["y"]) != (x, y):
            raise SystemExit(f"FALHOU: {nome}, ponto ({p['x']},{p['y']}) fora da ordem; o certo é ({x},{y})")
        r, g, b = p["cd_m2"]
        if not all(math.isfinite(v) for v in (r, g, b)):
            raise SystemExit(f"FALHOU: {nome}, ponto ({x},{y}) com valor que não é número ({r}, {g}, {b})")
        if not b > 0:
            raise SystemExit(f"FALHOU: {nome}, ponto ({x},{y}) sem azul ({r}, {g}, {b}): razão R/B não existe")
        medidas.append((0.2126 * r + 0.7152 * g + 0.0722 * b, r / b))
    return medidas


def _fracao_de_ceu(caminho, nome):
    """Fração dos pixels da faixa de céu (linhas de 0 a 20% da altura) em que B é maior que R em 20 níveis ou mais."""
    w, h, linhas = ler_png(caminho)
    if (w, h) != TAMANHO_TETO_360:
        raise SystemExit(f"FALHOU: {nome} tem {w}x{h}; a foto 360° do teto sai em 512x256")
    faixa = range(math.floor(h * FAIXA_CEU_360) + 1)
    total = len(faixa) * w
    ceu = 0
    for y in faixa:
        linha = linhas[y]
        for x in range(w):
            r, b = linha[x * 3], linha[x * 3 + 2]
            if b - r >= AZUL_A_MAIS_CEU:
                ceu += 1
    return ceu / total


def teto_360(metricas_com, metricas_sem, png_com, png_sem):
    """Foto 360° com e sem o teto só para a câmera e o reflexo: o teto aparece sem mudar a luz do cômodo.

    Confere: nos pontos 0 a 3 (piso e paredes), a luminância e a razão R/B da foto com teto ficam a até 2% das da
    sem teto; nos pontos 4 a 6 (teto e espelho), a sem teto é céu (R/B < 0,5) e a com teto é branca (R/B > 0,8);
    na faixa de céu do PNG, a sem teto tem 50% ou mais de pixel de céu e a com teto tem zero (o teto não aparece
    como céu). Um NaN em qualquer medida reprova.
    """
    com = _medidas_do_teto(metricas_com, "com teto")
    sem = _medidas_do_teto(metricas_sem, "sem teto")
    falhas = []
    for i in range(4):
        (lum_c, rb_c), (lum_s, rb_s) = com[i], sem[i]
        if not abs(lum_c - lum_s) <= TOLERANCIA_CENARIO_360 * abs(lum_s):
            falhas.append(f"ponto {i}: luminância {lum_c:.4f} com teto x {lum_s:.4f} sem ({abs(lum_c - lum_s) / abs(lum_s):.2%}, limite 2%)")
        if not abs(rb_c - rb_s) <= TOLERANCIA_CENARIO_360 * abs(rb_s):
            falhas.append(f"ponto {i}: R/B {rb_c:.4f} com teto x {rb_s:.4f} sem ({abs(rb_c - rb_s) / abs(rb_s):.2%}, limite 2%)")
    for i in (4, 5, 6):
        rb_sem, rb_com = sem[i][1], com[i][1]
        if not rb_sem < LIMITE_CEU_RB:
            falhas.append(f"ponto {i}: R/B sem teto {rb_sem:.4f} não é céu (tem de ser < 0,5)")
        if not rb_com > LIMITE_BRANCO_RB:
            falhas.append(f"ponto {i}: R/B com teto {rb_com:.4f} não é branco (tem de ser > 0,8)")
    fracao_sem = _fracao_de_ceu(png_sem, "sem teto")
    fracao_com = _fracao_de_ceu(png_com, "com teto")
    if fracao_sem < FRACAO_CEU_MINIMA_SEM_TETO:
        falhas.append(f"PNG sem teto: {fracao_sem:.1%} de pixel de céu na faixa (tem de ser 50% ou mais; o detector não vê o céu)")
    if fracao_com != 0:
        falhas.append(f"PNG com teto: {fracao_com:.1%} de pixel de céu na faixa (tem de ser zero; o teto apareceu como céu)")
    if falhas:
        raise SystemExit("FALHOU: " + "; ".join(falhas))
    print(
        f"ok: o teto não muda o cômodo (pontos 0 a 3 dentro de 2%), é branco no teto e no espelho e céu na sem teto "
        f"({fracao_sem:.1%} x {fracao_com:.1%} de pixel de céu na faixa)"
    )


if __name__ == "__main__":
    if len(sys.argv) == 4 and sys.argv[1] == "seis-direcoes":
        seis_direcoes(sys.argv[2], sys.argv[3])
    elif len(sys.argv) == 4 and sys.argv[1] == "ceu":
        ceu(sys.argv[2], sys.argv[3])
    elif len(sys.argv) == 5 and sys.argv[1] == "agx":
        agx_confere(sys.argv[2], sys.argv[3], sys.argv[4])
    elif len(sys.argv) == 4 and sys.argv[1] == "fotometria":
        fotometria(sys.argv[2], sys.argv[3])
    elif len(sys.argv) == 3 and sys.argv[1] == "noite-pontos":
        import json

        print(json.dumps(noite_pontos(sys.argv[2])))
    elif len(sys.argv) in (7, 8) and sys.argv[1] == "noite":
        if len(sys.argv) == 8 and sys.argv[7] != "--limpa":
            raise SystemExit(f"FALHOU: opção desconhecida {sys.argv[7]!r}; a única é --limpa")
        noite(sys.argv[2], sys.argv[3], sys.argv[4], sys.argv[5], sys.argv[6], limpa=len(sys.argv) == 8)
    elif len(sys.argv) == 4 and sys.argv[1] == "projeto":
        projeto(sys.argv[2], sys.argv[3])
    elif len(sys.argv) == 6 and sys.argv[1] == "teto-360":
        teto_360(sys.argv[2], sys.argv[3], sys.argv[4], sys.argv[5])
    elif len(sys.argv) == 4 and sys.argv[1] == "fotometria-vidro":
        fotometria_vidro(sys.argv[2], sys.argv[3])
    elif len(sys.argv) == 5 and sys.argv[1] == "fotometria-luzes":
        fotometria_luzes(sys.argv[2], sys.argv[3], sys.argv[4])
    elif len(sys.argv) == 6 and sys.argv[1] == "limpeza":
        limpeza(sys.argv[2], sys.argv[3], sys.argv[4], sys.argv[5])
    elif len(sys.argv) == 4 and sys.argv[1] == "comparar":
        comparar(sys.argv[2], sys.argv[3])
    elif len(sys.argv) == 3 and sys.argv[1] in ("lateralidade", "cozinha", "texturas", "projeto"):
        {"lateralidade": lateralidade, "cozinha": cozinha, "texturas": texturas, "projeto": projeto}[sys.argv[1]](sys.argv[2])
    else:
        raise SystemExit(__doc__)
