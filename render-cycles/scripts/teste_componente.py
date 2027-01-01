#!/usr/bin/env python3
"""Testes do montar_componente_windows.py: PEs sintéticos (montados em bytes), pastas temporárias e ninja falso.

Só biblioteca padrão. Rode com: python3 -I render-cycles/scripts/teste_componente.py
"""

import importlib.util
import os
import shutil
import struct
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

PASTA = os.path.dirname(os.path.abspath(__file__))
SCRIPT = os.path.join(PASTA, "montar_componente_windows.py")
LICENCAS_TXT = os.path.join("licencas", "LICENCAS-DA-FOTO-FINAL.txt")
# O alvo do Cycles usa o substituto do atomic do sem-gpl: o ninja falso sempre o lista (A4).
ATOMIC = os.path.join(os.path.dirname(PASTA), "sem-gpl", "atomic_ops.h")

# ninja falso: responde a `-t inputs` e `-t deps` com os arquivos da pasta FAKE_NINJA_DIR.
NINJA_FALSO = """#!/bin/sh
case "$*" in
  *"-t inputs"*) cat "$FAKE_NINJA_DIR/inputs" ;;
  *"-t deps"*) cat "$FAKE_NINJA_DIR/deps" ;;
  *) exit 2 ;;
esac
"""

CABECALHO_OK = "/* Copyright 2020 Blender Foundation\n * SPDX-License-Identifier: Apache-2.0 */\n#pragma once\nint x;\n"


def carregar_script():
    spec = importlib.util.spec_from_file_location("montar_componente_windows", SCRIPT)
    modulo = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(modulo)
    return modulo


MOD = carregar_script()


def escrever(caminho, conteudo):
    """Grava texto (UTF-8) ou bytes, criando as pastas."""
    os.makedirs(os.path.dirname(caminho), exist_ok=True)
    dados = conteudo if isinstance(conteudo, bytes) else conteudo.encode("utf-8")
    with open(caminho, "wb") as f:
        f.write(dados)
    return caminho


def pe_bytes(importa=(), atrasada=()):
    """PE32+ mínimo, com uma seção .idata em 0x1000: tabela de importação e tabela atrasada."""
    corpo = bytearray()

    def texto(s):
        pos = len(corpo)
        corpo.extend(s.encode("ascii") + b"\0")
        return 0x1000 + pos

    nomes_i = [texto(n) for n in importa]
    nomes_a = [texto(n) for n in atrasada]
    rva_i = 0x1000 + len(corpo)
    for nome_rva in nomes_i:
        corpo.extend(struct.pack("<IIIII", 0, 0, 0, nome_rva, 0))
    corpo.extend(b"\0" * 20)
    rva_a = 0x1000 + len(corpo)
    for nome_rva in nomes_a:
        corpo.extend(struct.pack("<IIIIIIII", 1, nome_rva, 0, 0, 0, 0, 0, 0))
    corpo.extend(b"\0" * 32)
    bruto = bytes(corpo) + b"\0" * ((-len(corpo)) % 0x200)
    cab = bytearray(0x200)
    cab[0:2] = b"MZ"
    struct.pack_into("<I", cab, 0x3C, 0x80)
    cab[0x80:0x84] = b"PE\0\0"
    struct.pack_into("<HHIIIHH", cab, 0x84, 0x8664, 1, 0, 0, 0, 0xF0, 0x22)
    opt = 0x98
    struct.pack_into("<H", cab, opt, 0x20B)
    struct.pack_into("<Q", cab, opt + 24, 0x140000000)
    struct.pack_into("<I", cab, opt + 108, 16)
    struct.pack_into("<II", cab, opt + 112 + 8, rva_i, 20 * (len(nomes_i) + 1))
    struct.pack_into("<II", cab, opt + 112 + 8 * 13, rva_a, 32 * (len(nomes_a) + 1))
    struct.pack_into("<8sIIIIIIHHI", cab, opt + 0xF0, b".idata", len(corpo), 0x1000, len(bruto), 0x200,
                     0, 0, 0, 0, 0x40000040)
    return bytes(cab) + bruto


