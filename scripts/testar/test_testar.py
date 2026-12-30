"""Testes do testar.py: só biblioteca padrão. Nenhum teste chama o cargo nem o git.

Rodar a partir da raiz do repositório:
  python3 -I -m unittest discover -s scripts/testar -p "test_*.py"

Os testes de afetados() usam pacotes inventados (base, meio, topo, prova, fora, leitor, openskp) e
textos inventados no lugar dos .rs.
"""

import contextlib
import importlib.util
import io
import json
import os
import re
import signal
import subprocess
import sys
import tempfile
import time
import unittest
from pathlib import Path

SCRIPT = Path(__file__).with_name("testar.py")


def carregar_modulo_script():
    spec = importlib.util.spec_from_file_location("testar", SCRIPT)
    modulo = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(modulo)
    return modulo


testar = carregar_modulo_script()


# Marca de teste de rodada diária que não está dentro do cfg_attr(debug_assertions, ...): um ignore assim nunca roda.
MARCA_DE_RODADA_SOLTA = re.compile(r'ignore\s*=\s*"rodada diária')
ABRE_CFG_ATTR_DE_DEBUG = re.compile(r"cfg_attr\(\s*debug_assertions\s*,")


def ignores_soltos_de_rodada(texto):
    """Número da linha de cada `ignore = "rodada diária..."` que não está num `cfg_attr(debug_assertions, ...)`.

    O atributo começa no último `#[` antes da marca; o rustfmt pode quebrá-lo em várias linhas.
    """
    achados = []
    for m in MARCA_DE_RODADA_SOLTA.finditer(texto):
        inicio = texto.rfind("#[", 0, m.start())
        atributo = texto[inicio:m.start()] if inicio >= 0 else ""
        if ABRE_CFG_ATTR_DE_DEBUG.search(atributo):
            continue
        achados.append(texto.count("\n", 0, m.start()) + 1)
    return achados


def pacote(nome, pasta, deps=(), alvos=()):
    return testar.Pacote(nome, pasta, "1.0.0", tuple(deps), tuple(alvos))


def pacotes_de_exemplo():
    return [
        pacote("base", "crates/base"),
        pacote("meio", "crates/meio", deps=[("base", "normal")]),
        pacote("topo", "crates/topo", deps=[("meio", "normal")]),
        pacote("prova", "crates/prova", deps=[("base", "dev")]),
        pacote("fora", "crates/fora", deps=[("prova", "normal")]),
        pacote("leitor", "crates/leitor"),
        pacote("openskp", "third_party/openskp"),
    ]


TEXTOS_DE_EXEMPLO = {
    "base": "fn base() {}",
    "meio": "fn meio() {}",
    "topo": 'let manual = "docs/manual.md";',
    "prova": "",
    "fora": "",
    "leitor": 'let dados = "../meio/tests/dados";',
    "openskp": "",
}


def le_texto_de(textos):
    return lambda nome: textos.get(nome, "")


def afetados_de_exemplo(arquivos, textos=None):
    return testar.afetados(
        arquivos,
        pacotes_de_exemplo(),
        le_texto_de(TEXTOS_DE_EXEMPLO if textos is None else textos),
    )


class AfetadosTeste(unittest.TestCase):
    def test_mudanca_na_base_inclui_normais_e_dev_mas_nao_o_que_depende_do_dev(self):
        self.assertEqual(
            afetados_de_exemplo(["crates/base/src/lib.rs"]),
            ["base", "meio", "prova", "topo"],
        )

    def test_mudanca_no_meio_inclui_quem_le_a_pasta_dele(self):
        self.assertEqual(afetados_de_exemplo(["crates/meio/x.rs"]), ["leitor", "meio", "topo"])

    def test_cargo_lock_muda_tudo_menos_openskp(self):
        self.assertEqual(
            afetados_de_exemplo(["Cargo.lock"]),
            ["base", "fora", "leitor", "meio", "prova", "topo"],
        )

    def test_openskp_entra_quando_o_arquivo_dele_muda(self):
        self.assertIn("openskp", afetados_de_exemplo(["third_party/openskp/src/lib.rs"]))

    def test_openskp_nao_entra_por_citacao_nem_por_cargo_lock(self):
        textos = dict(TEXTOS_DE_EXEMPLO, openskp="manual.md")
        self.assertNotIn("openskp", afetados_de_exemplo(["Cargo.lock"], textos))
        self.assertNotIn("openskp", afetados_de_exemplo(["docs/manual.md"], textos))

    def test_arquivo_de_docs_citado_no_texto_marca_so_quem_cita(self):
        self.assertEqual(afetados_de_exemplo(["docs/manual.md"]), ["topo"])

    def test_arquivo_de_docs_sem_citacao_nao_afeta_nada(self):
        self.assertEqual(afetados_de_exemplo(["docs/outro.md"]), [])

    def test_primeira_pasta_citada_no_texto_marca_pacote_mas_nao_dispara_leitores(self):
        textos = dict(TEXTOS_DE_EXEMPLO, meio='let p = "../../../acervo/LICENCAS/Y.txt";')
        self.assertEqual(
            afetados_de_exemplo(["acervo/LICENCAS/X.txt"], textos),
            ["meio", "topo"],
        )

    def test_lista_vazia_nao_afeta_nada(self):
        self.assertEqual(afetados_de_exemplo([]), [])

    def test_pasta_mais_longa_vence_quando_uma_e_prefixo_da_outra(self):
        pacotes = [
            pacote("croqui", "crates/croqui"),
            pacote("croqui_movel", "crates/croqui_movel"),
        ]
        resultado = testar.afetados(["crates/croqui_movel/a.rs"], pacotes, le_texto_de({}))
        self.assertEqual(resultado, ["croqui_movel"])

    def test_comentario_com_caminho_nao_conta_como_leitura(self):
        textos = dict(TEXTOS_DE_EXEMPLO, leitor='// "../meio/"\nlet x = 1;')
        sem = {nome: testar.sem_comentarios(texto) for nome, texto in textos.items()}
        self.assertEqual(testar.afetados(["crates/meio/x.rs"], pacotes_de_exemplo(), le_texto_de(sem)), ["meio", "topo"])

    def test_comentario_com_barras_tripas_tambem_sai(self):
        texto = '   /// caminho "../meio/x"\n//! "../meio/y"\nlet a = "../meio/z";'
        self.assertEqual(testar.sem_comentarios(texto), 'let a = "../meio/z";')

    def test_cargo_toml_de_um_pacote_muda_so_o_pacote(self):
        self.assertEqual(afetados_de_exemplo(["crates/topo/Cargo.toml"]), ["topo"])

    def test_arquivo_novo_dentro_de_pasta_de_pacote_conta(self):
        self.assertEqual(afetados_de_exemplo(["crates/topo/tests/novo.rs"]), ["topo"])


