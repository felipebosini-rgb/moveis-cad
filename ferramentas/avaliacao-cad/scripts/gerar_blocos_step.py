"""Gera um STEP AP214 com N blocos retangulares (B-rep fechado, mm), para testes de desempenho.

Uso: python3 -I gerar_blocos_step.py <saida.step> <n_blocos>

Cada bloco tem 60 x 40 x 18 mm e fica numa grade com passo de 100 mm. A topologia é a mesma do
bloco escrito à mão (6 faces planas, 12 arestas, 8 vértices). Não é ferragem real: é um proxy de
volume de entidades, para medir tempo e memória por tamanho de arquivo.
"""
import sys

ARESTAS = [(0, 1), (1, 2), (2, 3), (3, 0), (4, 5), (5, 6), (6, 7), (7, 4), (0, 4), (1, 5), (2, 6), (3, 7)]
VERTS = [(0, 0, 0), (60, 0, 0), (60, 40, 0), (0, 40, 0), (0, 0, 18), (60, 0, 18), (60, 40, 18), (0, 40, 18)]
# (normal, origem do plano, eixo x, laço: [(índice da aresta, sentido)])
FACES = [
    ((0, 0, -1), (0, 0, 0), (1, 0, 0), [(0, False), (3, False), (2, False), (1, False)]),
    ((0, 0, 1), (0, 0, 18), (1, 0, 0), [(4, True), (5, True), (6, True), (7, True)]),
    ((0, -1, 0), (0, 0, 0), (1, 0, 0), [(0, True), (9, True), (4, False), (8, False)]),
    ((1, 0, 0), (60, 0, 0), (0, 1, 0), [(1, True), (10, True), (5, False), (9, False)]),
    ((0, 1, 0), (0, 40, 0), (-1, 0, 0), [(2, True), (11, True), (6, False), (10, False)]),
    ((-1, 0, 0), (0, 0, 0), (0, -1, 0), [(3, True), (8, True), (7, False), (11, False)]),
]


class Modelo:
    """Entidades com id reservado antes do conteúdo: referências para a frente ficam certas."""

    def __init__(self):
        self.linhas = {}
        self.proximo = 0

    def reserva(self):
        self.proximo += 1
        return self.proximo

    def define(self, texto, idx=None):
        idx = idx if idx is not None else self.reserva()
        self.linhas[idx] = texto
        return idx

    def ref(self, texto):
        return self.define(texto)

    def escreve(self, saida):
        partes = ["ISO-10303-21;", "HEADER;",
                  "FILE_DESCRIPTION(('Blocos sinteticos para medir desempenho'),'2;1');",
                  "FILE_NAME('blocos.step','2026-12-09T00:00:00',('avaliacao'),('avaliacao'),'gerar_blocos_step.py','','');",
                  "FILE_SCHEMA(('AUTOMOTIVE_DESIGN { 1 0 10303 214 1 1 1 1 }'));", "ENDSEC;", "DATA;"]
        for i in sorted(self.linhas):
            partes.append(f"#{i}={self.linhas[i]};")
        partes += ["ENDSEC;", "END-ISO-10303-21;"]
        with open(saida, "w", encoding="utf-8") as f:
            f.write("\n".join(partes) + "\n")
        return len(self.linhas)