def escrever_pe(caminho, importa=(), atrasada=()):
    return escrever(caminho, pe_bytes(importa, atrasada))


class Base(unittest.TestCase):
    """Uma pasta de componente válida; cada teste muda só o que precisa provar."""

    def setUp(self):
        self.tmp = tempfile.mkdtemp(prefix="componente-teste-")
        self.addCleanup(shutil.rmtree, self.tmp, True)
        self.bin = os.path.join(self.tmp, "bin")
        self.runtime = os.path.join(self.tmp, "runtime")
        self.vcpkg = os.path.join(self.tmp, "vcpkg")
        self.oidn = os.path.join(self.tmp, "oidn")
        self.cycles = os.path.join(self.tmp, "cycles")
        self.build = os.path.join(self.tmp, "build")
        self.saida = os.path.join(self.tmp, "saida")
        self.ninja_dir = os.path.join(self.tmp, "ninja")
        for pasta in (self.bin, self.runtime, self.build, self.ninja_dir):
            os.makedirs(pasta)
        escrever_pe(os.path.join(self.bin, "axiordos-render.exe"), importa=("KERNEL32.dll",))
        escrever_pe(os.path.join(self.bin, "OpenImageDenoise_device_cpu.dll"))
        for nome in ("vcruntime140.dll", "vcruntime140_1.dll", "msvcp140.dll"):
            escrever_pe(os.path.join(self.runtime, nome))
        self._licencas_legais()
        ninja = escrever(os.path.join(self.tmp, "ninjabin", "ninja"), NINJA_FALSO)
        os.chmod(ninja, 0o755)
        self.env = dict(os.environ)
        self.env["PATH"] = os.path.dirname(ninja) + os.pathsep + os.environ.get("PATH", "")
        self.env["FAKE_NINJA_DIR"] = self.ninja_dir
        self.arq_ok = escrever(os.path.join(self.cycles, "src", "ok.cpp"), CABECALHO_OK)
        self.cab_ok = escrever(os.path.join(self.cycles, "src", "ok.h"), "/* SPDX-License-Identifier: Apache-2.0 */\n#pragma once\nint h;\n")
        self._ninja([self.arq_ok])

    def _licencas_legais(self):
        escrever(os.path.join(self.cycles, "LICENSE"), "Apache License\nVersion 2.0, January 2004\n")
        escrever(os.path.join(self.cycles, "src", "doc", "license", "BSD-3-Clause-license.txt"),
                 "Texto BSD de teste.\n")
        escrever(os.path.join(self.vcpkg, "share", "zlib", "copyright"), "Licença zlib de teste.\n")
        escrever(os.path.join(self.vcpkg, "share", "embree", "copyright"), "Embree de teste, Apache License.\n")
        escrever(os.path.join(self.vcpkg, "share", "embree", "doc", "embree4", "third-party-programs.txt"),
                 "Avisos do Embree de teste.\n")
        escrever(os.path.join(self.oidn, "doc", "LICENSE.txt"), "OpenImageDenoise de teste, Apache-2.0.\n")
        escrever(os.path.join(self.oidn, "doc", "third-party-programs.txt"), "Avisos do OIDN de teste.\n")

    def _ninja(self, inputs, deps=None):
        # Por padrão, o alvo tem um cabeçalho que vem do ninja -t deps (a conferência de licença exige).
        inputs = list(inputs)
        if inputs and ATOMIC not in inputs:
            inputs.append(ATOMIC)
        if deps is None:
            deps = f"{inputs[0]}: #deps 1, deps mtime 1 (VALID)\n    {self.cab_ok}\n"
        escrever(os.path.join(self.ninja_dir, "inputs"), "\n".join(inputs) + "\n")
        escrever(os.path.join(self.ninja_dir, "deps"), deps)

    def _rodar(self):
        cmd = [sys.executable, "-I", SCRIPT,
               "--bin", self.bin, "--vcpkg", self.vcpkg, "--cycles", self.cycles,
               "--oidn", self.oidn, "--runtime", self.runtime, "--build", self.build,
               "--saida", self.saida]
        return subprocess.run(cmd, capture_output=True, text=True, encoding="utf-8", env=self.env)

    def _texto_licencas(self):
        with open(os.path.join(self.saida, LICENCAS_TXT), encoding="utf-8") as f:
            return f.read()


