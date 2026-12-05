# Gera gerar-autocad-cad10.scr e cad10-manifesto.json (pendências do cad8, etapa 8 das cotas):
#  E1 DIMTMOVE 1: quando o AutoCAD deixa de desenhar a chamada (varia DIMASZ, DIMGAP, DIMTXT e DIMEXE em separado);
#  E2 DIMTMOVE 1 e 2 com DIMTOH 0 (texto alinhado), linha horizontal normal, inclinada e invertida, com outros parâmetros;
#  E3 DIMTMOVE 1 e 2 com DIMTOH 1 e linha inclinada, com outros parâmetros e outros ângulos;
#  E4 DIMJUST 3 e 4 com vão pequeno, outros parâmetros e DIMTAD 2 e 3;
#  E5 DIMTAD 2 e 3 com texto horizontal em linha inclinada, outros parâmetros;
#  E6 [CONFERIR] do relatório CABE: DIMTOFL 1 com DIMSOXD 1, DIMSOXD com DIMTIX 0 em linha inclinada, empate
#     Pt = SomaSetas no DIMATFIT 3, St < Sa com DIMTAD 1.
# Uso: python gerar-autocad-cad10.py  (grava o .scr e o manifesto ao lado)
# Depois: accoreconsole.exe /s testes\dxf\gerar-autocad-cad10.scr /l en-US  (grava autocad-2020-cad10-r2018.dxf e -r2000.dxf)
import math, json, os
AQUI = os.path.dirname(os.path.abspath(__file__))
CH = '0123456789.,-+=mxRL '
M = dict(zip(CH, [.77694]*10 + [.38813, .38813, .46521, .81583, .81583, 1.16371, .69850, 1.00887, .77694, .38813]))
F = dict(zip(CH, [.71453, .62040, .73158, .71385, .75477, .71453, .71999, .70634, .71589, .71453, .25682, .26774, .41644, .73363, .73363, 1.06719, .68383, .89461, .67019, .25682]))
E = dict(zip(CH, [.71453, .52490, .70771, .71794, .71385, .72544, .71726, .71794, .71999, .71999, .27115, .26842, .42599, .74250, .74250, 1.07810, .69270, .99557, .73158, .27115]))
def largura(t, h):
    if len(t) == 1: return (F[t] + E[t] - M[t]) * h
    return (F[t[0]] + sum(M[c] for c in t[1:-1]) + E[t[-1]]) * h
T1, T2 = '5', '123.45'
BASE = dict(ASZ=2.5, TXT=2.5, GAP=0.625, EXE=1.25, TAD=0, JUST=0, TIH=1, TOH=1, SCALE=1, ATFIT=3, TIX=0, SOXD=0, TMOVE=0,
            TOFL=0)
NOMES = dict(ASZ='DIMASZ', TXT='DIMTXT', GAP='DIMGAP', EXE='DIMEXE', TAD='DIMTAD', JUST='DIMJUST', TIH='DIMTIH', TOH='DIMTOH',
             SCALE='DIMSCALE', ATFIT='DIMATFIT', TIX='DIMTIX', SOXD='DIMSOXD', TMOVE='DIMTMOVE', TOFL='DIMTOFL')
out = []
man = []
def p(*a): out.append(' '.join(str(x) for x in a))
def n(v): return ('%.7f' % v).rstrip('0').rstrip('.')
def cabecalho(v):
    p('-DIMSTYLE R COTA-10')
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
p('-DIMSTYLE S COTA-10')
HL = [dict(tipo='H', L=L, texto=T2) for L in (2, 8)]
# --- E1: DIMTMOVE 1, chamada desenhada ou não (no cad8 só ASZ 4 com GAP 1,5 juntos, sem chamada)
for nome, kw in (('asz1.5', dict(ASZ=1.5)), ('asz4', dict(ASZ=4)), ('asz6', dict(ASZ=6)),
                 ('gap1', dict(GAP=1)), ('gap1.25', dict(GAP=1.25)), ('gap1.5', dict(GAP=1.5)), ('gap2', dict(GAP=2)),
                 ('gap-1.5', dict(GAP=-1.5)), ('asz4gap1', dict(ASZ=4, GAP=1)), ('txt5gap1.5', dict(TXT=5, GAP=1.5)),
                 ('txt1.5gap1.5', dict(TXT=1.5, GAP=1.5)), ('exe0gap1.5', dict(EXE=0, GAP=1.5)), ('exe3gap1.5', dict(EXE=3, GAP=1.5)),
                 ('exe3', dict(EXE=3)), ('scale2gap1.5', dict(SCALE=2, GAP=1.5))):
    grupo(mk(TMOVE=1, **kw), 'E1-tm1-' + nome, HL)