def main():
    if len(sys.argv) != 3:
        print(__doc__)
        return 2
    saida, n = sys.argv[1], int(sys.argv[2])
    m = Modelo()
    prod, ctx_prod, app = m.reserva(), m.reserva(), m.reserva()
    m.define(f"PRODUCT('blocos','blocos','',(#{ctx_prod}))", prod)
    m.define(f"PRODUCT_CONTEXT('',#{app},'mechanical')", ctx_prod)
    m.define("APPLICATION_CONTEXT('automotive design')", app)
    m.ref(f"APPLICATION_PROTOCOL_DEFINITION('international standard','automotive_design',2001,#{app})")
    pdf = m.ref(f"PRODUCT_DEFINITION_FORMATION_WITH_SPECIFIED_SOURCE('','',#{prod},.NOT_KNOWN.)")
    pdc = m.ref(f"PRODUCT_DEFINITION_CONTEXT('part definition',#{app},'design')")
    pd = m.ref(f"PRODUCT_DEFINITION('design','',#{pdf},#{pdc})")
    pds = m.ref(f"PRODUCT_DEFINITION_SHAPE('','',#{pd})")
    rep = m.reserva()
    m.ref(f"SHAPE_DEFINITION_REPRESENTATION(#{pds},#{rep})")
    unidade = m.ref("(LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.MILLI.,.METRE.))")
    ang = m.ref("(NAMED_UNIT(*) PLANE_ANGLE_UNIT() SI_UNIT($,.RADIAN.))")
    sol = m.ref("(NAMED_UNIT(*) SI_UNIT($,.STERADIAN.) SOLID_ANGLE_UNIT())")
    unc = m.ref(f"UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(0.001),#{unidade},'distance_accuracy_value','')")
    ctx = m.ref(f"(GEOMETRIC_REPRESENTATION_CONTEXT(3) GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((#{unc})) GLOBAL_UNIT_ASSIGNED_CONTEXT((#{unidade},#{ang},#{sol})) REPRESENTATION_CONTEXT('ID1','3D'))")
    dirs = {}
    for v, t in [((1, 0, 0), "1.,0.,0."), ((0, 1, 0), "0.,1.,0."), ((0, 0, 1), "0.,0.,1."),
                 ((-1, 0, 0), "-1.,0.,0."), ((0, -1, 0), "0.,-1.,0."), ((0, 0, -1), "0.,0.,-1.")]:
        dirs[v] = m.ref(f"DIRECTION('',({t}))")
    origem_global = m.ref("CARTESIAN_POINT('',(0.,0.,0.))")
    eixo_global = m.ref(f"AXIS2_PLACEMENT_3D('',#{origem_global},#{dirs[(0, 0, 1)]},#{dirs[(1, 0, 0)]})")
    solidos = []
    cols = max(1, int(n ** 0.5) + 1)
    for k in range(n):
        ox, oy = (k % cols) * 100.0, (k // cols) * 100.0
        pts = [m.ref(f"CARTESIAN_POINT('',({ox + x:.1f},{oy + y:.1f},{z:.1f}))") for (x, y, z) in VERTS]
        vtx = [m.ref(f"VERTEX_POINT('',#{p})") for p in pts]
        ed = []
        for (a, b) in ARESTAS:
            d = tuple(VERTS[b][i] - VERTS[a][i] for i in range(3))
            mag = sum(abs(c) for c in d)
            u = tuple(c // mag for c in d)
            vec = m.ref(f"VECTOR('',#{dirs[u]},{float(mag):.1f})")
            lin = m.ref(f"LINE('',#{pts[a]},#{vec})")
            ed.append(m.ref(f"EDGE_CURVE('',#{vtx[a]},#{vtx[b]},#{lin},.T.)"))
        bnds = []
        for (_nrm, _org, _xd, laco) in FACES:
            oe = [m.ref(f"ORIENTED_EDGE('',*,*,#{ed[i]},{'.T.' if s else '.F.'})") for (i, s) in laco]
            lp = m.ref("EDGE_LOOP('',(%s))" % ",".join(f"#{o}" for o in oe))
            bnds.append(m.ref(f"FACE_OUTER_BOUND('',#{lp},.T.)"))
        faces = []
        for (nrm, org, xd, _laco), bnd in zip(FACES, bnds):
            o = m.ref(f"CARTESIAN_POINT('',({ox + org[0]:.1f},{oy + org[1]:.1f},{org[2]:.1f}))")
            eixo = m.ref(f"AXIS2_PLACEMENT_3D('',#{o},#{dirs[nrm]},#{dirs[xd]})")
            pl = m.ref(f"PLANE('',#{eixo})")
            faces.append(m.ref(f"ADVANCED_FACE('',(#{bnd}),#{pl},.T.)"))
        casca = m.ref("CLOSED_SHELL('',(%s))" % ",".join(f"#{f}" for f in faces))
        solidos.append(m.ref(f"MANIFOLD_SOLID_BREP('bloco{k}',#{casca})"))
    m.define(f"ADVANCED_BREP_SHAPE_REPRESENTATION('',({','.join('#%d' % s for s in solidos + [eixo_global])}),#{ctx})", rep)
    total = m.escreve(saida)
    print(f"gravado {saida}: {n} blocos, {total} entidades")
    return 0


if __name__ == "__main__":
    sys.exit(main())
