#!/usr/bin/env python3
"""Confere com o ezdxf um DXF de prancha gravado pelo cad2d (etapa 6D) e imprime os fatos em JSON.

Uso: python3 conferir_dxf_prancha.py <arquivo.dxf> [camada_das_paredes]

Para cada layout: abre com `ezdxf.readfile`, roda `doc.audit()` (o critério é zero erros do auditor),
lê as janelas (VIEWPORT: centro, tamanho, altura da vista, escala, trava, camadas congeladas) e os
atributos dos INSERT do papel. Para cada janela, mede em mm de papel, **pela transformação da janela**
(`papel = centro + escala * (R(giro) * (P - alvo) - centro_da_vista)`, a regra medida no AutoCAD), o
maior segmento horizontal de polilinha da camada das paredes que cabe inteiro na região da janela: é a
parede de 5000 mm, que deve medir 100 mm a 1:50 e 200 mm a 1:25.

O ezdxf (MIT) é só ferramenta de teste: não faz parte do programa.
"""
import json
import math
import sys

import ezdxf

VSF_TRAVADA = 16384


def regiao_da_janela(vp):
    """A caixa (x0, y0, x1, y1) do modelo que a janela mostra, sem giro (o teste não gira)."""
    escala = vp.dxf.height / vp.dxf.view_height
    cx, cy = vp.dxf.view_center_point.x, vp.dxf.view_center_point.y
    tx, ty = vp.dxf.view_target_point.x, vp.dxf.view_target_point.y
    meia_l = vp.dxf.width / 2 / escala
    meia_a = vp.dxf.height / 2 / escala
    return (tx + cx - meia_l, ty + cy - meia_a, tx + cx + meia_l, ty + cy + meia_a), escala


def para_o_papel(vp, ponto):
    escala = vp.dxf.height / vp.dxf.view_height
    giro = math.radians(vp.dxf.view_twist_angle)
    px, py = ponto[0] - vp.dxf.view_target_point.x, ponto[1] - vp.dxf.view_target_point.y
    rx = math.cos(giro) * px - math.sin(giro) * py
    ry = math.sin(giro) * px + math.cos(giro) * py
    return (
        vp.dxf.center.x + escala * (rx - vp.dxf.view_center_point.x),
        vp.dxf.center.y + escala * (ry - vp.dxf.view_center_point.y),
    )


def segmentos(doc, camada):
    """Os segmentos (a, b) das LINE e dos lados das LWPOLYLINE da camada, no espaço do modelo."""
    for e in doc.modelspace().query("LINE"):
        if e.dxf.layer == camada:
            yield (e.dxf.start.x, e.dxf.start.y), (e.dxf.end.x, e.dxf.end.y)
    for e in doc.modelspace().query("LWPOLYLINE"):
        if e.dxf.layer != camada:
            continue
        pts = [(p[0], p[1]) for p in e.get_points()]
        n = len(pts)
        for i in range(n if e.closed else n - 1):
            yield pts[i], pts[(i + 1) % n]


def segmento_da_parede(doc, vp, camada):
    """O maior comprimento, em mm de papel, de um segmento horizontal da camada com mais de 4000 mm no
    modelo e inteiro na região da janela, medido pela transformação da janela."""
    (x0, y0, x1, y1), _ = regiao_da_janela(vp)
    melhor = 0.0
    medido = None
    for a, b in segmentos(doc, camada):
        dentro = all(x0 <= x <= x1 and y0 <= y <= y1 for x, y in (a, b))
        if dentro and abs(a[1] - b[1]) < 1e-6 and abs(a[0] - b[0]) > 4000:
            pa, pb = para_o_papel(vp, a), para_o_papel(vp, b)
            comp = math.hypot(pb[0] - pa[0], pb[1] - pa[1])
            if comp > melhor:
                melhor = comp
                medido = {"modelo_mm": abs(a[0] - b[0]), "papel_mm": comp}
    return medido


def main():
    if len(sys.argv) < 2:
        print(__doc__)
        return 2
    caminho = sys.argv[1]
    camada = sys.argv[2] if len(sys.argv) > 2 else "AX-PAREDE"
    doc = ezdxf.readfile(caminho)
    auditor = doc.audit()
    saida = {
        "versao": doc.dxfversion,
        "erros_do_audit": [f"{e.code} {e.message}" for e in auditor.errors],
        "ltscale": doc.header.get("$LTSCALE"),
        "psltscale": doc.header.get("$PSLTSCALE"),
        "estilos_de_cota": [s.dxf.name for s in doc.dimstyles],
        "blocos": [b.name for b in doc.blocks if not b.name.startswith("*")],
        "layouts": [],
    }
    for nome in doc.layouts.names():
        if nome == "Model":
            continue
        layout = doc.layout(nome)
        d = layout.dxf
        item = {
            "nome": nome,
            "papel": [d.paper_width, d.paper_height],
            "unidades": d.plot_paper_units,
            "janelas": [],
            "atributos": [],
        }
        for vp in layout.query("VIEWPORT"):
            veja, escala = regiao_da_janela(vp)
            janela = {
                "id": vp.dxf.id,
                "camada": vp.dxf.layer,
                "centro": [vp.dxf.center.x, vp.dxf.center.y],
                "largura": vp.dxf.width,
                "altura": vp.dxf.height,
                "altura_da_vista": vp.dxf.view_height,
                "denominador": round(vp.dxf.view_height / vp.dxf.height) if vp.dxf.height else None,
                "razao": vp.dxf.view_height / vp.dxf.height if vp.dxf.height else None,
                "travada": bool(vp.dxf.flags & VSF_TRAVADA),
                "ligada": vp.dxf.status != 0,
                "congeladas": list(vp.frozen_layers) if vp.dxf.id != 1 else [],
            }
            if vp.dxf.id != 1 and vp.dxf.status != 0:
                janela["parede"] = segmento_da_parede(doc, vp, camada)
            item["janelas"].append(janela)
        for ins in layout.query("INSERT"):
            item["atributos"].append(
                {
                    "bloco": ins.dxf.name,
                    "valores": {a.dxf.tag: a.dxf.text for a in ins.attribs},
                }
            )
        saida["layouts"].append(item)
    print(json.dumps(saida, ensure_ascii=False))
    return 1 if auditor.has_errors else 0


if __name__ == "__main__":
    sys.exit(main())
