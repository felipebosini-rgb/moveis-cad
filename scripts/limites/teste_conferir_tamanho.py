#!/usr/bin/env python3
"""Testes de conferir_tamanho.py.

Rode com: python3 -I scripts/limites/teste_conferir_tamanho.py
Cada teste cria um repositório git temporário; nada é lido do repositório real.
"""

import contextlib
import importlib.util
import io
import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

AQUI = Path(os.path.abspath(__file__)).parent
_spec = importlib.util.spec_from_file_location("conferir_tamanho", AQUI / "conferir_tamanho.py")
ct = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(ct)


def linhas(n):
    """Arquivo com exatamente n linhas, sem função."""
    return "".join(f"// linha {i}\n" for i in range(1, n + 1))


def funcao(nome, n):
    """Função com exatamente n linhas, contando a linha do fn e a do '}'."""
    corpo = "".join("    let x = 0;\n" for _ in range(n - 2))
    return f"fn {nome}() {{\n{corpo}}}\n"


def funcao_assinatura_longa(nome, n):
    """Função com assinatura em várias linhas e where, com exatamente n linhas."""
    corpo = "".join("    let x = 0;\n" for _ in range(n - 7))
    return f"pub fn {nome}(\n    a: u8,\n) -> u8\nwhere\n    u8: Copy,\n{{\n{corpo}}}\n"


def dentro_de_mod_teste(texto):
    """Põe o texto dentro de '#[cfg(test)] mod tests { ... }', com indentação."""
    indentado = "".join("    " + linha for linha in texto.splitlines(True))
    return "#[cfg(test)]\nmod tests {\n" + indentado + "}\n"


class Repo:
    """Repositório git temporário com arquivos adicionados ao índice."""

    def __init__(self, testcase):
        self.raiz = Path(tempfile.mkdtemp(prefix="teste-tamanho-"))
        testcase.addCleanup(shutil.rmtree, self.raiz, True)
        subprocess.run(["git", "init", "-q", str(self.raiz)], check=True)

    def escreve(self, rel, texto):
        alvo = self.raiz / rel
        alvo.parent.mkdir(parents=True, exist_ok=True)
        alvo.write_bytes(texto.encode("utf-8"))
        subprocess.run(["git", "-C", str(self.raiz), "add", "--", rel], check=True)

    def lista(self, tetos):
        """Grava a lista com {chave: teto}."""
        self.escreve(ct.LISTA, "".join(f"{t}\t{c}\n" for c, t in tetos.items()))

    def commit(self, mensagem):
        subprocess.run(
            ["git", "-C", str(self.raiz), "-c", "user.name=teste", "-c", "user.email=teste@exemplo.invalid",
             "-c", "commit.gpgsign=false", "commit", "-q", "-m", mensagem],
            check=True,
        )

    def conferir(self, base=None):
        return ct.conferir(self.raiz, base)

    def rodar(self, *args):
        """Roda main() e devolve (código, stdout, stderr)."""
        saida, erro = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(saida), contextlib.redirect_stderr(erro):
            codigo = ct.main(list(args), raiz=self.raiz)
        return codigo, saida.getvalue(), erro.getvalue()

    def itens(self):
        return ct.coletar(self.raiz)


class TestTetos(unittest.TestCase):
    def test_teto_e_tamanho_mais_quinze_por_cento_arredondado_para_cima(self):
        self.assertEqual(ct.teto_de(4000), 4600)
        self.assertEqual(ct.teto_de(201), 232)
        self.assertEqual(ct.teto_de(1500), 1725)


