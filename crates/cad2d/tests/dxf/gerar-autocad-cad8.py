# Gera gerar-autocad-cad8.scr (cotas que não cabem: DIMATFIT, DIMTIX, DIMSOXD, DIMTMOVE, DIMTOH, DIMJUST 3 e 4, DIMTAD 2 e 3).
# Uso: python gerar-autocad-cad8.py  (grava o .scr e cad8-manifesto.json ao lado)
import math, json, os
AQUI = os.path.dirname(os.path.abspath(__file__))
CH = '0123456789.,-+=mxRL '
M = dict(zip(CH, [.77694]*10 + [.38813, .38813, .46521, .81583, .81583, 1.16371, .69850, 1.00887, .77694, .38813]))
F = dict(zip(CH, [.71453, .62040, .73158, .71385, .75477, .71453, .71999, .70634, .71589, .71453, .25682, .26774, .41644, .73363, .73363, 1.06719, .68383, .89461, .67019, .25682]))
E = dict(zip(CH, [.71453, .52490, .70771, .71794, .71385, .72544, .71726, .71794, .71999, .71999, .27115, .26842, .42599, .74250, .74250, 1.07810, .69270, .99557, .73158, .27115]))
def largura(t, h):
    if len(t) == 1: return (F[t] + E[t] - M[t]) * h
    return (F[t[0]] + sum(M[c] for c in t[1:-1]) + E[t[-1]]) * h
T1, T2, T3 = '5', '123.45', '123456.78'
BASE = dict(ASZ=2.5, TXT=2.5, GAP=0.625, TAD=0, JUST=0, TIH=1, TOH=1, SCALE=1, ATFIT=3, TIX=0, SOXD=0, TMOVE=0, TOFL=0)
NOMES = dict(ASZ='DIMASZ', TXT='DIMTXT', GAP='DIMGAP', TAD='DIMTAD', JUST='DIMJUST', TIH='DIMTIH', TOH='DIMTOH', SCALE='DIMSCALE',
             ATFIT='DIMATFIT', TIX='DIMTIX', SOXD='DIMSOXD', TMOVE='DIMTMOVE', TOFL='DIMTOFL')
out = []
man = []
def p(*a): out.append(' '.join(str(x) for x in a))
def n(v): return ('%.6f' % v).rstrip('0').rstrip('.')
def cabecalho(v):
    p('-DIMSTYLE R COTA-8')
    p('DIMEXO 0.625'); p('DIMEXE 1.25'); p('DIMDEC 2'); p('DIMZIN 0'); p('DIMDSEP .')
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
MC = 0.5105729877  # metade da caixa do MTEXT / altura (etapa 4)
def limiares(v, texto, ang=0.0, tih=None):
    """Vãos em que o comportamento muda: parallelo = (St, Sa, St+Sa); não paralelo = (Pt, Sa, Pb+Sa)."""
    sc = v['SCALE']; h = v['TXT'] * sc; g = abs(v['GAP']) * sc; w = largura(texto, h) if texto else 0
    sa = 2 * v['ASZ'] * sc + 2 * g
    tih = v['TIH'] if tih is None else tih
    fi = 0.0 if tih == 0 else ang  # TIH 0 = alinhado; TIH 1 = horizontal (ângulo relativo = ang)
    c = abs(math.cos(math.radians(fi))); s_ = abs(math.sin(math.radians(fi)))
    ma = w / 2 + g; mb = MC * h + g
    if s_ < 1e-9 or c > 0.999999999: return [w + 2 * g, sa, w + 2 * g + sa]
    meia = min(ma / c if c > 1e-12 else 1e99, mb / s_)
    return [2 * (ma * c + mb * s_), sa, 2 * meia + sa]
def varre(v, grupo, texto, tipo='H', ang=0.0, janela=3, passo=0.1, extra=(), so=None):
    """Varre o vão só em torno de cada limiar (±janela passos de 0,1), mais um vão pequeno e um grande."""
    a = 90.0 if tipo == 'V' else ang
    lim = limiares(v, texto, a) if so is None else so
    pts = {round(max(0.5, lim[0] * 0.3), 1), round(max(lim) + 3, 1)}
    for T in lim:
        b = round(T, 1)
        for k in range(-janela, janela + 1): pts.add(round(b + k * passo, 1))
    for e in extra: pts.add(round(e, 2))
    cabecalho(v)
    for L in sorted(x for x in pts if x >= 0.5): dim(v, grupo, tipo, L, texto, ang)
