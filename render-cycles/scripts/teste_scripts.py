#!/usr/bin/env python3
"""Testes dos modos `comparar` e `texturas` de confere_imagem.py e de licencas_vcpkg.py.

Só biblioteca padrão. Os scripts rodam com `python -I`, numa pasta temporária, como no CI.
Uso: python3 render-cycles/scripts/teste_scripts.py
"""
import importlib.util
import json
import math
import os
import re
import struct
import subprocess
import sys
import tempfile
import unittest
import zlib

PASTA = os.path.dirname(os.path.abspath(__file__))
CONFERE = os.path.join(PASTA, "confere_imagem.py")
LICENCAS = os.path.join(PASTA, "licencas_vcpkg.py")
LICENCAS_LINUX = os.path.join(PASTA, "licencas_linux.py")


def rodar(script, *args):
    return subprocess.run(
        [sys.executable, "-I", script, *args], capture_output=True, text=True, encoding="utf-8"
    )


def gravar_png(caminho, largura, altura, pixel):
    """PNG RGB de 8 bits, sem entrelaçamento e com filtro 0. `pixel(x, y)` devolve (r, g, b)."""
    bruto = bytearray()
    for y in range(altura):
        bruto.append(0)
        for x in range(largura):
            bruto.extend(pixel(x, y))

    def bloco(tipo, corpo):
        return struct.pack(">I", len(corpo)) + tipo + corpo + struct.pack(">I", zlib.crc32(tipo + corpo))

    ihdr = struct.pack(">IIBBBBB", largura, altura, 8, 2, 0, 0, 0)
    dados = (
        b"\x89PNG\r\n\x1a\n"
        + bloco(b"IHDR", ihdr)
        + bloco(b"IDAT", zlib.compress(bytes(bruto)))
        + bloco(b"IEND", b"")
    )
    with open(caminho, "wb") as f:
        f.write(dados)


def cor(valor):
    return lambda x, y: (valor, valor, valor)


def com_pixels_diferentes(n):
    """Imagem 100x100 cinza 100, com vermelho 130 nos `n` primeiros pixels (em ordem de linha)."""

    def pixel(x, y):
        if y * 100 + x < n:
            return (130, 100, 100)
        return (100, 100, 100)

    return pixel


def espalhados(n, diferenca):
    """Imagem 100x100 cinza 100, com vermelho +`diferenca` em `n` pixels espalhados (passo fixo 97)."""
    marcados = {(i * 97) % 10000 for i in range(n)}

    def pixel(x, y):
        if y * 100 + x in marcados:
            return (100 + diferenca, 100, 100)
        return (100, 100, 100)

    return pixel


def com_bloco(x0, y0, delta, tam=16):
    """Cinza 100; o bloco tam x tam no canto (x0, y0) recebe +delta em todo canal."""

    def pixel(x, y):
        v = 100 + delta if x0 <= x < x0 + tam and y0 <= y < y0 + tam else 100
        return (v, v, v)

    return pixel


def xadrez(x0, y0, delta, tam=16):
    """Cinza 100; dentro do bloco, o quadriculado alterna +delta e -delta (a média do bloco não muda)."""

    def pixel(x, y):
        if x0 <= x < x0 + tam and y0 <= y < y0 + tam:
            v = 100 + (delta if (x + y) % 2 == 0 else -delta)
        else:
            v = 100
        return (v, v, v)

    return pixel


def meio_grau(passo_extra=False):
    """Cinza 100, com +1 em todo canal nos pixels do xadrez: média de 0,5. Com `passo_extra`, mais um canal +1."""

    def pixel(x, y):
        if passo_extra and (x, y) == (0, 1):
            return (101, 100, 100)
        v = 101 if (x + y) % 2 == 0 else 100
        return (v, v, v)

    return pixel


class CompararTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.dir = self.tmp.name

    def tearDown(self):
        self.tmp.cleanup()

    def comparar(self, pixel_a, pixel_b, tamanho=(100, 100), tamanho_b=None):
        a = os.path.join(self.dir, "a.png")
        b = os.path.join(self.dir, "b.png")
        gravar_png(a, tamanho[0], tamanho[1], pixel_a)
        gravar_png(b, *(tamanho_b or tamanho), pixel_b)
        return rodar(CONFERE, "comparar", a, b)

    def test_iguais_passa(self):
        r = self.comparar(cor(100), cor(100))
        self.assertEqual(r.returncode, 0, r.stderr)

    def test_media_de_meio_grau_passa_no_limite(self):
        r = self.comparar(cor(100), meio_grau())
        self.assertEqual(r.returncode, 0, r.stderr)

    def test_media_um_passo_acima_do_limite_reprova(self):
        r = self.comparar(cor(100), meio_grau(passo_extra=True))
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("diferença média", r.stderr)

    def test_mais_tres_em_todo_canal_reprova(self):
        r = self.comparar(cor(100), cor(103))
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("FALHOU", r.stderr)

    def test_um_por_mil_de_pixels_diferentes_passa_no_limite(self):
        r = self.comparar(cor(100), com_pixels_diferentes(10))
        self.assertEqual(r.returncode, 0, r.stderr)

    def test_um_por_mil_mais_um_pixel_reprova(self):
        r = self.comparar(cor(100), com_pixels_diferentes(11))
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("pixels demais", r.stderr)
        self.assertIn("(limite 0.1%)", r.stdout)

    def test_tamanhos_diferentes_reprova(self):
        r = self.comparar(cor(100), cor(100), tamanho_b=(100, 101))
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("tamanhos diferentes", r.stderr)

    def test_bloco_16x16_com_mais_3_reprova_com_media_e_fracao_ok(self):
        r = self.comparar(cor(100), com_bloco(0, 0, 3), tamanho=(320, 320))
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("bloco 16x16", r.stderr)
        self.assertIn("x=0, y=0", r.stderr)

    def test_bloco_com_mais_2_passa_no_limite(self):
        r = self.comparar(cor(100), com_bloco(16, 32, 2), tamanho=(320, 320))
        self.assertEqual(r.returncode, 0, r.stderr)

    def test_bloco_com_mais_3_reprova(self):
        r = self.comparar(cor(100), com_bloco(16, 32, 3), tamanho=(320, 320))
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("bloco 16x16", r.stderr)

    def test_xadrez_que_cancela_na_media_do_bloco_passa(self):
        r = self.comparar(cor(100), xadrez(0, 0, 20), tamanho=(320, 320))
        self.assertEqual(r.returncode, 0, r.stderr)

    def test_limiar_por_pixel_24_espalhados_passa(self):
        r = self.comparar(cor(100), espalhados(101, 24))
        self.assertEqual(r.returncode, 0, r.stderr)

    def test_limiar_por_pixel_25_no_limite_de_0_1_por_cento_passa(self):
        r = self.comparar(cor(100), espalhados(10, 25))
        self.assertEqual(r.returncode, 0, r.stderr)

    def test_limiar_por_pixel_25_um_pixel_acima_do_limite_reprova_pela_fracao(self):
        r = self.comparar(cor(100), espalhados(11, 25))
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("pixels demais", r.stderr)


MIT = "Permission is hereby granted, free of charge, to any person obtaining a copy of this software.\n"
GPL = "This program is free software; you can redistribute it under the GNU General Public License.\n"
LGPL = "Licença: LGPL-2.1-or-later\n"
FRASE_ZSTD = "ZSTD is dual licensed under BSD and GPLv2\n"


class LicencasTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.raiz = self.tmp.name
        os.makedirs(os.path.join(self.raiz, "share"))

    def tearDown(self):
        self.tmp.cleanup()

    def porta(self, nome, copyright=None, spdx=True, licenca="MIT", declarada=None):
        """`licenca` vai em licenseConcluded (None grava NOASSERTION); `declarada` vai em licenseDeclared."""
        pasta = os.path.join(self.raiz, "share", nome)
        os.makedirs(pasta, exist_ok=True)
        if copyright is not None:
            with open(os.path.join(pasta, "copyright"), "w", encoding="utf-8") as f:
                f.write(copyright)
        if spdx:
            pacote = {
                "SPDXID": "SPDXRef-port",
                "licenseConcluded": licenca if licenca is not None else "NOASSERTION",
            }
            if declarada is not None:
                pacote["licenseDeclared"] = declarada
            with open(os.path.join(pasta, "vcpkg.spdx.json"), "w", encoding="utf-8") as f:
                json.dump({"spdxVersion": "SPDX-2.3", "packages": [pacote]}, f)

    def licencas(self, *extra):
        return rodar(LICENCAS, self.raiz, *extra)

    def test_mit_declarada_passa(self):
        self.porta("mit", MIT, licenca="MIT")
        r = self.licencas()
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)

    def test_mpl_fora_da_lista_reprova(self):
        self.porta("mpl", MIT, licenca="MPL-2.0")
        r = self.licencas()
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("licença fora da lista: MPL-2.0", r.stdout)

    def test_gpl_reprova(self):
        self.porta("gpl", GPL, licenca="GPL-2.0-only")
        self.assertNotEqual(self.licencas().returncode, 0)

    def test_lgpl_no_texto_reprova_mesmo_com_licenca_declarada_aceita(self):
        # Declarada MIT de propósito: só o texto (a regex) pode reprovar esta porta.
        self.porta("lgpl", LGPL, licenca="MIT")
        self.assertNotEqual(self.licencas().returncode, 0)

    def test_lgpl_declarada_reprova_pela_lista(self):
        self.porta("lgpl-decl", MIT, licenca="LGPL-2.1-or-later")
        r = self.licencas()
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("licença fora da lista: LGPL-2.1-or-later", r.stdout)

    def test_lgpl_por_extenso_quebrada_em_linha_reprova(self):
        self.porta("quebra", "GNU Lesser General Public\nLicense\n", licenca="MIT")
        self.assertNotEqual(self.licencas().returncode, 0)

    def test_general_public_com_asterisco_na_linha_seguinte_reprova(self):
        self.porta("asterisco", "General Public\n * License\n", licenca="MIT")
        self.assertNotEqual(self.licencas().returncode, 0)

    def test_zstd_com_a_frase_e_or_com_bsd_passa_como_licenca_dupla(self):
        self.porta("zstd", FRASE_ZSTD, licenca="BSD-3-Clause OR GPL-2.0-only")
        r = self.licencas()
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertIn("licença dupla: usamos a BSD", r.stdout)

    def test_zstd_com_gpl_sem_a_frase_reprova(self):
        self.porta("zstd", GPL, licenca="BSD-3-Clause OR GPL-2.0-only")
        self.assertNotEqual(self.licencas().returncode, 0)

    def test_outra_porta_com_a_frase_do_zstd_reprova(self):
        self.porta("outra", FRASE_ZSTD, licenca="BSD-3-Clause OR GPL-2.0-only")
        self.assertNotEqual(self.licencas().returncode, 0)

    def test_and_com_licenca_fora_da_lista_reprova(self):
        self.porta("misto", MIT, licenca="MIT AND MPL-2.0")
        r = self.licencas()
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("licença fora da lista: MIT AND MPL-2.0", r.stdout)

    def test_expressao_com_parenteses_reprova(self):
        self.porta("paren", MIT, licenca="MIT OR (Apache-2.0 AND ISC)")
        self.assertNotEqual(self.licencas().returncode, 0)

    def test_and_e_or_misturados_reprova(self):
        self.porta("mistura", MIT, licenca="MIT AND Apache-2.0 OR ISC")
        self.assertNotEqual(self.licencas().returncode, 0)

    def test_embree_sem_licenca_com_a_frase_passa_pelo_texto(self):
        self.porta("embree", "Licensed under the Apache License, Version 2.0\n", licenca=None)
        r = self.licencas()
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertIn("conferida pelo texto", r.stdout)

    def test_embree_sem_licenca_sem_a_frase_reprova(self):
        self.porta("embree", "Copyright Embree authors\n", licenca=None)
        r = self.licencas()
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("licença não declarada", r.stdout)

    def test_outra_porta_sem_licenca_reprova(self):
        self.porta("outra-sem-licenca", MIT, licenca=None)
        self.assertNotEqual(self.licencas().returncode, 0)

    def test_licenca_declarada_vale_se_concluded_for_noassertion(self):
        self.porta("declarada", MIT, licenca=None, declarada="MIT")
        r = self.licencas()
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)

    def test_spdx_sem_copyright_reprova(self):
        self.porta("sem-copia", None, licenca="MIT")
        r = self.licencas()
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("sem arquivo copyright (conferir)", r.stdout)

    def test_copyright_sem_spdx_tambem_e_conferido(self):
        self.porta("so-copia", GPL, spdx=False)
        self.assertNotEqual(self.licencas().returncode, 0)

    def test_share_sem_porta_reprova(self):
        r = self.licencas()
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("nenhuma porta", r.stderr)

    def test_pasta_sem_os_dois_arquivos_ao_lado_de_porta_mit_e_ignorada(self):
        os.makedirs(os.path.join(self.raiz, "share", "vazia"))
        self.porta("mit", MIT, licenca="MIT")
        r = self.licencas()
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)

    def test_licenca_nula_do_vcpkg_com_a_frase_do_embree_passa(self):
        self.porta("embree", "Licensed under the Apache License, Version 2.0\n", licenca="LicenseRef-vcpkg-null")
        r = self.licencas()
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertIn("conferida pelo texto", r.stdout)

    def test_licenca_nula_do_vcpkg_sem_a_frase_do_embree_reprova(self):
        self.porta("embree", "Copyright Embree authors\n", licenca="LicenseRef-vcpkg-null")
        self.assertNotEqual(self.licencas().returncode, 0)

    def test_outra_porta_com_licenca_nula_do_vcpkg_reprova(self):
        self.porta("outra-nula", MIT, licenca="LicenseRef-vcpkg-null")
        self.assertNotEqual(self.licencas().returncode, 0)

    def test_zstd_com_expressao_entre_parenteses_e_a_frase_passa(self):
        self.porta("zstd", FRASE_ZSTD, licenca="(BSD-3-Clause OR GPL-2.0-only)")
        r = self.licencas()
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertIn("licença dupla: usamos a BSD", r.stdout)

    def test_parenteses_de_uma_licenca_so_reprovam(self):
        self.porta("so-gpl", MIT, licenca="(GPL-2.0-only)")
        self.assertNotEqual(self.licencas().returncode, 0)

    def test_dois_pares_de_parenteses_em_and_reprovam(self):
        self.porta("and-mpl", MIT, licenca="(MIT) AND (MPL-2.0)")
        self.assertNotEqual(self.licencas().returncode, 0)

    def test_dois_pares_de_parenteses_em_and_com_mit_reprovam(self):
        self.porta("and-mit", MIT, licenca="(MIT) AND (MIT)")
        self.assertNotEqual(self.licencas().returncode, 0)

    def test_parenteses_duplos_em_volta_da_expressao_reprovam(self):
        self.porta("duplo", MIT, licenca="((MIT))")
        self.assertNotEqual(self.licencas().returncode, 0)

    def test_saida_e_gravada_com_o_relatorio(self):
        self.porta("mit", MIT, licenca="MIT")
        saida = os.path.join(self.raiz, "relatorio.md")
        r = self.licencas("--saida", saida)
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        with open(saida, encoding="utf-8") as f:
            self.assertIn("| mit |", f.read())


# Modo `texturas`: imagens sintéticas 640x360 com as janelas 21x21 de confere_imagem.py nos mesmos pontos.
# Valores medidos da cena --texturas (ver confere_imagem.py): a imagem "certa" tem que passar.
PLACA_1_CERTA = [
    ((221, 155), (95, 2, 2)),  # cima-esquerda: vermelha
    ((271, 155), (2, 63, 1)),  # cima-direita: verde
    ((221, 205), (3, 2, 70)),  # baixo-esquerda: azul
    ((271, 205), (91, 73, 5)),  # baixo-direita: amarela
]
PLACA_2_CERTA = [
    ((369, 155), (63, 63, 63)),  # cima-esquerda: mais clara (relevo para a direita)
    ((419, 155), (27, 27, 27)),
    ((369, 205), (63, 63, 63)),  # baixo-esquerda: mais clara
    ((419, 205), (27, 27, 27)),
]
PLACA_3_CERTA = [
    ((302, 292), (242, 201, 135)),  # metade esquerda: lisa (rugosidade 0,3), mais clara
    ((338, 290), (86, 27, 2)),  # metade direita: fosca (rugosidade 0,9)
]
CENA_CERTA = PLACA_1_CERTA + PLACA_2_CERTA + PLACA_3_CERTA
FUNDO_TEXTURAS = (128, 128, 128)


def cenario(janelas):
    """Pixel(x, y) de uma imagem com a janela 21x21 de cada (centro, cor); o resto é cinza médio."""
    tabela = {}
    for (cx, cy), cor in janelas:
        for y in range(cy - 10, cy + 11):
            for x in range(cx - 10, cx + 11):
                tabela[(x, y)] = cor
    return lambda x, y: tabela.get((x, y), FUNDO_TEXTURAS)


def espelhado_na_horizontal(pixel):
    return lambda x, y: pixel(639 - x, y)


def de_cabeca_para_baixo(pixel):
    return lambda x, y: pixel(x, 359 - y)


class TexturasTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.dir = self.tmp.name

    def tearDown(self):
        self.tmp.cleanup()

    def conferir(self, pixel, tamanho=(640, 360)):
        caminho = os.path.join(self.dir, "texturas.png")
        gravar_png(caminho, tamanho[0], tamanho[1], pixel)
        return rodar(CONFERE, "texturas", caminho)

    def test_certa_passa_e_imprime_as_medidas(self):
        r = self.conferir(cenario(CENA_CERTA))
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn("placa 1 cima-esquerda (221,155): R=95.0 G=2.0 B=2.0", r.stdout)
        self.assertIn("placa 2 baixo-direita (419,205): luma=27.0", r.stdout)
        self.assertIn("placa 3 esquerda (302,292): R=242.0 G=201.0 B=135.0", r.stdout)

    def test_espelhada_na_horizontal_reprova(self):
        r = self.conferir(espelhado_na_horizontal(cenario(CENA_CERTA)))
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("FALHOU", r.stderr)

    def test_de_cabeca_para_baixo_reprova(self):
        r = self.conferir(de_cabeca_para_baixo(cenario(CENA_CERTA)))
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("placa 1 cima-esquerda deve ser vermelha", r.stderr)

    def test_relevo_trocado_reprova(self):
        trocado = [
            ((369, 155), (27, 27, 27)),
            ((419, 155), (63, 63, 63)),
            ((369, 205), (27, 27, 27)),
            ((419, 205), (63, 63, 63)),
        ]
        r = self.conferir(cenario(PLACA_1_CERTA + trocado + PLACA_3_CERTA))
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("placa 2 em cima", r.stderr)
        self.assertIn("placa 2 embaixo", r.stderr)

    def test_cores_da_placa_1_trocadas_reprova(self):
        trocadas = [
            ((221, 155), (2, 63, 1)),  # verde no lugar do vermelho
            ((271, 155), (95, 2, 2)),
            ((221, 205), (3, 2, 70)),
            ((271, 205), (91, 73, 5)),
        ]
        r = self.conferir(cenario(trocadas + PLACA_2_CERTA + PLACA_3_CERTA))
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("placa 1 cima-esquerda deve ser vermelha", r.stderr)

    def test_tamanho_errado_reprova(self):
        r = self.conferir(cenario(CENA_CERTA), tamanho=(640, 359))
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("tamanho 640x359", r.stderr)

    def test_relevo_lido_como_srgb_reprova_pelos_valores_medidos(self):
        # Relevo lido como sRGB sai mais escuro nesta exposição (17 EV): 24 e 7 no lugar de 63 e 27.
        lido = [
            ((369, 155), (24, 24, 24)),
            ((419, 155), (7, 7, 7)),
            ((369, 205), (24, 24, 24)),
            ((419, 205), (7, 7, 7)),
        ]
        r = self.conferir(cenario(PLACA_1_CERTA + lido + PLACA_3_CERTA))
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("placa 2 cima-esquerda fora de luma 63", r.stderr)

    def test_placa_3_com_as_metades_iguais_reprova(self):
        iguais = [
            ((302, 292), (242, 201, 135)),
            ((338, 290), (242, 201, 135)),
        ]
        r = self.conferir(cenario(CENA_CERTA[:8] + iguais))
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("1,25", r.stderr)