class DllsDoComponente(Base):
    def test_cadeia_de_dependencia_copia_os_indiretos(self):
        escrever_pe(os.path.join(self.bin, "axiordos-render.exe"), importa=("A.dll",))
        escrever_pe(os.path.join(self.bin, "A.dll"), importa=("B.dll",))
        escrever_pe(os.path.join(self.bin, "B.dll"))
        escrever_pe(os.path.join(self.bin, "C.dll"))
        r = self._rodar()
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertTrue(os.path.isfile(os.path.join(self.saida, "A.dll")))
        self.assertTrue(os.path.isfile(os.path.join(self.saida, "B.dll")), "dependência indireta ficou de fora")
        self.assertFalse(os.path.exists(os.path.join(self.saida, "C.dll")), "DLL sobrando em --bin entrou")

    def test_device_cpu_entra_com_as_dependencias(self):
        escrever_pe(os.path.join(self.bin, "OpenImageDenoise_device_cpu.dll"), importa=("D.dll",))
        escrever_pe(os.path.join(self.bin, "D.dll"))
        r = self._rodar()
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertTrue(os.path.isfile(os.path.join(self.saida, "OpenImageDenoise_device_cpu.dll")))
        self.assertTrue(os.path.isfile(os.path.join(self.saida, "D.dll")))

    def test_importacao_atrasada_entra(self):
        escrever_pe(os.path.join(self.bin, "axiordos-render.exe"), importa=("KERNEL32.dll",), atrasada=("E.dll",))
        escrever_pe(os.path.join(self.bin, "E.dll"))
        r = self._rodar()
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertTrue(os.path.isfile(os.path.join(self.saida, "E.dll")), "importação atrasada ignorada")

    def test_nomes_sem_diferenciar_maiusculas(self):
        escrever_pe(os.path.join(self.bin, "axiordos-render.exe"), importa=("ALFA.DLL",))
        escrever_pe(os.path.join(self.bin, "alfa.dll"))
        r = self._rodar()
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertTrue(os.path.isfile(os.path.join(self.saida, "alfa.dll")))

    def test_dll_do_windows_e_aceita_sem_copiar(self):
        escrever_pe(os.path.join(self.bin, "axiordos-render.exe"),
                    importa=("user32.dll", "api-ms-win-crt-runtime-l1-1-0.dll", "KERNEL32.dll"))
        r = self._rodar()
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertFalse(os.path.exists(os.path.join(self.saida, "user32.dll")))

    def test_faltas_listam_todas_com_quem_pediu_e_nada_e_gravado(self):
        escrever_pe(os.path.join(self.bin, "axiordos-render.exe"), importa=("X.dll", "Y.dll"))
        r = self._rodar()
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("X.dll (pedida por axiordos-render.exe)", r.stderr)
        self.assertIn("Y.dll (pedida por axiordos-render.exe)", r.stderr)
        self.assertFalse(os.path.exists(self.saida), "saída parcial foi criada")

    def test_runtime_ausente_reprova_com_o_nome(self):
        escrever_pe(os.path.join(self.bin, "axiordos-render.exe"), importa=("vcomp140.dll",))
        r = self._rodar()
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("vcomp140.dll", r.stderr)
        self.assertIn("--runtime", r.stderr)

    def test_runtime_sem_vcruntime_reprova(self):
        os.remove(os.path.join(self.runtime, "vcruntime140.dll"))
        r = self._rodar()
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("vcruntime140.dll", r.stderr)

    def test_arquivo_que_nao_e_pe_reprova_com_o_nome(self):
        escrever(os.path.join(self.bin, "ruim.dll"), "isto não é um programa\n")
        escrever_pe(os.path.join(self.bin, "axiordos-render.exe"), importa=("ruim.dll",))
        r = self._rodar()
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("ruim.dll", r.stderr)
        self.assertIn("não é um PE", r.stderr)

    def test_device_cpu_ausente_reprova(self):
        os.remove(os.path.join(self.bin, "OpenImageDenoise_device_cpu.dll"))
        r = self._rodar()
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("OpenImageDenoise_device_cpu.dll", r.stderr)

    def test_saida_nao_vazia_e_recusada_sem_mexer(self):
        escrever(os.path.join(self.saida, "velho.txt"), "não mexer\n")
        r = self._rodar()
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("não está vazia", r.stderr)
        self.assertEqual(os.listdir(self.saida), ["velho.txt"])


