# Gera a10-entidades.dxf (caso A10 da especificacao de comportamento): python3 gerar-a10.py | sed 's/$/\r/' > a10-entidades.dxf
import sys
out = []
def g(c, v): out.append(f"{c:>3}\n{v}\n")
def com(txt): g(999, txt)
def ent(tipo, *grupos, camada="0"):
    g(0, tipo); g(8, camada)
    for c, v in grupos: g(c, v)
def pt(c, x, y, z=0): return [(c, x), (c+10, y), (c+20, z)]

com("A10: uma entidade de cada tipo do DXF (R2000 a R2018). Gerado por gerar-a10.py; ver casos_especificacao.rs.")
com("Ordem: lidas (LINE ... VIEWPORT), cotas (7 tipos), guardadas (ELLIPSE ... TRACE), janelas do papel, nao lidas.")
g(0, "SECTION"); g(2, "HEADER"); g(9, "$ACADVER"); g(1, "AC1032"); g(9, "$INSUNITS"); g(70, 4); g(0, "ENDSEC")

# Blocos: o bloco de teste (com ATTDEF) e os blocos das cotas.
g(0, "SECTION"); g(2, "BLOCKS")
def bloco(nome, flags, descricao=None, corpo=None):
    g(0, "BLOCK"); g(8, "0"); g(2, nome); g(70, flags); g(10, 0); g(20, 0); g(30, 0); g(3, nome); g(1, "")
    if descricao: g(4, descricao)
    if corpo: corpo()
    g(0, "ENDBLK"); g(8, "0")
def corpo_blk():
    ent("LINE", *pt(10, 0, 0), *pt(11, 10, 0))
    ent("ATTDEF", *pt(10, 0, 5), (40, 2.5), (1, "padrao"), (3, "Tag?"), (2, "TAG"), (70, 0))
bloco("BLK", 2, "Bloco de teste", corpo_blk)
for k in range(1, 8): bloco(f"*D{k}", 1)
g(0, "ENDSEC")

g(0, "SECTION"); g(2, "ENTITIES")
ent("LINE", *pt(10, 0, 0), *pt(11, 100, 50))
ent("LWPOLYLINE", (90, 4), (70, 1), (10, 0), (20, 0), (10, 100), (20, 0), (42, 0.5), (10, 100), (20, 80), (10, 0), (20, 80))
ent("POLYLINE", (66, 1), *pt(10, 0, 0), (70, 1))
for x, y, b in [(0, 0, 0), (50, 0, 0.5), (50, 50, 0), (0, 50, 0)]:
    ent("VERTEX", *pt(10, x, y), *([(42, b)] if b else []), (70, 0))
g(0, "SEQEND"); g(8, "0")
ent("CIRCLE", *pt(10, 20, 20), (40, 15))
ent("ARC", *pt(10, 20, 20), (40, 15), (50, 30), (51, 120))
ent("TEXT", *pt(10, 5, 5), (40, 2.5), (1, "Texto"), (50, 10), (7, "Standard"))
ent("MTEXT", *pt(10, 5, 15), (40, 2.5), (41, 40), (71, 1), (1, "Texto\\Pmultilinha"), (7, "Standard"))
ent("POINT", *pt(10, 7, 7))
ent("SOLID", *pt(10, 0, 0), *pt(11, 10, 0), *pt(12, 0, 10), *pt(13, 10, 10))
ent("HATCH", (100, "AcDbHatch"), *pt(10, 0, 0), (210, 0), (220, 0), (230, 1), (2, "SOLID"), (70, 1), (71, 0),
    (91, 1), (92, 3), (72, 0), (73, 1), (93, 4), (10, 0), (20, 0), (10, 10), (20, 0), (10, 10), (20, 10), (10, 0), (20, 10),
    (97, 0), (75, 1), (76, 1), (98, 1), (10, 5), (20, 5))
ent("INSERT", (66, 1), (2, "BLK"), *pt(10, 30, 30), (41, 2), (42, 2), (43, 1), (50, 15))
ent("ATTRIB", *pt(10, 30, 40), (40, 2.5), (1, "valor"), (2, "TAG"), (70, 0))
g(0, "SEQEND"); g(8, "0")
def cota(tipo_bits, bloco, extra, medida):
    ent("DIMENSION", (2, bloco), *pt(10, 50, 20), *pt(11, 25, 22), (70, tipo_bits), (71, 5), (42, medida), (3, "Standard"), *extra)
