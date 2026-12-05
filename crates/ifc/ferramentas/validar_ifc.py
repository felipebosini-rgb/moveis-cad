#!/usr/bin/env python3
"""Confere um arquivo IFC gerado pelo `ifc` com o IfcOpenShell, um leitor independente.

Não faz parte do build nem do CI: é a verificação externa do arquivo. Precisa de
`pip install ifcopenshell pytest` (o pytest é usado pelo validador de regras do IfcOpenShell).

    python3 ferramentas/validar_ifc.py modelo.ifc [esperado.json]

Confere: (1) o esquema IFC4 e as regras do EXPRESS; (2) a quantidade de argumentos de cada
entidade; (3) que toda a geometria é construída; (4) que o volume de cada parede é o bruto menos
os vazios, e o de cada cômodo é área x altura (contas feitas do próprio arquivo); (5) com o segundo
argumento, o volume e a caixa no mundo de cada objeto contra o `esperado.json`, calculado do
MODELO por quem gerou o arquivo (o teste `externo` do pacote faz isso); (6) o resumo por tipo.
Sai com código 1 se algo falhar.
"""
import re
import sys

import ifcopenshell
import numpy as np
import ifcopenshell.geom
import ifcopenshell.util.element
import ifcopenshell.util.placement
import ifcopenshell.util.shape
import ifcopenshell.validate


def argumentos_de_topo(texto):
    """Quantidade de argumentos de primeiro nível dentro de `TIPO(...)`."""
    n, fundo, dentro, i = 1, 0, False, 0
    while i < len(texto):
        c = texto[i]
        if dentro:
            if c == "'":
                if texto[i + 1 : i + 2] == "'":
                    i += 1
                else:
                    dentro = False
        elif c == "'":
            dentro = True
        elif c == "(":
            fundo += 1
        elif c == ")":
            fundo -= 1
        elif c == "," and fundo == 0:
            n += 1
        i += 1
    return n