class PeLido(Base):
    def test_importacao_normal_e_atrasada(self):
        caminho = escrever_pe(os.path.join(self.tmp, "x.dll"), importa=("A.dll", "B.dll"), atrasada=("C.dll",))
        self.assertEqual(MOD.ler_importacoes(caminho), ["A.dll", "B.dll", "C.dll"])

    def test_importacao_repetida_aparece_uma_vez(self):
        caminho = escrever_pe(os.path.join(self.tmp, "x.dll"), importa=("KERNEL32.dll", "kernel32.DLL"))
        self.assertEqual(MOD.ler_importacoes(caminho), ["KERNEL32.dll"])

    def test_nao_pe_erro_com_o_nome(self):
        caminho = escrever(os.path.join(self.tmp, "texto.dll"), "nada de PE aqui")
        with self.assertRaises(MOD.ErroComponente) as contexto:
            MOD.ler_importacoes(caminho)
        self.assertIn("texto.dll", str(contexto.exception))


class LicencasDoComponente(Base):
    def test_cabecalho_repetido_aparece_uma_vez(self):
        bloco = "/* Copyright 2011 Texto Unico Abc, BSD-3-Clause */\nint a;\n"
        a = escrever(os.path.join(self.cycles, "src", "a.cpp"), bloco)
        b = escrever(os.path.join(self.cycles, "src", "b.cpp"), bloco)
        self._ninja([self.arq_ok, a, b])
        r = self._rodar()
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        texto = self._texto_licencas()
        self.assertEqual(texto.count("Texto Unico Abc"), 1)
        self.assertIn("src/a.cpp, src/b.cpp", texto)

    def test_spdx_apache_exato_nao_entra(self):
        escrever(self.arq_ok, "/* marcador-spdx-ok\n * SPDX-License-Identifier: Apache-2.0 */\nint x;\n")
        r = self._rodar()
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertNotIn("marcador-spdx-ok", self._texto_licencas())

    def test_apache_por_extenso_entra(self):
        a = escrever(os.path.join(self.cycles, "src", "ext.cpp"),
                     "/* Licensed under the Apache License, Version 2.0 marcador-apache-ext */\nint x;\n")
        self._ninja([self.arq_ok, a])
        r = self._rodar()
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertIn("marcador-apache-ext", self._texto_licencas())

    def test_sem_comentario_vai_para_a_lista_final(self):
        nu = escrever(os.path.join(self.cycles, "src", "nu.cpp"), "int y;\n")
        self._ninja([self.arq_ok, nu])
        r = self._rodar()
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        texto = self._texto_licencas()
        self.assertIn("Arquivos do Cycles sem aviso próprio (valem a LICENSE do Cycles)", texto)
        self.assertIn("src/nu.cpp", texto)

    def test_gpl_no_cabecalho_do_cycles_reprova(self):
        gpl = escrever(os.path.join(self.cycles, "src", "gpl.cpp"),
                       "/* Esta biblioteca é GNU General Public License versão 2. */\nint z;\n")
        self._ninja([self.arq_ok, gpl])
        r = self._rodar()
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("gpl.cpp", r.stderr)

    def test_porta_com_gpl_reprova_com_o_nome(self):
        escrever(os.path.join(self.vcpkg, "share", "xpto", "copyright"), "GNU General Public License versão 2\n")
        r = self._rodar()
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("xpto", r.stderr)

    def test_porta_dupla_zstd_passa(self):
        escrever(os.path.join(self.vcpkg, "share", "zstd", "copyright"),
                 "ZSTD is dual licensed under BSD and GPLv2\n")
        r = self._rodar()
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)

    def test_embree_sem_avisos_reprova(self):
        os.remove(os.path.join(self.vcpkg, "share", "embree", "doc", "embree4", "third-party-programs.txt"))
        r = self._rodar()
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("third-party-programs", r.stderr)

    def test_oidn_sem_license_reprova(self):
        os.remove(os.path.join(self.oidn, "doc", "LICENSE.txt"))
        r = self._rodar()
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("LICENSE.txt do OpenImageDenoise", r.stderr)

    def test_gpl_nos_avisos_do_oidn_passa_mas_imprime(self):
        escrever(os.path.join(self.oidn, "doc", "third-party-programs.txt"),
                 "Aviso comum.\nGNU General Public License, linha de conferência.\n")
        r = self._rodar()
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertIn("CONFERIR", r.stdout)
        self.assertIn("GNU General Public License, linha de conferência.", r.stdout)

    def test_texto_do_pacote_tem_as_partes_pedidas(self):
        r = self._rodar()
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        texto = self._texto_licencas()
        self.assertIn("Cycles 4.5.0 com alterações nossas", texto)
        self.assertIn("0001-ocio-2-1-const.patch", texto)
        self.assertIn(MOD.FRASE_IJG, texto)
        self.assertIn("Os arquivos msvcp140.dll, vcruntime140.dll, vcruntime140_1.dll são da Microsoft", texto)
        self.assertNotIn("\r", texto)

    def test_listagem_mostra_total_em_mb(self):
        r = self._rodar()
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertIn("MB", r.stdout)
        self.assertIn(LICENCAS_TXT.replace(os.sep, "/"), r.stdout)

    def test_licencas_funcionam_sem_nenhuma_dll(self):
        with mock.patch.dict(os.environ, {"PATH": self.env["PATH"], "FAKE_NINJA_DIR": self.ninja_dir}):
            partes = MOD.partes_do_cycles(self.cycles, self.build)
        titulos = [titulo for titulo, _texto in partes]
        self.assertIn("Cycles: LICENSE", titulos)
        self.assertIn("Cycles: src/doc/license/BSD-3-Clause-license.txt", titulos)


