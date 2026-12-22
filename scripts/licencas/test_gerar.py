"""Testes do gerar.py: só biblioteca padrão, e sem chamar o cargo.

Rodar a partir da raiz do repositório:
  python3 -I -m unittest discover -s scripts/licencas -p "test_*.py"

As funções testadas recebem texto pronto (o cargo-about não roda aqui). O único teste que lê
arquivos do repositório confere se os avisos fixos citam as versões do Cargo.lock e se os textos
de terceiros existem.
"""

import importlib.util
import unittest
from pathlib import Path

SCRIPT = Path(__file__).with_name("gerar.py")

LOCK_EXEMPLO = """
version = 4

[[package]]
name = "acadrust"
version = "0.6.9"

[[package]]
name = "ifc-lite-core"
version = "33.0.0"

[[package]]
name = "ifc-lite-geometry"
version = "33.0.0"
"""

AVISOS_EXEMPLO = """
Biblioteca acadrust 0.6.9 (https://github.com/hakanaktt/acadrust), usada sem alteração.
Também ifc-lite-core 33.0.0 e ifc-lite-geometry 33.0.0.
"""


def carregar_modulo_script():
    spec = importlib.util.spec_from_file_location("gerar", SCRIPT)
    modulo = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(modulo)
    return modulo


gerar = carregar_modulo_script()


class TestMontagem(unittest.TestCase):
    def test_junta_as_partes_na_ordem_e_separa_com_linha_em_branco(self):
        texto = gerar.montar_texto(["A", "B", "C"])
        self.assertEqual(texto, "A\n\nB\n\nC\n")

    def test_ignora_parte_vazia(self):
        self.assertEqual(gerar.montar_texto(["A", "   ", "B"]), "A\n\nB\n")

    def test_secao_tem_titulo_entre_linhas_e_o_corpo(self):
        texto = gerar.secao("TITULO", "corpo\n")
        self.assertIn("\nTITULO\n", texto)
        self.assertTrue(texto.endswith("corpo"))


class TestCopyright(unittest.TestCase):
    def test_troca_o_copyright_vazio_pelo_texto_com_autores(self):
        entrada = "MIT License\n\nCopyright (c) <year> <copyright holders>\n\nPermission..."
        saida = gerar.trocar_copyright(entrada)
        self.assertIn("Copyright (c) os autores listados acima", saida)
        self.assertNotIn("<copyright holders>", saida)

    def test_deixa_copyright_com_nome_do_autor(self):
        entrada = "Copyright (c) 2021 Albert Domenech"
        self.assertEqual(gerar.trocar_copyright(entrada), entrada)


class TestNomesObrigatorios(unittest.TestCase):
    def test_passa_quando_todos_os_nomes_estao_no_texto(self):
        texto = " ".join(gerar.NOMES_OBRIGATORIOS)
        gerar.conferir_nomes(texto)

    def test_falha_quando_falta_um_nome_e_diz_qual(self):
        texto = " ".join(n for n in gerar.NOMES_OBRIGATORIOS if n != "wgpu")
        with self.assertRaises(gerar.ErroDeLicencas) as contexto:
            gerar.conferir_nomes(texto)
        self.assertIn("wgpu", str(contexto.exception))

    def test_falha_quando_falta_a_licenca_da_fonte(self):
        texto = " ".join(n for n in gerar.NOMES_OBRIGATORIOS if n != "SIL OPEN FONT LICENSE")
        with self.assertRaises(gerar.ErroDeLicencas):
            gerar.conferir_nomes(texto)


class TestVersoes(unittest.TestCase):
    def test_le_as_versoes_do_cargo_lock(self):
        versoes = gerar.versoes_no_cargo_lock(LOCK_EXEMPLO)
        self.assertEqual(versoes["acadrust"], {"0.6.9"})
        self.assertEqual(versoes["ifc-lite-geometry"], {"33.0.0"})

    def test_passa_quando_as_versoes_citadas_batem_com_o_lock(self):
        gerar.conferir_versoes(AVISOS_EXEMPLO, LOCK_EXEMPLO)

    def test_falha_quando_a_versao_diverge_do_lock(self):
        lock_novo = LOCK_EXEMPLO.replace('version = "0.6.9"', 'version = "0.7.0"')
        with self.assertRaises(gerar.ErroDeLicencas) as contexto:
            gerar.conferir_versoes(AVISOS_EXEMPLO, lock_novo)
        self.assertIn("acadrust 0.6.9", str(contexto.exception))
        self.assertIn("0.7.0", str(contexto.exception))

    def test_falha_quando_um_aviso_nao_cita_a_versao(self):
        avisos_sem_geometria = AVISOS_EXEMPLO.replace("ifc-lite-geometry 33.0.0", "")
        with self.assertRaises(gerar.ErroDeLicencas) as contexto:
            gerar.conferir_versoes(avisos_sem_geometria, LOCK_EXEMPLO)
        self.assertIn("ifc-lite-geometry", str(contexto.exception))

    def test_falha_quando_a_biblioteca_nem_esta_no_lock(self):
        lock_sem_acadrust = LOCK_EXEMPLO.replace('name = "acadrust"', 'name = "outra"')
        with self.assertRaises(gerar.ErroDeLicencas):
            gerar.conferir_versoes(AVISOS_EXEMPLO, lock_sem_acadrust)


class TestArquivos(unittest.TestCase):
    def test_arquivo_que_falta_vira_erro_claro(self):
        with self.assertRaises(gerar.ErroDeLicencas) as contexto:
            gerar.ler_texto(Path("/nao/existe/licenca.txt"))
        self.assertIn("falta o arquivo", str(contexto.exception))

    def test_avisos_fixos_batem_com_o_cargo_lock_do_repositorio(self):
        avisos = gerar.ler_texto(gerar.AVISOS_FIXOS)
        gerar.conferir_versoes(avisos, gerar.ler_texto(gerar.CARGO_LOCK))

    def test_fontes_e_textos_de_terceiros_existem(self):
        for caminho in gerar.FONTES:
            if caminho.is_dir():
                self.assertTrue(list(caminho.glob("OFL-*.txt")), caminho)
            else:
                self.assertTrue(caminho.is_file(), caminho)
        for _, caminho in gerar.TEXTOS_DE_TERCEIROS:
            self.assertTrue(caminho.is_file(), caminho)


if __name__ == "__main__":
    unittest.main()