# Modo `projeto`: imagens sintéticas 1280x720. A certa tem variação dentro das janelas (ponto médio), com a
# média medida; as erradas são piso preto, porta branca e porta lisa (sem textura).
PROJETO_FUNDO = (120, 120, 120)


def pixel_do_projeto(janelas):
    """Pixel(x, y) com as janelas dadas: ((cx, cy), meia, função (x, y) -> cor); o resto é cinza médio."""

    def pixel(x, y):
        for (cx, cy), meia, cor in janelas:
            if abs(x - cx) <= meia and abs(y - cy) <= meia:
                return cor(x, y)
        return PROJETO_FUNDO

    return pixel


def com_listras(media):
    """Porta com variação de ±10 em cada coluna par ou ímpar: desvio de luma 10 (acima do ponto médio)."""
    return lambda x, y: tuple(c + (10 if x % 2 == 0 else -10) for c in media)


def cor_lisa(media):
    return lambda x, y: media


def com_juntas(media):
    """Piso com blocos 4x4 alternados em ±5 (as juntas): desvio dos blocos 5, acima do ponto médio."""

    def cor(x, y):
        par = ((x - 390) // 4 + (y - 640) // 4) % 2 == 0
        return tuple(c + (5 if par else -5) for c in media)

    return cor


PORTA_AEREO = ((465, 120), 10)
PORTA_BALCAO = ((735, 480), 10)
PISO = ((410, 660), 20)
MEDIA_AEREO = (217, 193, 159)
MEDIA_BALCAO = (216, 191, 153)
MEDIA_PISO = (171, 167, 163)


def cena_certa():
    return [
        (PORTA_AEREO[0], PORTA_AEREO[1], com_listras(MEDIA_AEREO)),
        (PORTA_BALCAO[0], PORTA_BALCAO[1], com_listras(MEDIA_BALCAO)),
        (PISO[0], PISO[1], com_juntas(MEDIA_PISO)),
    ]


class ProjetoTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.dir = self.tmp.name

    def tearDown(self):
        self.tmp.cleanup()

    def conferir(self, pixel, tamanho=(1280, 720)):
        caminho = os.path.join(self.dir, "projeto.png")
        gravar_png(caminho, tamanho[0], tamanho[1], pixel)
        return rodar(CONFERE, "projeto", caminho)

    def test_certa_passa_e_imprime_as_medidas(self):
        r = self.conferir(pixel_do_projeto(cena_certa()))
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertIn("porta do aéreo (465,120): R=216.5 G=192.5 B=158.5", r.stdout)
        self.assertIn("piso (410,660) 41x41", r.stdout)

    def test_piso_preto_reprova(self):
        cena = [(PORTA_AEREO[0], PORTA_AEREO[1], com_listras(MEDIA_AEREO)),
                (PORTA_BALCAO[0], PORTA_BALCAO[1], com_listras(MEDIA_BALCAO)),
                (PISO[0], PISO[1], cor_lisa((0, 0, 0)))]
        r = self.conferir(pixel_do_projeto(cena))
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("piso: média fora", r.stderr)

    def test_porta_branca_reprova(self):
        cena = [(PORTA_AEREO[0], PORTA_AEREO[1], cor_lisa((255, 255, 255))),
                (PORTA_BALCAO[0], PORTA_BALCAO[1], com_listras(MEDIA_BALCAO)),
                (PISO[0], PISO[1], com_juntas(MEDIA_PISO))]
        r = self.conferir(pixel_do_projeto(cena))
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("porta do aéreo: média fora", r.stderr)

    def test_porta_lisa_reprova_sem_textura(self):
        cena = [(PORTA_AEREO[0], PORTA_AEREO[1], cor_lisa(MEDIA_AEREO)),
                (PORTA_BALCAO[0], PORTA_BALCAO[1], com_listras(MEDIA_BALCAO)),
                (PISO[0], PISO[1], com_juntas(MEDIA_PISO))]
        r = self.conferir(pixel_do_projeto(cena))
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("porta do aéreo: sem textura visível", r.stderr)

    def test_tamanho_errado_reprova(self):
        r = self.conferir(pixel_do_projeto(cena_certa()), tamanho=(1280, 719))
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("tamanho 1280x719", r.stderr)


# Modo `fotometria-luzes`: três métricas sintéticas com os valores das contas (cd/m², cor neutra).
# Pontual: centro 3,1663 e 30° 2,0566; spot: centro 47,267 e 30° 15,350; fita: centro 12,165.
class FotometriaLuzesTest(unittest.TestCase):
    def _metricas(self, pasta, nome, valores):
        caminho = os.path.join(pasta, nome + ".json")
        pontos = [{"x": 320 + 95 * i, "y": 180, "cd_m2": [v, v, v]} for i, v in enumerate(valores)]
        with open(caminho, "w", encoding="utf-8") as f:
            json.dump({"pontos": pontos}, f)
        return caminho

    def _rodar(self, pontual, spot, fita):
        with tempfile.TemporaryDirectory() as pasta:
            caminhos = [
                self._metricas(pasta, "pontual", pontual),
                self._metricas(pasta, "spot", spot),
                self._metricas(pasta, "fita", fita),
            ]
            return subprocess.run(
                [sys.executable, "-I", CONFERE, "fotometria-luzes", *caminhos],
                capture_output=True, encoding="utf-8",
            )

    def test_valores_das_contas_passam(self):
        r = self._rodar([3.1663, 2.0566], [47.267, 15.350], [12.165])
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertIn("ok: cada luz sai com a fotometria das contas", r.stdout)

    def test_fator_dois_no_spot_reprova(self):
        r = self._rodar([3.1663, 2.0566], [94.534, 30.700], [12.165])
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("FALHOU", r.stderr + r.stdout)

    def test_spot_fora_do_eixo_a_11_por_cento_reprova_e_a_9_passa(self):
        r = self._rodar([3.1663, 2.0566], [47.267, 15.350 * 1.11], [12.165])
        self.assertNotEqual(r.returncode, 0)
        r = self._rodar([3.1663, 2.0566], [47.267, 15.350 * 1.09], [12.165])
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)

    def test_fita_a_6_por_cento_reprova(self):
        r = self._rodar([3.1663, 2.0566], [47.267, 15.350], [12.165 * 1.06])
        self.assertNotEqual(r.returncode, 0)


# Modo `noite`: métricas e PNG sintéticos com os pontos de `noite-pontos` (640x360).
def _parede_refletida(verde):
    # A parede refletida em RGB, com a proporção medida (77,38 / 54,46 / 37,56) e o verde dado.
    return [verde * 77.38 / 54.46, verde, verde * 37.56 / 54.46]


class NoiteTest(unittest.TestCase):
    PONTOS = {
        "parede_fita": [261, 177],
        "espelho": [471, 159],
        "parede_espelho": [574, 163],
        "piso_globo": [327, 351],
        "piso_atras_vidro": [264, 284],
        "reflexo_parede": [455, 150],
        "reflexo_janela": [505, 150],
        "porta_no_espelho": [485, 130],
    }
    DIRETA_PISO_GLOBO = 1.849

    def _metricas(self, pasta, nome, valores):
        caminho = os.path.join(pasta, nome + ".json")
        pontos = [{"x": x, "y": y, "cd_m2": list(v) if isinstance(v, list) else [v, v, v]}
                  for (x, y), v in zip(self.PONTOS.values(), valores)]
        with open(caminho, "w", encoding="utf-8") as f:
            json.dump({"pontos": pontos}, f)
        return caminho

    def _rodar(self, base, sem_vidro, globo, espelho_liso=False, sem_porta=False):
        with tempfile.TemporaryDirectory() as pasta:
            pontos = os.path.join(pasta, "pontos.json")
            dados = dict(self.PONTOS, direta_piso_globo=self.DIRETA_PISO_GLOBO)
            if sem_porta:
                del dados["porta_no_espelho"]
            with open(pontos, "w", encoding="utf-8") as f:
                json.dump(dados, f)
            m_base = self._metricas(pasta, "base", base)
            m_sv = self._metricas(pasta, "sem_vidro", sem_vidro)
            m_gs = self._metricas(pasta, "globo", globo)
            png = os.path.join(pasta, "base.png")
            cor = (120, 120, 120) if espelho_liso else None

            def pixel(x, y):
                if cor is not None:
                    return cor
                return (200, 200, 200) if (x // 3 + y // 3) % 2 == 0 else (40, 40, 40)

            gravar_png(png, 640, 360, pixel)
            return subprocess.run(
                [sys.executable, "-I", CONFERE, "noite", pontos, m_base, m_sv, m_gs, png],
                capture_output=True, encoding="utf-8",
            )

    # Valores medidos na cena de noite (31/12/2026, adaptador de 78cfcd8, vidro [204, 226, 235]): parede da
    # fita em RGB 82,97 / 78,68 / 48,66; espelho 50,37 contra parede 32,50; piso do globo 37,10 (com sombra
    # 32,05); piso atrás da porta 21,64 com o vidro e 46,04 sem (razão 0,470); reflexo da parede 54,46 e da
    # janela 4,55. A diferença do globo é 5,05.
    # A porta refletida no espelho (485,130): azul/vermelho 1,946 contra a parede refletida (sem a cor, 1,0).
    BOM = dict(base=[[82.967, 78.676, 48.655], 50.37, 32.5, 37.1, 21.64, [77.38, 54.46, 37.56], 4.55, [27.6, 29.72, 26.06]],
               sem_vidro=[[291.39, 177.34, 91.98], 51.32, 32.53, 37.42, 46.04, 53.74, 4.55],
               globo=[[76.69, 74.73, 47.45], 42.99, 22.48, 32.05, 19.06, 46.5, 4.1])

    def test_cena_boa_passa(self):
        r = self._rodar(self.BOM["base"], self.BOM["sem_vidro"], self.BOM["globo"])
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertIn("ok: vidro, espelho e globo conferem", r.stdout)

    def test_vidro_sem_perda_reprova(self):
        base = list(self.BOM["base"])
        base[4] = self.BOM["sem_vidro"][4] * 0.98
        r = self._rodar(base, self.BOM["sem_vidro"], self.BOM["globo"])
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("vidro", r.stderr)

    def test_vidro_fora_de_10_por_cento_do_medido_reprova(self):
        base = list(self.BOM["base"])
        base[4] = self.BOM["sem_vidro"][4] * 0.38
        r = self._rodar(base, self.BOM["sem_vidro"], self.BOM["globo"])
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("±10% do valor medido", r.stderr)

    def test_espelho_abaixo_de_5_por_cento_reprova(self):
        base = list(self.BOM["base"])
        base[1] = 0.04 * base[2]
        r = self._rodar(base, self.BOM["sem_vidro"], self.BOM["globo"])
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("espelho", r.stderr)

    def test_reflexo_da_parede_abaixo_de_3_vezes_a_janela_reprova(self):
        base = list(self.BOM["base"])
        base[5] = _parede_refletida(2.0 * base[6])  # rugosidade 1: a parede e a janela refletidas quase se igualam
        r = self._rodar(base, self.BOM["sem_vidro"], self.BOM["globo"])
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("3 vezes o da janela", r.stderr)

    def test_reflexo_da_parede_com_3_vezes_a_janela_passa(self):
        base = list(self.BOM["base"])
        base[5] = _parede_refletida(3.0 * base[6] + 0.01)  # acima do limite, logo passa
        r = self._rodar(base, self.BOM["sem_vidro"], self.BOM["globo"])
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)

    def test_espelho_liso_reprova(self):
        r = self._rodar(self.BOM["base"], self.BOM["sem_vidro"], self.BOM["globo"], espelho_liso=True)
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("lisa", r.stderr)

    def test_globo_abaixo_de_0_8_da_direta_reprova(self):
        globo = list(self.BOM["globo"])
        globo[3] = self.BOM["base"][3] - 1.0  # diferença 1,0 < 0,8 × 1,849
        r = self._rodar(self.BOM["base"], self.BOM["sem_vidro"], globo)
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("0,8 vez a luz direta", r.stderr)

    def test_globo_fora_de_15_por_cento_do_medido_reprova(self):
        globo = list(self.BOM["globo"])
        globo[3] = self.BOM["base"][3] - 2.5  # diferença 2,5: passa de 0,8 × direta, mas não é 4,86 ±15%
        r = self._rodar(self.BOM["base"], self.BOM["sem_vidro"], globo)
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("±15% do valor medido", r.stderr)

    def test_ponto_da_porta_no_espelho_ausente_reprova(self):
        r = self._rodar(self.BOM["base"], self.BOM["sem_vidro"], self.BOM["globo"], sem_porta=True)
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("falta o ponto da porta refletida", r.stderr)


