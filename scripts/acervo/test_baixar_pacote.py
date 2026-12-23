"""Testes do baixar_pacote.py: só biblioteca padrão.

Rodar a partir da raiz do repositório:
  python3 -I -m unittest discover -s scripts/acervo -p "test_*.py"

Cada teste monta uma pasta temporária com um manifesto, um ZIP e um destino, roda o script como
programa (como quem o executa) e confere o código de saída, a mensagem e o que foi gravado.
"""

import contextlib
import hashlib
import http.server
import importlib.util
import json
import os
import socket
import subprocess
import sys
import tempfile
import threading
import unittest
import urllib.request
import zipfile
from pathlib import Path

SCRIPT = Path(__file__).with_name("baixar_pacote.py")
CAMINHO = "ceus/quarry.hdr"
CONTEUDO = b"#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n"
URL_RELEASE_PADRAO = "https://github.com/felipebosini-rgb/moveis-cad/releases/download/acervo-v1/acervo-v1.zip"


def carregar_modulo_script():
    spec = importlib.util.spec_from_file_location("baixar_pacote", SCRIPT)
    modulo = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(modulo)
    return modulo


def manifesto_base(caminho=CAMINHO, conteudo=CONTEUDO):
    return {
        "formato": 1,
        "versao": "acervo-v1",
        "itens": [
            {
                "id": "polyhaven/quarry_01",
                "revisao": 1,
                "nome": "Céu",
                "categoria": "ceu",
                "fonte": "Poly Haven",
                "url": "https://polyhaven.com/a/quarry_01",
                "autor": "Poly Haven",
                "licenca": "CC0-1.0",
                "obtido_em": "2026-12-05",
                "arquivos": [
                    {
                        "caminho": caminho,
                        "papel": "ceu",
                        "sha256": hashlib.sha256(conteudo).hexdigest(),
                        "bytes": len(conteudo),
                    }
                ],
                "alterado": "sem alteração",
            }
        ],
    }


def release_para_zip(zip_bytes, url=URL_RELEASE_PADRAO):
    return {
        "versao": "acervo-v1",
        "arquivo": "acervo-v1.zip",
        "url": url,
        "sha256": hashlib.sha256(zip_bytes).hexdigest(),
        "bytes": len(zip_bytes),
    }


def ambiente_limpo(extra=None):
    env = os.environ.copy()
    for chave in (
        "GH_TOKEN",
        "GITHUB_TOKEN",
        "HTTP_PROXY",
        "HTTPS_PROXY",
        "http_proxy",
        "https_proxy",
        "ALL_PROXY",
        "all_proxy",
    ):
        env.pop(chave, None)
    if extra:
        env.update(extra)
    return env


@contextlib.contextmanager
def servidor_http_local(tratador_cls):
    servidor = http.server.ThreadingHTTPServer(("127.0.0.1", 0), tratador_cls)
    servidor.requisicoes = []
    thread = threading.Thread(target=servidor.serve_forever, daemon=True)
    thread.start()
    try:
        yield servidor
    finally:
        servidor.shutdown()
        servidor.server_close()
        thread.join(timeout=5)


def porta_fechada_local():
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


class CasoComPasta(unittest.TestCase):
    def setUp(self):
        self._pasta = tempfile.TemporaryDirectory(prefix="teste-acervo-")
        self.tmp = Path(self._pasta.name)
        self.destino = self.tmp / "acervo"

    def tearDown(self):
        self._pasta.cleanup()

    def escrever_json(self, nome, documento):
        caminho = self.tmp / nome
        caminho.write_text(json.dumps(documento), encoding="utf-8")
        return caminho

    def escrever_zip(self, entradas, nome="acervo-v1.zip"):
        caminho = self.tmp / nome
        with zipfile.ZipFile(caminho, "w") as zf:
            for entrada, dados in entradas:
                zf.writestr(entrada, dados)
        return caminho

    def rodar(self, manifesto, zip_caminho, release=None):
        release = release or self.tmp / "nao-existe.json"
        return subprocess.run(
            [
                sys.executable,
                "-I",
                str(SCRIPT),
                "--zip",
                str(zip_caminho),
                "--manifesto",
                str(manifesto),
                "--release",
                str(release),
                "--destino",
                str(self.destino),
            ],
            capture_output=True,
            text=True,
            timeout=120,
        )

    def rodar_download(self, manifesto, release, api_base=None, env_extra=None):
        comando = [
            sys.executable,
            "-I",
            str(SCRIPT),
            "--manifesto",
            str(manifesto),
            "--release",
            str(release),
            "--destino",
            str(self.destino),
        ]
        if api_base is not None:
            comando.extend(["--api-base", api_base])
        return subprocess.run(
            comando,
            capture_output=True,
            text=True,
            timeout=120,
            env=ambiente_limpo(env_extra),
        )

    def afirmar_recusado(self, resultado, trecho=None):
        self.assertEqual(resultado.returncode, 1, resultado.stderr)
        self.assertNotIn("Traceback", resultado.stderr, resultado.stderr)
        if trecho is not None:
            self.assertIn(trecho, resultado.stderr)


