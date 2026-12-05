# Gera gerar-autocad-cad19.scr e cad19-manifesto.json (etapa 14, cotas restantes):
#  G1 caixa do texto por caracteres: DIMTAD 1 (gap 0,625 e 0, horizontal e vertical) e DIMTAD 4, texto que cabe;
#  G2 altura do texto movido (DIMTMOVE 2 e 1, DIMTOH 1 e 0) com os mesmos textos;
#  G3 limite da chamada do DIMTMOVE 1 com DIMGAP 0 e texto alinhado (cota 50 do cad10): ângulos e DIMEXE;
#  G4 DIMTMOVE 1 sem chamada, texto horizontal, DIMASZ 3 a 6, de 0 a 90 graus de 5 em 5 (regimes do cad11).
# Uso: python gerar-autocad-cad19.py  (grava o .scr e o manifesto ao lado)
# Depois: apagar os dois DXF do cad19 e rodar
#   accoreconsole.exe /s testes\dxf\gerar-autocad-cad19.scr /l en-US  (grava autocad-2020-cad19-r2018.dxf e -r2000.dxf)
import math, json, os
AQUI = os.path.dirname(os.path.abspath(__file__))
T2 = '123.45'
BASE = dict(ASZ=2.5, TXT=2.5, GAP=0.625, EXE=1.25, TAD=0, JUST=0, TIH=1, TOH=1, SCALE=1, ATFIT=3, TIX=0, SOXD=0, TMOVE=0,
            TOFL=0)
NOMES = dict(ASZ='DIMASZ', TXT='DIMTXT', GAP='DIMGAP', EXE='DIMEXE', TAD='DIMTAD', JUST='DIMJUST', TIH='DIMTIH', TOH='DIMTOH',
             SCALE='DIMSCALE', ATFIT='DIMATFIT', TIX='DIMTIX', SOXD='DIMSOXD', TMOVE='DIMTMOVE', TOFL='DIMTOFL')
out = []
man = []
def p(*a): out.append(' '.join(str(x) for x in a))
def n(v): return ('%.7f' % v).rstrip('0').rstrip('.')
def cabecalho(v):
    p('-DIMSTYLE R COTA-19')
    p('DIMEXO 0.625'); p('DIMDEC 2'); p('DIMZIN 0'); p('DIMDSEP .')
    for k, nome in NOMES.items(): p(nome, n(v[k]))
idx = [0]
def dim(v, grupo, tipo, L, texto=None, ang=0.0, troca=False, lado=1):
    """tipo H (horizontal), V (vertical), A (alinhada com ângulo ang). L = medida."""
    i = idx[0]; idx[0] += 1
    y = 40.0 * i + 100
    a = math.radians(ang)
    if tipo == 'V': a = math.pi / 2
    if tipo == 'H': a = 0.0
    p1 = (0.0, y); p2 = (L * math.cos(a), y + L * math.sin(a))
    if troca: p1, p2 = p2, p1
    mx, my = (p1[0] + p2[0]) / 2, (p1[1] + p2[1]) / 2
    off = 15.0 * lado
    pt = (mx - math.sin(a) * off, my + math.cos(a) * off)
    s1 = '%s,%s' % (n(p1[0]), n(p1[1])); s2 = '%s,%s' % (n(p2[0]), n(p2[1])); sp = '%s,%s' % (n(pt[0]), n(pt[1]))
    if tipo == 'A':
        p('DIMALIGNED', s1, s2, *(['T'] if texto else []))
        if texto: p(texto)
        p(sp)
    else:
        p('DIMLINEAR', s1, s2, *(['T'] if texto else []))
        if texto: p(texto)
        p(tipo, sp)
    man.append(dict(i=i, grupo=grupo, tipo=tipo, L=L, texto=texto, ang=ang, troca=troca, lado=lado, v=v))
def mk(**kw):
    d = dict(BASE); d.update(kw); return d
def grupo(v, nome, itens):
    cabecalho(v)
    for it in itens: dim(v, nome, **it)