class FotometriaTest(unittest.TestCase):
    # O centro do piso fosco: 6.891,6 cd/m² no sol e 500 cd/m² no céu, nos três canais.
    def _rodar(self, sol, ceu):
        with tempfile.TemporaryDirectory() as pasta:
            caminhos = []
            for nome, valor in (("sol", sol), ("ceu", ceu)):
                caminho = os.path.join(pasta, nome + ".json")
                with open(caminho, "w", encoding="utf-8") as f:
                    json.dump({"pontos": [{"x": 320, "y": 180, "cd_m2": [valor] * 3}]}, f)
                caminhos.append(caminho)
            return subprocess.run([sys.executable, "-I", CONFERE, "fotometria", *caminhos],
                                  capture_output=True, encoding="utf-8")

    def test_sol_e_ceu_com_as_contas_passam(self):
        r = self._rodar(6891.6, 500.0)
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertIn("ok: o piso fosco sai com a luminância das contas, sol e céu", r.stdout)

    def test_sol_9_por_cento_abaixo_reprova(self):
        r = self._rodar(6891.6 * 0.91, 500.0)
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("sol, canal R", r.stderr)


class AdaptadorTest(unittest.TestCase):
    # fmaxf/fminf sem std:: ou ccl:: (o Linux aceita; no Windows, o UCRT e o ccl::fmaxf são ambíguos).
    PADRAO = re.compile(r"(?<![\w:.>])(fmaxf|fminf)\s*\(")

    def test_fmaxf_e_fminf_sem_qualificacao_nao_aparecem_no_adaptador(self):
        pasta = os.path.join(os.path.dirname(PASTA), "adaptador")
        achados = []
        for nome in sorted(os.listdir(pasta)):
            if not nome.endswith(".cpp"):
                continue
            with open(os.path.join(pasta, nome), encoding="utf-8") as f:
                for n, linha in enumerate(f, 1):
                    if self.PADRAO.search(linha):
                        achados.append(f"{nome}:{n}")
        self.assertEqual(achados, [], "use std::max/std::min no lugar de fmaxf/fminf")

    def test_o_padrao_pega_a_chamada_sem_qualificacao(self):
        self.assertIsNotNone(self.PADRAO.search("x = fmaxf(1e-4f, y);"))
        self.assertIsNotNone(self.PADRAO.search("x = fminf (1.0f, y);"))
        self.assertIsNone(self.PADRAO.search("x = std::max(1e-4f, y);"))
        self.assertIsNone(self.PADRAO.search("x = ccl::fmaxf(1.0f, y);"))


class PortaNoEspelhoTest(unittest.TestCase):
    def _rodar(self, porta):
        import importlib.util

        spec = importlib.util.spec_from_file_location("confere_imagem", CONFERE)
        modulo = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(modulo)
        with tempfile.TemporaryDirectory() as pasta:
            pontos = os.path.join(pasta, "pontos.json")
            with open(pontos, "w", encoding="utf-8") as f:
                json.dump({"porta_no_espelho": [485, 130], "reflexo_parede": [455, 150]}, f)
            base = os.path.join(pasta, "base.json")
            with open(base, "w", encoding="utf-8") as f:
                json.dump({"pontos": [
                    {"x": 485, "y": 130, "cd_m2": porta},
                    {"x": 455, "y": 150, "cd_m2": [77.38, 54.46, 37.56]},
                ]}, f)
            return modulo.porta_no_espelho(pontos, base)

    def test_faixa_azul_da_porta_passa(self):
        # Razão 1,946, dentro de ±10% de 1,909.
        self.assertEqual(self._rodar([27.6, 29.72, 26.06]), [])

    def test_porta_sem_tinta_azul_reprova(self):
        # Razão 1,045: a porta refletida sem a cor do vidro (o caso sem "Is Singular Ray").
        self.assertNotEqual(self._rodar([27.6, 29.72, 14.0]), [])


class FotometriaVidroTest(unittest.TestCase):
    # Valores das contas de Fresnel (IOR 1,5, sRGB 200, 120, 60, transmissão 0,8): livre 6.895 cd/m²;
    # mancha/livre 0,91868 nos três canais; pela placa/livre 0,19676, 0,02081 e 0,00120.
    LIVRE = [6895.0, 6895.0, 6895.0]

    def _rodar(self, mancha, placa, nome):
        with tempfile.TemporaryDirectory() as pasta:
            caminhos = []
            for variante in ("liso", "textura"):
                caminho = os.path.join(pasta, f"{variante}.json")
                pontos = [{"x": 420, "y": 180, "cd_m2": self.LIVRE},
                          {"x": 320, "y": 180, "cd_m2": placa},
                          {"x": 320, "y": 228, "cd_m2": mancha}]
                with open(caminho, "w", encoding="utf-8") as f:
                    json.dump({"pontos": pontos}, f)
                caminhos.append(caminho)
            return subprocess.run([sys.executable, "-I", CONFERE, "fotometria-vidro", *caminhos],
                                  capture_output=True, encoding="utf-8")

    def test_contas_de_fresnel_passam(self):
        r = self._rodar([6334.4, 6334.4, 6334.4], [1356.8, 143.5, 8.27], "passa")
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertIn("ok: a placa de vidro sai com as contas de Fresnel", r.stdout)

    def test_mancha_5_por_cento_abaixo_reprova(self):
        r = self._rodar([6334.4 * 0.95] * 3, [1356.8, 143.5, 8.27], "mancha")
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("mancha", r.stderr)

    def test_placa_com_canal_azul_trocado_reprova(self):
        r = self._rodar([6334.4, 6334.4, 6334.4], [1356.8, 143.5, 1356.8], "placa")
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("pela placa, canal B", r.stderr)


class AgxTest(unittest.TestCase):
    # Pixels de AgX para EV 13 (fator 1/(1,2 · 2^13)): 1000 cd/m² em cinza vira (101, 101, 101) e
    # (300, 120, 40) vira (53, 23, 5).
    def _rodar(self, pixel_de_40):
        with tempfile.TemporaryDirectory() as pasta:
            cena = os.path.join(pasta, "cena.json")
            with open(cena, "w", encoding="utf-8") as f:
                json.dump({"camera": {"exposicao_ev": 13.0}}, f)
            metricas = os.path.join(pasta, "m.json")
            with open(metricas, "w", encoding="utf-8") as f:
                json.dump({"fator_de_exposicao": 1.0 / (1.2 * 2.0 ** 13), "pontos": [
                    {"x": 10, "y": 5, "cd_m2": [1000.0, 1000.0, 1000.0]},
                    {"x": 20, "y": 6, "cd_m2": [300.0, 120.0, 40.0]},
                ]}, f)
            png = os.path.join(pasta, "img.png")

            def pixel(x, y):
                if (x, y) == (10, 5):
                    return (101, 101, 101)
                if (x, y) == (20, 6):
                    return pixel_de_40
                return (0, 0, 0)

            gravar_png(png, 32, 16, pixel)
            return subprocess.run([sys.executable, "-I", CONFERE, "agx", png, metricas, cena],
                                  capture_output=True, encoding="utf-8")

    def test_pixels_da_curva_passam(self):
        r = self._rodar((53, 23, 5))
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertIn("ok: a curva AgX do adaptador bate", r.stdout)

    def test_pixel_10_niveis_acima_reprova(self):
        r = self._rodar((63, 33, 15))
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("ponto (20,6)", r.stderr)