class ControleEPacoteValido(CasoComPasta):
    def test_pacote_valido_e_instalado(self):
        manifesto = self.escrever_json("acervo.json", manifesto_base())
        zip_caminho = self.escrever_zip([(CAMINHO, CONTEUDO)])
        resultado = self.rodar(manifesto, zip_caminho)
        self.assertEqual(resultado.returncode, 0, resultado.stderr)
        self.assertEqual((self.destino / CAMINHO).read_bytes(), CONTEUDO)


class DestinoComLinkNaoGravaFora(CasoComPasta):
    def setUp(self):
        super().setUp()
        self.fora = self.tmp / "fora-do-acervo"
        self.fora.mkdir()

    def _link(self, alvo, link):
        link.parent.mkdir(parents=True, exist_ok=True)
        try:
            os.symlink(alvo, link, target_is_directory=alvo.is_dir())
        except (OSError, NotImplementedError):
            self.skipTest("este sistema não cria links simbólicos")

    def test_pasta_do_destino_como_link_e_recusada(self):
        self._link(self.fora, self.destino / "ceus")
        manifesto = self.escrever_json("acervo.json", manifesto_base())
        zip_caminho = self.escrever_zip([(CAMINHO, CONTEUDO)])
        resultado = self.rodar(manifesto, zip_caminho)
        self.afirmar_recusado(resultado)
        self.assertEqual(list(self.fora.iterdir()), [], "nada pode ser gravado fora do destino")

    def test_arquivo_do_destino_como_link_nao_sobrescreve_o_alvo(self):
        vitima = self.tmp / "VITIMA.txt"
        vitima.write_text("conteúdo importante\n", encoding="utf-8")
        self._link(vitima, self.destino / CAMINHO)
        manifesto = self.escrever_json("acervo.json", manifesto_base())
        zip_caminho = self.escrever_zip([(CAMINHO, CONTEUDO)])
        resultado = self.rodar(manifesto, zip_caminho)
        self.afirmar_recusado(resultado, "link")
        self.assertEqual(vitima.read_text(encoding="utf-8"), "conteúdo importante\n")

    def test_destino_que_e_link_e_recusado(self):
        real = self.tmp / "real"
        real.mkdir()
        self._link(real, self.destino)
        manifesto = self.escrever_json("acervo.json", manifesto_base())
        zip_caminho = self.escrever_zip([(CAMINHO, CONTEUDO)])
        resultado = self.rodar(manifesto, zip_caminho)
        self.afirmar_recusado(resultado, "link")
        self.assertEqual(list(real.iterdir()), [])


class ZipEReleaseSemTraceback(CasoComPasta):
    def test_zip_criptografado_vira_mensagem_e_codigo_1(self):
        zip_caminho = self.escrever_zip([(CAMINHO, CONTEUDO)])
        dados = bytearray(zip_caminho.read_bytes())
        for assinatura, desloc in ((b"PK\x03\x04", 6), (b"PK\x01\x02", 8)):
            i = dados.find(assinatura)
            dados[i + desloc] |= 1
        zip_caminho.write_bytes(bytes(dados))
        manifesto = self.escrever_json("acervo.json", manifesto_base())
        self.afirmar_recusado(self.rodar(manifesto, zip_caminho), "criptografada")

    def test_metodo_de_compressao_nao_suportado_vira_mensagem(self):
        zip_caminho = self.escrever_zip([(CAMINHO, CONTEUDO)])
        dados = bytearray(zip_caminho.read_bytes())
        for assinatura, desloc in ((b"PK\x03\x04", 8), (b"PK\x01\x02", 10)):
            i = dados.find(assinatura)
            dados[i + desloc : i + desloc + 2] = (93).to_bytes(2, "little")
        zip_caminho.write_bytes(bytes(dados))
        manifesto = self.escrever_json("acervo.json", manifesto_base())
        self.afirmar_recusado(self.rodar(manifesto, zip_caminho), "compressão")

    def test_release_com_bytes_como_texto_e_recusado(self):
        manifesto = self.escrever_json("acervo.json", manifesto_base())
        zip_caminho = self.escrever_zip([(CAMINHO, CONTEUDO)])
        release = self.escrever_json(
            "release.json",
            {
                "versao": "acervo-v1",
                "arquivo": "acervo-v1.zip",
                "url": "https://exemplo.org/acervo-v1.zip",
                "sha256": "0" * 64,
                "bytes": "123",
            },
        )
        self.afirmar_recusado(self.rodar(manifesto, zip_caminho, release), "bytes")

    def test_release_com_sha256_fora_do_padrao_e_recusado(self):
        manifesto = self.escrever_json("acervo.json", manifesto_base())
        zip_caminho = self.escrever_zip([(CAMINHO, CONTEUDO)])
        release = self.escrever_json(
            "release.json",
            {
                "versao": "acervo-v1",
                "arquivo": "acervo-v1.zip",
                "url": "https://exemplo.org/acervo-v1.zip",
                "sha256": "A" * 64,
                "bytes": 10,
            },
        )
        self.afirmar_recusado(self.rodar(manifesto, zip_caminho, release), "sha256")

    def test_release_com_versao_diferente_do_manifesto_e_recusado(self):
        manifesto = self.escrever_json("acervo.json", manifesto_base())
        zip_caminho = self.escrever_zip([(CAMINHO, CONTEUDO)])
        release = self.escrever_json(
            "release.json",
            {
                "versao": "acervo-v2",
                "arquivo": "acervo-v2.zip",
                "url": "https://exemplo.org/acervo-v2.zip",
                "sha256": "0" * 64,
                "bytes": 10,
            },
        )
        self.afirmar_recusado(self.rodar(manifesto, zip_caminho, release), "versão")

    def test_manifesto_que_nao_e_objeto_vira_mensagem(self):
        manifesto = self.escrever_json("acervo.json", [1, 2, 3])
        zip_caminho = self.escrever_zip([(CAMINHO, CONTEUDO)])
        self.afirmar_recusado(self.rodar(manifesto, zip_caminho), "objeto")