def main(caminho, caminho_esperado=None):
    erros = []
    f = ifcopenshell.open(caminho)
    print("esquema:", f.schema, "| entidades:", len(list(f)))

    # (1) Esquema e regras.
    log = ifcopenshell.validate.json_logger()
    ifcopenshell.validate.validate(f, log, express_rules=True)
    for s in log.statements:
        erros.append(f"validação: {s['message'][:300]}")

    # (2) Quantidade de argumentos de cada entidade, contra o esquema.
    esquema = ifcopenshell.schema_by_name("IFC4")
    texto = open(caminho, encoding="ascii").read()
    for m in re.finditer(r"^#(\d+)=([A-Z0-9]+)\((.*)\);$", texto, re.M):
        numero, tipo, corpo = m.groups()
        decl = esquema.declaration_by_name(tipo)
        esperado = len(decl.all_attributes())
        achado = argumentos_de_topo(corpo)
        if achado != esperado:
            erros.append(f"#{numero} {tipo}: {achado} argumentos, o esquema tem {esperado}")

    # (3) Geometria de todos os produtos.
    cfg = ifcopenshell.geom.settings()
    cfg.set("use-world-coords", True)
    produtos = f.by_type("IfcProduct")
    sem_corpo, com_corpo, falhas = 0, 0, []
    volumes = {}
    for p in produtos:
        if p.is_a("IfcOpeningElement") or p.Representation is None:
            sem_corpo += 1
            continue
        try:
            forma = ifcopenshell.geom.create_shape(cfg, p)
            com_corpo += 1
            volumes[p.GlobalId] = forma
        except Exception as e:  # noqa: BLE001
            falhas.append(f"{p.is_a()} {p.Name}: {e}")
    print(f"produtos: {len(produtos)} | com corpo: {com_corpo} | sem corpo: {sem_corpo}")
    erros.extend(f"geometria: {x}" for x in falhas)

    # (4) Volumes: parede = bruto menos os vazios; cômodo = área líquida x altura.
    def volume(p):
        forma = volumes.get(p.GlobalId)
        return None if forma is None else ifcopenshell.util.shape.get_volume(forma.geometry)

    def qto(p, nome):
        for q in ifcopenshell.util.element.get_psets(p, qtos_only=True).values():
            if nome in q:
                return q[nome]
        return None

    for parede in f.by_type("IfcWall"):
        v, bruto = volume(parede), qto(parede, "GrossVolume")
        if v is None or bruto is None:
            continue
        vazios = 0.0
        for rel in parede.HasOpenings:
            forma = ifcopenshell.geom.create_shape(cfg, rel.RelatedOpeningElement)
            vazios += ifcopenshell.util.shape.get_volume(forma.geometry)
        esperado = bruto - vazios
        print(f"parede {parede.Name}: {len(parede.HasOpenings)} vazio(s), volume {v:.4f} m3, esperado {esperado:.4f}")
        if abs(v - esperado) > 1e-3 * max(1.0, bruto):
            erros.append(f"{parede.Name}: volume {v} != bruto {bruto} - vazios {vazios}")
    for espaco in f.by_type("IfcSpace"):
        v, area, altura = volume(espaco), qto(espaco, "NetFloorArea"), qto(espaco, "Height")
        esperado = area * altura / 1000.0
        print(f"cômodo {espaco.Name}: volume {v:.4f} m3, área x altura {esperado:.4f}")
        if abs(v - esperado) > 1e-4 * max(1.0, esperado):
            erros.append(f"{espaco.Name}: volume {v} != área x altura {esperado}")
    for cob in f.by_type("IfcCovering"):
        v, area = volume(cob), qto(cob, "NetArea")
        if v is None:
            continue
        print(f"cobertura {cob.Name} ({cob.PredefinedType}): volume {v:.5f} m3, área {area:.4f} m2 -> espessura {1000*v/area:.2f} mm")

    # Móveis: caixa envolvente no mundo, em metros (só impressa; a conferência é a do esperado.json).
    for mov in f.by_type("IfcFurniture"):
        pontos = []
        partes = [o for r in mov.IsDecomposedBy for o in r.RelatedObjects] or [mov]
        for parte in partes:
            forma = volumes.get(parte.GlobalId)
            if forma is not None:
                pontos.append(np.array(forma.geometry.verts).reshape(-1, 3))
        if pontos:
            todos = np.vstack(pontos)
            print(f"móvel {mov.Name} ({len(partes)} parte(s)): de {todos.min(0).round(3)} a {todos.max(0).round(3)} m")

    # (5) O que o modelo diz que deve existir (volume e caixa no mundo, em m³ e m).
    if caminho_esperado:
        import json

        esperado = json.load(open(caminho_esperado))
        conferidos = 0
        for guid, quer in esperado.items():
            forma = volumes.get(guid)
            if forma is None:
                erros.append(f"esperado {guid}: o arquivo não tem esse objeto com corpo")
                continue
            if "volume" in quer:
                v = ifcopenshell.util.shape.get_volume(forma.geometry)
                if abs(v - quer["volume"]) > 1e-6 * max(1.0, abs(quer["volume"])):
                    erros.append(f"{guid}: volume {v} != esperado {quer['volume']}")
            if "caixa" in quer:
                pts = np.array(forma.geometry.verts).reshape(-1, 3)
                for achado, esperado_ in ((pts.min(0), quer["caixa"][0]), (pts.max(0), quer["caixa"][1])):
                    if np.abs(achado - np.array(esperado_)).max() > 1e-5:
                        erros.append(f"{guid}: caixa {achado} != esperada {esperado_}")
            conferidos += 1
        print(f"conferidos contra o modelo: {conferidos} objeto(s)")

    # (6) Resumo por tipo e hierarquia.
    contagem = {}
    for p in produtos:
        contagem[p.is_a()] = contagem.get(p.is_a(), 0) + 1
    for tipo in sorted(contagem):
        print(f"  {tipo}: {contagem[tipo]}")
    for andar in f.by_type("IfcBuildingStorey"):
        contidos = ifcopenshell.util.element.get_contained(andar)
        comodos = ifcopenshell.util.element.get_decomposition(andar)
        print(f"andar {andar.Name} (cota {andar.Elevation}): {len(contidos)} elementos, {len(comodos)} cômodos")

    if erros:
        print(f"\n{len(erros)} PROBLEMA(S):")
        for e in erros:
            print(" -", e)
        return 1
    print("\nOK: sem problemas.")
    return 0


if __name__ == "__main__":
    sys.exit(main(*sys.argv[1:3]))