grupo(mk(TMOVE=2, GAP=1.5), 'E1-tm2-gap1.5', HL)
grupo(mk(TMOVE=1, GAP=1.5), 'E1-tm1-gap1.5-incl', [dict(tipo='A', L=3, texto=T2, ang=a) for a in (30, 150)])
grupo(mk(TMOVE=1, GAP=1.5, TIH=0, TOH=0), 'E1-tm1-gap1.5-al', [dict(tipo='A', L=3, texto=T2, ang=a) for a in (0, 30, 150)])
# --- E2: DIMTOH 0 (texto alinhado) com DIMTMOVE 1 e 2
ORI = [dict(tipo='A', L=3, texto=T2, ang=0), dict(tipo='H', L=3, texto=T2, troca=True), dict(tipo='A', L=3, texto=T2, ang=30),
       dict(tipo='A', L=3, texto=T2, ang=150), dict(tipo='A', L=3, texto=T2, ang=-30), dict(tipo='A', L=3, texto=T2, ang=210)]
for tm in (1, 2):
    grupo(mk(TMOVE=tm, TIH=0, TOH=0), 'E2-tm%d-base' % tm, ORI + [dict(tipo='A', L=8, texto=T2, ang=0), dict(tipo='V', L=3, texto=T2)])
    for nome, kw in (('txt5', dict(TXT=5)), ('gap0', dict(GAP=0)), ('gap1', dict(GAP=1)), ('scale2', dict(SCALE=2)),
                     ('exe3', dict(EXE=3)), ('asz4', dict(ASZ=4))):
        grupo(mk(TMOVE=tm, TIH=0, TOH=0, **kw), 'E2-tm%d-%s' % (tm, nome), [ORI[0], ORI[2], ORI[3]])
# --- E3: DIMTOH 1 (texto horizontal) com DIMTMOVE 1 e 2, linha inclinada
for tm in (1, 2):
    grupo(mk(TMOVE=tm), 'E3-tm%d-angulos' % tm, [dict(tipo='A', L=3, texto=T2, ang=a) for a in (60, 120, 210, 270, 330, -90)] +
          [dict(tipo='V', L=3, texto=T2, troca=True)])
    for nome, kw in (('txt5', dict(TXT=5)), ('gap0', dict(GAP=0)), ('gap1', dict(GAP=1)), ('scale2', dict(SCALE=2)),
                     ('exe3', dict(EXE=3)), ('asz4', dict(ASZ=4))):
        grupo(mk(TMOVE=tm, **kw), 'E3-tm%d-%s' % (tm, nome), [dict(tipo='A', L=3, texto=T2, ang=a) for a in (30, 150)])
# --- E4: DIMJUST 3 e 4
for js in (3, 4):
    for tih in (0, 1):
        grupo(mk(JUST=js, TIH=tih, TOH=tih), 'E4-js%d-tih%d-vao' % (js, tih), [dict(tipo='H', L=L, texto=T2) for L in (2, 4, 6, 8, 13)] +
              [dict(tipo='A', L=L, texto=T2, ang=30) for L in (2, 8)])
    for nome, kw in (('txt5', dict(TXT=5)), ('gap1', dict(GAP=1)), ('gap-0.625', dict(GAP=-0.625)), ('scale2', dict(SCALE=2)),
                     ('exe3', dict(EXE=3)), ('asz4', dict(ASZ=4)), ('tad2', dict(TAD=2)), ('tad3', dict(TAD=3)),
                     ('tad1gap1', dict(TAD=1, GAP=1))):
        its = []
        for a in (0, 30):
            its += [dict(tipo='A', L=100, ang=a), dict(tipo='A', L=100, ang=a, troca=True, lado=-1)]
        grupo(mk(JUST=js, TIH=0, TOH=0, **kw), 'E4-js%d-%s' % (js, nome), its)