class CaminhosDoManifestoComAsRegrasDoRust(CasoComPasta):
    def _recusa(self, caminho, trecho):
        manifesto = self.escrever_json("acervo.json", manifesto_base(caminho=caminho))
        zip_caminho = self.escrever_zip([(caminho, CONTEUDO)])
        self.afirmar_recusado(self.rodar(manifesto, zip_caminho), trecho)

    def test_nome_reservado_do_windows_e_recusado(self):
        self._recusa("ceus/CON.hdr", "reservado")
        self._recusa("ceus/nul .hdr", "ASCII")
        self._recusa("ceus/COM0.hdr", "reservado")

    def test_caractere_fora_do_ascii_seguro_e_recusado(self):
        self._recusa("ceus/a:b.hdr", "ASCII")
        self._recusa("ceus/café.hdr", "ASCII")

    def test_caminho_fora_das_pastas_do_acervo_e_recusado(self):
        self._recusa("outra/quarry.hdr", "pastas do acervo")

    def test_caminho_repetido_sem_diferenciar_caixa_e_recusado(self):
        documento = manifesto_base()
        segundo = json.loads(json.dumps(documento["itens"][0]))
        segundo["id"] = "polyhaven/quarry_02"
        segundo["arquivos"][0]["caminho"] = "ceus/QUARRY.hdr"
        documento["itens"].append(segundo)
        manifesto = self.escrever_json("acervo.json", documento)
        zip_caminho = self.escrever_zip([(CAMINHO, CONTEUDO), ("ceus/QUARRY.hdr", CONTEUDO)])
        self.afirmar_recusado(self.rodar(manifesto, zip_caminho), "repetido")


