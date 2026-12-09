"""Testes do baixar_pacote.py: só biblioteca padrão.

Rodar a partir da raiz do repositório:
  python3 -I -m unittest discover -s scripts/acervo -p "test_*.py"

Cada teste monta uma pasta temporária com um manifesto, um ZIP e um destino, roda o script como
programa (como quem o executa) e confere o código de saída, a mensagem e o que foi gravado.
"""

import hashlib
import json
import os
import subprocess
import sys
import tempfile
import unittest
import zipfile
from pathlib import Path

SCRIPT = Path(__file__).with_name("baixar_pacote.py")
CAMINHO = "ceus/quarry.hdr"
CONTEUDO = b"#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n"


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


if __name__ == "__main__":
    unittest.main()