class TestLimites(unittest.TestCase):
    def setUp(self):
        self.r = Repo(self)
        self.r.lista({})

    def test_arquivo_no_limite_passa_e_um_a_mais_falha(self):
        self.r.escreve("crates/a/src/x.rs", linhas(1500))
        erros, _, _, _ = self.r.conferir()
        self.assertEqual(erros, [])
        self.r.escreve("crates/a/src/x.rs", linhas(1501))
        erros, _, _, _ = self.r.conferir()
        self.assertEqual(len(erros), 1)
        self.assertIn("crates/a/src/x.rs: tamanho 1501", erros[0])

    def test_funcao_no_limite_passa_e_um_a_mais_falha(self):
        self.r.escreve("crates/a/src/f.rs", funcao("grande", 200))
        erros, _, _, _ = self.r.conferir()
        self.assertEqual(erros, [])
        self.assertEqual(self.r.itens()["crates/a/src/f.rs::grande"], ("funcao", 200))
        self.r.escreve("crates/a/src/f.rs", funcao("grande", 201))
        erros, _, _, _ = self.r.conferir()
        self.assertEqual(len(erros), 1)
        self.assertIn("crates/a/src/f.rs::grande: tamanho 201", erros[0])

    def test_item_da_lista_no_teto_passa_e_um_a_mais_falha(self):
        self.r.escreve("crates/a/src/x.rs", linhas(1680))
        self.r.lista({"crates/a/src/x.rs": 1680})
        self.assertEqual(self.r.conferir()[0], [])
        self.r.escreve("crates/a/src/x.rs", linhas(1681))
        erros, _, _, _ = self.r.conferir()
        self.assertEqual(len(erros), 1)
        self.assertIn("teto 1680", erros[0])

    def test_item_novo_acima_do_limite_falha(self):
        self.r.escreve("crates/a/src/novo.rs", linhas(1501))
        erros, _, _, _ = self.r.conferir()
        self.assertEqual(len(erros), 1)
        self.assertIn("fora da lista", erros[0])

    def test_mensagem_de_erro_traz_o_quanto_passou_e_as_tres_saidas(self):
        self.r.escreve("crates/a/src/novo.rs", linhas(1501))
        codigo, _, erro = self.r.rodar()
        self.assertEqual(codigo, 1)
        self.assertIn("passou 1 do limite de 1500", erro)
        self.assertIn("mover o código para um arquivo próprio", erro)
        self.assertIn("trocar o caminho na lista e manter o número", erro)
        self.assertIn("pedir o ok do Felipe", erro)

    def test_arquivo_listado_que_sumiu_do_disco_vira_aviso(self):
        self.r.escreve("crates/a/src/sumido.rs", linhas(10))
        (self.r.raiz / "crates/a/src/sumido.rs").unlink()
        erros, avisos, _, _ = self.r.conferir()
        self.assertEqual(erros, [])
        self.assertTrue(any("sumido.rs" in aviso and "não existe no disco" in aviso for aviso in avisos))

    def test_funcao_sem_fechamento_vira_aviso_sem_derrubar_a_conferencia(self):
        self.r.escreve("crates/a/src/s.rs", "    fn sem_fim() {\n        let x = 1;\n")
        self.r.escreve("crates/a/src/ok.rs", linhas(10))
        erros, avisos, _, _ = self.r.conferir()
        self.assertEqual(erros, [])
        self.assertTrue(any("s.rs" in aviso and "linha 1" in aviso for aviso in avisos))
        self.assertNotIn("crates/a/src/s.rs::sem_fim", self.r.itens())
        self.assertIn("crates/a/src/ok.rs", self.r.itens())

    def test_bloco_de_teste_nao_conta(self):
        texto = linhas(1400) + dentro_de_mod_teste(linhas(300))
        self.r.escreve("crates/a/src/x.rs", texto)
        self.assertEqual(self.r.itens()["crates/a/src/x.rs"], ("arquivo", 1400))
        self.assertEqual(self.r.conferir()[0], [])

    def test_funcao_dentro_de_bloco_de_teste_nao_conta(self):
        self.r.escreve("crates/a/src/f.rs", dentro_de_mod_teste(funcao("teste_grande", 300)))
        self.assertNotIn("crates/a/src/f.rs::teste_grande", self.r.itens())
        self.assertEqual(self.r.conferir()[0], [])

    def test_modificadores_de_fn_sao_reconhecidos(self):
        self.r.escreve(
            "crates/a/src/m.rs",
            "pub(crate) async fn a() {\n}\nconst fn b() -> u8 {\n    1\n}\nextern \"C\" fn c() {\n}\n",
        )
        itens = self.r.itens()
        self.assertEqual(itens["crates/a/src/m.rs::a"], ("funcao", 2))
        self.assertEqual(itens["crates/a/src/m.rs::b"], ("funcao", 3))
        self.assertEqual(itens["crates/a/src/m.rs::c"], ("funcao", 2))

    def test_funcao_de_uma_linha_conta_como_uma_linha(self):
        self.r.escreve("crates/a/src/m.rs", "fn um() { 1 }\nfn nada() {}\n")
        itens = self.r.itens()
        self.assertEqual(itens["crates/a/src/m.rs::um"], ("funcao", 1))
        self.assertEqual(itens["crates/a/src/m.rs::nada"], ("funcao", 1))

    def test_declaracao_sem_corpo_nao_conta(self):
        self.r.escreve(
            "crates/a/src/t.rs",
            "pub trait T {\n    fn f(&self) -> u8;\n    fn g(\n        &self,\n        a: [u8; 4],\n    ) -> u8;\n}\n",
        )
        itens = self.r.itens()
        self.assertNotIn("crates/a/src/t.rs::f", itens)
        self.assertNotIn("crates/a/src/t.rs::g", itens)

    def test_assinatura_em_varias_linhas_com_where(self):
        self.r.escreve("crates/a/src/l.rs", funcao_assinatura_longa("longa", 201))
        self.assertEqual(self.r.itens()["crates/a/src/l.rs::longa"], ("funcao", 201))
        self.assertEqual(len(self.r.conferir()[0]), 1)
        self.r.escreve("crates/a/src/l.rs", funcao_assinatura_longa("longa", 200))
        self.assertEqual(self.r.itens()["crates/a/src/l.rs::longa"], ("funcao", 200))
        self.assertEqual(self.r.conferir()[0], [])

    def test_nome_repetido_no_mesmo_arquivo_vale_a_maior(self):
        self.r.escreve("crates/a/src/r.rs", funcao("igual", 10) + funcao("igual", 250))
        self.assertEqual(self.r.itens()["crates/a/src/r.rs::igual"], ("funcao", 250))
        self.assertEqual(len(self.r.conferir()[0]), 1)

    def test_nome_com_acento_e_caminho_com_acento(self):
        self.r.escreve("crates/a/src/canção.rs", linhas(1500) + "fn ação() {\n}\n")
        self.assertEqual(self.r.itens()["crates/a/src/canção.rs"], ("arquivo", 1502))
        self.assertEqual(self.r.itens()["crates/a/src/canção.rs::ação"], ("funcao", 2))
        self.assertEqual(len(self.r.conferir()[0]), 1)
        self.r.lista({"crates/a/src/canção.rs": 1600})
        erros, _, _, _ = self.r.conferir()
        self.assertEqual(erros, [])