class DownloadAutenticadoApiGitHub(CasoComPasta):
    def _criar_tratador_armazenamento(self, zip_bytes):
        class TratadorArmazenamento(http.server.BaseHTTPRequestHandler):
            def do_GET(self_req):
                cabecalhos = {k.lower(): v for k, v in self_req.headers.items()}
                self_req.server.requisicoes.append((self_req.path, cabecalhos))
                self_req.send_response(200)
                self_req.send_header("Content-Type", "application/octet-stream")
                self_req.send_header("Content-Length", str(len(zip_bytes)))
                self_req.end_headers()
                self_req.wfile.write(zip_bytes)

            def log_message(self_req, formato, *args):
                pass

        return TratadorArmazenamento

    def _criar_tratador_api(
        self,
        url_armazenamento,
        codigo_redirecionamento=302,
        erro_api=None,
        ecoar_token_no_erro=False,
    ):
        class TratadorApi(http.server.BaseHTTPRequestHandler):
            def do_GET(self_req):
                cabecalhos = {k.lower(): v for k, v in self_req.headers.items()}
                self_req.server.requisicoes.append((self_req.path, cabecalhos))
                if erro_api is not None:
                    auth = cabecalhos.get("authorization", "")
                    razao = f"Falha {auth}" if ecoar_token_no_erro else "Erro simulado"
                    corpo = (f"detalhe com segredo {auth}" if ecoar_token_no_erro else "erro").encode("utf-8")
                    self_req.send_response(erro_api, razao)
                    self_req.send_header("Content-Type", "text/plain; charset=utf-8")
                    self_req.send_header("Content-Length", str(len(corpo)))
                    self_req.end_headers()
                    self_req.wfile.write(corpo)
                    return

                if self_req.path == "/repos/felipebosini-rgb/moveis-cad/releases/tags/acervo-v1":
                    corpo = json.dumps(
                        {
                            "tag_name": "acervo-v1",
                            "assets": [
                                {"id": 111, "name": "outro.txt"},
                                {"id": 98765, "name": "acervo-v1.zip"},
                            ],
                        }
                    ).encode("utf-8")
                    self_req.send_response(200)
                    self_req.send_header("Content-Type", "application/json")
                    self_req.send_header("Content-Length", str(len(corpo)))
                    self_req.end_headers()
                    self_req.wfile.write(corpo)
                    return

                if self_req.path == "/repos/felipebosini-rgb/moveis-cad/releases/assets/98765":
                    self_req.send_response(codigo_redirecionamento)
                    self_req.send_header("Location", url_armazenamento)
                    self_req.send_header("Content-Length", "0")
                    self_req.end_headers()
                    return

                self_req.send_response(404)
                self_req.end_headers()

            def log_message(self_req, formato, *args):
                pass

        return TratadorApi

    def test_download_autenticado_envia_token_na_api_e_remove_no_redirecionamento(self):
        token = "ghp_segredo_teste_api_privada_987654"
        manifesto = self.escrever_json("acervo.json", manifesto_base())
        zip_caminho = self.escrever_zip([(CAMINHO, CONTEUDO)])
        zip_bytes = zip_caminho.read_bytes()
        release = self.escrever_json("release.json", release_para_zip(zip_bytes))

        tratador_arm = self._criar_tratador_armazenamento(zip_bytes)
        with servidor_http_local(tratador_arm) as srv_arm:
            url_arm = f"http://127.0.0.1:{srv_arm.server_port}/storage/acervo-v1.zip"
            tratador_api = self._criar_tratador_api(url_arm, codigo_redirecionamento=302)
            with servidor_http_local(tratador_api) as srv_api:
                api_base = f"http://127.0.0.1:{srv_api.server_port}"
                resultado = self.rodar_download(
                    manifesto, release, api_base=api_base, env_extra={"GH_TOKEN": token}
                )

                self.assertEqual(resultado.returncode, 0, resultado.stderr)
                self.assertEqual((self.destino / CAMINHO).read_bytes(), CONTEUDO)
                self.assertNotIn(token, resultado.stdout)
                self.assertNotIn(token, resultado.stderr)

                # API recebeu 2 chamadas autenticadas com Bearer <token> e cabeçalhos esperados
                self.assertEqual(len(srv_api.requisicoes), 2)
                caminho_tag, cab_tag = srv_api.requisicoes[0]
                self.assertEqual(caminho_tag, "/repos/felipebosini-rgb/moveis-cad/releases/tags/acervo-v1")
                self.assertEqual(cab_tag.get("authorization"), f"Bearer {token}")
                self.assertEqual(cab_tag.get("accept"), "application/vnd.github+json")
                self.assertEqual(cab_tag.get("x-github-api-version"), "2022-11-28")
                self.assertTrue(cab_tag.get("user-agent"))

                caminho_asset, cab_asset = srv_api.requisicoes[1]
                self.assertEqual(caminho_asset, "/repos/felipebosini-rgb/moveis-cad/releases/assets/98765")
                self.assertEqual(cab_asset.get("authorization"), f"Bearer {token}")
                self.assertEqual(cab_asset.get("accept"), "application/octet-stream")

                # Servidor de armazenamento (outro host/porta) NÃO recebeu Authorization nem Cookie
                self.assertEqual(len(srv_arm.requisicoes), 1)
                caminho_arm, cab_arm = srv_arm.requisicoes[0]
                self.assertEqual(caminho_arm, "/storage/acervo-v1.zip")
                self.assertNotIn("authorization", cab_arm)
                self.assertNotIn("cookie", cab_arm)

    def test_redirecionamentos_301_303_307_308_removem_authorization(self):
        token = "ghp_segredo_redirecionamento_todos_codigos"
        manifesto = self.escrever_json("acervo.json", manifesto_base())
        zip_caminho = self.escrever_zip([(CAMINHO, CONTEUDO)])
        zip_bytes = zip_caminho.read_bytes()
        release = self.escrever_json("release.json", release_para_zip(zip_bytes))

        for codigo in (301, 303, 307, 308):
            with self.subTest(codigo=codigo):
                tratador_arm = self._criar_tratador_armazenamento(zip_bytes)
                with servidor_http_local(tratador_arm) as srv_arm:
                    url_arm = f"http://127.0.0.1:{srv_arm.server_port}/storage/acervo-v1.zip"
                    tratador_api = self._criar_tratador_api(url_arm, codigo_redirecionamento=codigo)
                    with servidor_http_local(tratador_api) as srv_api:
                        api_base = f"http://127.0.0.1:{srv_api.server_port}"
                        resultado = self.rodar_download(
                            manifesto, release, api_base=api_base, env_extra={"GH_TOKEN": token}
                        )
                        self.assertEqual(resultado.returncode, 0, resultado.stderr)
                        self.assertEqual(len(srv_arm.requisicoes), 1)
                        self.assertNotIn("authorization", srv_arm.requisicoes[0][1])

    def test_prioridade_gh_token_e_fallback_github_token(self):
        manifesto = self.escrever_json("acervo.json", manifesto_base())
        zip_caminho = self.escrever_zip([(CAMINHO, CONTEUDO)])
        zip_bytes = zip_caminho.read_bytes()
        release = self.escrever_json("release.json", release_para_zip(zip_bytes))

        cenarios = [
            ("prioridade_gh_token", {"GH_TOKEN": "tok_gh_1", "GITHUB_TOKEN": "tok_github_2"}, "tok_gh_1"),
            ("fallback_gh_vazio", {"GH_TOKEN": "   ", "GITHUB_TOKEN": "tok_github_2"}, "tok_github_2"),
            ("apenas_github_token", {"GITHUB_TOKEN": "tok_github_3"}, "tok_github_3"),
        ]
        for nome, env_extra, esperado in cenarios:
            with self.subTest(cenario=nome):
                tratador_arm = self._criar_tratador_armazenamento(zip_bytes)
                with servidor_http_local(tratador_arm) as srv_arm:
                    url_arm = f"http://127.0.0.1:{srv_arm.server_port}/storage/acervo-v1.zip"
                    tratador_api = self._criar_tratador_api(url_arm)
                    with servidor_http_local(tratador_api) as srv_api:
                        api_base = f"http://127.0.0.1:{srv_api.server_port}"
                        resultado = self.rodar_download(
                            manifesto, release, api_base=api_base, env_extra=env_extra
                        )
                        self.assertEqual(resultado.returncode, 0, resultado.stderr)
                        self.assertEqual(
                            srv_api.requisicoes[0][1].get("authorization"), f"Bearer {esperado}"
                        )
                        self.assertNotIn("authorization", srv_arm.requisicoes[0][1])

    def test_sem_token_falha_com_orientacao_para_gh_e_zip(self):
        manifesto = self.escrever_json("acervo.json", manifesto_base())
        zip_bytes = self.escrever_zip([(CAMINHO, CONTEUDO)]).read_bytes()
        release = self.escrever_json("release.json", release_para_zip(zip_bytes))

        for env_extra in ({}, {"GH_TOKEN": "   ", "GITHUB_TOKEN": ""}):
            with self.subTest(env=env_extra):
                resultado = self.rodar_download(manifesto, release, env_extra=env_extra)
                self.afirmar_recusado(resultado, "gh release download")
                self.assertIn("--zip", resultado.stderr)
                self.assertIn("GH_TOKEN", resultado.stderr)
                self.assertIn("GITHUB_TOKEN", resultado.stderr)

    def test_erros_http_e_rede_nunca_vazam_o_token(self):
        token = "ghp_SEGREDO_CRITICO_NAO_PODE_VAZAR_777"
        manifesto = self.escrever_json("acervo.json", manifesto_base())
        zip_bytes = self.escrever_zip([(CAMINHO, CONTEUDO)]).read_bytes()
        release = self.escrever_json("release.json", release_para_zip(zip_bytes))

        for codigo in (401, 404, 500):
            with self.subTest(codigo_http=codigo):
                tratador_api = self._criar_tratador_api(
                    "http://127.0.0.1:1/unused",
                    erro_api=codigo,
                    ecoar_token_no_erro=True,
                )
                with servidor_http_local(tratador_api) as srv_api:
                    api_base = f"http://127.0.0.1:{srv_api.server_port}"
                    resultado = self.rodar_download(
                        manifesto, release, api_base=api_base, env_extra={"GH_TOKEN": token}
                    )
                    self.afirmar_recusado(resultado, str(codigo))
                    self.assertNotIn(token, resultado.stdout)
                    self.assertNotIn(token, resultado.stderr)

        # Erro de rede (porta fechada local, sem acesso externo)
        porta = porta_fechada_local()
        resultado_rede = self.rodar_download(
            manifesto,
            release,
            api_base=f"http://127.0.0.1:{porta}",
            env_extra={"GH_TOKEN": token},
        )
        self.afirmar_recusado(resultado_rede, "rede")
        self.assertNotIn(token, resultado_rede.stdout)
        self.assertNotIn(token, resultado_rede.stderr)

    def test_download_mantem_conferencias_de_sha256_tamanho_e_manifesto(self):
        token = "ghp_token_conferencias_456"
        manifesto = self.escrever_json("acervo.json", manifesto_base())
        zip_valido = self.escrever_zip([(CAMINHO, CONTEUDO)]).read_bytes()
        zip_extra = self.escrever_zip([(CAMINHO, CONTEUDO), ("ceus/intruso.hdr", b"x")], "extra.zip").read_bytes()

        cenarios = [
            (
                "sha256_invalido",
                release_para_zip(zip_valido),
                bytes([zip_valido[0] ^ 0xFF]) + zip_valido[1:],
                "sha256",
            ),
            (
                "tamanho_maior",
                release_para_zip(zip_valido),
                zip_valido + b"0123456789",
                "passou de",
            ),
            (
                "tamanho_menor",
                release_para_zip(zip_valido),
                zip_valido[:-4],
                "bytes",
            ),
            (
                "entrada_fora_do_manifesto",
                release_para_zip(zip_extra),
                zip_extra,
                "fora do manifesto",
            ),
        ]

        for nome, doc_release, bytes_servidos, trecho_erro in cenarios:
            with self.subTest(cenario=nome):
                release = self.escrever_json(f"release-{nome}.json", doc_release)
                tratador_arm = self._criar_tratador_armazenamento(bytes_servidos)
                with servidor_http_local(tratador_arm) as srv_arm:
                    url_arm = f"http://127.0.0.1:{srv_arm.server_port}/storage/acervo-v1.zip"
                    tratador_api = self._criar_tratador_api(url_arm)
                    with servidor_http_local(tratador_api) as srv_api:
                        api_base = f"http://127.0.0.1:{srv_api.server_port}"
                        resultado = self.rodar_download(
                            manifesto, release, api_base=api_base, env_extra={"GH_TOKEN": token}
                        )
                        self.afirmar_recusado(resultado, trecho_erro)
                        self.assertNotIn(token, resultado.stderr)
                        self.assertFalse(self.destino.exists(), "nada deve ser instalado se falhar")

    def test_api_base_http_nao_local_e_recusada(self):
        token = "ghp_token_nao_vazar_http_externo"
        manifesto = self.escrever_json("acervo.json", manifesto_base())
        zip_bytes = self.escrever_zip([(CAMINHO, CONTEUDO)]).read_bytes()
        release = self.escrever_json("release.json", release_para_zip(zip_bytes))
        resultado = self.rodar_download(
            manifesto,
            release,
            api_base="http://api.github.com",
            env_extra={"GH_TOKEN": token},
        )
        self.afirmar_recusado(resultado, "https://")
        self.assertNotIn(token, resultado.stderr)

    def test_tratador_redirecionamento_remove_cookie_e_recusa_downgrade_https(self):
        modulo = carregar_modulo_script()
        tratador = modulo.TratadorRedirecionamentoSeguro()

        req = urllib.request.Request(
            "https://api.github.com/repos/a/b/releases/assets/1",
            headers={
                "Authorization": "Bearer segredo",
                "Cookie": "sessao=xyz",
                "Accept": "application/octet-stream",
            },
        )
        novo_req = tratador.redirect_request(
            req,
            None,
            302,
            "Found",
            {},
            "https://objects.githubusercontent.com/arquivo.zip",
        )
        chaves = {k.lower() for k in novo_req.headers} | {k.lower() for k in novo_req.unredirected_hdrs}
        self.assertNotIn("authorization", chaves)
        self.assertNotIn("cookie", chaves)

        with self.assertRaises(modulo.ErroPacote):
            tratador.redirect_request(
                req,
                None,
                302,
                "Found",
                {},
                "http://objects.githubusercontent.com/arquivo.zip",
            )