p('FILEDIA 0'); p('CMDDIA 0'); p('OSMODE 0'); p('INSUNITS 4')
for k, nome in NOMES.items(): p(nome, n(BASE[k]))
p('DIMEXO 0.625'); p('DIMDEC 2'); p('DIMZIN 0'); p('DIMDSEP .'); p('DIMRND 0'); p('DIMLFAC 1'); p('DIMPOST .')
p('DIMTOL 0'); p('DIMLIM 0'); p('DIMALT 0')
p('-DIMSTYLE S COTA-19')
# --- G1: caixa do texto por caracteres (DIMTAD 1 e 4, texto que cabe), um texto por cota
TEXTOS = ['1', '4', '7', '5', '12', '11', '-', '1,5', '87.6', '4.4', 'x', 'm', '%%d', 'A', '-1', '+5', '=', 'R5', 'L',
          'X', '%%c8', '%%p1']
grupo(mk(TAD=1), 'G1-tad1-h', [dict(tipo='H', L=20, texto=t) for t in TEXTOS])
grupo(mk(TAD=1, GAP=0), 'G1-tad1-gap0-h', [dict(tipo='H', L=20, texto=t) for t in TEXTOS])
grupo(mk(TAD=1, TIH=0), 'G1-tad1-v', [dict(tipo='V', L=20, texto=t) for t in TEXTOS])
grupo(mk(TAD=4), 'G1-tad4-h', [dict(tipo='H', L=20, texto=t) for t in TEXTOS])
# --- G2: altura do texto movido por caracteres (vão curto, DIMATFIT 3)
grupo(mk(TMOVE=2), 'G2-tm2-toh1', [dict(tipo='H', L=0.5, texto=t) for t in TEXTOS])
grupo(mk(TMOVE=1), 'G2-tm1-toh1', [dict(tipo='H', L=0.5, texto=t) for t in TEXTOS])
grupo(mk(TMOVE=1, TOH=0, TIH=0), 'G2-tm1-toh0', [dict(tipo='A', L=0.5, texto=t, ang=30) for t in TEXTOS])
# --- G3: limite da chamada do DIMTMOVE 1 com DIMGAP 0 e texto alinhado (cota 50 do cad10)
grupo(mk(TMOVE=1, TOH=0, TIH=0, GAP=0), 'G3-gap0-toh0-angulos',
      [dict(tipo='A', L=3, texto=T2, ang=a) for a in (0, 5, 10, 15, 20, 25, 30, 45, 60, 90)])
for a in (0, 30):
    for exe in (1.2, 1.25, 1.3, 1.4, 1.5, 1.6, 1.7, 1.8, 1.9, 2.0, 2.2):
        grupo(mk(TMOVE=1, TOH=0, TIH=0, GAP=0, EXE=exe), 'G3-gap0-toh0-a%d-exe%s' % (a, n(exe)),
              [dict(tipo='A', L=3, texto=T2, ang=a)])
for a in (0, 30):
    for exe in (1.2, 1.25, 1.3, 1.4, 1.5, 1.6, 1.7, 1.8):
        grupo(mk(TMOVE=1, TOH=1, GAP=0, EXE=exe), 'G3-gap0-toh1-a%d-exe%s' % (a, n(exe)),
              [dict(tipo='A', L=3, texto=T2, ang=a)])
# --- G4: DIMTMOVE 1 sem chamada, texto horizontal, DIMASZ 3 a 6, de 0 a 90 graus de 5 em 5 (regimes do cad11)
for asz in (3, 4, 5, 6):
    grupo(mk(TMOVE=1, ASZ=asz), 'G4-tm1-asz%d' % asz, [dict(tipo='A', L=3, texto=T2, ang=a) for a in range(0, 95, 5)])
p('SAVEAS DXF V 2018 16 "C:\\Projetos\\CAD-Consultoria\\testes\\dxf\\autocad-2020-cad19-r2018.dxf"')
p('SAVEAS DXF V 2000 16 "C:\\Projetos\\CAD-Consultoria\\testes\\dxf\\autocad-2020-cad19-r2000.dxf"')
p('QUIT Y')
open(os.path.join(AQUI, 'gerar-autocad-cad19.scr'), 'w', newline='\n').write('\n'.join(out) + '\n')
json.dump(man, open(os.path.join(AQUI, 'cad19-manifesto.json'), 'w'), separators=(',', ':'))
print(len(man), 'cotas')