class MetadataTeste(unittest.TestCase):
    def test_dependencias_internas_com_tipo_e_auto_dependencia_ignorada(self):
        raiz = Path("/raiz")
        meta = {
            "packages": [
                {
                    "name": "a",
                    "version": "1.2.3",
                    "manifest_path": "/raiz/crates/a/Cargo.toml",
                    "targets": [{"name": "a", "kind": ["lib"]}],
                    "dependencies": [
                        {"name": "a", "path": "/raiz/crates/a", "kind": "dev"},
                        {"name": "b", "path": "/raiz/crates/b", "kind": None},
                        {"name": "c", "path": "/raiz/crates/c", "kind": "build"},
                        {"name": "d", "path": "/raiz/crates/d", "kind": "dev"},
                        {"name": "externo", "path": None, "kind": None},
                    ],
                },
                {
                    "name": "b",
                    "version": "1.0.0",
                    "manifest_path": "/raiz/crates/b/Cargo.toml",
                    "targets": [{"name": "b", "kind": ["lib"]}],
                    "dependencies": [],
                },
                {
                    "name": "c",
                    "version": "1.0.0",
                    "manifest_path": "/raiz/crates/c/Cargo.toml",
                    "targets": [{"name": "c", "kind": ["lib"]}],
                    "dependencies": [],
                },
                {
                    "name": "d",
                    "version": "1.0.0",
                    "manifest_path": "/raiz/crates/d/Cargo.toml",
                    "targets": [{"name": "d", "kind": ["lib"]}],
                    "dependencies": [],
                },
            ]
        }
        pacotes = {p.nome: p for p in testar.pacotes_do_metadata(meta, raiz)}
        self.assertEqual(pacotes["a"].pasta, "crates/a")
        self.assertEqual(pacotes["a"].versao, "1.2.3")
        self.assertEqual(pacotes["a"].dependencias, (("b", "normal"), ("c", "normal"), ("d", "dev")))
        self.assertEqual(pacotes["a"].alvos, (testar.Alvo("a", ("lib",)),))


class ContarEFalharTeste(unittest.TestCase):
    def test_soma_de_duas_linhas_de_resultado(self):
        saida = (
            "test result: ok. 10 passed; 1 failed; 2 ignored; 0 measured; 0 filtered out\n"
            "test result: ok. 4 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out\n"
        )
        contagem = testar.contar_resultados(saida)
        self.assertEqual((contagem.passaram, contagem.falharam, contagem.ignorados), (14, 1, 3))

    def test_saida_sem_linha_de_resultado_da_zero(self):
        contagem = testar.contar_resultados("erro qualquer\n")
        self.assertEqual((contagem.passaram, contagem.falharam, contagem.ignorados), (0, 0, 0))

    def test_nomes_que_falharam_inclui_should_panic(self):
        saida = (
            "test modulo::a ... ok\n"
            "test modulo::b ... FAILED\n"
            "test x - should panic ... FAILED\n"
            "test c ... ok\n"
        )
        self.assertEqual(testar.nomes_que_falharam(saida), ["modulo::b", "x"])