if __name__ == "__main__":
    unittest.main()


MINIATURA_OBJETO = b"\xFF\xD8\xFFminiatura de teste"
GLB_OBJETO = b"glTF" + b"\x00" * 60


def manifesto_de_objetos(glb=GLB_OBJETO, com_miniatura=True, categoria="objeto"):
    arquivos = [
        {
            "caminho": "objetos/vaso_01.glb",
            "papel": "objeto",
            "sha256": hashlib.sha256(glb).hexdigest(),
            "bytes": len(glb),
        }
    ]
    if com_miniatura:
        arquivos.append(
            {
                "caminho": "objetos/vaso_01-miniatura.jpg",
                "papel": "miniatura",
                "sha256": hashlib.sha256(MINIATURA_OBJETO).hexdigest(),
                "bytes": len(MINIATURA_OBJETO),
            }
        )
    return {
        "formato": 1,
        "versao": "acervo-objetos-v1",
        "itens": [
            {
                "id": "polyhaven/vaso_01",
                "revisao": 1,
                "nome": "Vaso",
                "categoria": categoria,
                "fonte": "Poly Haven",
                "url": "https://polyhaven.com/a/vaso_01",
                "autor": "Autor de teste",
                "licenca": "CC0-1.0",
                "obtido_em": "2026-12-20",
                "arquivos": arquivos,
                "alterado": "sem alteração",
                "subcategoria": "decoracao",
                "apoio": "bancada",
                "medida_mm": [100.0, 100.0, 200.0],
            }
        ],
    }