# Foto 360° da cena de seis cubos (`seis-direcoes`). A imagem sai da conta da própria cena: cada pixel
# vira uma direção (longitude a partir da frente, latitude a partir do zênite) e o cubo que ela atinge dá a cor.
SEIS_CUBOS = [  # (eixo, sinal, cor): centro a 1000 mm do olho, meia-aresta de 200 mm
    (0, 1, (220, 30, 30)), (0, -1, (30, 30, 220)),
    (1, 1, (30, 200, 30)), (1, -1, (220, 220, 30)),
    (2, 1, (220, 30, 220)), (2, -1, (30, 220, 220)),
]
SEIS_FUNDO = (128, 128, 128)


def _acerta_caixa(d, centro, meia):
    """Distância do olho (na origem) até a caixa que a direção unitária `d` atinge, ou None."""
    t0, t1 = 0.0, math.inf
    for k in range(3):
        lo, hi = centro[k] - meia, centro[k] + meia
        if abs(d[k]) < 1e-12:
            if not lo <= 0.0 <= hi:
                return None
            continue
        ta, tb = lo / d[k], hi / d[k]
        if ta > tb:
            ta, tb = tb, ta
        t0, t1 = max(t0, ta), min(t1, tb)
    return t0 if t0 <= t1 and t1 > 0 else None


def _seis_direcoes_pixels(largura, altura, direcao, alargar_azul=1.0):
    """Linhas de pixels (de cima para baixo) da cena de seis cubos com a câmera virada para `direcao`.
    `alargar_azul` aumenta a largura angular do cubo -X (lateral em `y`) por esse fator."""
    cubos = []
    for eixo, sinal, cor in SEIS_CUBOS:
        meia, centro = 200.0, 1000.0
        if alargar_azul != 1.0 and eixo == 0 and sinal == -1:
            meia = 800 * math.tan(alargar_azul * math.atan(200 / 800))  # face mais perto continua a 800 mm
            centro = 800 + meia
        c = [0.0, 0.0, 0.0]
        c[eixo] = sinal * centro
        cubos.append((c, meia, cor))
    linhas = []
    for y in range(altura):
        theta = math.pi * (y + 0.5) / altura
        linha = []
        for x in range(largura):
            phi = math.pi * (1 - 2 * (x + 0.5) / largura)
            dc = (math.sin(theta) * math.cos(phi), math.sin(theta) * math.sin(phi), math.cos(theta))
            d = (-dc[1], dc[0], dc[2]) if direcao == "y" else dc
            melhor, cor_do_pixel = None, SEIS_FUNDO
            for c, meia, cor in cubos:
                t = _acerta_caixa(d, c, meia)
                if t is not None and (melhor is None or t < melhor):
                    melhor, cor_do_pixel = t, cor
            linha.append(cor_do_pixel)
        linhas.append(linha)
    return linhas


class SeisDirecoesTest(unittest.TestCase):
    W, H = 512, 256  # 28,07° de cubo são 40 pixels: a quantização cabe nas tolerâncias de 5%

    @classmethod
    def setUpClass(cls):
        cls.certa = {d: _seis_direcoes_pixels(cls.W, cls.H, d) for d in ("y", "x")}
        cls.lateral_larga = _seis_direcoes_pixels(cls.W, cls.H, "y", alargar_azul=1.10)

    def setUp(self):
        pasta = tempfile.TemporaryDirectory()
        self.addCleanup(pasta.cleanup)
        self.pasta = pasta.name

    def _conferir(self, linhas, direcao, nome):
        caminho = os.path.join(self.pasta, nome + ".png")
        gravar_png(caminho, self.W, self.H, lambda x, y: linhas[y][x])
        return rodar(CONFERE, "seis-direcoes", caminho, direcao)

    def test_certa_passa_y(self):
        r = self._conferir(self.certa["y"], "y", "certa_y")
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertIn("ok:", r.stdout)

    def test_certa_passa_x(self):
        r = self._conferir(self.certa["x"], "x", "certa_x")
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertIn("ok:", r.stdout)

    def test_espelhada_reprova(self):
        linhas = [linha[::-1] for linha in self.certa["y"]]
        r = self._conferir(linhas, "y", "espelhada")
        self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
        self.assertIn("FALHOU", r.stderr)

    def test_de_cabeca_para_baixo_reprova(self):
        r = self._conferir(self.certa["y"][::-1], "y", "cabeca")
        self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
        self.assertIn("FALHOU", r.stderr)

    def test_girada_5_por_cento_da_largura_reprova(self):
        s = round(0.05 * self.W)
        linhas = [linha[-s:] + linha[:-s] for linha in self.certa["y"]]
        r = self._conferir(linhas, "y", "girada")
        self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
        self.assertIn("FALHOU", r.stderr)

    def test_emenda_com_ultima_coluna_10_niveis_mais_clara_reprova(self):
        linhas = [linha[:-1] + [tuple(min(255, v + 10) for v in linha[-1])] for linha in self.certa["y"]]
        r = self._conferir(linhas, "y", "emenda")
        self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
        self.assertIn("FALHOU", r.stderr)

    def test_emenda_com_ultima_coluna_1_nivel_mais_clara_reprova(self):
        linhas = [linha[:-1] + [tuple(min(255, v + 1) for v in linha[-1])] for linha in self.certa["y"]]
        r = self._conferir(linhas, "y", "emenda_1")
        self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
        self.assertIn("FALHOU", r.stderr)

    def test_lateral_com_largura_10_por_cento_maior_reprova(self):
        r = self._conferir(self.lateral_larga, "y", "lateral")
        self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
        self.assertIn("FALHOU", r.stderr)


class NoitePontosTest(unittest.TestCase):
    # A câmera da cena de noite (640x360, 60 graus), com as luzes da cena real para a direta.
    CAMERA = {"olho": [2.3, 0.55, -2.7], "alvo": [-0.3, 0.15, -0.3], "cima": [0.0, 1.0, -0.0],
              "projecao": {"tipo": "perspectiva", "campo_de_visao_graus": 60.0}, "exposicao_ev": 7.0}

    def _rodar(self, camera):
        with tempfile.TemporaryDirectory() as pasta:
            cena = os.path.join(pasta, "noite.json")
            with open(cena, "w", encoding="utf-8") as f:
                json.dump({"saida": {"largura": 640, "altura": 360, "amostras": 64, "semente": 1},
                           "camera": camera, "luzes": [{"tipo": "pontual", "posicao": [0.0, 1.0, 0.0],
                                                        "lumens": 800.0, "cor": [1.0, 1.0, 1.0]}]}, f)
            return subprocess.run([sys.executable, "-I", CONFERE, "noite-pontos", cena],
                                  capture_output=True, encoding="utf-8")

    def test_camera_da_noite_acha_os_pontos(self):
        r = self._rodar(self.CAMERA)
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        pontos = json.loads(r.stdout)
        self.assertEqual(pontos["espelho"], [471, 159])
        self.assertEqual(pontos["parede_fita"], [261, 177])
        self.assertIn("direta_piso_globo", pontos)

    def test_camera_virada_para_fora_reprova(self):
        virada = dict(self.CAMERA, alvo=[-0.3, 0.15, 0.7])  # olha para fora da sala, de costas para os pontos
        r = self._rodar(virada)
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("fora do quadro", r.stderr)


# Auditoria Linux: o OIDN é conhecido pelo nome exato e pela versão fixada (licencas_linux.py).
def carregar_licencas_linux():
    spec = importlib.util.spec_from_file_location("licencas_linux", LICENCAS_LINUX)
    modulo = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(modulo)
    return modulo


class OidnLicencaLinuxTest(unittest.TestCase):
    def setUp(self):
        self.lic = carregar_licencas_linux()

    def test_oidn_da_versao_fixada_tem_licenca_apache(self):
        self.assertEqual(
            self.lic.licenca_oidn("libOpenImageDenoise_device_cpu.so.2.3.3"),
            "Apache-2.0 (OpenImageDenoise 2.3.3)",
        )
        self.assertEqual(
            self.lic.licenca_oidn("/caminho/lib/libOpenImageDenoise.so.2"),
            "Apache-2.0 (OpenImageDenoise 2.3.3)",
        )

    def test_outra_versao_do_oidn_nao_e_conhecida(self):
        self.assertIsNone(self.lic.licenca_oidn("libOpenImageDenoise_core.so.2.2.0"))

    def test_bibliotecas_desconhecidas_continuam_sem_licenca(self):
        for nome in ["libOpenImageDenoise_device_cuda.so.2.3.3", "libsycl.so.8", "libtbb.so.12", "libfoo.so.1"]:
            self.assertIsNone(self.lic.licenca_oidn(nome), nome)



# Versões e sha256 do OIDN: os arquivos que os citam têm de dizer o mesmo. Esquecer um deles reprova.
REPO = os.path.dirname(os.path.dirname(PASTA))
VERSAO_OIDN = "2.3.3"
SHA256_OIDN_LINUX = "3c385230d9e6f63527ba72f2229594dbac5051674219d72e0044b5d0b841796f"
SHA256_OIDN_WINDOWS = "30e41f6fe648536ef5657b45bccd2b27c6caed6461c832bde4949b0f965be0e0"
OIDN_TRES_DLLS = ["OpenImageDenoise.dll", "OpenImageDenoise_core.dll", "OpenImageDenoise_device_cpu.dll"]


def ler_do_repo(caminho):
    with open(os.path.join(REPO, caminho), encoding="utf-8") as f:
        return f.read()