class TestModulosDeTeste(unittest.TestCase):
    def setUp(self):
        self.r = Repo(self)
        self.r.lista({})

    def _sem_arquivo(self, rel):
        self.assertNotIn(rel, self.r.itens())

    def test_mod_de_teste_na_mesma_pasta_fica_fora(self):
        self.r.escreve("crates/a/src/lib.rs", "#[cfg(test)]\nmod x;\n")
        self.r.escreve("crates/a/src/x.rs", linhas(2000))
        self.assertEqual(self.r.conferir()[0], [])
        self._sem_arquivo("crates/a/src/x.rs")

    def test_mod_de_teste_com_atributo_no_meio_fica_fora(self):
        self.r.escreve("crates/a/src/lib.rs", "#[cfg(test)]\n#[allow(dead_code)]\nmod x;\n")
        self.r.escreve("crates/a/src/x.rs", linhas(2000))
        self.assertEqual(self.r.conferir()[0], [])
        self._sem_arquivo("crates/a/src/x.rs")

    def test_mod_de_teste_com_path_fica_fora(self):
        self.r.escreve("crates/a/src/lib.rs", '#[cfg(test)]\n#[path = "outro/t.rs"]\nmod x;\n')
        self.r.escreve("crates/a/src/outro/t.rs", linhas(2000))
        self.assertEqual(self.r.conferir()[0], [])
        self._sem_arquivo("crates/a/src/outro/t.rs")

    def test_mod_de_teste_em_mod_rs_e_pasta_filha_ficam_fora(self):
        self.r.escreve("crates/a/src/a/mod.rs", "#[cfg(test)]\nmod x;\n")
        self.r.escreve("crates/a/src/a/x.rs", linhas(2000))
        self.r.escreve("crates/a/src/a/x/y.rs", linhas(2000))
        self.assertEqual(self.r.conferir()[0], [])
        self._sem_arquivo("crates/a/src/a/x.rs")
        self._sem_arquivo("crates/a/src/a/x/y.rs")

    def test_mod_de_teste_em_arquivo_que_nao_e_mod_rs(self):
        self.r.escreve("crates/a/src/a.rs", "#[cfg(test)]\nmod x;\n")
        self.r.escreve("crates/a/src/a/x.rs", linhas(2000))
        self.assertEqual(self.r.conferir()[0], [])
        self._sem_arquivo("crates/a/src/a/x.rs")

    def test_mod_sem_cfg_test_conta(self):
        self.r.escreve("crates/a/src/lib.rs", "mod x;\n")
        self.r.escreve("crates/a/src/x.rs", linhas(1600))
        erros, _, _, _ = self.r.conferir()
        self.assertEqual(len(erros), 1)
        self.assertIn("crates/a/src/x.rs", erros[0])

    def test_pastas_e_nomes_de_teste_ficam_fora(self):
        self.r.escreve("crates/a/tests/grande.rs", linhas(2000))
        self.r.escreve("crates/a/examples/e.rs", linhas(2000))
        self.r.escreve("crates/a/src/teste_util.rs", linhas(2000))
        self.r.escreve("crates/a/src/util_teste.rs", linhas(2000))
        self.r.escreve("crates/a/src/testes.rs", linhas(2000))
        self.r.escreve("scripts/fora.rs", linhas(2000))
        self.assertEqual(self.r.conferir()[0], [])

    def test_nome_parecido_com_teste_nao_fica_fora(self):
        self.r.escreve("crates/a/src/testemunha.rs", linhas(1600))
        erros, _, _, _ = self.r.conferir()
        self.assertEqual(len(erros), 1)

    def test_slint_tem_so_limite_de_arquivo(self):
        self.r.escreve("crates/a/src/tela.slint", linhas(1501) + "fn falso() {\n}\n")
        self.assertEqual(self.r.itens()["crates/a/src/tela.slint"], ("arquivo", 1503))
        self.assertNotIn("crates/a/src/tela.slint::falso", self.r.itens())