def mk(**kw):
    d = dict(BASE); d.update(kw); return d
def grupo(v, nome, itens):
    cabecalho(v)
    for it in itens: dim(v, nome, **it)

p('FILEDIA 0'); p('CMDDIA 0'); p('OSMODE 0'); p('INSUNITS 4')
for k, nome in NOMES.items(): p(nome, n(BASE[k]))
p('DIMEXO 0.625'); p('DIMEXE 1.25'); p('DIMDEC 2'); p('DIMZIN 0'); p('DIMDSEP .'); p('DIMRND 0'); p('DIMLFAC 1'); p('DIMPOST .')
p('DIMTOL 0'); p('DIMLIM 0'); p('DIMALT 0')
p('-DIMSTYLE S COTA-8')
# --- A: ensaio fino do limiar (passo 0,1; texto digitado de largura fixa)
for t in (T1, T2, T3): varre(mk(), 'A1-' + t, t)
for af in (0, 1, 2): varre(mk(ATFIT=af), 'A1-af%d' % af, T2)
varre(mk(TAD=1), 'A2-tad1', T2)
varre(mk(ASZ=4, GAP=1.5), 'A3-asz4gap1.5', T2)
varre(mk(TXT=5), 'A4-txt5', T2)
varre(mk(GAP=0), 'A5-gap0', T2)
# --- B: comportamento quando não cabe
SP = [2, 8, 13, 20]  # nada cabe; só setas; texto; tudo (T2: St 11,4, Sa 6,25, St+Sa 17,7)
for af in range(4):
    for tix in (0, 1):
        for so in (0, 1):
            grupo(mk(ATFIT=af, TIX=tix, SOXD=so), 'B1-af%d-tix%d-so%d' % (af, tix, so), [dict(tipo='H', L=L, texto=T2) for L in SP])
for tm in (1, 2):
    for af in range(4):
        grupo(mk(ATFIT=af, TMOVE=tm), 'B2-tm%d-af%d' % (tm, af), [dict(tipo='H', L=L, texto=T2) for L in SP])
    grupo(mk(ATFIT=3, TMOVE=tm, TIX=1), 'B2-tm%d-af3-tix1' % tm, [dict(tipo='H', L=L, texto=T2) for L in SP])
grupo(mk(ATFIT=3, TOFL=1), 'B3-tofl1', [dict(tipo='H', L=L, texto=T2) for L in SP])
grupo(mk(ATFIT=1, TOFL=1), 'B3-tofl1-af1', [dict(tipo='H', L=L, texto=T2) for L in SP])
SP5 = [3, 12]
# orientação (TIH x TOH), vários ângulos, ordem trocada
for tih in (0, 1):
    for toh in (0, 1):
        for tm in (0, 1, 2):
            its = []
            for L in SP5:
                its += [dict(tipo='A', L=L, texto=T2, ang=30), dict(tipo='V', L=L, texto=T2), dict(tipo='A', L=L, texto=T2, ang=150),
                        dict(tipo='H', L=L, texto=T2, troca=True)]
            grupo(mk(TIH=tih, TOH=toh, TMOVE=tm), 'B4-tih%d-toh%d-tm%d' % (tih, toh, tm), its)
# DIMTAD e DIMJUST com texto fora
for tad in (0, 1, 2, 3, 4):
    for js in (0, 1, 2):
        its = []
        for L in SP5:
            its += [dict(tipo='H', L=L, texto=T2), dict(tipo='A', L=L, texto=T2, ang=30)]
        grupo(mk(TAD=tad, JUST=js, TIH=0, TOH=0), 'B5-tad%d-js%d' % (tad, js), its)
        if tad in (0, 1) and js in (0, 1): grupo(mk(TAD=tad, JUST=js, TIH=1, TOH=1), 'B5-tad%d-js%d-h' % (tad, js), its)
# escala 2 e outros textos
for af in range(4):
    grupo(mk(SCALE=2, ATFIT=af), 'B6-scale2-af%d' % af, [dict(tipo='H', L=L, texto=T2) for L in [8, 16, 24, 40]])
for t in (T1, T3):
    grupo(mk(ATFIT=3), 'B7-tx' + t, [dict(tipo='H', L=L, texto=t) for L in [2, 6, 10, 20]])
