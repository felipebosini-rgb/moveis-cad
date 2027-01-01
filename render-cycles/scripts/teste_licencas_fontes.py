#!/usr/bin/env python3
"""Testes do licencas_fontes.py (ninja falso no PATH) e do atomic_ops.h do sem-gpl.

Só biblioteca padrão. O teste do atomic_ops.h compila um programa com `c++ -O2 -pthread`: sem `c++` ele FALHA.
"""

import importlib.util
import os
import re
import shutil
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

PASTA = os.path.dirname(os.path.abspath(__file__))
SCRIPT = os.path.join(PASTA, "licencas_fontes.py")
SEM_GPL = os.path.join(os.path.dirname(PASTA), "sem-gpl")
ATOMIC = os.path.join(SEM_GPL, "atomic_ops.h")

CABECALHO_APACHE = "/* SPDX-License-Identifier: Apache-2.0 */\n#pragma once\n"
CABECALHO_GPL = (
    "/* Este arquivo é software livre: GNU General Public License versão 2 ou posterior.\n"
    " * SPDX-License-Identifier: GPL-2.0-or-later */\n"
)

# ninja falso: responde a `-t inputs` e `-t deps` com os arquivos da pasta FAKE_NINJA_DIR.
NINJA_FALSO = """#!/bin/sh
if [ "$FAKE_NINJA_FALHA" = "1" ]; then
  echo "ninja: erro falso" >&2
  exit 1
fi
case "$*" in
  *"-t inputs"*) cat "$FAKE_NINJA_DIR/inputs" ;;
  *"-t deps"*) cat "$FAKE_NINJA_DIR/deps" ;;
  *) exit 2 ;;
esac
"""

# Atomics de CPU do sem-gpl: valores de retorno, casos com bits (-0.0, NaN) e 4 threads x 200000 somas.
TESTE_ATOMIC = r"""
#include "atomic_ops.h"
#include <cmath>
#include <cstdio>
#include <thread>
#include <vector>

static int falhas = 0;
#define CONFERE(cond, msg) do { if (!(cond)) { std::printf("FALHA: %s\n", msg); falhas++; } } while (0)

int main() {
  uint32_t u = 5;
  CONFERE(atomic_fetch_and_add_uint32(&u, 3) == 5 && u == 8, "fetch_and_add_uint32 devolve o anterior");
  CONFERE(atomic_fetch_and_add_uint32(&u, -1) == 8 && u == 7, "fetch_and_add_uint32 com -1");
  CONFERE(atomic_fetch_and_sub_uint32(&u, 2) == 7 && u == 5, "fetch_and_sub_uint32 devolve o anterior");
  CONFERE(atomic_fetch_and_or_uint32(&u, 8) == 5 && u == 13, "fetch_and_or_uint32 devolve o anterior");
  int i = 10;
  CONFERE(atomic_fetch_and_add_uint32(&i, 1) == 10 && i == 11, "int*: fetch_and_add_uint32");
  CONFERE(atomic_fetch_and_sub_uint32(&i, 1) == 11 && i == 10, "int*: fetch_and_sub_uint32");
  unsigned int n = 5;
  CONFERE(atomic_add_and_fetch_u(&n, 3u) == 8 && n == 8, "add_and_fetch_u devolve o novo (unsigned)");
  int m = 5;
  CONFERE(atomic_add_and_fetch_u(&m, 3) == 8 && m == 8, "add_and_fetch_u devolve o novo (int)");

  size_t z = 10;
  CONFERE(atomic_add_and_fetch_z(&z, 5) == 15 && z == 15, "add_and_fetch_z devolve o novo");
  CONFERE(atomic_sub_and_fetch_z(&z, 3) == 12 && z == 12, "sub_and_fetch_z devolve o novo");
  CONFERE(atomic_fetch_and_update_max_z(&z, 20) == 12 && z == 20, "max devolve o anterior e sobe");
  CONFERE(atomic_fetch_and_update_max_z(&z, 7) == 20 && z == 20, "max não desce");

  float f = 1.5f;
  CONFERE(atomic_add_and_fetch_fl(&f, 2.0f) == 3.5f && f == 3.5f, "add_and_fetch_fl devolve o novo");
  CONFERE(atomic_cas_float(&f, 3.5f, 4.0f) == 3.5f && f == 4.0f, "cas_float troca e devolve o anterior");
  CONFERE(atomic_cas_float(&f, 9.0f, 1.0f) == 4.0f && f == 4.0f, "cas_float com valor errado não troca");

  float zero_negativo = -0.0f;
  float previo = atomic_cas_float(&zero_negativo, 0.0f, 1.0f);
  CONFERE(std::signbit(previo) && std::signbit(zero_negativo), "cas_float compara bits: -0.0 não é 0.0");

  float nan = std::nanf("");
  float previo_nan = atomic_cas_float(&nan, std::nanf(""), 1.0f);
  CONFERE(std::isnan(previo_nan) && nan == 1.0f, "cas_float troca NaN pelos bits");

  const int threads = 4, vezes = 200000;
  uint32_t contagem = 0;
  float soma = 0.0f;
  std::vector<std::thread> lista;
  for (int t = 0; t < threads; t++) {
    lista.emplace_back([&] {
      for (int k = 0; k < vezes; k++) {
        atomic_fetch_and_add_uint32(&contagem, 1);
        atomic_add_and_fetch_fl(&soma, 1.0f);
      }
    });
  }
  for (auto &t : lista) t.join();
  CONFERE(contagem == 800000u, "4 threads x 200000 somas inteiras dão 800000");
  CONFERE(soma == 800000.0f, "4 threads x 200000 somas float dão 800000");

  std::printf(falhas ? "FALHOU\n" : "ok\n");
  return falhas ? 1 : 0;
}
"""