class TestLista(unittest.TestCase):
    def setUp(self):
        self.r = Repo(self)

    def _erro_da_lista(self, texto):
        self.r.escreve(ct.LISTA, texto)
        with self.assertRaises(ct.ErroDeUso) as contexto:
            ct.ler_lista(self.r.raiz / ct.LISTA)
        return str(contexto.exception)

    def test_linha_sem_tab_e_malformada(self):
        self.assertIn("linha 2", self._erro_da_lista("# cabeçalho\n1500 crates/a.rs\n"))

    def test_teto_que_nao_e_numero_e_malformado(self):
        self.assertIn("linha 1", self._erro_da_lista("abc\tcrates/a.rs\n"))

    def test_teto_zero_nao_e_positivo(self):
        self.assertIn("linha 1", self._erro_da_lista("0\tcrates/a.rs\n"))
        self.assertIn("não positivo", self._erro_da_lista("0\tcrates/a.rs\n"))

    def test_teto_negativo_nao_e_positivo(self):
        self.assertIn("não positivo", self._erro_da_lista("-3\tcrates/a.rs\n"))

    def test_chave_repetida_da_erro_com_a_linha(self):
        mensagem = self._erro_da_lista("1600\tcrates/a.rs\n1600\tcrates/a.rs\n")
        self.assertIn("linha 2", mensagem)
        self.assertIn("repetida", mensagem)

    def test_chave_vazia_e_malformada(self):
        self.assertIn("linha 1", self._erro_da_lista("1600\t\n"))

    def test_comentario_e_linha_em_branco_sao_ignorados(self):
        self.r.escreve(ct.LISTA, "# nada\n\n1600\tcrates/a.rs\n")
        self.assertEqual(ct.ler_lista(self.r.raiz / ct.LISTA), {"crates/a.rs": 1600})

    def test_lista_ausente_pede_criar(self):
        with self.assertRaises(ct.ErroDeUso) as contexto:
            ct.ler_lista(self.r.raiz / ct.LISTA)
        self.assertIn("--criar", str(contexto.exception))