class VersoesOidnTest(unittest.TestCase):
    def test_versao_do_oidn_igual_em_todos_os_arquivos(self):
        achados = {
            "construir_linux.sh": re.search(r"^OIDN_VERSAO=(\S+)$", ler_do_repo("render-cycles/scripts/construir_linux.sh"), re.M),
            "construir_windows.ps1": re.search(r"\$OidnVersao = '([^']+)'", ler_do_repo("render-cycles/scripts/construir_windows.ps1")),
            "licencas_linux.py": re.search(r'OIDN_VERSAO = "([^"]+)"', ler_do_repo("render-cycles/scripts/licencas_linux.py")),
            "licencas_vcpkg.py": re.search(r'OIDN_VERSAO = "([^"]+)"', ler_do_repo("render-cycles/scripts/licencas_vcpkg.py")),
        }
        versoes = {nome: (m.group(1) if m else None) for nome, m in achados.items()}
        self.assertEqual(set(versoes.values()), {VERSAO_OIDN}, versoes)

    def test_sha256_do_oidn_igual_nos_arquivos_que_o_citam(self):
        linux = re.search(r"^OIDN_SHA256=([0-9a-f]{64})$", ler_do_repo("render-cycles/scripts/construir_linux.sh"), re.M)
        windows = re.search(r"\$OidnSha256 = '([0-9a-f]{64})'", ler_do_repo("render-cycles/scripts/construir_windows.ps1"))
        cache = re.search(r"cycles-linux-v2-oidn-([0-9a-f]{8})-", ler_do_repo(".github/workflows/cycles.yml"))
        self.assertIsNotNone(linux, "sha256 do Linux no construir_linux.sh")
        self.assertIsNotNone(windows, "sha256 do Windows no construir_windows.ps1")
        self.assertIsNotNone(cache, "chave de cache do OIDN no cycles.yml")
        self.assertEqual(linux.group(1), SHA256_OIDN_LINUX)
        self.assertEqual(windows.group(1), SHA256_OIDN_WINDOWS)
        self.assertEqual(cache.group(1), SHA256_OIDN_LINUX[:8])


class DllsOidnTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.raiz = self.tmp.name
        pasta = os.path.join(self.raiz, "share", "mit")
        os.makedirs(pasta)
        with open(os.path.join(pasta, "copyright"), "w", encoding="utf-8") as f:
            f.write(MIT)
        with open(os.path.join(pasta, "vcpkg.spdx.json"), "w", encoding="utf-8") as f:
            json.dump({"spdxVersion": "SPDX-2.3", "packages": [{"SPDXID": "SPDXRef-port", "licenseConcluded": "MIT"}]}, f)
        self.bin = os.path.join(self.raiz, "bin")
        self.pacote = os.path.join(self.raiz, "pacote")
        os.makedirs(self.bin)
        os.makedirs(self.pacote)
        self.tocar(self.bin, ["tbb12.dll"])
        self.tocar(self.pacote, ["tbb12.dll"] + OIDN_TRES_DLLS)

    def tocar(self, pasta, nomes):
        for nome in nomes:
            open(os.path.join(pasta, nome), "w").close()

    def dlls(self):
        return rodar(LICENCAS, self.raiz, "--dlls", self.pacote)

    def test_dlls_do_vcpkg_e_as_tres_do_oidn_passam(self):
        r = self.dlls()
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertIn("OpenImageDenoise 2.3.3, Apache-2.0, zip oficial, sha256 conferido", r.stdout)

    def test_dll_desconhecida_reprova(self):
        self.tocar(self.pacote, ["estranha.dll"])
        r = self.dlls()
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("estranha.dll", r.stdout)

    def test_falta_uma_do_oidn_reprova(self):
        os.remove(os.path.join(self.pacote, "OpenImageDenoise_device_cpu.dll"))
        r = self.dlls()
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("falta a DLL do OIDN: OpenImageDenoise_device_cpu.dll", r.stdout)

    def test_dll_do_vcpkg_que_nao_esta_no_bin_reprova(self):
        os.remove(os.path.join(self.bin, "tbb12.dll"))
        r = self.dlls()
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("DLL desconhecida: tbb12.dll", r.stdout)


class PacoteLinuxTest(unittest.TestCase):
    def test_biblioteca_fora_da_auditoria_reprova_e_o_oidn_passa(self):
        lic = carregar_licencas_linux()
        with tempfile.TemporaryDirectory() as lib:
            for nome in ["libtbb.so.12", "libOpenImageDenoise_device_cpu.so.2.3.3", "libfoo.so.1"]:
                open(os.path.join(lib, nome), "w").close()
            self.assertEqual(lic.conferir_pacote(lib, {"libtbb.so.12"}), ["libfoo.so.1"])
            self.assertEqual(lic.conferir_pacote(lib, {"libtbb.so.12", "libfoo.so.1"}), [])

    def test_oidn_incompleto_no_pacote_reprova(self):
        lic = carregar_licencas_linux()
        with tempfile.TemporaryDirectory() as pacote:
            os.makedirs(os.path.join(pacote, "lib"))
            for nome in ["libOpenImageDenoise.so.2", "libOpenImageDenoise_core.so.2.3.3"]:
                open(os.path.join(pacote, "lib", nome), "w").close()
            self.assertEqual(
                lic.faltando_oidn(pacote),
                ["libOpenImageDenoise_device_cpu.so.2.3.3", "licencas/oidn/LICENSE.txt"],
            )
            for nome in ["libOpenImageDenoise_device_cpu.so.2.3.3"]:
                open(os.path.join(pacote, "lib", nome), "w").close()
            os.makedirs(os.path.join(pacote, "licencas", "oidn"))
            open(os.path.join(pacote, "licencas", "oidn", "LICENSE.txt"), "w").close()
            self.assertEqual(lic.faltando_oidn(pacote), [])


def imagem_com_grao(pasta, nome, centros, fator, amplitude, semente, base=120):
    """Imagem 640x360: o desenho (grão de ±8) multiplicado por `fator` nas janelas 21x21 de `centros`, e ruído de ±amplitude.
    Dentro de cada janela, o ruído é tirado da parte que anda junto com o desenho: a covariância com a referência
    fica exata e a razão de contraste sai igual ao `fator` (sem isso, o acaso mexe a razão em cerca de 7%)."""
    import random

    rnd = random.Random(semente)
    grao = {}
    ruido = {}
    for cx, cy in centros:
        celulas = [(x, y) for y in range(cy - 10, cy + 11) for x in range(cx - 10, cx + 11)]
        for c in celulas:
            grao[c] = ((c[0] * 7 + c[1] * 13) % 17) - 8
        r = [rnd.randint(-amplitude, amplitude) for _ in celulas]
        g = [grao[c] for c in celulas]
        mr, mg = sum(r) / len(r), sum(g) / len(g)
        vg = sum((v - mg) ** 2 for v in g)
        b = sum((rv - mr) * (gv - mg) for rv, gv in zip(r, g)) / vg if vg else 0.0
        for c, rv, gv in zip(celulas, r, g):
            ruido[c] = rv - mr - b * (gv - mg)

    def pixel(x, y):
        ruido_aqui = ruido[(x, y)] if (x, y) in ruido else rnd.randint(-amplitude, amplitude)
        v = round(base + grao.get((x, y), 0) * fator + ruido_aqui)
        return (v, v, v)

    caminho = os.path.join(pasta, nome)
    gravar_png(caminho, 640, 360, pixel)
    return caminho


def imagem_achatada(pasta, nome, fator):
    """Limpa com o desenho da porta multiplicado por `fator` em torno da média (o grão fica menor)."""
    import random

    rnd = random.Random(5)
    grao = {}
    for y in range(60 - 10, 60 + 11):
        for x in range(232 - 10, 232 + 11):
            grao[(x, y)] = ((x * 7 + y * 13) % 17) - 8

    def pixel(x, y):
        v = round(120 + grao.get((x, y), 0) * fator + rnd.randint(-3, 3))
        return (v, v, v)

    caminho = os.path.join(pasta, nome)
    gravar_png(caminho, 640, 360, pixel)
    return caminho


def imagem_lisa_ref(pasta):
    caminho = os.path.join(pasta, "ref_lisa.png")
    gravar_png(caminho, 640, 360, lambda x, y: (120, 120, 120))
    return caminho


# Modo `limpeza` (prova do aceite do OIDN): imagens sintéticas 640x360 com os três critérios.
class LimpezaTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        import random

        cls.tmp = tempfile.TemporaryDirectory()
        base = 120
        grao = {}  # textura da porta do projeto (232,60): grão de ±8 nos pixels da janela de 21x21
        for y in range(60 - 10, 60 + 11):
            for x in range(232 - 10, 232 + 11):
                grao[(x, y)] = ((x * 7 + y * 13) % 17) - 8

        def imagem(nome, valor):
            caminho = os.path.join(cls.tmp.name, nome)
            gravar_png(caminho, 640, 360, valor)
            return caminho

        def com_ruido(amplitude, semente, com_grao=True):
            rnd = random.Random(semente)

            def pixel(x, y):
                v = base + (grao.get((x, y), 0) if com_grao else 0) + rnd.randint(-amplitude, amplitude)
                return (v, v, v)

            return pixel

        cls.ref = imagem("ref.png", lambda x, y: (base + grao.get((x, y), 0),) * 3)
        cls.ruidosa = imagem("ruidosa.png", com_ruido(12, 1))
        cls.limpa = imagem("limpa.png", com_ruido(3, 2))
        cls.limpa_sem_veio = imagem("sem_veio.png", com_ruido(3, 3, com_grao=False))
        cls.limpa_mais_clara = imagem("clara.png", lambda x, y: (base + 12,) * 3)
        cls.limpa_pior = imagem("pior.png", com_ruido(20, 4))

    @classmethod
    def tearDownClass(cls):
        cls.tmp.cleanup()

    def limpeza(self, limpa):
        return rodar(CONFERE, "limpeza", "projeto", self.ref, self.ruidosa, limpa)

    def test_limpa_com_64_que_cumpre_os_tres_criterios_passa(self):
        r = self.limpeza(self.limpa)
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertIn("ok: a limpa com 64 amostras cumpre os critérios do aceite", r.stdout)

    def test_limpa_sem_o_desenho_da_porta_reprova(self):
        r = self.limpeza(self.limpa_sem_veio)
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("contraste achatado", r.stderr)

    def test_contraste_achatado_reprova(self):
        # Metade do desenho da porta (o grão) na limpa: a covariância cai para cerca de metade.
        achatada = imagem_achatada(self.tmp.name, "achatada.png", 0.5)
        r = self.limpeza(achatada)
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("contraste achatado", r.stderr)

    def test_janela_sem_desenho_reprova(self):
        # Referência lisa na porta: a covariância com a ruidosa é zero, e não há sinal para medir.
        lisa = imagem_lisa_ref(self.tmp.name)
        r = rodar(CONFERE, "limpeza", "projeto", lisa, self.ruidosa, self.limpa)
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("janela sem desenho para medir", r.stderr)

    def test_limpa_com_media_que_muda_mais_de_2_por_cento_reprova(self):
        r = self.limpeza(self.limpa_mais_clara)
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("a média muda", r.stderr)

    def test_limpa_com_mais_erro_que_a_ruidosa_reprova(self):
        r = self.limpeza(self.limpa_pior)
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("a limpa com 64 tem erro maior", r.stderr)