# medida real (sem texto digitado), vão pequeno
grupo(mk(), 'B8-medida', [dict(tipo='H', L=L) for L in [1.5, 5, 9, 13, 17.5, 20]])
# --- C: pendentes da etapa 4: DIMJUST 3 e 4 e DIMTAD 2 e 3 com texto não paralelo (vão grande)
for js in (3, 4):
    for tad in (0, 1, 4):
        for tih in (0, 1):
            its = []
            for a in (0, 30, 90):
                its += [dict(tipo='A', L=100, ang=a), dict(tipo='A', L=100, ang=a, troca=True, lado=-1)]
            grupo(mk(JUST=js, TAD=tad, TIH=tih, TOH=tih), 'C1-js%d-tad%d-tih%d' % (js, tad, tih), its)
for tad in (2, 3):
    for tih in (0, 1):
        its = []
        for a in (0, 30, 90):
            its += [dict(tipo='A', L=100, ang=a), dict(tipo='A', L=100, ang=a, troca=True, lado=-1)]
        grupo(mk(TAD=tad, TIH=tih, TOH=tih), 'C2-tad%d-tih%d' % (tad, tih), its)
# --- D: segunda rodada (limiar com texto não paralelo; TAD 1 com outros ASZ e GAP; DIMTMOVE e pouso do DIMTOH com outros parâmetros)
varre(mk(), 'D1-a30', T2, tipo='A', ang=30)
varre(mk(), 'D1-a60', T2, tipo='A', ang=60, extra=[8.94 + 0.02 * k for k in range(7)])
varre(mk(), 'D1-v', T2, tipo='V')
varre(mk(TAD=1), 'D1-a30-tad1', T2, tipo='A', ang=30)
varre(mk(TIH=0, TOH=0), 'D1-a30-alinhado', T2, tipo='A', ang=30)
# D1b: ATFIT 1 (texto primeiro) com texto não paralelo: o limiar do texto sozinho aparece mesmo com Sa maior
for nome, tp, an in (('a30', 'A', 30), ('a60', 'A', 60), ('v', 'V', 90)):
    varre(mk(ATFIT=1), 'D1-af1-' + nome, T2, tipo=tp, ang=an, janela=2, so=limiares(mk(), T2, an)[:1])
varre(mk(TAD=1, ASZ=4, GAP=1.5), 'D2-tad1-asz4gap1.5', T2)
varre(mk(TAD=1, GAP=0), 'D2-tad1-gap0', T2)
for nome, kw in (('asz4gap1.5', dict(ASZ=4, GAP=1.5)), ('txt5', dict(TXT=5)), ('gap0', dict(GAP=0)), ('scale2', dict(SCALE=2)), ('base', dict())):
    for tm in (1, 2):
        grupo(mk(TMOVE=tm, **kw), 'D3-tm%d-%s' % (tm, nome), [dict(tipo='H', L=L, texto=T2) for L in (2, 6, 10)])
    for tad in (0, 1):
        grupo(mk(TAD=tad, **kw), 'D3-toh-tad%d-%s' % (tad, nome), [dict(tipo='A', L=3, texto=T2, ang=30), dict(tipo='A', L=8, texto=T2, ang=30)])
grupo(mk(), 'D4-pouso', [dict(tipo='A', L=3, texto=T2, ang=270), dict(tipo='A', L=3, texto=T2, ang=210), dict(tipo='V', L=3, texto=T2, troca=True),
                          dict(tipo='A', L=3, texto=T2, ang=90), dict(tipo='A', L=3, texto=T2, ang=30, troca=True), dict(tipo='A', L=8, texto=T2, ang=30, troca=True)])
for tm in (1, 2):
    grupo(mk(TMOVE=tm), 'D4-tm%d-incl' % tm, [dict(tipo='A', L=L, texto=T2, ang=a) for L in (3, 8) for a in (30, 90, 150)])
    grupo(mk(TMOVE=tm, TIH=0, TOH=0), 'D4-tm%d-incl-al' % tm, [dict(tipo='A', L=L, texto=T2, ang=a) for L in (3, 8) for a in (30, 90, 150)])
p('SAVEAS DXF V 2018 16 "C:\\Projetos\\CAD-Consultoria\\testes\\dxf\\autocad-2020-cad8-r2018.dxf"')
p('SAVEAS DXF V 2000 16 "C:\\Projetos\\CAD-Consultoria\\testes\\dxf\\autocad-2020-cad8-r2000.dxf"')
p('QUIT Y')
open(os.path.join(AQUI, 'gerar-autocad-cad8.scr'), 'w', newline='\n').write('\n'.join(out) + '\n')
json.dump(man, open(os.path.join(AQUI, 'cad8-manifesto.json'), 'w'), separators=(',', ':'))
print(len(man), 'cotas')