class TemposETempoTeste(unittest.TestCase):
    def test_tempos_invalidos_viram_vazio(self):
        with tempfile.TemporaryDirectory() as pasta:
            caminho = Path(pasta) / "tempos.json"
            caminho.write_text("{isto não é json", encoding="utf-8")
            self.assertEqual(testar.ler_tempos(caminho), {})

    def test_tempos_que_nao_sao_objeto_viram_vazio(self):
        with tempfile.TemporaryDirectory() as pasta:
            caminho = Path(pasta) / "tempos.json"
            caminho.write_text(json.dumps([1, 2]), encoding="utf-8")
            self.assertEqual(testar.ler_tempos(caminho), {})

    def test_arquivo_ausente_vira_vazio(self):
        self.assertEqual(testar.ler_tempos(Path("/nao/existe/tempos.json")), {})

    def test_formatacao_de_numeros_e_tempo(self):
        self.assertEqual(testar.formatar_inteiro(14307), "14.307")
        self.assertEqual(testar.formatar_minutos(12.4 * 60), "12,4 min")
        self.assertEqual(testar.formatar_segundos(12.34), "12,3")

    def test_fila_mais_demorado_primeiro_e_pesados_antes_dos_sem_registro(self):
        programas = [
            testar.Programa("a", "x", ("lib",), "/e/a", "/r/a", "1.0.0"),
            testar.Programa("b", "y", ("test",), "/e/b", "/r/b", "1.0.0"),
            testar.Programa("c", "z", ("test",), "/e/c", "/r/c", "1.0.0"),
        ]
        tempos = {"a::x (lib)": 1.0}
        pesados = {("c", "z")}
        ordem = [p.chave for p in testar.ordenar_fila(programas, tempos, pesados)]
        self.assertEqual(ordem, ["a::x (lib)", "c::z", "b::y"])

    def test_comando_para_repetir_conforme_o_tipo_do_alvo(self):
        self.assertEqual(
            testar.comando_para_repetir("editor", "importacao", ("test",)),
            "cargo test -p editor --locked --test importacao",
        )
        self.assertEqual(
            testar.comando_para_repetir("modelo", "modelo", ("lib",)),
            "cargo test -p modelo --locked --lib",
        )
        self.assertEqual(
            testar.comando_para_repetir("app", "axiordos-arq", ("bin",)),
            "cargo test -p app --locked --bin axiordos-arq",
        )


class ProgramasDeMesmoNomeTeste(unittest.TestCase):
    def test_biblioteca_e_teste_de_mesmo_nome_tem_chave_e_log_diferentes(self):
        biblioteca = testar.Programa("croqui", "croqui", ("lib",), "/e/lib", "/r/croqui", "1.0.0")
        teste = testar.Programa("croqui", "croqui", ("test",), "/e/teste", "/r/croqui", "1.0.0")
        self.assertEqual(biblioteca.chave, "croqui::croqui (lib)")
        self.assertEqual(teste.chave, "croqui::croqui")
        self.assertEqual(testar.nome_do_log("croqui", "croqui", ("lib",)), "croqui__croqui__lib.log")
        self.assertEqual(testar.nome_do_log("croqui", "croqui", ("test",)), "croqui__croqui.log")

    def test_binario_ganha_sufixo_bin(self):
        self.assertEqual(testar.rotulo("app", "axiordos-arq", ("bin",)), "app::axiordos-arq (bin)")
        self.assertEqual(testar.nome_do_log("app", "axiordos-arq", ("bin",)), "app__axiordos-arq__bin.log")

    def test_cdylib_conta_como_biblioteca(self):
        self.assertEqual(testar.rotulo("web", "web", ("cdylib", "rlib")), "web::web (lib)")


class FalharamTeste(unittest.TestCase):
    def test_programa_que_falhou_com_contagem_zero_conta_um(self):
        self.assertEqual(testar.total_falharam(0, False), 1)

    def test_com_contagem_do_libtest_vale_a_contagem(self):
        self.assertEqual(testar.total_falharam(2, False), 2)

    def test_programa_ok_nao_conta(self):
        self.assertEqual(testar.total_falharam(0, True), 0)


class SaidaPorLinhaTeste(unittest.TestCase):
    class FluxoComReconfigure:
        def __init__(self):
            self.argumentos = None

        def reconfigure(self, **argumentos):
            self.argumentos = argumentos

    def test_fluxo_com_reconfigure_sai_por_linha(self):
        fluxo = self.FluxoComReconfigure()
        testar.preparar_saida(fluxo)
        self.assertEqual(fluxo.argumentos, {"line_buffering": True})

    def test_fluxo_sem_reconfigure_nao_quebra(self):
        testar.preparar_saida(object())


class LinhaFinalTeste(unittest.TestCase):
    def test_separa_compilar_e_testar(self):
        self.assertEqual(
            testar.linha_final(15195, 0, 161, 492.0, 726.0),
            "15.195 passaram, 0 falharam, 161 ignorados; compilar 8,2 min, testar 12,1 min",
        )