class DesenhoFracoTest(unittest.TestCase):
    """Desenho positivo de 1 a 2 erros-padrão (cov > 0, mas não o bastante): a janela não mede."""

    @classmethod
    def setUpClass(cls):
        cls.tmp = tempfile.TemporaryDirectory()
        p = cls.tmp.name
        # Base 128: com ruído de ±118 e desenho de ±8, os pixels ficam entre 2 e 254.
        cls.ref = imagem_com_grao(p, "ref.png", [(232, 60)], 0.7, 0, 1, base=128)
        # Desenho a 0,7 e ruído de ±118 sem covariância com o desenho: a razão desenho/erro-padrão fica perto de 1,5.
        cls.ruidosa = imagem_com_grao(p, "ruidosa.png", [(232, 60)], 0.7, 118, 2, base=128)
        cls.limpa = imagem_com_grao(p, "limpa.png", [(232, 60)], 0.7, 3, 3, base=128)

    @classmethod
    def tearDownClass(cls):
        cls.tmp.cleanup()

    def test_desenho_de_1_a_2_erros_padrao_reprova_por_sem_desenho(self):
        import re

        r = rodar(CONFERE, "limpeza", "projeto", self.ref, self.ruidosa, self.limpa)
        self.assertNotEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertIn("janela sem desenho para medir", r.stderr)
        m = re.search(r"desenho = (\d+\.\d+) erros-padrão", r.stdout)
        self.assertIsNotNone(m, r.stdout)
        self.assertTrue(1.0 <= float(m.group(1)) <= 2.0, m.group(1))


class FatorDoContrasteTest(unittest.TestCase):
    """Limpa com o desenho multiplicado por 0,75 (reprova, mínimo 0,8) e por 0,85 (passa), em projeto e em noite.
    Cena noite: as duas janelas atrás do vidro (240,318) e (264,284) estão no critério, com mínimo 0,8."""

    @classmethod
    def setUpClass(cls):
        cls.tmp = tempfile.TemporaryDirectory()
        p = cls.tmp.name
        cls.projeto = {
            "centros": [(232, 60)],
            "ref": imagem_com_grao(p, "p_ref.png", [(232, 60)], 1, 0, 1),
            "ruidosa": imagem_com_grao(p, "p_ruidosa.png", [(232, 60)], 1, 12, 2),
            "limpa085": imagem_com_grao(p, "p_limpa085.png", [(232, 60)], 0.85, 3, 3),
            "limpa075": imagem_com_grao(p, "p_limpa075.png", [(232, 60)], 0.75, 3, 4),
        }
        centros = [(240, 318), (264, 284)]
        cls.noite = {
            "ref": imagem_com_grao(p, "n_ref.png", centros, 1, 0, 1),
            "ruidosa": imagem_com_grao(p, "n_ruidosa.png", centros, 1, 12, 2),
            "limpa085": imagem_com_grao(p, "n_limpa085.png", centros, 0.85, 3, 3),
            "limpa075": imagem_com_grao(p, "n_limpa075.png", centros, 0.75, 3, 4),
        }

    @classmethod
    def tearDownClass(cls):
        cls.tmp.cleanup()

    def test_projeto_com_desenho_085_passa(self):
        c = self.projeto
        r = rodar(CONFERE, "limpeza", "projeto", c["ref"], c["ruidosa"], c["limpa085"])
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertIn("ok: a limpa com 64 amostras cumpre os critérios do aceite", r.stdout)

    def test_projeto_com_desenho_075_reprova_na_porta(self):
        c = self.projeto
        r = rodar(CONFERE, "limpeza", "projeto", c["ref"], c["ruidosa"], c["limpa075"])
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("porta: contraste achatado", r.stderr)

    def test_noite_com_desenho_085_passa(self):
        c = self.noite
        r = rodar(CONFERE, "limpeza", "noite", c["ref"], c["ruidosa"], c["limpa085"])
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertIn("ok: a limpa com 64 amostras cumpre os critérios do aceite", r.stdout)

    def test_noite_com_desenho_075_reprova_e_diz_as_duas_janelas(self):
        c = self.noite
        r = rodar(CONFERE, "limpeza", "noite", c["ref"], c["ruidosa"], c["limpa075"])
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("junta_pelo_vidro: contraste achatado", r.stderr)
        self.assertIn("porta_vidro_piso: contraste achatado", r.stderr)

class PatchDaArvoreDeLuzes(unittest.TestCase):
    """O patch 0003 troca o nth_element da árvore de luzes por ordenação com desempate (ordem completa)."""

    CAMINHO = os.path.normpath(os.path.join(PASTA, "..", "patches", "0003-ordem-da-arvore-de-luzes.patch"))

    def test_troca_nth_element_por_ordenacao_com_desempate(self):
        # Sem o arquivo, a leitura falha: o teste quebra se o patch sumir.
        with open(self.CAMINHO, encoding="utf-8") as f:
            linhas = f.read().splitlines()
        tiradas = [l for l in linhas if l.startswith("-") and not l.startswith("---")]
        postas = [l for l in linhas if l.startswith("+") and not l.startswith("+++")]
        self.assertTrue(any("std::nth_element" in l for l in tiradas), "o patch não tira o std::nth_element")
        self.assertTrue(any("std::sort" in l for l in postas), "o patch não põe o std::sort")
        self.assertTrue(any("emissor_antes(l, r)" in l for l in postas), "o patch não tem o desempate")
        self.assertTrue(any("emissor_antes(a, b)" in l for l in postas), "o patch não tem o desempate dentro do sort_leaf")


class PatchDaLimpeza(unittest.TestCase):
    """O patch 0004 põe o status "Limpando" logo antes do denoise em memória (o adaptador lê esse aviso)."""

    CAMINHO = os.path.normpath(os.path.join(PASTA, "..", "patches", "0004-avisar-a-limpeza.patch"))

    def test_poe_o_status_antes_do_denoise(self):
        # Sem o arquivo, a leitura falha: o teste quebra se o patch sumir.
        with open(self.CAMINHO, encoding="utf-8") as f:
            linhas = f.read().splitlines()
        aviso = [i for i, l in enumerate(linhas) if l.startswith("+") and 'progress_set_status("Limpando", "");' in l]
        denoise = [i for i, l in enumerate(linhas) if "denoiser_->denoise_buffer(" in l]
        self.assertTrue(aviso, "o patch não põe o status Limpando")
        self.assertTrue(denoise, "o patch não mexe perto do denoise_buffer")
        self.assertLess(aviso[0], denoise[0], "o status Limpando tem de vir antes do denoise_buffer")


# Motor da foto final nos workflows (C6b2): lê o texto dos YAML, sem PyYAML.
def _job_do_yml(texto, nome):
    """Texto de um job: do cabeçalho `  nome:` até o próximo job (ou o fim do arquivo)."""
    m = re.search(r"^  " + re.escape(nome) + r":\n", texto, re.M)
    if m is None:
        return ""
    resto = texto[m.end():]
    proximo = re.search(r"^  [a-z][a-z-]*:\n", resto, re.M)
    return resto[:proximo.start()] if proximo else resto


def _passos_da_acao(texto):
    """Cada passo da composite action começa com `    - `."""
    return re.split(r"(?m)^    - ", texto)[1:]


class MotorFotoFinalTest(unittest.TestCase):
    ACAO = ".github/actions/motor-foto-final/action.yml"
    USO = "uses: ./.github/actions/motor-foto-final"

    def test_a_acao_e_composta_e_sem_timeout_em_passo(self):
        acao = ler_do_repo(self.ACAO)
        self.assertRegex(acao, r"(?m)^  using: composite$")
        self.assertNotIn("timeout-minutes", acao, "composite não aceita timeout-minutes em passo")

    def test_todo_passo_run_da_acao_tem_shell(self):
        passos = _passos_da_acao(ler_do_repo(self.ACAO))
        self.assertGreater(len(passos), 0)
        for passo in passos:
            nome = passo.splitlines()[0]
            if re.search(r"(?m)^      run:", passo):
                self.assertRegex(passo, r"(?m)^      shell: ", nome)

    def test_passo_de_salvar_o_cache_roda_mesmo_se_a_compilacao_falhar(self):
        passos = [p for p in _passos_da_acao(ler_do_repo(self.ACAO)) if "actions/cache/save@v4" in p]
        self.assertEqual(len(passos), 1)
        self.assertIn("if: always()", passos[0])

    def test_passo_do_montador_confere_o_codigo_de_saida(self):
        passos = [p for p in _passos_da_acao(ler_do_repo(self.ACAO)) if "montar_componente_windows.py" in p]
        self.assertEqual(len(passos), 1)
        self.assertIn("$LASTEXITCODE", passos[0])

    def test_a_acao_e_usada_pelos_dois_fluxos(self):
        for arquivo in (".github/workflows/cycles.yml", ".github/workflows/release-windows.yml"):
            self.assertIn(self.USO, ler_do_repo(arquivo), arquivo)

    def test_job_windows_do_cycles_so_renderiza_com_o_componente(self):
        windows = _job_do_yml(ler_do_repo(".github/workflows/cycles.yml"), "windows")
        self.assertNotIn("render-cycles/build/cycles/build/bin/axiordos-render.exe", windows)
        self.assertIn("BIN=componente/axiordos-render.exe", windows)
        self.assertIn("teste_leitor.py componente/axiordos-render.exe", windows)

    def test_noite_com_limpeza_mede_os_mesmos_pontos_nos_dois_jobs(self):
        cycles = ler_do_repo(".github/workflows/cycles.yml")
        for job in ("linux", "windows"):
            linhas = _job_do_yml(cycles, job).splitlines()
            sem = [l for l in linhas if "saida/noite.json" in l and "--limpar 0" in l]
            com = [l for l in linhas if "saida/noite.json" in l and "--limpar 1" in l]
            self.assertEqual(len(sem), 1, job)
            self.assertEqual(len(com), 1, job)
            pontos = sorted(re.findall(r"--medir (\d+,\d+)", sem[0]))
            self.assertTrue(pontos, job)
            self.assertEqual(sorted(re.findall(r"--medir (\d+,\d+)", com[0])), pontos, job)

    def test_instalador_so_roda_com_motor_que_deu_certo_ou_foi_pulado(self):
        release = ler_do_repo(".github/workflows/release-windows.yml")
        instalador = _job_do_yml(release, "instalador-windows")
        self.assertIn("    needs: motor-foto-final\n", instalador)
        self.assertIn(
            "    if: ${{ !cancelled() && (needs.motor-foto-final.result == 'success' || needs.motor-foto-final.result == 'skipped') }}\n",
            instalador)

    def test_publicar_so_depois_do_instalador_que_deu_certo(self):
        publicar = _job_do_yml(ler_do_repo(".github/workflows/release-windows.yml"), "publicar-release")
        self.assertIn("    if: ${{ !cancelled() && needs.instalador-windows.result == 'success' && ((github.event_name == 'push'", publicar)