cota(0, "*D1", pt(13, 0, 0) + pt(14, 50, 0), 50)          # linear
cota(1, "*D2", pt(13, 0, 0) + pt(14, 50, 0), 50)          # alinhada
cota(2, "*D3", pt(13, 0, 0) + pt(14, 50, 0) + pt(15, 0, 10) + pt(16, 50, 10), 0.5)   # angular de 2 linhas
cota(3, "*D4", pt(15, 10, 10) + [(40, 0)], 20)            # diametro
cota(4, "*D5", pt(15, 10, 10) + [(40, 0)], 10)            # raio
cota(5, "*D6", pt(13, 0, 0) + pt(14, 50, 0) + pt(15, 0, 10), 0.5)  # angular de 3 pontos
cota(6 + 64, "*D7", pt(13, 5, 5) + pt(14, 5, 25), 5)  # ordenada em X
ent("ELLIPSE", (100, "AcDbEntity"), (100, "AcDbEllipse"), *pt(10, 60, 60), *pt(11, 20, 0), (210, 0), (220, 0), (230, 1), (40, 0.5), (41, 0), (42, 6.283185307179586))
ent("SPLINE", (100, "AcDbEntity"), (100, "AcDbSpline"), (210, 0), (220, 0), (230, 1), (70, 8), (71, 3), (72, 8), (73, 4), (74, 0),
    (40, 0), (40, 0), (40, 0), (40, 0), (40, 1), (40, 1), (40, 1), (40, 1),
    *pt(10, 0, 0), *pt(10, 10, 20), *pt(10, 20, 20), *pt(10, 30, 0))
ent("3DFACE", (100, "AcDbEntity"), (100, "AcDbFace"), *pt(10, 0, 0), *pt(11, 10, 0), *pt(12, 10, 10), *pt(13, 0, 10), (70, 0))
ent("RAY", (100, "AcDbEntity"), (100, "AcDbRay"), *pt(10, 0, 0), *pt(11, 1, 1))
ent("XLINE", (100, "AcDbEntity"), (100, "AcDbXline"), *pt(10, 0, 0), *pt(11, 1, 0))
ent("TRACE", (100, "AcDbEntity"), (100, "AcDbTrace"), *pt(10, 0, 0), *pt(11, 10, 0), *pt(12, 0, 5), *pt(13, 10, 5))
def janela(numero, cx, cy, l, a):
    g(0, "VIEWPORT"); g(8, "0"); g(67, 1); g(100, "AcDbViewport")
    for c, v in pt(10, cx, cy) + [(40, l), (41, a), (68, 1 if numero > 1 else 2), (69, numero)] + pt(12, 0, 0)[:2] + [(16, 0), (26, 0), (36, 1)] + pt(17, 0, 0) + [(45, a)]: g(c, v if c in (68, 69) else float(v))
janela(1, 148.5, 105, 297, 210)
janela(2, 100, 100, 80, 60)
ent("POLYLINE", (66, 1), *pt(10, 0, 0), (70, 8))   # 3D
for x, y, z in [(0, 0, 0), (10, 0, 5), (10, 10, 10)]:
    ent("VERTEX", *pt(10, x, y, z), (70, 32))
g(0, "SEQEND"); g(8, "0")
ent("POLYLINE", (66, 1), *pt(10, 0, 0), (70, 16), (71, 2), (72, 2))  # malha
for x, y, z in [(0, 0, 0), (10, 0, 0), (0, 10, 0), (10, 10, 3)]:
    ent("VERTEX", *pt(10, x, y, z), (70, 64))
g(0, "SEQEND"); g(8, "0")
for t in ["LEADER", "MLEADER", "MLINE", "TOLERANCE", "SHAPE", "IMAGE", "WIPEOUT", "OLE2FRAME", "3DSOLID", "REGION", "BODY",
          "MESH", "LIGHT", "PDFUNDERLAY", "DWFUNDERLAY", "DGNUNDERLAY", "TABLE", "HELIX", "ARC_DIMENSION", "LARGE_RADIAL_DIMENSION",
          "EXTRUDEDSURFACE", "LOFTEDSURFACE", "REVOLVEDSURFACE", "SWEPTSURFACE", "PLANESURFACE", "NURBSURFACE", "SECTION",
          "ACAD_PROXY_ENTITY", "GEOPOSITIONMARKER"]:
    ent(t, *pt(10, 1, 1))
g(0, "ENDSEC"); g(0, "EOF")
sys.stdout.write("".join(out))