class CorrecoesDaRodada1(Base):
    """Uma prova por correção da primeira revisão (C6c, parte A)."""

    def test_pasta_do_cmake_sem_copyright_e_ignorada(self):
        vc = os.path.join(self.tmp, "vc-pasta-cmake")
        escrever(os.path.join(vc, "share", "nlohmann-json", "copyright"), "Licença MIT de teste.\n")
        os.makedirs(os.path.join(vc, "share", "nlohmann_json"))
        partes = MOD.partes_do_vcpkg(vc)
        self.assertEqual([titulo for titulo, _ in partes], ["nlohmann-json (vcpkg)"])

    def test_porta_com_spdx_e_sem_copyright_reprova(self):
        vc = os.path.join(self.tmp, "vc-spdx")
        escrever(os.path.join(vc, "share", "porta-sem-copyright", "vcpkg.spdx.json"), "{}\n")
        with self.assertRaises(MOD.ErroComponente) as erro:
            MOD.partes_do_vcpkg(vc)
        self.assertIn("porta-sem-copyright", str(erro.exception))

    def test_vcpkg_sem_nenhuma_porta_reprova(self):
        vc = os.path.join(self.tmp, "vc-vazio")
        os.makedirs(os.path.join(vc, "share", "jpeg"))
        with self.assertRaises(MOD.ErroComponente):
            MOD.partes_do_vcpkg(vc)

    def test_aviso_de_copyright_no_meio_do_arquivo_entra(self):
        corpo = ("#pragma once\nvoid f() {\n  /* SPDX-License-Identifier: MIT\n"
                 "   * Copyright (c) 2019 Autor Inventado */\n  int y;\n}\n")
        meio = escrever(os.path.join(self.cycles, "src", "kernel", "meio.h"),
                        "/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation\n *\n"
                        " * SPDX-License-Identifier: Apache-2.0 */\n" + corpo)
        self._ninja([self.arq_ok, meio])
        with mock.patch.dict(os.environ, self.env):  # o ninja falso precisa estar no PATH deste processo
            avisos = dict(MOD.partes_do_cycles(self.cycles, self.build))["Avisos dos arquivos do Cycles"]
        self.assertIn("Autor Inventado", avisos)
        self.assertIn("kernel/meio.h", avisos)

    def test_aviso_inicial_aponta_a_fonte_e_as_alteracoes(self):
        r = self._rodar()
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        texto = self._texto_licencas()
        self.assertIn("A fonte do Cycles 4.5.0 está em github.com/blender/cycles (v4.5.0).", texto)
        self.assertIn("As nossas alterações (os patches e a pasta sem-gpl) estão em "
                      "github.com/felipebosini-rgb/moveis-cad, em render-cycles.", texto)
        self.assertNotIn("A fonte do Cycles e as alterações estão em", texto)

    def test_tbbmalloc_entra_quando_esta_no_bin(self):
        escrever_pe(os.path.join(self.bin, "tbbmalloc.dll"))
        r = self._rodar()
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertTrue(os.path.isfile(os.path.join(self.saida, "tbbmalloc.dll")))

    def test_maquina_que_nao_e_x64_reprova(self):
        caminho = escrever_pe(os.path.join(self.tmp, "arm.dll"))
        with open(caminho, "rb") as f:
            dados = bytearray(f.read())
        struct.pack_into("<H", dados, 0x84, 0xAA64)
        escrever(caminho, bytes(dados))
        with self.assertRaises(MOD.ErroComponente) as erro:
            MOD.ler_importacoes(caminho)
        self.assertIn("0xaa64", str(erro.exception).lower())

    def test_nota_do_oidn_vem_antes_dos_avisos_dele(self):
        partes = MOD.partes_de_embree_e_oidn(self.vcpkg, self.oidn)
        posicao_nota = next(i for i, (_t, texto) in enumerate(partes)
                            if texto.startswith("Estes avisos são os do pacote oficial do Open Image Denoise"))
        posicao_aviso = next(i for i, (titulo, _t) in enumerate(partes)
                             if titulo == "OpenImageDenoise: third-party-programs.txt")
        self.assertLess(posicao_nota, posicao_aviso)