class ListasDeMedicaoTeste(unittest.TestCase):
    def test_indireta_da_placa_roda_sozinha_e_nao_esta_nos_pesados(self):
        self.assertIn(("vista3d", "indireta_vista_gpu"), testar.SOZINHOS)
        self.assertIn(("vista3d", "indireta_gpu"), testar.SOZINHOS)
        self.assertNotIn(("vista3d", "indireta_vista_gpu"), testar.PESADOS)


class ProgramasDoJsonTeste(unittest.TestCase):
    def test_so_entra_o_executavel_de_teste_de_pacote_conhecido(self):
        caminho = str(Path("/r/crates/croqui/Cargo.toml").resolve())
        pacote_croqui = testar.Pacote("croqui", "crates/croqui", "1.0.0", manifesto=caminho)
        base = {"reason": "compiler-artifact", "manifest_path": caminho, "profile": {"test": True}}
        bom = dict(base, executable="/t/croqui-abc", target={"name": "croqui", "kind": ["lib"]})
        sem_executavel = dict(base, executable=None, target={"name": "x", "kind": ["test"]})
        sem_teste = dict(base, profile={"test": False}, executable="/t/y", target={"name": "y", "kind": ["test"]})
        desconhecido = dict(
            bom, manifest_path="/outro/Cargo.toml", executable="/t/z", target={"name": "z", "kind": ["test"]}
        )
        saida = "\n".join(
            [
                json.dumps(bom),
                json.dumps(sem_executavel),
                json.dumps(sem_teste),
                "{não é json",
                json.dumps(desconhecido),
                json.dumps({"reason": "compiler-build-finished"}),
            ]
        )
        programas = testar.programas_do_json(saida, {caminho: pacote_croqui})
        self.assertEqual([(p.pacote, p.alvo, p.executavel) for p in programas], [("croqui", "croqui", "/t/croqui-abc")])


class AlvosQueFaltaramTeste(unittest.TestCase):
    def pacote_app(self):
        alvos = (
            testar.Alvo("axiordos-arq", ("bin",)),
            testar.Alvo("quebrou", ("test",)),
            testar.Alvo("leitura_rvt", ("test",), exige=("rvt",)),
            testar.Alvo("desligado", ("test",), testa=False),
            testar.Alvo("exemplo", ("example",)),
        )
        return testar.Pacote("app", "crates/app", alvos=alvos)

    def test_alvo_sem_exige_que_nao_virou_programa_conta_como_nao_compilou(self):
        programas = [testar.Programa("app", "axiordos-arq", ("bin",), "/e/a", "/r/app", "1.0.0")]
        sem, com = testar.alvos_que_faltaram(["app"], [self.pacote_app()], programas)
        self.assertEqual([(p, a.nome) for p, a in sem], [("app", "quebrou")])
        self.assertEqual(com, [("app", self.pacote_app().alvos[2])])

    def test_alvo_com_exige_sem_programa_e_so_nao_rodou(self):
        programas = [
            testar.Programa("app", "axiordos-arq", ("bin",), "/e/a", "/r/app", "1.0.0"),
            testar.Programa("app", "quebrou", ("test",), "/e/q", "/r/app", "1.0.0"),
        ]
        sem, com = testar.alvos_que_faltaram(["app"], [self.pacote_app()], programas)
        self.assertEqual(sem, [])
        self.assertEqual([a.nome for _, a in com], ["leitura_rvt"])
        self.assertEqual(
            testar.linha_nao_rodou(testar.rotulo("app", "leitura_rvt", ("test",)), ("rvt",)),
            "NÃO RODOU: app::leitura_rvt (precisa de --features rvt)",
        )

    def test_pacote_nao_escolhido_nao_conta(self):
        sem, com = testar.alvos_que_faltaram(["outro"], [self.pacote_app()], [])
        self.assertEqual((sem, com), ([], []))


class AlvosDePlacaTeste(unittest.TestCase):
    def textos(self, **por_caminho):
        return lambda caminho: por_caminho.get(caminho, "")

    def test_alvo_com_a_palavra_de_placa_entra(self):
        alvos = [("vista3d", testar.Alvo("gpu", ("test",), caminho="/r/gpu.rs"))]
        self.assertEqual(testar.alvos_de_placa(alvos, self.textos(**{"/r/gpu.rs": "AXIORDOS_EXIGIR_GPU"})), [("vista3d", "gpu")])

    def test_alvo_com_a_outra_palavra_entra(self):
        alvos = [("editor", testar.Alvo("planta", ("test",), caminho="/r/p.rs"))]
        self.assertEqual(testar.alvos_de_placa(alvos, self.textos(**{"/r/p.rs": "let a = request_adapter();"})), [("editor", "planta")])

    def test_alvo_sem_nenhuma_palavra_fica_fora(self):
        alvos = [("editor", testar.Alvo("aceite", ("test",), caminho="/r/a.rs"))]
        self.assertEqual(testar.alvos_de_placa(alvos, self.textos(**{"/r/a.rs": "fn x() {}"})), [])

    def test_alvo_lib_com_a_palavra_fica_fora(self):
        alvos = [("vista3d", testar.Alvo("vista3d", ("lib",), caminho="/r/lib.rs"))]
        self.assertEqual(testar.alvos_de_placa(alvos, self.textos(**{"/r/lib.rs": "request_adapter"})), [])

    def test_alvo_sem_caminho_fica_fora(self):
        alvos = [("editor", testar.Alvo("x", ("test",)))]
        self.assertEqual(testar.alvos_de_placa(alvos, testar.le_arquivo_bruto), [])

    def test_palavra_so_em_comentario_conta_como_texto_bruto(self):
        alvos = [("editor", testar.Alvo("c", ("test",), caminho="/r/c.rs"))]
        self.assertEqual(
            testar.alvos_de_placa(alvos, self.textos(**{"/r/c.rs": "// AXIORDOS_EXIGIR_GPU"})),
            [("editor", "c")],
        )