class PacoteDeObjetos(CasoComPasta):
    def setUp(self):
        super().setUp()
        self.destino_objetos = self.tmp / "acervo-objetos"

    def rodar_objetos(self, manifesto, zip_caminho, pacote="objetos"):
        release = self.tmp / "nao-existe.json"
        return subprocess.run(
            [
                sys.executable,
                "-I",
                str(SCRIPT),
                "--pacote",
                pacote,
                "--zip",
                str(zip_caminho),
                "--manifesto",
                str(manifesto),
                "--release",
                str(release),
                "--destino",
                str(self.destino_objetos),
            ],
            capture_output=True,
            text=True,
            timeout=120,
        )

    def test_mensagem_sem_token_do_pacote_de_objetos_ensina_o_comando_com_pacote(self):
        # Quem copia o comando da mensagem tem de instalar o pacote de objetos, não o principal.
        modulo = carregar_modulo_script()
        release = {
            "url": "https://github.com/felipebosini-rgb/moveis-cad/releases/download/acervo-objetos-v1/acervo-objetos-v1.zip",
            "versao": "acervo-objetos-v1",
            "arquivo": "acervo-objetos-v1.zip",
        }
        mensagem = modulo.mensagem_sem_token(release, "objetos")
        self.assertIn("baixar_pacote.py --pacote objetos --zip", mensagem)
        principal = modulo.mensagem_sem_token(
            {"url": URL_RELEASE_PADRAO, "versao": "acervo-v1", "arquivo": "acervo-v1.zip"}
        )
        self.assertIn("baixar_pacote.py --zip", principal)
        self.assertNotIn("--pacote", principal)

    def test_pacote_de_objetos_valido_e_instalado_na_pasta_dele(self):
        manifesto = self.escrever_json("acervo.json", manifesto_de_objetos())
        zip_caminho = self.escrever_zip(
            [("objetos/vaso_01.glb", GLB_OBJETO), ("objetos/vaso_01-miniatura.jpg", MINIATURA_OBJETO)]
        )
        resultado = self.rodar_objetos(manifesto, zip_caminho)
        self.assertEqual(resultado.returncode, 0, resultado.stderr)
        self.assertEqual((self.destino_objetos / "objetos/vaso_01.glb").read_bytes(), GLB_OBJETO)
        self.assertFalse((self.tmp / "acervo").exists())

    def test_objeto_sem_miniatura_no_pacote_de_objetos_e_recusado(self):
        manifesto = self.escrever_json("acervo.json", manifesto_de_objetos(com_miniatura=False))
        zip_caminho = self.escrever_zip([("objetos/vaso_01.glb", GLB_OBJETO)])
        self.afirmar_recusado(self.rodar_objetos(manifesto, zip_caminho), "miniatura")

    def test_glb_de_mais_de_3_mib_no_pacote_de_objetos_e_recusado(self):
        glb = b"glTF" + b"\x00" * (3 * 1024 * 1024)
        manifesto = self.escrever_json("acervo.json", manifesto_de_objetos(glb=glb))
        zip_caminho = self.escrever_zip(
            [("objetos/vaso_01.glb", glb), ("objetos/vaso_01-miniatura.jpg", MINIATURA_OBJETO)]
        )
        self.afirmar_recusado(self.rodar_objetos(manifesto, zip_caminho), "3 MiB")

    def test_categoria_que_nao_e_objeto_no_pacote_de_objetos_e_recusada(self):
        manifesto = self.escrever_json("acervo.json", manifesto_de_objetos(categoria="madeira"))
        zip_caminho = self.escrever_zip(
            [("objetos/vaso_01.glb", GLB_OBJETO), ("objetos/vaso_01-miniatura.jpg", MINIATURA_OBJETO)]
        )
        self.afirmar_recusado(self.rodar_objetos(manifesto, zip_caminho), "só traz objetos")

    def test_manifesto_de_objetos_no_pacote_principal_e_recusado(self):
        manifesto = self.escrever_json("acervo.json", manifesto_de_objetos())
        zip_caminho = self.escrever_zip(
            [("objetos/vaso_01.glb", GLB_OBJETO), ("objetos/vaso_01-miniatura.jpg", MINIATURA_OBJETO)]
        )
        resultado = self.rodar_objetos(manifesto, zip_caminho, pacote="principal")
        self.afirmar_recusado(resultado, "pacote de objetos")

    def test_pacote_principal_continua_sem_exigir_miniatura(self):
        manifesto = self.escrever_json("acervo.json", manifesto_base(caminho="objetos/vaso_01.glb"))
        zip_caminho = self.escrever_zip([("objetos/vaso_01.glb", CONTEUDO)])
        resultado = subprocess.run(
            [
                sys.executable,
                "-I",
                str(SCRIPT),
                "--zip",
                str(zip_caminho),
                "--manifesto",
                str(manifesto),
                "--release",
                str(self.tmp / "nao-existe.json"),
                "--destino",
                str(self.destino),
            ],
            capture_output=True,
            text=True,
            timeout=120,
        )
        self.assertEqual(resultado.returncode, 0, resultado.stderr)


