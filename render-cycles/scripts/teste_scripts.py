#!/usr/bin/env python3
"""Testes do modo `comparar` de confere_imagem.py e de licencas_vcpkg.py.

Só biblioteca padrão. Os scripts rodam com `python -I`, numa pasta temporária, como no CI.
Uso: python3 render-cycles/scripts/teste_scripts.py
"""
import os
import struct
import subprocess
import sys
import tempfile
import unittest
import zlib

PASTA = os.path.dirname(os.path.abspath(__file__))
CONFERE = os.path.join(PASTA, "confere_imagem.py")
LICENCAS = os.path.join(PASTA, "licencas_vcpkg.py")


def rodar(script, *args):
    return subprocess.run([sys.executable, "-I", script, *args], capture_output=True, text=True, encoding="utf-8")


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


class CompararTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.dir = self.tmp.name

    def tearDown(self):
        self.tmp.cleanup()

    def comparar(self, pixel_a, pixel_b, tamanho_b=(100, 100)):
        a = os.path.join(self.dir, "a.png")
        b = os.path.join(self.dir, "b.png")
        gravar_png(a, 100, 100, pixel_a)
        gravar_png(b, tamanho_b[0], tamanho_b[1], pixel_b)
        return rodar(CONFERE, "comparar", a, b)

    def test_iguais_passa(self):
        r = self.comparar(cor(100), cor(100))
        self.assertEqual(r.returncode, 0, r.stderr)

    def test_mais_dois_em_todo_canal_passa_no_limite(self):
        r = self.comparar(cor(100), cor(102))
        self.assertEqual(r.returncode, 0, r.stderr)

    def test_mais_tres_em_todo_canal_reprova(self):
        r = self.comparar(cor(100), cor(103))
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("FALHOU", r.stderr)

    def test_um_por_cento_de_pixels_diferentes_passa_no_limite(self):
        r = self.comparar(cor(100), com_pixels_diferentes(100))
        self.assertEqual(r.returncode, 0, r.stderr)

    def test_mais_de_um_por_cento_de_pixels_diferentes_reprova(self):
        r = self.comparar(cor(100), com_pixels_diferentes(101))
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("FALHOU", r.stderr)

    def test_tamanhos_diferentes_reprova(self):
        r = self.comparar(cor(100), cor(100), tamanho_b=(100, 101))
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("tamanhos diferentes", r.stderr)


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

    def porta(self, nome, copyright=None, spdx=True):
        pasta = os.path.join(self.raiz, "share", nome)
        os.makedirs(pasta, exist_ok=True)
        if copyright is not None:
            with open(os.path.join(pasta, "copyright"), "w", encoding="utf-8") as f:
                f.write(copyright)
        if spdx:
            with open(os.path.join(pasta, "vcpkg.spdx.json"), "w", encoding="utf-8") as f:
                f.write("{}\n")

    def licencas(self):
        return rodar(LICENCAS, self.raiz)

    def test_mit_passa(self):
        self.porta("mit", MIT)
        r = self.licencas()
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)

    def test_gpl_reprova(self):
        self.porta("gpl", GPL)
        self.assertNotEqual(self.licencas().returncode, 0)

    def test_lgpl_reprova(self):
        self.porta("lgpl", LGPL)
        self.assertNotEqual(self.licencas().returncode, 0)

    def test_zstd_com_a_frase_passa_como_licenca_dupla(self):
        self.porta("zstd", FRASE_ZSTD)
        r = self.licencas()
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertIn("licença dupla: usamos a BSD", r.stdout)

    def test_zstd_com_gpl_sem_a_frase_reprova(self):
        self.porta("zstd", GPL)
        self.assertNotEqual(self.licencas().returncode, 0)

    def test_outra_porta_com_a_frase_do_zstd_reprova(self):
        self.porta("outra", FRASE_ZSTD)
        self.assertNotEqual(self.licencas().returncode, 0)

    def test_spdx_sem_copyright_reprova(self):
        self.porta("sem-copia", None, spdx=True)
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
        self.porta("mit", MIT)
        r = self.licencas()
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)


if __name__ == "__main__":
    unittest.main(verbosity=2)