class ArquivosDePlacaTeste(unittest.TestCase):
    def le(self, **por_caminho):
        return lambda caminho: por_caminho.get(caminho, "")

    def test_rs_de_src_com_a_palavra_aparece(self):
        arquivos = [("src", "/r/src/x.rs")]
        self.assertEqual(
            testar.arquivos_de_placa_mal_colocados(arquivos, set(), self.le(**{"/r/src/x.rs": "AXIORDOS_EXIGIR_GPU"})),
            [("src", "/r/src/x.rs")],
        )

    def test_src_com_so_request_adapter_nao_conta(self):
        # Como vista3d/src/abertura.rs: código de biblioteca que cria o adaptador, não teste de placa.
        arquivos = [("src", "/r/src/abertura.rs")]
        self.assertEqual(
            testar.arquivos_de_placa_mal_colocados(arquivos, set(), self.le(**{"/r/src/abertura.rs": "request_adapter"})),
            [],
        )

    def test_arquivo_principal_de_alvo_com_a_palavra_nao_conta(self):
        arquivos = [("tests", "/r/tests/a.rs")]
        principais = {"/r/tests/a.rs"}
        self.assertEqual(
            testar.arquivos_de_placa_mal_colocados(arquivos, principais, self.le(**{"/r/tests/a.rs": "AXIORDOS_EXIGIR_GPU"})),
            [],
        )

    def test_modulo_comum_em_subpasta_de_tests_com_a_palavra_aparece(self):
        arquivos = [("tests", "/r/tests/comum/mod.rs")]
        self.assertEqual(
            testar.arquivos_de_placa_mal_colocados(arquivos, set(), self.le(**{"/r/tests/comum/mod.rs": "AXIORDOS_EXIGIR_GPU"})),
            [("tests", "/r/tests/comum/mod.rs")],
        )

    def test_arquivo_sem_palavra_nao_aparece(self):
        arquivos = [("src", "/r/src/y.rs")]
        self.assertEqual(testar.arquivos_de_placa_mal_colocados(arquivos, set(), self.le()), [])

    def test_mensagem_de_src_manda_para_tests(self):
        caminho = str(testar.RAIZ / "crates/editor/src/x.rs")
        mensagem = testar.mensagem_de_placa_mal_colocada("src", caminho)
        self.assertIn("teste de placa em src/ não roda no job de placa; leve-o para tests/", mensagem)
        self.assertIn("crates/editor/src/x.rs", mensagem)


class PlacaComandoETamanhoTeste(unittest.TestCase):
    def test_compilacao_so_dos_alvos_pedidos(self):
        comando = testar.comando_de_compilacao_de_alvos(["editor", "vista3d"], ["gpu", "abertura", "gpu"])
        self.assertEqual(
            comando,
            [
                "cargo", "test", "--no-run", "--locked",
                "-p", "editor", "-p", "vista3d",
                "--test", "abertura", "--test", "gpu",
                "--message-format", "json-render-diagnostics",
            ],
        )
        for proibido in ("--lib", "--bins", "--tests", "--doc"):
            self.assertNotIn(proibido, comando)

    def test_abaixo_de_vinte_alvos_e_erro(self):
        with self.assertRaises(testar.ErroDeTestes) as contexto:
            testar.conferir_minimo_de_placa(19)
        self.assertIn("só achei 19 alvos de placa", str(contexto.exception))

    def test_vinte_alvos_passam(self):
        testar.conferir_minimo_de_placa(20)

    def test_faltou_so_nos_alvos_pedidos(self):
        pacote = testar.Pacote(
            "editor",
            "crates/editor",
            alvos=(testar.Alvo("gpu", ("test",)), testar.Alvo("aceite", ("test",))),
        )
        sem, com = testar.alvos_que_faltaram(["editor"], [pacote], [], pedidos={("editor", "gpu")})
        self.assertEqual([(p, a.nome) for p, a in sem], [("editor", "gpu")])
        self.assertEqual(com, [])

    def test_sem_pedidos_confere_todos_os_alvos_do_pacote(self):
        pacote = testar.Pacote(
            "editor",
            "crates/editor",
            alvos=(testar.Alvo("gpu", ("test",)), testar.Alvo("aceite", ("test",))),
        )
        sem, _ = testar.alvos_que_faltaram(["editor"], [pacote], [])
        self.assertEqual(sorted(a.nome for _, a in sem), ["aceite", "gpu"])

    def test_caminho_do_alvo_vem_do_src_path(self):
        meta = {
            "packages": [
                {
                    "name": "editor",
                    "version": "1.0.0",
                    "manifest_path": "/raiz/crates/editor/Cargo.toml",
                    "targets": [{"name": "gpu", "kind": ["test"], "src_path": "/raiz/crates/editor/tests/gpu.rs"}],
                    "dependencies": [],
                }
            ]
        }
        pacote = testar.pacotes_do_metadata(meta, Path("/raiz"))[0]
        self.assertEqual(pacote.alvos[0].caminho, "/raiz/crates/editor/tests/gpu.rs")