class PacoteExtra(unittest.TestCase):
    """O pacote extra (acervo-extra/): só CC-BY 4.0, com o crédito completo que a licença exige."""

    def manifesto_extra(self, **trocas):
        manifesto = manifesto_de_objetos()
        manifesto["versao"] = "acervo-extra-v1"
        item = manifesto["itens"][0]
        item.update(
            {
                "licenca": "CC-BY-4.0",
                "autor": "Maria de Teste",
                "fonte": "Wikimedia Commons",
                "titulo_original": "Vaso original",
                "url": "https://commons.wikimedia.org/wiki/File:Vaso.glb",
                "alterado": "redimensionado",
            }
        )
        item.update(trocas)
        return manifesto

    def test_extra_valido_e_tem_pacote_e_pasta_proprios(self):
        modulo = carregar_modulo_script()
        registro = modulo.registro_do_manifesto(self.manifesto_extra(), "extra")
        self.assertIn("objetos/vaso_01.glb", registro)
        self.assertEqual(modulo.PACOTES["extra"]["pasta"].name, "acervo-extra")

    def test_manifesto_de_outro_pacote_nao_entra_no_extra(self):
        modulo = carregar_modulo_script()
        with self.assertRaises(modulo.ErroPacote):
            modulo.registro_do_manifesto(self.manifesto_extra(), "objetos")
        with self.assertRaises(modulo.ErroPacote):
            modulo.registro_do_manifesto(manifesto_de_objetos(), "extra")

    def test_cc_by_sem_credito_completo_e_recusada(self):
        modulo = carregar_modulo_script()
        for trocas in (
            {"autor": "Vários autores"},
            {"autor": "Wikimedia Commons"},
            {"autor": "-"},
            {"titulo_original": ""},
            {"url": "http://commons.wikimedia.org/x"},
            {"alterado": "-"},
            {"licenca": "CC0-1.0"},
        ):
            with self.subTest(trocas=trocas):
                with self.assertRaises(modulo.ErroPacote):
                    modulo.registro_do_manifesto(self.manifesto_extra(**trocas), "extra")

    def test_url_com_arroba_no_servidor_ou_caractere_bidi_e_recusada_como_no_rust(self):
        modulo = carregar_modulo_script()
        for url in (
            "https://commons.wikimedia.org@evil.example/x.glb",
            "https://usuario@commons.wikimedia.org/x.glb",
            "https://commons.wikimedia.org/\u202eblb.glb",
            "https://commons.wikimedia.org/x\u2066y.glb",
            "https://commons.wikimedia.org/x\u200by.glb",
        ):
            with self.subTest(url=url):
                with self.assertRaises(modulo.ErroPacote):
                    modulo.registro_do_manifesto(self.manifesto_extra(url=url), "extra")

    def test_arroba_no_caminho_da_url_nao_e_recusada(self):
        modulo = carregar_modulo_script()
        registro = modulo.registro_do_manifesto(
            self.manifesto_extra(url="https://commons.wikimedia.org/wiki/File:Vaso@2x.glb"), "extra"
        )
        self.assertIn("objetos/vaso_01.glb", registro)

    def test_titulo_com_caractere_de_direcao_ou_controle_e_recusado_como_no_rust(self):
        modulo = carregar_modulo_script()
        for titulo in ("Vaso\u202eoriginal", "Vaso\u200boriginal", "Vaso\u0007original"):
            with self.subTest(titulo=titulo):
                with self.assertRaises(modulo.ErroPacote):
                    modulo.registro_do_manifesto(
                        self.manifesto_extra(titulo_original=titulo), "extra"
                    )

    def test_aviso_do_licenciador_que_nao_e_texto_limpo_e_recusado(self):
        modulo = carregar_modulo_script()
        for aviso in (42, ["Copyright"], "Copyright\u202e", "Copyright\u0007"):
            with self.subTest(aviso=aviso):
                with self.assertRaises(modulo.ErroPacote):
                    modulo.registro_do_manifesto(
                        self.manifesto_extra(aviso_do_licenciador=aviso), "extra"
                    )

    def test_aviso_do_licenciador_de_texto_limpo_e_aceito(self):
        modulo = carregar_modulo_script()
        registro = modulo.registro_do_manifesto(
            self.manifesto_extra(aviso_do_licenciador="Copyright Maria de Teste"), "extra"
        )
        self.assertIn("objetos/vaso_01.glb", registro)