class TestAvisos(unittest.TestCase):
    def setUp(self):
        self.r = Repo(self)

    def test_item_que_sumiu_e_item_que_coube_geram_aviso_sem_falhar(self):
        self.r.escreve("crates/a/src/pequeno.rs", linhas(100))
        self.r.lista({"crates/a/src/sumiu.rs": 1600, "crates/a/src/pequeno.rs": 1600})
        codigo, saida, erro = self.r.rodar()
        self.assertEqual(codigo, 0)
        self.assertIn("Passou", saida)
        self.assertIn("sumiu.rs", erro)
        self.assertIn("pequeno.rs", erro)
        self.assertIn("aviso", erro)


class TestCriar(unittest.TestCase):
    def setUp(self):
        self.r = Repo(self)

    def test_criar_grava_os_acima_do_limite_e_recusa_se_existe(self):
        self.r.escreve("crates/a/src/grande.rs", linhas(2000))
        self.r.escreve("crates/a/src/pequeno.rs", linhas(10))
        codigo, _, _ = self.r.rodar("--criar")
        self.assertEqual(codigo, 0)
        self.assertEqual(ct.ler_lista(self.r.raiz / ct.LISTA), {"crates/a/src/grande.rs": 2300})
        codigo, _, erro = self.r.rodar("--criar")
        self.assertEqual(codigo, 1)
        self.assertIn("não sobrescreve", erro)


class TestApertar(unittest.TestCase):
    def setUp(self):
        self.r = Repo(self)

    def test_apertar_so_baixa_e_tira_o_que_coube_ou_sumiu(self):
        self.r.escreve("crates/a/src/a.rs", linhas(1600))
        self.r.escreve("crates/a/src/b.rs", linhas(1400))
        self.r.escreve("crates/a/src/c.rs", linhas(2000))
        self.r.escreve("crates/a/src/d.rs", linhas(1800))
        self.r.lista(
            {
                "crates/a/src/a.rs": 9999,
                "crates/a/src/b.rs": 1600,
                "crates/a/src/c.rs": 1000,
                "crates/a/src/gone.rs": 1700,
            }
        )
        codigo, saida, _ = self.r.rodar("--apertar")
        self.assertEqual(codigo, 0)
        self.assertEqual(
            ct.ler_lista(self.r.raiz / ct.LISTA),
            {"crates/a/src/a.rs": 1840, "crates/a/src/c.rs": 1000},
        )
        self.assertIn("2 itens", saida)
        self.assertIn("2 tirados", saida)


