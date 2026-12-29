"""Testes do gerar.py: só biblioteca padrão. Nenhum teste chama o cargo ou o rustc de verdade.

Rodar a partir da raiz do repositório:
  python3 -I -m unittest discover -s scripts/licencas -p "test_*.py"

As funções de texto são testadas com texto pronto. Os testes de principal() usam um cargo e um
rustc falsos (um pequeno programa Python no lugar do comando). Os testes que leem arquivos do
repositório conferem os avisos fixos contra o Cargo.lock e a existência dos textos de terceiros.
"""

import contextlib
import importlib.util
import io
import os
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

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

[[package]]
name = "Slint"
version = "1.19.1"
"""



def conjunto_de_versoes(versoes_do_lock=None):
    """Avisos e Cargo.lock de exemplo que citam e trazem todas as bibliotecas com versão citada, na
    versão 1.2.3. `versoes_do_lock` troca a versão de algum pacote só no Cargo.lock."""
    extra = versoes_do_lock or {}
    citadas, pacotes = [], []
    for nome in gerar.BIBLIOTECAS_COM_VERSAO_CITADA:
        citadas.append(f"Biblioteca {nome} 1.2.3 (exemplo).")
        nome_no_lock = nome.capitalize() if nome == "slint" else nome
        pacotes.append(
            f'[[package]]\nname = "{nome_no_lock}"\nversion = "{extra.get(nome, "1.2.3")}"\n'
        )
    return "\n".join(citadas), "version = 4\n\n" + "\n".join(pacotes)


def carregar_modulo_script():
    spec = importlib.util.spec_from_file_location("gerar", SCRIPT)
    modulo = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(modulo)
    return modulo


gerar = carregar_modulo_script()


def lista_do_programa(sem=()):
    """Texto no formato do cargo-about com os nomes obrigatórios do programa (menos os de `sem`)."""
    linhas = ["Bibliotecas que usam esta licença:"]
    for nome in gerar.NOMES_NO_PROGRAMA:
        if nome not in sem:
            linhas.append(f"- {nome} 1.0.0")
            linhas.append("  Endereço: https://exemplo.invalid/" + nome)
    return "\n".join(linhas)


# O que o avisos-fixos.txt cita, nos testes de copyright genérico.
CITADAS_EXEMPLO = {
    "libm": {"0.2.16"},
    "taffy": {"0.15.1"},
    "dpi": {"0.1.2"},
    "i_key_sort": {"0.10.3", "0.12.0"},
}


def bloco_licenca(nome_licenca, bibliotecas, texto="Permissão de uso."):
    """Um bloco do cargo-about: título, lista de bibliotecas e o texto da licença. Cada item da lista
    é "nome versão" (ex.: "libm 0.2.16")."""
    lista = "\n".join(f"- {item}" for item in bibliotecas)
    return (
        "=" * 80
        + f"\nLicença: {nome_licenca}\n\nBibliotecas que usam esta licença:\n{lista}\n\n"
        + f"Texto da licença:\n\n{texto}\n"
    )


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


class TestCopyrightGenerico(unittest.TestCase):
    def test_bloco_de_biblioteca_coberta_leva_a_linha_de_aviso_fixo(self):
        bloco = bloco_licenca(
            "MIT License (MIT)", ["libm 0.2.16", "taffy 0.15.1"], f"MIT\n\n{gerar.COPYRIGHT_VAZIO}"
        )
        saida = gerar.conferir_copyright_generico(bloco, "Bibliotecas do programa", CITADAS_EXEMPLO)
        self.assertIn(gerar.COPYRIGHT_VAZIO, saida)
        self.assertIn(gerar.LINHA_DE_AVISO_FIXO, saida)
        self.assertLess(saida.index("Texto da licença:"), saida.index(gerar.LINHA_DE_AVISO_FIXO))

    def test_falha_quando_biblioteca_fora_da_lista_tem_copyright_generico(self):
        bloco = bloco_licenca(
            "MIT License (MIT)", ["libm 0.2.16", "biblioteca-nova 1.0.0"], gerar.COPYRIGHT_VAZIO
        )
        with self.assertRaises(gerar.ErroDeLicencas) as contexto:
            gerar.conferir_copyright_generico(bloco, "Bibliotecas do instalador", CITADAS_EXEMPLO)
        self.assertIn("biblioteca-nova", str(contexto.exception))
        self.assertIn("Bibliotecas do instalador", str(contexto.exception))

    def test_falha_quando_o_marcador_de_ano_aparece_sem_lista_de_nomes(self):
        bloco = "=" * 80 + "\nLicença: MIT\n\nTexto da licença:\n\n<year>\n"
        with self.assertRaises(gerar.ErroDeLicencas):
            gerar.conferir_copyright_generico(bloco, "Bibliotecas do programa", CITADAS_EXEMPLO)

    def test_bloco_com_copyright_do_autor_passa_sem_mudanca(self):
        bloco = bloco_licenca("MIT License (MIT)", ["ufbx 1.0.0"], "Copyright (c) 2023 Bruce Mitchener")
        self.assertEqual(
            gerar.conferir_copyright_generico(bloco, "Bibliotecas do programa", CITADAS_EXEMPLO), bloco
        )

    def test_divide_os_blocos_pela_linha_de_licenca(self):
        texto = bloco_licenca("MIT License (MIT)", ["libm 0.2.16"], gerar.COPYRIGHT_VAZIO) + bloco_licenca(
            "Apache License 2.0 (Apache-2.0)", ["serde_json 1.0.0"], "Apache"
        )
        saida = gerar.conferir_copyright_generico(texto, "Bibliotecas do programa", CITADAS_EXEMPLO)
        self.assertEqual(saida.count(gerar.LINHA_DE_AVISO_FIXO), 1)
        self.assertIn("Licença: Apache License 2.0", saida)

    def test_segunda_versao_de_biblioteca_coberta_falha_e_diz_qual(self):
        # libm 0.2.16 é a citada; a 0.3.0 entra junto com o copyright genérico, e o aviso não existe.
        texto = bloco_licenca("MIT License (MIT)", ["libm 0.2.16"], gerar.COPYRIGHT_VAZIO) + bloco_licenca(
            "MIT License (MIT)", ["libm 0.3.0"], gerar.COPYRIGHT_VAZIO
        )
        with self.assertRaises(gerar.ErroDeLicencas) as contexto:
            gerar.conferir_copyright_generico(texto, "Bibliotecas do programa", CITADAS_EXEMPLO)
        self.assertIn("libm 0.3.0", str(contexto.exception))
        self.assertNotIn("libm 0.2.16", str(contexto.exception))

    def test_falha_quando_o_bloco_de_biblioteca_coberta_perde_o_copyright(self):
        bloco = bloco_licenca("MIT License (MIT)", ["libm 0.2.16"], "Permissão, sem nome de autor.")
        with self.assertRaises(gerar.ErroDeLicencas) as contexto:
            gerar.conferir_copyright_generico(bloco, "Bibliotecas do programa", CITADAS_EXEMPLO)
        self.assertIn("libm", str(contexto.exception))
        self.assertIn("Copyright", str(contexto.exception))


class TestBibliotecasDoPrograma(unittest.TestCase):
    def test_passa_quando_todas_as_obrigatorias_sao_itens_da_lista(self):
        gerar.conferir_bibliotecas_do_programa(lista_do_programa())

    def test_falha_quando_a_acadrust_nao_esta_na_lista_do_programa(self):
        with self.assertRaises(gerar.ErroDeLicencas) as contexto:
            gerar.conferir_bibliotecas_do_programa(lista_do_programa(sem=("acadrust",)))
        self.assertIn("acadrust", str(contexto.exception))

    def test_nome_citado_fora_da_lista_nao_conta(self):
        texto = lista_do_programa(sem=("wgpu",)) + "\nwgpu aparece num comentário, não como item.\n"
        with self.assertRaises(gerar.ErroDeLicencas) as contexto:
            gerar.conferir_bibliotecas_do_programa(texto)
        self.assertIn("wgpu", str(contexto.exception))


class TestNomesNoArquivo(unittest.TestCase):
    def test_passa_quando_todos_os_textos_fixos_estao_no_arquivo(self):
        gerar.conferir_nomes_no_arquivo(" ".join(gerar.NOMES_NO_ARQUIVO))

    def test_falha_quando_falta_o_autor_do_neuquant_e_diz_qual(self):
        texto = " ".join(n for n in gerar.NOMES_NO_ARQUIVO if n != "Anthony Dekker")
        with self.assertRaises(gerar.ErroDeLicencas) as contexto:
            gerar.conferir_nomes_no_arquivo(texto)
        self.assertIn("Anthony Dekker", str(contexto.exception))

    def test_falha_quando_falta_o_w3c_e_diz_qual(self):
        texto = " ".join(n for n in gerar.NOMES_NO_ARQUIVO if n != "W3C")
        with self.assertRaises(gerar.ErroDeLicencas) as contexto:
            gerar.conferir_nomes_no_arquivo(texto)
        self.assertIn("W3C", str(contexto.exception))

    def test_falha_quando_falta_a_licenca_da_fonte_e_diz_qual(self):
        texto = " ".join(n for n in gerar.NOMES_NO_ARQUIVO if n != "SIL OPEN FONT LICENSE")
        with self.assertRaises(gerar.ErroDeLicencas) as contexto:
            gerar.conferir_nomes_no_arquivo(texto)
        self.assertIn("SIL OPEN FONT LICENSE", str(contexto.exception))


class TestVersoes(unittest.TestCase):
    def test_le_as_versoes_do_cargo_lock(self):
        versoes = gerar.versoes_no_cargo_lock(LOCK_EXEMPLO)
        self.assertEqual(versoes["acadrust"], {"0.6.9"})
        self.assertEqual(versoes["ifc-lite-geometry"], {"33.0.0"})

    def test_passa_quando_todas_as_versoes_citadas_batem_com_o_lock(self):
        avisos, lock = conjunto_de_versoes()
        gerar.conferir_versoes(avisos, lock)

    def test_nome_do_lock_com_maiuscula_bate_com_o_aviso_em_minuscula(self):
        # O Slint está no lock como "Slint" e nos avisos como "Slint 1.2.3": não diferencia maiúscula.
        avisos, lock = conjunto_de_versoes()
        self.assertIn("Slint", lock)
        gerar.conferir_versoes(avisos, lock)

    def test_aviso_com_Slint_em_maiuscula_confere_com_o_lock(self):
        avisos, lock = conjunto_de_versoes()
        avisos = avisos.replace("slint 1.2.3", "Slint 1.2.3")
        self.assertIn("Slint 1.2.3", avisos)
        gerar.conferir_versoes(avisos, lock)

    def test_falha_quando_o_slint_em_maiuscula_diverge_do_lock(self):
        avisos, lock = conjunto_de_versoes({"slint": "1.20.0"})
        avisos = avisos.replace("slint 1.2.3", "Slint 1.2.3")
        with self.assertRaises(gerar.ErroDeLicencas) as contexto:
            gerar.conferir_versoes(avisos, lock)
        self.assertIn("slint 1.2.3", str(contexto.exception))

    def test_color_quant_entra_na_conferencia_de_versoes(self):
        self.assertIn("color_quant", gerar.BIBLIOTECAS_COM_VERSAO_CITADA)
        avisos, lock = conjunto_de_versoes()
        sem_color_quant = avisos.replace("Biblioteca color_quant 1.2.3 (exemplo).", "")
        with self.assertRaises(gerar.ErroDeLicencas) as contexto:
            gerar.conferir_versoes(sem_color_quant, lock)
        self.assertIn("color_quant", str(contexto.exception))

    def test_falha_quando_a_versao_diverge_do_lock(self):
        avisos, lock = conjunto_de_versoes({"acadrust": "0.7.0"})
        with self.assertRaises(gerar.ErroDeLicencas) as contexto:
            gerar.conferir_versoes(avisos, lock)
        self.assertIn("acadrust 1.2.3", str(contexto.exception))
        self.assertIn("0.7.0", str(contexto.exception))

    def test_falha_quando_a_versao_do_slint_muda_no_lock(self):
        avisos, lock = conjunto_de_versoes({"slint": "1.20.0"})
        with self.assertRaises(gerar.ErroDeLicencas) as contexto:
            gerar.conferir_versoes(avisos, lock)
        self.assertIn("slint 1.2.3", str(contexto.exception))

    def test_falha_quando_um_aviso_nao_cita_a_versao(self):
        avisos, lock = conjunto_de_versoes()
        avisos_sem_geometria = avisos.replace("ifc-lite-geometry 1.2.3", "")
        with self.assertRaises(gerar.ErroDeLicencas) as contexto:
            gerar.conferir_versoes(avisos_sem_geometria, lock)
        self.assertIn("ifc-lite-geometry", str(contexto.exception))

    def test_falha_quando_a_biblioteca_nem_esta_no_lock(self):
        avisos, lock = conjunto_de_versoes()
        lock_sem_acadrust = lock.replace('name = "acadrust"', 'name = "outra"')
        with self.assertRaises(gerar.ErroDeLicencas):
            gerar.conferir_versoes(avisos, lock_sem_acadrust)


class TestTextoDeHtml(unittest.TestCase):
    def test_tira_o_que_nao_e_texto_e_mantem_o_pre(self):
        html_pequeno = (
            "<!DOCTYPE html><html><head><title>Titulo da pagina</title><style>p{color:red}</style></head>"
            "<body><h1>Copyright &amp; Direitos</h1>"
            "<p>Primeira   linha\n   continua aqui.</p>"
            "<pre>  indentado  &lt;tag&gt;\n    segunda</pre>"
            "<script>alert(1)</script><p>Fim</p></body></html>"
        )
        texto = gerar.html_para_texto(html_pequeno)
        self.assertNotIn("Titulo da pagina", texto)
        self.assertNotIn("color:red", texto)
        self.assertNotIn("alert", texto)
        self.assertIn("Copyright & Direitos", texto)
        self.assertIn("Primeira linha continua aqui.", texto)
        self.assertIn("  indentado  <tag>\n    segunda", texto)
        self.assertTrue(texto.endswith("Fim"))
        self.assertNotIn("\n\n\n", texto)


class TestBibliotecaPadraoDoRust(unittest.TestCase):
    def test_falha_com_mensagem_clara_quando_o_arquivo_nao_existe(self):
        with tempfile.TemporaryDirectory() as sysroot:
            with mock.patch.object(gerar, "subprocess") as subproc:
                subproc.run.return_value = mock.Mock(returncode=0, stdout=sysroot + "\n")
                with self.assertRaises(gerar.ErroDeLicencas) as contexto:
                    gerar.texto_da_biblioteca_padrao(["rustc"])
        self.assertIn("COPYRIGHT-library.html", str(contexto.exception))

    def test_le_o_arquivo_da_toolchain_em_texto(self):
        with tempfile.TemporaryDirectory() as sysroot:
            caminho = Path(sysroot) / gerar.ARQUIVO_COPYRIGHT_RUST
            caminho.parent.mkdir(parents=True)
            caminho.write_text("<html><body><p>Biblioteca padrão</p></body></html>", encoding="utf-8")
            with mock.patch.object(gerar, "subprocess") as subproc:
                subproc.run.return_value = mock.Mock(returncode=0, stdout=sysroot + "\n")
                texto = gerar.texto_da_biblioteca_padrao(["rustc"])
        self.assertEqual(texto, "Biblioteca padrão")


class TestComandos(unittest.TestCase):
    def test_comando_com_varios_pedacos_e_separado_por_espacos(self):
        with mock.patch.dict(os.environ, {"CARGO": "cargo +1.100"}):
            self.assertEqual(gerar.comando_cargo(), ["cargo", "+1.100"])

    def test_arquivo_que_existe_vai_inteiro_mesmo_com_espacos(self):
        with tempfile.TemporaryDirectory() as pasta:
            caminho = Path(pasta) / "pasta com espaço" / "cargo.exe"
            caminho.parent.mkdir()
            caminho.write_bytes(b"")
            with mock.patch.dict(os.environ, {"CARGO": str(caminho)}):
                self.assertEqual(gerar.comando_cargo(), [str(caminho)])

    def test_rustc_sem_variavel_usa_o_toolchain_do_cargo(self):
        with mock.patch.dict(os.environ, {"CARGO": "cargo +1.100"}):
            os.environ.pop("RUSTC", None)
            self.assertEqual(gerar.comando_rustc(), ["rustc", "+1.100"])

    def test_rustc_com_variavel_vence_o_toolchain_do_cargo(self):
        with mock.patch.dict(os.environ, {"CARGO": "cargo +1.100", "RUSTC": "rustc +1.96"}):
            self.assertEqual(gerar.comando_rustc(), ["rustc", "+1.96"])

    def test_rustc_sem_toolchain_no_cargo_usa_rustc_puro(self):
        with mock.patch.dict(os.environ, {"CARGO": "cargo"}):
            os.environ.pop("RUSTC", None)
            self.assertEqual(gerar.comando_rustc(), ["rustc"])

    def test_sem_variavel_usa_o_padrao(self):
        with mock.patch.dict(os.environ, {}, clear=False):
            os.environ.pop("CARGO", None)
            self.assertEqual(gerar.comando_cargo(), ["cargo"])
            os.environ.pop("RUSTC", None)
            self.assertEqual(gerar.comando_rustc(), ["rustc"])


class TestAmbienteDoCargo(unittest.TestCase):
    def test_rustc_com_toolchain_sai_do_ambiente(self):
        with mock.patch.dict(os.environ, {"RUSTC": "rustc +1.100"}):
            self.assertNotIn("RUSTC", gerar.ambiente_do_cargo())

    def test_rustc_que_e_arquivo_fica_no_ambiente(self):
        with tempfile.TemporaryDirectory() as pasta:
            caminho = str(Path(pasta) / "rustc.exe")
            Path(caminho).write_bytes(b"")
            with mock.patch.dict(os.environ, {"RUSTC": caminho}):
                self.assertEqual(gerar.ambiente_do_cargo().get("RUSTC"), caminho)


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

    def test_timeout_do_cargo_about_e_de_dez_minutos(self):
        self.assertEqual(gerar.TIMEOUT_SEGUNDOS, 600)


# Um cargo falso: responde ao "about --version" e ao "about generate". O modo vem da variável
# FAKE_CARGO_MODO ("ok", "sem_acadrust", "falha" ou "copyright_generico"). Não chama o cargo de verdade.
CODIGO_CARGO_FALSO = r'''
import os, sys
args = sys.argv[1:]
modo = os.environ.get("FAKE_CARGO_MODO", "ok")
if args[:2] == ["about", "--version"]:
    print("cargo-about 0.9.3")
    sys.exit(0)
if args[:2] == ["about", "generate"]:
    if modo == "falha":
        print("erro simulado do cargo about", file=sys.stderr)
        sys.exit(3)
    manifesto = args[args.index("-m") + 1]
    saida = args[args.index("-o") + 1]
    nomes = [n for n in os.environ["FAKE_NOMES"].split(",") if n]
    if "--features" in args:
        # O instalador não tem a chave: o cargo de verdade recusaria.
        if "instalador" in manifesto:
            sys.exit(4)
        nomes.append(args[args.index("--features") + 1])
    if "instalador" in manifesto:
        nomes = ["libm"]
    if modo == "sem_acadrust" and "instalador" not in manifesto:
        nomes = [n for n in nomes if n != "acadrust"]
    texto = "Resumo por licença:\n\n================\nLicença: Apache License 2.0 (Apache-2.0)\n\n"
    texto += "Bibliotecas que usam esta licença:\n" + "".join(f"- {n} 1.0.0\n" for n in nomes)
    texto += "\nTexto da licença:\n\nCopyright (c) 2020 Autor de exemplo\n\nApache\n"
    if modo == "copyright_generico":
        texto += "\n================\nLicença: MIT License (MIT)\n\nBibliotecas que usam esta licença:\n- sem-aviso 2.0.0\n\nTexto da licença:\n\nMIT License\n\nCopyright (c) <year> <copyright holders>\n"
    with open(saida, "w", encoding="utf-8") as arquivo:
        arquivo.write(texto)
    sys.exit(0)
sys.exit(1)
'''

# Um rustc falso: imprime o sysroot que o teste preparou em FAKE_SYSROOT.
CODIGO_RUSTC_FALSO = r'''
import os, sys
if sys.argv[1:3] == ["--print", "sysroot"]:
    print(os.environ["FAKE_SYSROOT"])
    sys.exit(0)
sys.exit(1)
'''


class TestPrincipalComFerramentasFalsas(unittest.TestCase):
    def setUp(self):
        self.pasta = tempfile.TemporaryDirectory()
        self.sysroot = Path(self.pasta.name) / "sysroot"
        copia = self.sysroot / gerar.ARQUIVO_COPYRIGHT_RUST
        copia.parent.mkdir(parents=True)
        copia.write_text("<html><body><p>Copyright da biblioteca padrão.</p></body></html>", encoding="utf-8")
        self.saida = Path(self.pasta.name) / "LICENCAS.txt"
        todos = ",".join(gerar.NOMES_NO_PROGRAMA)
        self.ambiente = {"FAKE_NOMES": todos, "FAKE_SYSROOT": str(self.sysroot), "FAKE_CARGO_MODO": "ok"}
        self.cargo = [sys.executable, "-I", "-c", CODIGO_CARGO_FALSO]
        self.rustc = [sys.executable, "-I", "-c", CODIGO_RUSTC_FALSO]

    def tearDown(self):
        self.pasta.cleanup()

    def rodar(self, modo="ok", nomes=None, cargo=None, cargo_lock=None, avisos=None, argumentos=()):
        ambiente = dict(self.ambiente, FAKE_CARGO_MODO=modo)
        if nomes is not None:
            ambiente["FAKE_NOMES"] = ",".join(nomes)
        with contextlib.ExitStack() as pilha:
            pilha.enter_context(mock.patch.dict(os.environ, ambiente))
            pilha.enter_context(mock.patch.object(gerar, "comando_cargo", return_value=cargo or self.cargo))
            pilha.enter_context(mock.patch.object(gerar, "comando_rustc", return_value=self.rustc))
            if cargo_lock is not None:
                pilha.enter_context(mock.patch.object(gerar, "CARGO_LOCK", cargo_lock))
            if avisos is not None:
                pilha.enter_context(mock.patch.object(gerar, "AVISOS_FIXOS", avisos))
            saida_padrao, erro = io.StringIO(), io.StringIO()
            with contextlib.redirect_stdout(saida_padrao), contextlib.redirect_stderr(erro):
                codigo = gerar.principal(["--saida", str(self.saida), *argumentos])
        return codigo, saida_padrao.getvalue(), erro.getvalue()

    def test_caminho_feliz_junta_tudo_e_inclui_a_biblioteca_padrao(self):
        codigo, _, erro = self.rodar()
        self.assertEqual(codigo, 0, erro)
        texto = self.saida.read_text(encoding="utf-8")
        self.assertIn("BIBLIOTECA PADRÃO DO RUST", texto)
        self.assertIn("Copyright da biblioteca padrão.", texto)
        self.assertIn("BIBLIOTECAS DO PROGRAMA", texto)
        self.assertNotIn("os autores listados acima", texto)

    def test_a_rvt_so_entra_com_o_leitor_de_revit(self):
        notice = gerar.ler_texto(gerar.TEXTOS_DO_REVIT[1][1]).strip()
        codigo, _, erro = self.rodar(argumentos=["--com-leitor-de-revit"])
        self.assertEqual(codigo, 0, erro)
        com = self.saida.read_text(encoding="utf-8")
        self.assertIn(notice, com)
        self.assertIn("\n- rvt 1.0.0\n", com)

        codigo, _, erro = self.rodar()
        self.assertEqual(codigo, 0, erro)
        sem = self.saida.read_text(encoding="utf-8")
        self.assertNotIn(notice, sem)
        self.assertNotIn("rvt (leitura", sem)

        # A biblioteca no programa de venda, por engano, para tudo.
        self.saida.unlink()
        codigo, _, erro = self.rodar(nomes=[*gerar.NOMES_NO_PROGRAMA, "rvt"])
        self.assertEqual(codigo, 1)
        self.assertIn("programa de venda", erro)
        self.assertFalse(self.saida.exists())

    def test_cargo_about_sem_acadrust_faz_o_script_falhar(self):
        codigo, _, erro = self.rodar(modo="sem_acadrust")
        self.assertEqual(codigo, 1)
        self.assertIn("acadrust", erro)
        self.assertNotIn("Traceback", erro)
        self.assertFalse(self.saida.exists())

    def test_cargo_lock_divergente_faz_falhar_e_diz_a_versao(self):
        texto_lock = gerar.ler_texto(gerar.CARGO_LOCK)
        divergente = texto_lock.replace(
            'name = "acadrust"\nversion = "0.6.9"', 'name = "acadrust"\nversion = "0.7.0"', 1
        )
        self.assertNotEqual(divergente, texto_lock)
        lock = Path(self.pasta.name) / "Cargo.lock"
        lock.write_text(divergente, encoding="utf-8")
        codigo, _, erro = self.rodar(cargo_lock=lock)
        self.assertEqual(codigo, 1)
        self.assertIn("acadrust 0.6.9", erro)
        self.assertIn("0.7.0", erro)
        self.assertNotIn("Traceback", erro)
        self.assertFalse(self.saida.exists())

    def test_texto_fixo_faltando_no_avisos_faz_falhar_e_diz_qual(self):
        avisos = gerar.ler_texto(gerar.AVISOS_FIXOS).replace("ACadSharp", "Albert")
        caminho = Path(self.pasta.name) / "avisos-sem-acadsharp.txt"
        caminho.write_text(avisos, encoding="utf-8")
        codigo, _, erro = self.rodar(avisos=caminho)
        self.assertEqual(codigo, 1)
        self.assertIn("ACadSharp", erro)
        self.assertNotIn("Traceback", erro)
        self.assertFalse(self.saida.exists())

    def test_cargo_about_com_falha_mostra_a_saida_e_para(self):
        codigo, _, erro = self.rodar(modo="falha")
        self.assertEqual(codigo, 1)
        self.assertIn("o cargo about falhou", erro)
        self.assertIn("erro simulado do cargo about", erro)
        self.assertNotIn("Traceback", erro)

    def test_cargo_ausente_diz_como_instalar(self):
        with mock.patch.dict(os.environ, {"CARGO": "cargo-que-nao-existe-xyz"}):
            saida_padrao, erro = io.StringIO(), io.StringIO()
            with contextlib.redirect_stdout(saida_padrao), contextlib.redirect_stderr(erro):
                codigo = gerar.principal(["--saida", str(self.saida)])
        self.assertEqual(codigo, 1)
        self.assertIn("não encontrei o cargo", erro.getvalue())
        self.assertNotIn("Traceback", erro.getvalue())

    def test_copyright_generico_de_biblioteca_fora_da_lista_faz_falhar(self):
        codigo, _, erro = self.rodar(modo="copyright_generico")
        self.assertEqual(codigo, 1)
        self.assertIn("sem-aviso", erro)

    def test_rustc_sem_o_arquivo_faz_falhar_com_mensagem(self):
        self.ambiente["FAKE_SYSROOT"] = str(Path(self.pasta.name) / "vazio")
        codigo, _, erro = self.rodar()
        self.assertEqual(codigo, 1)
        self.assertIn("COPYRIGHT-library.html", erro)


if __name__ == "__main__":
    unittest.main()