class PacoteExtraNaLinhaDeComando(CasoComPasta):
    """O pacote extra pela linha de comando: instala na pasta dele, recusa o manifesto de objetos sem
    traceback e a mensagem sem token ensina `--pacote extra`."""

    def setUp(self):
        super().setUp()
        self.destino_extra = self.tmp / "acervo-extra"

    def rodar_extra(self, manifesto, zip_caminho, pacote="extra"):
        return subprocess.run(
            [
                sys.executable,
                "-I",
                str(SCRIPT),
                "--pacote",
                pacote,
                "--zip",
                str(zip_caminho),
                "--manifesto",
                str(manifesto),
                "--release",
                str(self.tmp / "nao-existe.json"),
                "--destino",
                str(self.destino_extra),
            ],
            capture_output=True,
            text=True,
            timeout=120,
        )

    def manifesto_extra_valido(self):
        manifesto = manifesto_de_objetos()
        manifesto["versao"] = "acervo-extra-v1"
        item = manifesto["itens"][0]
        item.update(
            {
                "licenca": "CC-BY-4.0",
                "autor": "Maria de Teste",
                "fonte": "Wikimedia Commons",
                "titulo_original": "Vaso original",
                "url": "https://commons.wikimedia.org/wiki/File:Vaso.glb",
                "alterado": "redimensionado",
            }
        )
        return self.escrever_json("acervo.json", manifesto)

    def zip_extra(self):
        return self.escrever_zip(
            [("objetos/vaso_01.glb", GLB_OBJETO), ("objetos/vaso_01-miniatura.jpg", MINIATURA_OBJETO)]
        )

    def test_pacote_extra_valido_e_instalado_na_pasta_dele(self):
        resultado = self.rodar_extra(self.manifesto_extra_valido(), self.zip_extra())
        self.assertEqual(resultado.returncode, 0, resultado.stderr)
        self.assertEqual((self.destino_extra / "objetos/vaso_01.glb").read_bytes(), GLB_OBJETO)
        self.assertFalse((self.tmp / "acervo-objetos").exists())

    def test_manifesto_de_objetos_no_pacote_extra_e_recusado_sem_traceback(self):
        manifesto = self.escrever_json("acervo.json", manifesto_de_objetos())
        self.afirmar_recusado(self.rodar_extra(manifesto, self.zip_extra()), "pacote de objetos")

    def test_mensagem_sem_token_do_pacote_extra_ensina_o_comando_com_pacote(self):
        modulo = carregar_modulo_script()
        release = {
            "url": "https://github.com/felipebosini-rgb/moveis-cad/releases/download/acervo-extra-v1/acervo-extra-v1.zip",
            "versao": "acervo-extra-v1",
            "arquivo": "acervo-extra-v1.zip",
        }
        self.assertIn("baixar_pacote.py --pacote extra --zip", modulo.mensagem_sem_token(release, "extra"))