def carregar_script():
    spec = importlib.util.spec_from_file_location("licencas_fontes", SCRIPT)
    modulo = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(modulo)
    return modulo


class TestesLicencasFontes(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp(prefix="licencas-fontes-")
        self.addCleanup(shutil.rmtree, self.tmp, True)
        self.cycles = os.path.join(self.tmp, "fonte", "cycles")
        self.fonte = os.path.dirname(self.cycles)
        self.build = os.path.join(self.tmp, "build")
        self.ninja_dir = os.path.join(self.tmp, "ninja")
        os.makedirs(self.build)
        os.makedirs(self.ninja_dir)
        self.arq_ok = self._escrever("src/ok.cpp", CABECALHO_APACHE)
        self.arq_gpl = self._escrever("third_party/atomic/gpl_exemplo.h", CABECALHO_GPL)
        self.cab_ok = self._escrever("src/ok.h", CABECALHO_APACHE)
        bin_dir = os.path.join(self.tmp, "bin")
        os.makedirs(bin_dir)
        ninja = os.path.join(bin_dir, "ninja")
        with open(ninja, "w", encoding="utf-8") as f:
            f.write(NINJA_FALSO)
        os.chmod(ninja, 0o755)
        self.env = dict(os.environ)
        self.env["PATH"] = bin_dir + os.pathsep + os.environ.get("PATH", "")
        self.env["FAKE_NINJA_DIR"] = self.ninja_dir
        self.env.pop("FAKE_NINJA_FALHA", None)

    def _escrever(self, relativo, texto):
        caminho = os.path.join(self.cycles, relativo)
        os.makedirs(os.path.dirname(caminho), exist_ok=True)
        with open(caminho, "w", encoding="utf-8") as f:
            f.write(texto)
        return caminho

    def _ninja(self, inputs, deps=None, atomico=True):
        # Por padrão o alvo usa o atomic_ops.h do sem-gpl e um cabeçalho que vem do ninja -t deps (o que a conferência exige).
        inputs = list(inputs)
        if atomico and inputs and ATOMIC not in inputs:
            inputs.append(ATOMIC)
        if deps is None:
            deps = f"{inputs[0]}: #deps 1, deps mtime 1 (VALID)\n    {self.cab_ok}\n" if inputs else ""
        with open(os.path.join(self.ninja_dir, "inputs"), "w", encoding="utf-8") as f:
            f.write("\n".join(inputs) + "\n")
        with open(os.path.join(self.ninja_dir, "deps"), "w", encoding="utf-8") as f:
            f.write(deps)

    def _rodar(self, cycles=None):
        cmd = [sys.executable, "-I", SCRIPT, "--build", self.build,
               "--cycles", cycles or self.cycles]
        return subprocess.run(cmd, capture_output=True, text=True, env=self.env)

    def test_limpo_passa(self):
        self._ninja([self.arq_ok])
        r = self._rodar()
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertIn("3 arquivos conferidos", r.stdout)
        self.assertIn("ok", r.stdout)

    def test_cabecalho_gpl_incluido_reprova_com_o_nome(self):
        obj = os.path.join(self.build, "obj.o")
        self._ninja([self.arq_ok, obj], deps=f"{obj}: #deps 1, deps mtime 1 (VALID)\n\n    {self.arq_gpl}\n\n")
        r = self._rodar()
        self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
        self.assertIn("gpl_exemplo.h", r.stdout)
        self.assertIn("REPROVADO", r.stdout)

    def test_gpl_nao_usado_nao_reprova(self):
        self._ninja([self.arq_ok])
        r = self._rodar()
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertNotIn("gpl_exemplo.h", r.stdout)

    def test_dependencia_de_no_fora_do_alvo_nao_conta(self):
        obj = os.path.join(self.build, "outro.o")
        self._ninja([self.arq_ok], deps=f"{obj}: #deps 1, deps mtime 1 (VALID)\n\n    {self.arq_gpl}\n\n")
        r = self._rodar()
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)

    def test_lista_vazia_reprova(self):
        self._ninja([])
        r = self._rodar()
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("ERRO", r.stderr)

    def test_arquivo_gerado_na_pasta_do_build_nao_conta(self):
        # A pasta do build fica dentro da raiz do Cycles: o que está lá (arquivo interno do CMake que nem
        # existe) não é fonte e não pode derrubar a conferência.
        self.build = os.path.join(self.cycles, "build")
        os.makedirs(self.build)
        interno = os.path.join(self.build, "cmake_object_order_depends_target_axiordos-render")
        self._ninja([self.arq_ok, interno])
        r = self._rodar()
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertIn("3 arquivos conferidos", r.stdout)

    def test_pasta_como_dependencia_de_ordem_nao_conta(self):
        # CMake novo escreve `|| .` e pastas como dependência de ordem: o `ninja -t inputs` lista a pasta.
        # A pasta do build (dentro da raiz) e uma pasta da fonte não são arquivos e não entram no relatório.
        self.build = os.path.join(self.cycles, "build")
        os.makedirs(self.build)
        pasta_fonte = os.path.join(self.cycles, "src")
        self._ninja([self.arq_ok, ".", pasta_fonte])
        relatorio = os.path.join(self.tmp, "relatorio.md")
        cmd = [sys.executable, "-I", SCRIPT, "--build", self.build,
               "--cycles", self.cycles, "--saida", relatorio]
        r = subprocess.run(cmd, capture_output=True, text=True, env=self.env)
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertIn("3 arquivos conferidos", r.stdout)
        with open(relatorio, encoding="utf-8") as f:
            texto = f.read()
        # Compara a linha inteira: "- .../src" não pode casar com "- .../src/ok.cpp".
        self.assertNotIn(f"- {self.build}\n", texto)
        self.assertNotIn(f"- {pasta_fonte}\n", texto)

    def test_entrada_inexistente_na_raiz_reprova(self):
        # Arquivo que não existe ou não pode ser lido continua dando erro: não é pulado.
        self._ninja([self.arq_ok, os.path.join(self.cycles, "src", "sumiu.cpp")])
        r = self._rodar()
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("não consegui ler", r.stderr)

    def _arquivo_abs(self, caminho, texto):
        os.makedirs(os.path.dirname(caminho), exist_ok=True)
        with open(caminho, "w", encoding="utf-8") as f:
            f.write(texto)
        return caminho

    def _conferir_com_rc(self, rc_falso, arquivos, deps):
        """conferir() em processo, com RENDER_CYCLES trocado por pasta temporária (o script real lê a pasta dele)."""
        self._ninja(arquivos, deps=deps)
        mod = carregar_script()
        mod.RENDER_CYCLES = rc_falso
        with mock.patch.dict(os.environ, self.env):
            conferidos, achados = mod.conferir(self.build, self.cycles)
        return mod, conferidos, achados

    def test_pacote_do_vcpkg_nao_conta(self):
        # zstd.h e zstd_errors.h do vcpkg (BSD-3 OU GPL-2; valemos da BSD) em <render-cycles>/build/vcpkg_installed.
        # Não entram na conferência nem no relatório: quem confere pacote do vcpkg é o licencas_vcpkg.py.
        texto = "/* zstd: BSD-3-Clause OU GPLv2 */\n"
        pasta = os.path.join(self.fonte, "build", "vcpkg_installed", "x64-windows-release", "include")
        zstd = self._arquivo_abs(os.path.join(pasta, "zstd.h"), texto)
        zstd_err = self._arquivo_abs(os.path.join(pasta, "zstd_errors.h"), texto)
        deps = (f"{self.arq_ok}: #deps 3, deps mtime 1 (VALID)\n"
                f"    {self.cab_ok}\n    {zstd}\n    {zstd_err}\n")
        mod, conferidos, achados = self._conferir_com_rc(self.fonte, [self.arq_ok, zstd, zstd_err], deps)
        self.assertEqual(achados, [])
        self.assertNotIn(zstd, conferidos)
        self.assertNotIn(zstd_err, conferidos)
        self.assertEqual(len(conferidos), 2)
        relatorio = os.path.join(self.tmp, "relatorio.md")
        mod.escrever_relatorio(relatorio, conferidos, achados)
        with open(relatorio, encoding="utf-8") as f:
            relatorio_texto = f.read()
        self.assertNotIn(zstd, relatorio_texto)
        self.assertNotIn(zstd_err, relatorio_texto)

    def test_outro_cabecalho_do_vcpkg_na_mesma_include_reprova(self):
        # Só o zstd é exceção (BSD OU GPL-2). Outro cabeçalho do vcpkg, na mesma include, é lido e reprova.
        pasta = os.path.join(self.fonte, "build", "vcpkg_installed", "x64-windows-release", "include")
        outro = self._arquivo_abs(os.path.join(pasta, "outro.h"), "/* GPLv2 */\n")
        deps = f"{self.arq_ok}: #deps 2, deps mtime 1 (VALID)\n    {self.cab_ok}\n    {outro}\n"
        _, _, achados = self._conferir_com_rc(self.fonte, [self.arq_ok, outro], deps)
        self.assertIn(outro, [a for a, _ in achados])

    def test_zstd_fora_de_include_do_vcpkg_reprova(self):
        # zstd.h numa subpasta do vcpkg que não é include (share/) não é a exceção: reprova.
        caminho = os.path.join(self.fonte, "build", "vcpkg_installed", "x64-windows-release", "share", "zstd.h")
        zstd = self._arquivo_abs(caminho, "/* BSD-3-Clause OU GPLv2 */\n")
        deps = f"{self.arq_ok}: #deps 2, deps mtime 1 (VALID)\n    {self.cab_ok}\n    {zstd}\n"
        _, _, achados = self._conferir_com_rc(self.fonte, [self.arq_ok, zstd], deps)
        self.assertIn(zstd, [a for a, _ in achados])

    def _binario_abs(self, caminho, dados):
        os.makedirs(os.path.dirname(caminho), exist_ok=True)
        with open(caminho, "wb") as f:
            f.write(dados)
        return caminho

    def test_biblioteca_e_objeto_prontos_nao_contam(self):
        # Biblioteca ou objeto pronto (ELF, ar, PE) tem bytes que casam com GPL por acaso. A licença deles é
        # conferida pelo licencas_linux.py e pelo licencas_vcpkg.py. Decide-se pelo conteúdo, não pela extensão.
        pasta = os.path.join(self.fonte, "build", "deps", "lib")
        elf = self._binario_abs(os.path.join(pasta, "libx.so.6"), b"\x7fELF" + b"\x00" * 60 + b"GPL" + b"\x00" * 20)
        ar = self._binario_abs(os.path.join(pasta, "libx.a"), b"!<arch>\n" + b"\x00" * 30 + b"GPL" + b"\x00" * 10)
        lib = self._binario_abs(os.path.join(pasta, "x.lib"), b"MZ\x90\x00" + b"\x00" * 40 + b"GPL")
        dll = self._binario_abs(os.path.join(pasta, "x.dll"), b"MZ\x90\x00" + b"\x00" * 40 + b"GPL")
        deps = f"{self.arq_ok}: #deps 1, deps mtime 1 (VALID)\n    {self.cab_ok}\n"
        _, conferidos, achados = self._conferir_com_rc(self.fonte, [self.arq_ok, elf, ar, lib, dll], deps)
        self.assertEqual(achados, [])
        for binario in (elf, ar, lib, dll):
            self.assertNotIn(binario, conferidos)
        self.assertEqual(len(conferidos), 2)

    def test_texto_com_nome_de_biblioteca_continua_reprovado(self):
        # Sem a assinatura do formato o conteúdo é texto: GPLv2 reprova, mesmo com nome de .so.6.
        caminho = self._arquivo_abs(os.path.join(self.fonte, "build", "deps", "lib", "x.so.6"), "/* GPLv2 */\n")
        deps = f"{self.arq_ok}: #deps 1, deps mtime 1 (VALID)\n    {self.cab_ok}\n"
        _, _, achados = self._conferir_com_rc(self.fonte, [self.arq_ok, caminho], deps)
        self.assertIn(caminho, [a for a, _ in achados])

    def test_texto_que_comeca_com_mz_sem_byte_zero_continua_reprovado(self):
        caminho = self._arquivo_abs(os.path.join(self.fonte, "build", "deps", "lib", "nota.dll"),
                                    "MZ texto com GPLv2 e sem byte zero\n")
        deps = f"{self.arq_ok}: #deps 1, deps mtime 1 (VALID)\n    {self.cab_ok}\n"
        _, _, achados = self._conferir_com_rc(self.fonte, [self.arq_ok, caminho], deps)
        self.assertIn(caminho, [a for a, _ in achados])

    def test_exececao_so_vale_para_a_pasta_do_vcpkg(self):
        # Mesmo cabeçalho GPL em outra pasta de build continua REPROVADO.
        texto = "/* GPLv2 */\n"
        outra = self._arquivo_abs(os.path.join(self.fonte, "build", "outra_pasta", "include", "x.h"), texto)
        deps = f"{self.arq_ok}: #deps 2, deps mtime 1 (VALID)\n    {self.cab_ok}\n    {outra}\n"
        _, _, achados = self._conferir_com_rc(self.fonte, [self.arq_ok, outra], deps)
        self.assertIn(outra, [a for a, _ in achados])

    def test_vcpkg_dentro_da_fonte_do_cycles_reprova(self):
        # Uma pasta chamada vcpkg_installed DENTRO da raiz do Cycles não é a do vcpkg: continua REPROVADA.
        texto = "/* GPLv2 */\n"
        dentro = self._arquivo_abs(os.path.join(self.cycles, "vcpkg_installed", "x.h"), texto)
        deps = f"{self.arq_ok}: #deps 2, deps mtime 1 (VALID)\n    {self.cab_ok}\n    {dentro}\n"
        _, _, achados = self._conferir_com_rc(self.fonte, [self.arq_ok, dentro], deps)
        self.assertIn(dentro, [a for a, _ in achados])

    def test_nenhum_arquivo_da_fonte_reprova(self):
        self._ninja([os.path.join(self.tmp, "fora", "x.cpp")], atomico=False)
        r = self._rodar()
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("atomic_ops.h", r.stderr)

    def test_ninja_com_erro_reprova(self):
        self._ninja([self.arq_ok])
        self.env["FAKE_NINJA_FALHA"] = "1"
        r = self._rodar()
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("falhou", r.stderr)

    def test_caixa_diferente_na_raiz_ainda_confere(self):
        # Windows não diferencia caixa: a raiz passada em maiúsculas ainda pega o arquivo.
        self._ninja([self.arq_ok])
        r = self._rodar(cycles=self.cycles.upper())
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertIn("3 arquivos conferidos", r.stdout)

    def test_caminhos_do_windows(self):
        mod = carregar_script()
        self.assertTrue(mod.dentro_de(r"C:\Obra\Cycles\third_party\atomic\x.h", r"c:\obra\cycles"))
        self.assertTrue(mod.dentro_de("C:/Obra/Cycles/src/a.cpp", r"c:\obra\cycles"))
        self.assertFalse(mod.dentro_de(r"C:\Outra\x.h", r"c:\obra\cycles"))
        self.assertFalse(mod.dentro_de(r"C:\obra\cycles_extra\x.h", r"c:\obra\cycles"))

    def test_atomic_ops_do_sem_gpl(self):
        # Sem c++ este teste FALHA (não pula).
        pasta = tempfile.mkdtemp(prefix="atomic-ops-")
        self.addCleanup(shutil.rmtree, pasta, True)
        fonte = os.path.join(pasta, "teste_atomic.cpp")
        binario = os.path.join(pasta, "teste_atomic")
        with open(fonte, "w", encoding="utf-8") as f:
            f.write(TESTE_ATOMIC)
        compilar = subprocess.run(["c++", "-O2", "-pthread", "-I", SEM_GPL, fonte, "-o", binario],
                                  capture_output=True, text=True)
        self.assertEqual(compilar.returncode, 0, compilar.stderr)
        rodar = subprocess.run([binario], capture_output=True, text=True, timeout=120)
        self.assertEqual(rodar.returncode, 0, rodar.stdout)
        self.assertIn("ok", rodar.stdout)


    def test_sem_cabecalho_vindo_do_deps_reprova(self):
        self._ninja([self.arq_ok], deps="")
        r = self._rodar()
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("cabeçalho", r.stderr)

    def test_sem_atomic_ops_do_sem_gpl_reprova(self):
        self._ninja([self.arq_ok], atomico=False)
        r = self._rodar()
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("atomic_ops.h", r.stderr)

    def test_ninja_do_cmake_e_o_usado(self):
        # O ninja do CMakeCache.txt vale. O do PATH aqui falha de propósito: só passa se o do CMake for usado.
        self._ninja([self.arq_ok])
        pasta = os.path.join(self.tmp, "cmake")
        os.makedirs(pasta)
        do_cmake = os.path.join(pasta, "ninja-do-cmake")
        shutil.copy(os.path.join(self.tmp, "bin", "ninja"), do_cmake)
        with open(os.path.join(self.build, "CMakeCache.txt"), "w", encoding="utf-8") as f:
            f.write(f"CMAKE_MAKE_PROGRAM:FILEPATH={do_cmake}\n")
        with open(os.path.join(self.tmp, "bin", "ninja"), "w", encoding="utf-8") as f:
            f.write('#!/bin/sh\necho "ninja do PATH" >&2\nexit 3\n')
        r = self._rodar()
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)

    def test_atomic_ops_sem_simbolo_global(self):
        # Função com ligação externa (W ou T) se repete entre unidades SSE4.2 e AVX2. Em -O0 a função não é
        # embutida, então aparece no objeto se for global: o teste pega o cabeçalho antigo.
        pasta = tempfile.mkdtemp(prefix="atomic-simbolo-")
        self.addCleanup(shutil.rmtree, pasta, True)
        fonte = os.path.join(pasta, "usa.cpp")
        objeto = os.path.join(pasta, "usa.o")
        with open(fonte, "w", encoding="utf-8") as f:
            f.write('#include "atomic_ops.h"\n'
                    "int usa(float *f, uint32_t *u, size_t *z) {\n"
                    "  atomic_add_and_fetch_fl(f, 1.0f);\n"
                    "  atomic_fetch_and_add_uint32(u, 1);\n"
                    "  atomic_fetch_and_update_max_z(z, 3);\n"
                    "  return (int)atomic_add_and_fetch_u(u, 2u);\n"
                    "}\n")
        compilar = subprocess.run(["c++", "-O0", "-c", "-I", SEM_GPL, fonte, "-o", objeto],
                                  capture_output=True, text=True)
        self.assertEqual(compilar.returncode, 0, compilar.stderr)
        nm = subprocess.run(["nm", "-C", objeto], capture_output=True, text=True)
        self.assertEqual(nm.returncode, 0, nm.stderr)
        globais = [linha for linha in nm.stdout.splitlines() if re.search(r" [TWVDB] .*(atomic_|axiordos_)", linha)]
        self.assertEqual(globais, [], "símbolos com ligação externa:\n" + "\n".join(globais))


if __name__ == "__main__":
    unittest.main()
