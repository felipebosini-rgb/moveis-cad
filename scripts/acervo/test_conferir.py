"""Testes da conferência independente da curadoria (scripts/acervo/curadoria/conferir.py): a CC-BY 4.0
só entra no pacote extra (acervo-extra-), que traz o crédito; a CC0 vale em qualquer pacote."""

import json
import subprocess
import sys
import tempfile
import unittest
import zipfile
from pathlib import Path

CONFERIR = Path(__file__).resolve().parent / "curadoria" / "conferir.py"


def conferir_pacote_com_um_item(versao, licenca):
    """Roda a conferência com um item sem arquivos (só a licença está em jogo) e devolve a saída."""
    with tempfile.TemporaryDirectory() as pasta:
        pasta = Path(pasta)
        manifesto = pasta / "manifesto.json"
        manifesto.write_text(
            json.dumps(
                {
                    "formato": 1,
                    "versao": versao,
                    "itens": [
                        {
                            "id": "obra/teste",
                            "nome": "Obra de teste",
                            "categoria": "objeto",
                            "fonte": "Wikimedia Commons",
                            "licenca": licenca,
                            "arquivos": [],
                        }
                    ],
                }
            ),
            encoding="utf-8",
        )
        zip_vazio = pasta / "pacote.zip"
        with zipfile.ZipFile(zip_vazio, "w"):
            pass
        resultado = subprocess.run(
            [sys.executable, "-I", str(CONFERIR), str(manifesto), str(zip_vazio)],
            capture_output=True,
            text=True,
            encoding="utf-8",
        )
    return resultado.stdout


class LicencaNaConferencia(unittest.TestCase):
    def test_cc_by_so_passa_no_pacote_extra(self):
        saida = conferir_pacote_com_um_item("acervo-extra-v1", "CC-BY-4.0")
        self.assertIn("ERROS 0", saida)
        for versao in ("acervo-objetos-v1", "acervo-v1"):
            with self.subTest(versao=versao):
                saida = conferir_pacote_com_um_item(versao, "CC-BY-4.0")
                self.assertIn("ERROS 1", saida)
                self.assertIn("licença CC-BY-4.0", saida)

    def test_cc0_passa_em_qualquer_pacote_e_outra_licenca_continua_recusada(self):
        for versao in ("acervo-objetos-v1", "acervo-extra-v1"):
            with self.subTest(versao=versao):
                self.assertIn("ERROS 0", conferir_pacote_com_um_item(versao, "CC0-1.0"))
        self.assertIn("ERROS 1", conferir_pacote_com_um_item("acervo-extra-v1", "Apache-2.0"))


if __name__ == "__main__":
    unittest.main()