class PrincipaisDeTesteTeste(unittest.TestCase):
    def test_so_o_arquivo_principal_de_teste_entra(self):
        alvos = [
            testar.Alvo("vista3d", ("lib",), caminho="/r/crates/vista3d/src/lib.rs"),
            testar.Alvo("gpu", ("test",), caminho="/r/crates/vista3d/tests/gpu.rs"),
        ]
        self.assertEqual(testar.caminhos_dos_testes(alvos), {"/r/crates/vista3d/tests/gpu.rs"})

    def test_lib_com_a_palavra_em_src_vira_erro_de_placa(self):
        # A biblioteca não entra em principais: o src/lib.rs com AXIORDOS_EXIGIR_GPU tem de dar erro.
        alvos = [testar.Alvo("vista3d", ("lib",), caminho="/r/crates/vista3d/src/lib.rs")]
        principais = testar.caminhos_dos_testes(alvos)
        mal = testar.arquivos_de_placa_mal_colocados(
            [("src", "/r/crates/vista3d/src/lib.rs")],
            principais,
            lambda caminho: "const X: &str = \"AXIORDOS_EXIGIR_GPU\";",
        )
        self.assertEqual(mal, [("src", "/r/crates/vista3d/src/lib.rs")])


class PalavrasDePlacaTeste(unittest.TestCase):
    def test_wgpu_no_arquivo_de_teste_conta(self):
        alvos = [("vista3d", testar.Alvo("nuvem", ("test",), caminho="/r/nuvem.rs"))]
        self.assertEqual(
            testar.alvos_de_placa(alvos, lambda caminho: "use wgpu::Device;"),
            [("vista3d", "nuvem")],
        )

    def test_wgpu_em_src_nao_e_erro(self):
        self.assertEqual(
            testar.arquivos_de_placa_mal_colocados(
                [("src", "/r/src/a.rs")], set(), lambda caminho: "use wgpu::Device;"
            ),
            [],
        )

    def test_wgpu_em_modulo_comum_de_tests_e_erro(self):
        self.assertEqual(
            testar.arquivos_de_placa_mal_colocados(
                [("tests", "/r/tests/comum/mod.rs")], set(), lambda caminho: "use wgpu::Device;"
            ),
            [("tests", "/r/tests/comum/mod.rs")],
        )


class ParaRepetirComGpuTeste(unittest.TestCase):
    def test_sem_a_variavel_o_prefixo_fica_vazio(self):
        self.assertEqual(testar.prefixo_de_ambiente({}), "")

    def test_com_a_variavel_entra_na_frente(self):
        self.assertEqual(testar.prefixo_de_ambiente({"AXIORDOS_EXIGIR_GPU": "1"}), "AXIORDOS_EXIGIR_GPU=1 ")

    def test_valor_com_espaco_vai_com_aspas(self):
        self.assertEqual(testar.prefixo_de_ambiente({"AXIORDOS_EXIGIR_GPU": "a b"}), "AXIORDOS_EXIGIR_GPU='a b' ")

    def test_documentacao_com_e_sem_a_variavel(self):
        comando = ["cargo", "test", "--doc", "--locked", "--no-fail-fast", "-p", "editor"]
        self.assertEqual(
            testar.texto_para_repetir_documentacao(comando, {"AXIORDOS_EXIGIR_GPU": "1"}),
            "AXIORDOS_EXIGIR_GPU=1 cargo test --doc --locked --no-fail-fast -p editor",
        )
        self.assertEqual(
            testar.texto_para_repetir_documentacao(comando, {}),
            "cargo test --doc --locked --no-fail-fast -p editor",
        )


def _vivo(pid):
    try:
        os.kill(pid, 0)
    except ProcessLookupError:
        return False
    except PermissionError:
        return True
    return True


MOTORISTA_DE_SINAL = """
import importlib.util, os, subprocess, sys
from pathlib import Path
spec = importlib.util.spec_from_file_location("testar", sys.argv[1])
testar = importlib.util.module_from_spec(spec)
spec.loader.exec_module(testar)
pid_arquivo = Path(sys.argv[2])
testar.instalar_tratamento_de_sinais()
try:
    testar.executar_com_limite(
        ["sh", "-c", 'echo $$ > "' + str(pid_arquivo) + '"; exec sleep 60'],
        str(Path(sys.argv[2]).parent), dict(os.environ), 60, Path(sys.argv[2]).parent / "log.txt",
    )
except KeyboardInterrupt:
    testar.matar_vivos()
    sys.exit(130)
sys.exit(0)
"""


