#!/usr/bin/env python3
"""Audita com o ezdxf os DXF gravados pelo cad2d.

Uso: python3 auditar_ezdxf.py <pasta com os .dxf> [--detalhes]

Para cada arquivo: abre com `ezdxf.readfile` (a leitura não pode falhar) e roda
`doc.audit()`. O critério de aprovação é **zero erros** do auditor (`auditor.has_errors`).
Os avisos (`auditor.has_fixes` e `auditor.has_warnings`), que o ezdxf corrige sozinho ou só
anota, são contados e mostrados, mas não reprovam. Também confere que o arquivo gravado é
R2000 (`AC1015`). Sai com código 1 se algum arquivo reprovar.

O ezdxf (MIT, versão 1.4.5 fixada no CI) é só ferramenta de teste: não faz parte do programa.
"""
import sys
from pathlib import Path

import ezdxf


def auditar(caminho: Path, detalhes: bool) -> bool:
    try:
        doc = ezdxf.readfile(str(caminho))
    except Exception as e:  # noqa: BLE001 - qualquer falha de leitura reprova
        print(f"REPROVADO {caminho.name}: não abriu: {e}")
        return False
    versao = doc.dxfversion
    auditor = doc.audit()
    erros = list(auditor.errors)
    avisos = list(auditor.fixes)
    ok = not auditor.has_errors and versao == "AC1015"
    estado = "ok       " if ok else "REPROVADO"
    print(
        f"{estado} {caminho.name}: versão {versao}, "
        f"{len(erros)} erro(s), {len(avisos)} correção(ões)"
    )
    if detalhes or not ok:
        for e in erros:
            print(f"    erro: {e.code} {e.message}")
        if detalhes:
            for a in avisos:
                print(f"    correção: {a.code} {a.message}")
    return ok


def main() -> int:
    argumentos = [a for a in sys.argv[1:] if not a.startswith("--")]
    detalhes = "--detalhes" in sys.argv
    if len(argumentos) != 1:
        print(__doc__)
        return 2
    arquivos = sorted(Path(argumentos[0]).glob("*.dxf"))
    if not arquivos:
        print("nenhum .dxf na pasta")
        return 2
    reprovados = [a.name for a in arquivos if not auditar(a, detalhes)]
    print(f"{len(arquivos)} arquivo(s), {len(reprovados)} reprovado(s)")
    return 1 if reprovados else 0


if __name__ == "__main__":
    sys.exit(main())
