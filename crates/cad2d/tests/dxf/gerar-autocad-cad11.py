# Gera gerar-autocad-cad11.scr e cad11-manifesto.json (revisão da etapa 8 das cotas):
#  F1 e F2 DIMTMOVE 1 sem chamada (DIMASZ 4; DIMASZ 6 com DIMTXT 3,5), texto horizontal, linha alinhada de 0 a 345 graus
#     de 15 em 15 (no cad10 só havia a 30 graus, E3 106);
#  F3 DIMJUST 3 e 4 com DIMSOXD 1, DIMTIX 0 e vão pequeno (setas que não cabem).
# Uso: python gerar-autocad-cad11.py  (grava o .scr e o manifesto ao lado)
# Depois: apagar os dois DXF do cad11 e rodar
#   accoreconsole.exe /s testes\dxf\gerar-autocad-cad11.scr /l en-US  (grava autocad-2020-cad11-r2018.dxf e -r2000.dxf)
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
    p('-DIMSTYLE R COTA-11')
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
p('-DIMSTYLE S COTA-11')
# --- F1 e F2: DIMTMOVE 1 sem chamada, texto horizontal, linha em todos os ângulos
ANGS = list(range(0, 360, 15))
grupo(mk(TMOVE=1, ASZ=4), 'F1-tm1-asz4-angulos', [dict(tipo='A', L=3, texto=T2, ang=a) for a in ANGS])
grupo(mk(TMOVE=1, ASZ=6, TXT=3.5), 'F2-tm1-asz6-txt3.5-angulos', [dict(tipo='A', L=3, texto=T2, ang=a) for a in ANGS])
# --- F3: DIMJUST 3 e 4 com DIMSOXD 1 e DIMTIX 0, vão pequeno
for js in (3, 4):
    for tih in (0, 1):
        grupo(mk(JUST=js, SOXD=1, TIH=tih, TOH=tih), 'F3-js%d-soxd1-tih%d' % (js, tih),
              [dict(tipo='A', L=L, texto=T2, ang=a) for L in (4, 6, 13) for a in (0, 45)])
p('SAVEAS DXF V 2018 16 "C:\\Projetos\\CAD-Consultoria\\testes\\dxf\\autocad-2020-cad11-r2018.dxf"')
p('SAVEAS DXF V 2000 16 "C:\\Projetos\\CAD-Consultoria\\testes\\dxf\\autocad-2020-cad11-r2000.dxf"')
p('QUIT Y')
open(os.path.join(AQUI, 'gerar-autocad-cad11.scr'), 'w', newline='\n').write('\n'.join(out) + '\n')
json.dump(man, open(os.path.join(AQUI, 'cad11-manifesto.json'), 'w'), separators=(',', ':'))
print(len(man), 'cotas')