# --- E5: DIMTAD 2 e 3 com texto horizontal em linha inclinada
for tad in (2, 3):
    its = []
    for a in (60, 120, 150):
        its += [dict(tipo='A', L=100, ang=a), dict(tipo='A', L=100, ang=a, troca=True, lado=-1)]
    grupo(mk(TAD=tad), 'E5-tad%d-angulos' % tad, its)
    for nome, kw in (('txt5', dict(TXT=5)), ('gap1', dict(GAP=1)), ('gap0', dict(GAP=0)), ('gap-0.625', dict(GAP=-0.625)),
                     ('scale2', dict(SCALE=2))):
        grupo(mk(TAD=tad, **kw), 'E5-tad%d-%s' % (tad, nome), [dict(tipo='A', L=100, ang=30), dict(tipo='A', L=100, ang=30, troca=True, lado=-1)])
    grupo(mk(TAD=tad), 'E5-tad%d-vao' % tad, [dict(tipo='A', L=L, texto=T2, ang=30) for L in (3, 13, 16, 20, 24)])
# --- E6: [CONFERIR] do relatório CABE
SP = [2, 8, 13, 20]
for af in range(4):
    for tix in (0, 1):
        grupo(mk(ATFIT=af, TIX=tix, SOXD=1, TOFL=1), 'E6-tofl1-so1-af%d-tix%d' % (af, tix), [dict(tipo='H', L=L, texto=T2) for L in SP])
    grupo(mk(ATFIT=af, SOXD=1), 'E6-so1-tix0-af%d-incl' % af, [dict(tipo='A', L=L, texto=T2, ang=30) for L in SP])
for nome, asz in (('acima', 5.08099), ('igual', 5.0809875), ('abaixo', 5.08098)):
    grupo(mk(ASZ=asz), 'E6-empate-' + nome, [dict(tipo='H', L=L, texto=T2) for L in (15, 20)])
grupo(mk(TAD=1), 'E6-tad1-st-menor', [dict(tipo='H', L=L, texto=T1) for L in (1.5, 2.5, 3, 3.5, 4, 5, 6, 6.2, 6.3, 7, 10)])
# E7: varredura do limite em que o DIMTMOVE 1 omite a chamada (EXE muda a altura do texto, ASZ muda o limite).
for asz in (2, 2.5, 3.5):
    for k in range(26):
        grupo(mk(TMOVE=1, ASZ=asz, EXE=k / 10), 'E7-tm1-limite-asz%g' % asz, [dict(tipo='H', L=2, texto=T2)])
for a in (0, 30):
    for k in range(26):
        grupo(mk(TMOVE=1, TIH=0, TOH=0, EXE=k / 10), 'E7-tm1-al-limite-a%d' % a, [dict(tipo='A', L=3, texto=T2, ang=a)])
p('SAVEAS DXF V 2018 16 "C:\\Projetos\\CAD-Consultoria\\testes\\dxf\\autocad-2020-cad10-r2018.dxf"')
p('SAVEAS DXF V 2000 16 "C:\\Projetos\\CAD-Consultoria\\testes\\dxf\\autocad-2020-cad10-r2000.dxf"')
p('QUIT Y')
open(os.path.join(AQUI, 'gerar-autocad-cad10.scr'), 'w', newline='\n').write('\n'.join(out) + '\n')
json.dump(man, open(os.path.join(AQUI, 'cad10-manifesto.json'), 'w'), separators=(',', ':'))
print(len(man), 'cotas')