class TestBase(unittest.TestCase):
    def setUp(self):
        self.r = Repo(self)
        self.r.lista({})

    def test_sem_base_a_conferencia_e_absoluta_e_a_saida_diz_isso(self):
        self.r.escreve("crates/a/src/x.rs", linhas(1600))
        erros, avisos, _, _ = self.r.conferir()
        self.assertEqual(len(erros), 1)
        self.assertTrue(any("conferência absoluta" in aviso for aviso in avisos))

    def test_ja_acima_na_base_com_mesmo_tamanho_vira_aviso(self):
        self.r.escreve("crates/a/src/x.rs", linhas(1600))
        self.r.commit("base")
        erros, avisos, _, _ = self.r.conferir(base="HEAD")
        self.assertEqual(erros, [])
        self.assertTrue(any("já estava acima do teto antes deste ramo" in aviso for aviso in avisos))

    def test_funcao_ja_acima_na_base_vira_aviso(self):
        self.r.escreve("crates/a/src/f.rs", funcao("grande", 210))
        self.r.commit("base")
        erros, avisos, _, _ = self.r.conferir(base="HEAD")
        self.assertEqual(erros, [])
        self.assertTrue(any("crates/a/src/f.rs::grande" in aviso for aviso in avisos))

    def test_cresceu_em_relacao_a_base_vira_erro_mesmo_sem_commit(self):
        self.r.escreve("crates/a/src/x.rs", linhas(1600))
        self.r.commit("base")
        self.r.escreve("crates/a/src/x.rs", linhas(1601))
        erros, _, _, _ = self.r.conferir(base="HEAD")
        self.assertEqual(len(erros), 1)
        self.assertIn("1600 na base, 1601 agora", erros[0])

    def test_mudou_de_lugar_sem_existir_na_base_vira_erro(self):
        self.r.escreve("crates/a/src/a.rs", linhas(1600))
        self.r.commit("base")
        subprocess.run(["git", "-C", str(self.r.raiz), "rm", "-q", "--", "crates/a/src/a.rs"], check=True)
        self.r.escreve("crates/a/src/b.rs", linhas(1600))
        erros, _, _, _ = self.r.conferir(base="HEAD")
        self.assertEqual(len(erros), 1)
        self.assertIn("crates/a/src/b.rs", erros[0])

    def test_base_que_nao_existe_da_erro(self):
        self.r.escreve("crates/a/src/x.rs", linhas(10))
        with self.assertRaises(ct.ErroDeUso) as contexto:
            self.r.conferir(base="nao-existe")
        self.assertIn("base não encontrada", str(contexto.exception))


class TestSoAvisar(unittest.TestCase):
    def setUp(self):
        self.r = Repo(self)
        self.r.lista({})

    def test_so_avisar_sai_zero_com_os_erros_no_relatorio(self):
        self.r.escreve("crates/a/src/novo.rs", linhas(1501))
        codigo, _, erro = self.r.rodar("--so-avisar")
        self.assertEqual(codigo, 0)
        self.assertIn("erro: crates/a/src/novo.rs", erro)

    def test_so_avisar_nao_passa_lista_malformada(self):
        self.r.escreve(ct.LISTA, "abc\tx\n")
        codigo, _, _ = self.r.rodar("--so-avisar")
        self.assertEqual(codigo, 1)


class TestEncolheu(unittest.TestCase):
    def setUp(self):
        self.r = Repo(self)

    def test_teto_folgado_demais_vira_aviso_com_o_comando(self):
        self.r.escreve("crates/a/src/a.rs", linhas(1600))
        self.r.lista({"crates/a/src/a.rs": 2300})
        erros, avisos, _, _ = self.r.conferir()
        self.assertEqual(erros, [])
        self.assertTrue(
            any("encolheu" in aviso and "--apertar crates/a/src/a.rs" in aviso for aviso in avisos)
        )

    def test_teto_no_limite_do_calculo_nao_avisa(self):
        self.r.escreve("crates/a/src/a.rs", linhas(1600))
        self.r.lista({"crates/a/src/a.rs": 1840})
        _, avisos, _, _ = self.r.conferir()
        self.assertFalse(any("encolheu" in aviso for aviso in avisos))