class TextosDoFluxoDoMotor(unittest.TestCase):
    """Textos da action, dos workflows e do licencas_linux que o GitHub não roda aqui (C6c, A5, A9, A12)."""

    REPO = os.path.dirname(os.path.dirname(PASTA))

    def _ler(self, *partes):
        with open(os.path.join(self.REPO, *partes), encoding="utf-8") as f:
            return f.read()

    def test_action_audita_antes_de_montar(self):
        acao = self._ler(".github", "actions", "motor-foto-final", "action.yml")
        montar = acao.index("montar_componente_windows.py")
        self.assertLess(acao.index("licencas_vcpkg.py"), montar)
        self.assertLess(acao.index("licencas_fontes.py"), montar)

    def test_cycles_nao_audita_o_windows_no_passo_proprio(self):
        cycles = self._ler(".github", "workflows", "cycles.yml")
        self.assertNotIn("licencas_vcpkg.py", cycles)
        self.assertEqual(cycles.count("scripts/licencas_fontes.py"), 1)

    def test_upload_do_componente_guarda_3_dias_e_so_com_sucesso(self):
        cycles = self._ler(".github", "workflows", "cycles.yml")
        passos = [p for p in cycles.split("\n      - ") if "name: foto-final-windows" in p]
        self.assertEqual(len(passos), 1)
        self.assertIn("retention-days: 3", passos[0])
        self.assertNotIn("if: always()", passos[0])

    def test_ci_roda_os_testes_do_motor_no_linux(self):
        ci = self._ler(".github", "workflows", "ci.yml")
        for nome in ("teste_scripts.py", "teste_componente.py", "teste_licencas_fontes.py"):
            self.assertIn(nome, ci)

    def test_licencas_linux_diz_a_verdade_sobre_sky_e_atomic(self):
        lin = self._ler("render-cycles", "scripts", "licencas_linux.py")
        self.assertIn("sky_model", lin)
        self.assertIn("sem-gpl", lin)
        self.assertNotIn("`third_party/atomic` (BSD)", lin)
        self.assertNotIn("`third_party/sky` (Hosek-Wilkie, BSD-3)", lin)


class TetoTest(unittest.TestCase):
    """`confere_imagem.py teto-360`: o teto só para a câmera não muda a luz e não aparece como céu."""

    W, H = 512, 256
    PONTOS = [(220, 190), (310, 175), (115, 150), (425, 150), (260, 50), (130, 20), (305, 95)]
    CINZA = (128, 128, 128)
    CEU = (100, 120, 200)  # B 72 níveis acima de R: céu
    BRANCO = (240, 240, 240)
    CEU_MEDIDO = (40, 60, 120)  # R/B 0,33: céu, no lugar de um ponto do teto ou do espelho com teto
    BRANCO_MEDIDO = (200, 200, 200)  # R/B 1: branco, no lugar de um ponto do teto ou do espelho sem teto

    def setUp(self):
        pasta = tempfile.TemporaryDirectory()
        self.addCleanup(pasta.cleanup)
        self.pasta = pasta.name

    def _metricas(self, nome, cores, pontos=None):
        """JSON do --medir: `cores` dá o cd_m2 de cada ponto, na ordem de `pontos` (padrão: os sete)."""
        pontos = pontos or self.PONTOS
        corpo = {"pontos": [{"x": x, "y": y, "cd_m2": list(c)} for (x, y), c in zip(pontos, cores)]}
        caminho = os.path.join(self.pasta, nome + ".m.json")
        with open(caminho, "w", encoding="utf-8") as f:
            json.dump(corpo, f)
        return caminho

    def _png(self, nome, pixel):
        caminho = os.path.join(self.pasta, nome + ".png")
        gravar_png(caminho, self.W, self.H, pixel)
        return caminho

    @staticmethod
    def _cores_sem():
        # Piso e paredes neutros (R/B 1), o teto e o espelho como céu (R/B 0,33).
        return [(100, 100, 100)] * 4 + [(40, 60, 120)] * 3

    @staticmethod
    def _cores_com():
        # Piso e paredes iguais aos da sem teto; o teto e o espelho viram branco (R/B 1).
        return [(100, 100, 100)] * 4 + [(200, 200, 200)] * 3

    def _png_sem_padrao(self, linhas_de_ceu=52):
        # Céu nas primeiras `linhas_de_ceu` linhas (52 = a faixa de 0 a 20% de 256), cinza embaixo.
        return lambda x, y: self.CEU if y < linhas_de_ceu else self.CINZA

    def _png_com_padrao(self):
        return lambda x, y: self.BRANCO if y < 52 else self.CINZA

    def _conferir(self, cores_com=None, cores_sem=None, pixel_com=None, pixel_sem=None,
                  pontos_com=None, pontos_sem=None):
        m_com = self._metricas("com", cores_com or self._cores_com(), pontos_com)
        m_sem = self._metricas("sem", cores_sem or self._cores_sem(), pontos_sem)
        p_com = self._png("com", pixel_com or self._png_com_padrao())
        p_sem = self._png("sem", pixel_sem or self._png_sem_padrao())
        return rodar(CONFERE, "teto-360", m_com, m_sem, p_com, p_sem)

    def test_certo_passa(self):
        r = self._conferir()
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertIn("ok:", r.stdout)

    def test_piso_3_por_cento_mais_escuro_reprova(self):
        cores = self._cores_com()
        cores[0] = (97, 97, 97)  # 3% abaixo do piso da sem teto
        r = self._conferir(cores_com=cores)
        self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
        self.assertIn("FALHOU", r.stderr)

    def test_rb_3_por_cento_diferente_reprova(self):
        cores = self._cores_com()
        cores[1] = (103, 100, 100)  # luminância 0,6% acima (passa), R/B 3% acima (reprova)
        r = self._conferir(cores_com=cores)
        self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
        self.assertIn("FALHOU", r.stderr)

    def test_teto_azul_na_com_teto_reprova(self):
        r = self._conferir(pixel_com=self._png_sem_padrao())
        self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
        self.assertIn("FALHOU", r.stderr)

    def test_um_unico_pixel_de_ceu_na_com_teto_reprova(self):
        def pixel(x, y):
            if (x, y) == (5, 5):
                return self.CEU
            return self._png_com_padrao()(x, y)

        r = self._conferir(pixel_com=pixel)
        self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
        self.assertIn("FALHOU", r.stderr)

    def test_sem_teto_sem_ceu_reprova(self):
        # O detector tem de ver o céu: sem ele na foto sem teto, a conferência reprova.
        r = self._conferir(pixel_sem=lambda x, y: self.CINZA)
        self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
        self.assertIn("FALHOU", r.stderr)

    def test_sem_teto_com_ceu_abaixo_de_50_por_cento_reprova(self):
        # 21 linhas de céu em 52 da faixa: 40%, abaixo do limite de 50%.
        r = self._conferir(pixel_sem=self._png_sem_padrao(linhas_de_ceu=21))
        self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
        self.assertIn("FALHOU", r.stderr)

    def test_menos_de_sete_pontos_reprova(self):
        r = self._conferir(
            cores_com=self._cores_com()[:6],
            pontos_com=self.PONTOS[:6],
        )
        self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
        self.assertIn("FALHOU", r.stderr)

    def test_mais_de_sete_pontos_reprova(self):
        r = self._conferir(
            cores_com=self._cores_com() + [(1, 1, 1)],
            pontos_com=self.PONTOS + [(1, 1)],
        )
        self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
        self.assertIn("FALHOU", r.stderr)

    def test_pontos_fora_da_ordem_reprova(self):
        pontos = [self.PONTOS[1], self.PONTOS[0]] + self.PONTOS[2:]
        r = self._conferir(pontos_com=pontos)
        self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
        self.assertIn("FALHOU", r.stderr)


    def test_ponto_do_teto_ou_do_espelho_azul_na_com_teto_reprova(self):
        # Só as métricas mudam: o PNG continua certo. O ponto 4, 5 ou 6 tem de ser branco na com teto.
        for i in (4, 5, 6):
            with self.subTest(ponto=i):
                cores = self._cores_com()
                cores[i] = self.CEU_MEDIDO
                r = self._conferir(cores_com=cores)
                self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
                self.assertIn(f"ponto {i}: R/B com teto", r.stderr)
                self.assertIn("não é branco", r.stderr)

    def test_ponto_do_teto_ou_do_espelho_branco_na_sem_teto_reprova(self):
        # Só as métricas mudam: o ponto 4, 5 ou 6 tem de ser céu na sem teto.
        for i in (4, 5, 6):
            with self.subTest(ponto=i):
                cores = self._cores_sem()
                cores[i] = self.BRANCO_MEDIDO
                r = self._conferir(cores_sem=cores)
                self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
                self.assertIn(f"ponto {i}: R/B sem teto", r.stderr)
                self.assertIn("não é céu", r.stderr)

    def test_nan_em_uma_medida_reprova(self):
        # NaN não passa em comparação nenhuma: a conferência reprova, com a mensagem de valor que não é número.
        cores = self._cores_com()
        cores[1] = (float("nan"), 100, 100)
        r = self._conferir(cores_com=cores)
        self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
        self.assertIn("valor que não é número", r.stderr)



if __name__ == "__main__":
    unittest.main(verbosity=2)