class PastasDoCmakeNaoEntram(Base):
    def test_pasta_do_build_e_da_fonte_como_dependencia_de_ordem_nao_entram(self):
        # O CMake novo põe "|| ." e pastas como dependência de ordem, e `ninja -t inputs` as lista. O build fica
        # dentro da raiz do Cycles, como no layout real (render-cycles/build/cycles/build).
        self.build = os.path.join(self.cycles, "build")
        os.makedirs(self.build)
        a = escrever(os.path.join(self.cycles, "src", "a.cpp"),
                     "/* Copyright 2011 Texto Unico Abc, BSD-3-Clause */\nint a;\n")
        pasta_fonte = os.path.join(self.cycles, "src")
        self._ninja([self.arq_ok, a, ".", pasta_fonte])
        r = self._rodar()
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertNotIn("Is a directory", r.stderr)
        texto = self._texto_licencas()
        self.assertIn("Texto Unico Abc", texto)
        self.assertIn("src/a.cpp", texto)
        # Nenhuma pasta na lista: "src" sozinho (não "src/a.cpp") e "build" não aparecem.
        self.assertNotRegex(texto, r"(^|[\s,(])src($|[\s,)\n])")
        self.assertNotIn("build", texto)


class EmbreeEmSubpastas(Base):
    """O Embree instala os avisos em share/embree/doc/embree4/ (o nome do projeto é embree4)."""

    def test_aviso_na_subpasta_do_embree_entra_com_o_caminho_relativo(self):
        partes = dict(MOD.partes_de_embree_e_oidn(self.vcpkg, self.oidn))
        self.assertIn("Embree: embree4/third-party-programs.txt", partes)
        self.assertIn("Avisos do Embree de teste", partes["Embree: embree4/third-party-programs.txt"])

    def test_nota_do_embree_vem_antes_dos_avisos_dele(self):
        # O TBB do pacote do Embree traz o texto da GPL (biblioteca do GCC): a nota explica, antes dos avisos.
        texto_exato = ("Estes avisos vêm do código-fonte do Embree, copiados inteiros. Incluem avisos de partes que "
                       "não vão neste programa: o contorno para a libstdc++ (biblioteca do GCC), citado no arquivo do "
                       "TBB, que não entra na compilação com o Visual C++, e os componentes DPC++, de placa de vídeo.")
        partes = MOD.partes_de_embree_e_oidn(self.vcpkg, self.oidn)
        titulos = [titulo for titulo, _t in partes]
        self.assertIn("Embree: nota sobre os avisos", titulos)
        self.assertLess(titulos.index("Embree: nota sobre os avisos"),
                        titulos.index("Embree: embree4/third-party-programs.txt"))
        self.assertEqual(dict(partes)["Embree: nota sobre os avisos"], texto_exato)
        r = self._rodar()
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        texto = self._texto_licencas()
        self.assertIn("Estes avisos vêm do código-fonte do Embree", texto)
        self.assertLess(texto.index("Estes avisos vêm do código-fonte do Embree"),
                        texto.index("Avisos do Embree de teste"))

    def test_aviso_em_cp1252_sai_com_acento_e_sem_substituto(self):
        # Aviso do Embree em cp1252 (0xE9 = é): sai com "é", sem o caractere de substituição.
        caminho = os.path.join(self.vcpkg, "share", "embree", "doc", "embree4", "third-party-programs.txt")
        with open(caminho, "wb") as f:
            f.write("Université Bordeaux\n".encode("cp1252"))
        texto = dict(MOD.partes_de_embree_e_oidn(self.vcpkg, self.oidn))["Embree: embree4/third-party-programs.txt"]
        self.assertIn("Université Bordeaux", texto)
        self.assertNotIn("\ufffd", texto)

    def test_aviso_em_utf8_com_bom_sai_sem_bom_e_com_quebras_de_linha_do_unix(self):
        caminho = os.path.join(self.vcpkg, "share", "embree", "doc", "embree4", "third-party-programs.txt")
        with open(caminho, "wb") as f:
            f.write(b"\xef\xbb\xbfUniversit\xc3\xa9 Bordeaux\r\nlinha dois\rlinha tres\n")
        texto = dict(MOD.partes_de_embree_e_oidn(self.vcpkg, self.oidn))["Embree: embree4/third-party-programs.txt"]
        self.assertIn("Université Bordeaux", texto)
        self.assertNotIn("\ufeff", texto)
        self.assertNotIn("\r", texto)

    def test_doc_sem_nenhum_aviso_reprova(self):
        os.remove(os.path.join(self.vcpkg, "share", "embree", "doc", "embree4", "third-party-programs.txt"))
        with self.assertRaises(MOD.ErroComponente) as erro:
            MOD.partes_de_embree_e_oidn(self.vcpkg, self.oidn)
        self.assertIn("não achei third-party-programs*.txt", str(erro.exception))

    def test_sem_a_pasta_doc_do_embree_reprova(self):
        shutil.rmtree(os.path.join(self.vcpkg, "share", "embree", "doc"))
        with self.assertRaises(MOD.ErroComponente) as erro:
            MOD.partes_de_embree_e_oidn(self.vcpkg, self.oidn)
        self.assertIn("não achei a pasta", str(erro.exception))


if __name__ == "__main__":
    unittest.main()