class TestApertarChaves(unittest.TestCase):
    def setUp(self):
        self.r = Repo(self)

    def test_apertar_com_chave_mexe_so_nela(self):
        self.r.escreve("crates/a/src/a.rs", linhas(1600))
        self.r.escreve("crates/a/src/b.rs", linhas(1600))
        self.r.lista({"crates/a/src/a.rs": 9999, "crates/a/src/b.rs": 9999})
        codigo, _, _ = self.r.rodar("--apertar", "crates/a/src/a.rs")
        self.assertEqual(codigo, 0)
        self.assertEqual(
            ct.ler_lista(self.r.raiz / ct.LISTA),
            {"crates/a/src/a.rs": 1840, "crates/a/src/b.rs": 9999},
        )

    def test_apertar_chave_que_nao_esta_na_lista_da_erro(self):
        self.r.lista({})
        codigo, _, erro = self.r.rodar("--apertar", "crates/a/src/zzz.rs")
        self.assertEqual(codigo, 1)
        self.assertIn("não está na lista", erro)

    def test_base_e_so_avisar_nao_valem_para_apertar(self):
        self.r.lista({})
        codigo, _, erro = self.r.rodar("--apertar", "--base", "HEAD")
        self.assertEqual(codigo, 1)
        self.assertIn("só valem para conferir", erro)