@unittest.skipUnless(hasattr(os, "killpg") and hasattr(signal, "SIGTERM"), "precisa de grupos de processo (Linux)")
class SinalDeParadaTeste(unittest.TestCase):
    def test_sigterm_mata_o_filho_que_roda(self):
        with tempfile.TemporaryDirectory() as pasta:
            pasta = Path(pasta)
            motorista = pasta / "motorista.py"
            motorista.write_text(MOTORISTA_DE_SINAL, encoding="utf-8")
            pid_arquivo = pasta / "pid"
            processo = subprocess.Popen(
                [sys.executable, "-I", str(motorista), str(SCRIPT), str(pid_arquivo)],
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
            )
            filho = None
            try:
                for _ in range(300):  # até 15 s para o filho aparecer
                    if pid_arquivo.exists() and pid_arquivo.read_text().strip().isdigit():
                        filho = int(pid_arquivo.read_text().strip())
                        break
                    time.sleep(0.05)
                self.assertIsNotNone(filho, "o filho não começou")
                processo.send_signal(signal.SIGTERM)
                codigo = processo.wait(timeout=30)
                self.assertEqual(codigo, 130)
                self.assertFalse(_vivo(filho), "o sleep do filho sobreviveu ao SIGTERM")
            finally:
                if processo.poll() is None:
                    processo.kill()
                if filho is not None and _vivo(filho):
                    os.kill(filho, signal.SIGKILL)


class PlacaArgumentosTeste(unittest.TestCase):
    def saida_de_erro(self, argv):
        erro = io.StringIO()
        with contextlib.redirect_stderr(erro), self.assertRaises(SystemExit) as contexto:
            testar.principal(argv)
        return contexto.exception.code, erro.getvalue()

    def test_so_placa_com_tudo_e_erro_dois(self):
        codigo, _ = self.saida_de_erro(["--so-placa", "--tudo"])
        self.assertEqual(codigo, 2)

    def test_so_placa_com_pacote_e_erro_dois(self):
        codigo, _ = self.saida_de_erro(["--so-placa", "-p", "modelo"])
        self.assertEqual(codigo, 2)

    def test_so_placa_com_base_diferente_e_erro_dois(self):
        codigo, texto = self.saida_de_erro(["--so-placa", "--base", "outra"])
        self.assertEqual(codigo, 2)
        self.assertIn("--so-placa não se usa", texto)


class ResultadoDeUmProgramaTeste(unittest.TestCase):
    LOG = Path("/tmp/nao-usado.log")
    REPETIR = "cargo test -p x --locked"

    def test_caiu_com_codigo_menos_onze(self):
        res = testar._resultado("x::y", -11, "running 2 tests\n", False, 1.0, self.LOG, self.REPETIR)
        self.assertFalse(res.ok)
        self.assertEqual(res.motivo, "terminou com código -11")
        self.assertEqual(res.falharam, 1)

    def test_codigo_zero_sem_linha_de_resultado_falha(self):
        res = testar._resultado("x::y", 0, "olá\n", False, 1.0, self.LOG, self.REPETIR)
        self.assertFalse(res.ok)
        self.assertEqual(res.motivo, "não mostrou resultado de teste")
        self.assertEqual(res.falharam, 1)

    def test_nenhum_teste_rodou_continua_ok_com_aviso(self):
        saida = "test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out\n"
        res = testar._resultado("x::y", 0, saida, False, 1.0, self.LOG, self.REPETIR)
        self.assertTrue(res.ok)
        self.assertEqual(res.aviso, "nenhum teste rodou")
        self.assertEqual(res.falharam, 0)

    def test_documentacao_nao_leva_o_aviso(self):
        saida = "test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out\n"
        res = testar._resultado("documentação", 0, saida, False, 1.0, self.LOG, self.REPETIR, documentacao=True)
        self.assertEqual(res.aviso, "")

    def test_passou_do_limite_conta_um_e_diz_o_motivo(self):
        res = testar._resultado("x::y", -9, "", True, 1800.0, self.LOG, self.REPETIR)
        self.assertFalse(res.ok)
        self.assertEqual(res.motivo, "passou de 30 min")
        self.assertEqual(res.falharam, 1)

    def test_falha_com_nome_leva_o_nome_no_comando(self):
        saida = (
            "test a ... FAILED\n"
            "test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out\n"
        )
        res = testar._resultado("x::y", 101, saida, False, 1.0, self.LOG, self.REPETIR)
        self.assertEqual(res.falharam, 1)
        self.assertEqual(res.repetir, self.REPETIR + " -- a")