class TestTetoNaBase(unittest.TestCase):
    def setUp(self):
        self.r = Repo(self)

    def test_teto_que_sobe_em_relacao_a_base_vira_aviso(self):
        self.r.lista({"crates/a/src/a.rs": 1800})
        self.r.escreve("crates/a/src/a.rs", linhas(1800))
        self.r.commit("base")
        self.r.lista({"crates/a/src/a.rs": 1900})
        erros, avisos, _, _ = self.r.conferir(base="HEAD")
        self.assertEqual(erros, [])
        self.assertTrue(
            any("teto subiu de 1800 para 1900: precisa do ok do Felipe" in a for a in avisos)
        )

    def test_item_novo_na_lista_vira_aviso(self):
        self.r.lista({"crates/a/src/a.rs": 1800})
        self.r.escreve("crates/a/src/a.rs", linhas(1800))
        self.r.commit("base")
        self.r.escreve("crates/a/src/b.rs", linhas(2000))
        self.r.lista({"crates/a/src/a.rs": 1800, "crates/a/src/b.rs": 2000})
        erros, avisos, _, _ = self.r.conferir(base="HEAD")
        self.assertEqual(erros, [])
        self.assertTrue(
            any("crates/a/src/b.rs: item novo na lista (teto 2000)" in a for a in avisos)
        )

    def test_troca_de_caminho_com_mesmo_nome_e_teto_igual_nao_avisa(self):
        self.r.lista({"crates/a/src/x.rs": 1800})
        self.r.escreve("crates/a/src/x.rs", linhas(1800))
        self.r.commit("base")
        subprocess.run(["git", "-C", str(self.r.raiz), "rm", "-q", "--", "crates/a/src/x.rs"], check=True)
        self.r.escreve("crates/b/src/x.rs", linhas(1800))
        self.r.lista({"crates/b/src/x.rs": 1800})
        erros, avisos, _, _ = self.r.conferir(base="HEAD")
        self.assertEqual(erros, [])
        self.assertFalse(any("item novo na lista" in a for a in avisos))

    def test_troca_de_caminho_com_teto_maior_vira_aviso(self):
        self.r.lista({"crates/a/src/x.rs": 1800})
        self.r.escreve("crates/a/src/x.rs", linhas(1800))
        self.r.commit("base")
        subprocess.run(["git", "-C", str(self.r.raiz), "rm", "-q", "--", "crates/a/src/x.rs"], check=True)
        self.r.escreve("crates/b/src/x.rs", linhas(1800))
        self.r.lista({"crates/b/src/x.rs": 1900})
        _, avisos, _, _ = self.r.conferir(base="HEAD")
        self.assertTrue(any("crates/b/src/x.rs: item novo na lista (teto 1900)" in a for a in avisos))

    def test_funcao_que_trocou_de_arquivo_com_mesmo_nome_nao_avisa(self):
        self.r.lista({"crates/a/src/f.rs::grande": 250})
        self.r.escreve("crates/a/src/f.rs", funcao("grande", 250))
        self.r.commit("base")
        subprocess.run(["git", "-C", str(self.r.raiz), "rm", "-q", "--", "crates/a/src/f.rs"], check=True)
        self.r.escreve("crates/b/src/g.rs", funcao("grande", 250))
        self.r.lista({"crates/b/src/g.rs::grande": 250})
        erros, avisos, _, _ = self.r.conferir(base="HEAD")
        self.assertEqual(erros, [])
        self.assertFalse(any("item novo na lista" in a for a in avisos))

    def test_sem_lista_na_base_nao_diz_nada_sobre_tetos(self):
        self.r.escreve("crates/a/src/x.rs", linhas(1800))
        self.r.commit("base")
        self.r.lista({"crates/a/src/x.rs": 1800})
        _, avisos, _, _ = self.r.conferir(base="HEAD")
        self.assertFalse(any("item novo na lista" in a or "teto subiu" in a for a in avisos))

    def test_erro_mostra_o_valor_da_base(self):
        self.r.lista({"crates/a/src/a.rs": 1800})
        self.r.escreve("crates/a/src/a.rs", linhas(1900))
        self.r.commit("base")
        self.r.escreve("crates/a/src/a.rs", linhas(1901))
        erros, _, _, _ = self.r.conferir(base="HEAD")
        self.assertEqual(len(erros), 1)
        self.assertIn("1900 na base, 1901 agora, teto 1800", erros[0])


class TestJuncaoSemCommit(unittest.TestCase):
    def setUp(self):
        self.r = Repo(self)

    def test_junção_sem_commit_vira_erro_no_fim(self):
        self.r.escreve("crates/a/src/a.rs", linhas(10))
        self.r.lista({})
        self.r.commit("base")
        sha = subprocess.run(
            ["git", "-C", str(self.r.raiz), "rev-parse", "HEAD"], capture_output=True, text=True, check=True
        ).stdout.strip()
        (self.r.raiz / ".git" / "MERGE_HEAD").write_text(sha + "\n", encoding="utf-8")
        erros, _, _, _ = self.r.conferir()
        self.assertEqual(erros[-1], "Há uma junção sem commit: faça o commit dela antes de conferir.")
        codigo, _, _ = self.r.rodar()
        self.assertEqual(codigo, 1)


class TestCaminhoDoScript(unittest.TestCase):
    def test_roda_de_outra_pasta_com_a_raiz_do_proprio_arquivo(self):
        r = Repo(self)
        script = r.raiz / "scripts" / "limites"
        script.mkdir(parents=True)
        shutil.copy(AQUI / "conferir_tamanho.py", script / "conferir_tamanho.py")
        r.escreve("crates/a/src/x.rs", linhas(10))
        r.lista({})
        resultado = subprocess.run(
            [sys.executable, "-I", str(script / "conferir_tamanho.py")],
            cwd="/",
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(resultado.returncode, 0, resultado.stderr)
        self.assertIn("Passou: 1 itens conferidos, 0 na lista.", resultado.stdout)


if __name__ == "__main__":
    unittest.main(verbosity=2)