class NomesQueFalharamTeste(unittest.TestCase):
    def test_bloco_de_falhas_entra_sem_repetir(self):
        saida = (
            "running 2 tests\n"
            "test a ... FAILED\n"
            "test x - should panic ... FAILED\n"
            "\n"
            "failures:\n"
            "\n"
            "---- a stdout ----\n"
            "erro\n"
            "\n"
            "failures:\n"
            "    a\n"
            "    x - should panic\n"
            "\n"
            "test result: FAILED. 0 passed; 2 failed; 0 ignored\n"
        )
        self.assertEqual(testar.nomes_que_falharam(saida), ["a", "x"])

    def test_nome_so_no_bloco_de_falhas_entra(self):
        saida = "failures:\n    b\n\ntest result: FAILED. 0 passed; 1 failed; 0 ignored\n"
        self.assertEqual(testar.nomes_que_falharam(saida), ["b"])


class ComandoDeRepetirTeste(unittest.TestCase):
    def test_no_maximo_cinco_nomes_e_com_aspas_quando_precisa(self):
        base = "cargo test -p x --locked --test y"
        nomes = ["a b", "c", "d", "e", "f", "g"]
        self.assertEqual(testar.comando_de_repetir(base, nomes), base + " -- 'a b' c d e f")

    def test_sem_nomes_fica_so_a_base(self):
        base = "cargo test -p x --locked --test y"
        self.assertEqual(testar.comando_de_repetir(base, []), base)

    def test_prefixo_de_pilha_so_no_linux(self):
        prefixo = testar.prefixo_de_repetir()
        if sys.platform == "linux":
            self.assertIn("RUST_MIN_STACK=524288", prefixo)
        else:
            self.assertEqual(prefixo, "")

    def test_compilacao_so_com_tests(self):
        comando = testar.comando_de_compilacao(["modelo"])
        self.assertIn("--tests", comando)
        self.assertNotIn("--lib", comando)
        self.assertNotIn("--bins", comando)


class LimiteDeTempoTeste(unittest.TestCase):
    ROTEIRO_COM_NETO = (
        "import subprocess, sys, time\n"
        "subprocess.Popen([sys.executable, '-c', 'import time; time.sleep(60)'])\n"
        "time.sleep(60)\n"
    )

    def test_filho_que_herda_a_saida_nao_segura_o_limite(self):
        with tempfile.TemporaryDirectory() as pasta:
            log = Path(pasta) / "saida.log"
            inicio = time.monotonic()
            _, estouro, _ = testar.executar_com_limite(
                [sys.executable, "-c", self.ROTEIRO_COM_NETO], pasta, dict(os.environ), 1, log
            )
            decorrido = time.monotonic() - inicio
        self.assertTrue(estouro)
        self.assertLess(decorrido, 10)

    def test_programa_que_termina_grava_a_saida_no_log(self):
        with tempfile.TemporaryDirectory() as pasta:
            log = Path(pasta) / "saida.log"
            codigo, estouro, _ = testar.executar_com_limite(
                [sys.executable, "-c", "print('oi')"], pasta, dict(os.environ), 30, log
            )
            texto = log.read_text(encoding="utf-8")
        self.assertEqual(codigo, 0)
        self.assertFalse(estouro)
        self.assertEqual(texto.strip(), "oi")


class RodadaDiariaTeste(unittest.TestCase):
    def test_marca_dentro_de_cfg_attr_de_debug_passa(self):
        texto = '#[test]\n#[cfg_attr(debug_assertions, ignore = "rodada diária: só imprime uma tabela")]\nfn t() {}\n'
        self.assertEqual(ignores_soltos_de_rodada(texto), [])

    def test_marca_quebrada_pelo_rustfmt_dentro_de_cfg_attr_passa(self):
        texto = (
            '#[test]\n#[cfg_attr(\n    debug_assertions,\n    ignore = "rodada diária: mede a velocidade"\n)]\nfn t() {}\n'
        )
        self.assertEqual(ignores_soltos_de_rodada(texto), [])

    def test_ignore_puro_com_rodada_diaria_e_acusado_na_linha_certa(self):
        texto = '#[test]\n#[ignore = "rodada diária: mede a velocidade"]\nfn t() {}\n'
        self.assertEqual(ignores_soltos_de_rodada(texto), [2])

    def test_cfg_attr_de_release_com_rodada_diaria_e_acusado(self):
        texto = '#[test]\n#[cfg_attr(not(debug_assertions), ignore = "rodada diária: x")]\nfn t() {}\n'
        self.assertEqual(ignores_soltos_de_rodada(texto), [2])

    def test_nenhum_arquivo_rs_de_crates_tem_ignore_solto_de_rodada(self):
        raiz = Path(__file__).resolve().parents[2]
        achados = []
        for arquivo in sorted((raiz / "crates").rglob("*.rs")):
            texto = arquivo.read_text(encoding="utf-8")
            for linha in ignores_soltos_de_rodada(texto):
                achados.append(f"{arquivo.relative_to(raiz)}:{linha}")
        self.assertEqual(achados, [])


if __name__ == "__main__":
    unittest.main()
