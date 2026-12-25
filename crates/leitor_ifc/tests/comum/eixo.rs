//! IFC sintético para o eixo da parede: cada parede tem o contorno, o placement, os vãos e o
//! `IfcMaterialLayerSetUsage` que o teste pedir. Texto STEP gerado aqui, em mm; nada vem de fora.
//!
//! As medidas do contorno e dos vãos são no referencial da parede (o placement dela), como no IFC.

use std::fmt::Write as _;

use leitor_ifc::{Conversao, OpcoesConversao, OpcoesDoRevit, converter_bytes};
use modelo::{LadoReferencia, Parede};

use super::{aplicar_e_validar, opcoes};

/// Onde fica o `IfcMaterialLayerSetUsage` da parede.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Uso {
    /// Sem associação de material.
    Nenhum,
    /// Na parede, com esta direção (`AXIS1`, `AXIS2` ou `AXIS3`).
    NaParede(&'static str),
    /// No tipo da parede (`IfcWallType`); a parede não tem material.
    NoTipo(&'static str),
    /// No tipo da parede, e a parede tem um `IfcMaterial` só dela.
    NoTipoComMaterialNaParede(&'static str),
    /// Na parede (o primeiro) e no tipo dela (o segundo).
    NaParedeENoTipo(&'static str, &'static str),
    /// A parede tem só o `IfcMaterialLayerSet`, sem o uso (o arquivo não diz o eixo).
    SoAsCamadas,
}

/// Um vão retangular que atravessa a parede, com ou sem porta ou janela.
#[derive(Clone, Copy, Debug)]
pub struct VaoTeste {
    /// Centro do vão no plano da parede (x, y), mm.
    pub centro: (f64, f64),
    /// Medidas do vão em x e em y, mm.
    pub medidas: (f64, f64),
    /// Altura da base do vão acima da base da parede, e altura do vão, mm.
    pub z: f64,
    pub altura: f64,
    /// Preenchimento.
    pub folha: Folha,
}

/// Um vão cujo corpo é uma malha, como a `rvt` grava o furo da janela.
#[derive(Clone, Debug)]
pub struct MalhaTeste {
    /// Pontos no referencial da parede (x, y) e a altura acima da base dela, mm.
    pub pontos: Vec<[f64; 3]>,
    /// Faces, com os índices dos pontos a partir de zero.
    pub faces: Vec<Vec<usize>>,
    /// Grava `IfcTriangulatedFaceSet`, com cada face cortada em triângulos a partir do primeiro ponto dela (só
    /// serve para face convexa). Senão, `IfcPolygonalFaceSet`.
    pub em_triangulos: bool,
    /// Preenchimento.
    pub folha: Folha,
}

impl MalhaTeste {
    /// O perfil `(y, altura)` levado de `x0` a `x1`: o furo de uma parede com o comprimento no X.
    pub fn prisma(perfil: &[(f64, f64)], x0: f64, x1: f64, folha: Folha) -> Self {
        let n = perfil.len();
        let pontos = [x0, x1]
            .iter()
            .flat_map(|x| perfil.iter().map(move |(y, z)| [*x, *y, *z]))
            .collect();
        let mut faces = vec![(0..n).collect(), (n..2 * n).rev().collect()];
        faces.extend((0..n).map(|i| {
            let j = (i + 1) % n;
            vec![j, i, i + n, j + n]
        }));
        Self {
            pontos,
            faces,
            em_triangulos: false,
            folha,
        }
    }

    pub fn em_triangulos(mut self) -> Self {
        self.em_triangulos = true;
        self
    }
}

/// O que preenche o vão.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Folha {
    Nenhuma,
    Janela,
    /// Porta com esta operação; o X local dela gira estes graus em relação ao X da parede.
    Porta(&'static str, f64),
}

/// Uma parede do arquivo sintético.
#[derive(Clone, Debug)]
pub struct ParedeTeste {
    /// Contorno no referencial da parede, sem repetir o primeiro ponto.
    pub contorno: Vec<(f64, f64)>,
    pub altura: f64,
    /// Origem do placement, mm.
    pub origem: (f64, f64),
    /// Direção do X local no mundo, em graus.
    pub graus: f64,
    /// Placement com o Z local para baixo (a parede continua subindo no mundo).
    pub invertida: bool,
    pub uso: Uso,
    /// Representação `Axis` (dois pontos no referencial da parede).
    pub axis: Option<[(f64, f64); 2]>,
    pub vaos: Vec<VaoTeste>,
    pub malhas: Vec<MalhaTeste>,
}

impl ParedeTeste {
    /// Parede de caixa `x0..x1` por `y0..y1`, com 2.700 mm de altura, na origem.
    pub fn caixa(x0: f64, x1: f64, y0: f64, y1: f64) -> Self {
        Self {
            contorno: vec![(x0, y0), (x1, y0), (x1, y1), (x0, y1)],
            altura: 2700.0,
            origem: (0.0, 0.0),
            graus: 0.0,
            invertida: false,
            uso: Uso::Nenhum,
            axis: None,
            vaos: Vec::new(),
            malhas: Vec::new(),
        }
    }

    pub fn com_uso(mut self, uso: Uso) -> Self {
        self.uso = uso;
        self
    }

    pub fn em(mut self, x: f64, y: f64, graus: f64) -> Self {
        self.origem = (x, y);
        self.graus = graus;
        self
    }

    pub fn com_vao(mut self, vao: VaoTeste) -> Self {
        self.vaos.push(vao);
        self
    }

    pub fn com_malha(mut self, malha: MalhaTeste) -> Self {
        self.malhas.push(malha);
        self
    }

    /// A **mesma parede no mundo**, escrita com o placement um quarto de volta adiante: o X do
    /// placement novo é o Y do antigo. É o oráculo dos testes: a parede com a espessura no X tem de
    /// dar o mesmo que esta, que tem o comprimento no X.
    pub fn com_um_quarto_de_volta(&self) -> Self {
        // Com Z para cima, o Y local está a +90° do X no mundo; com Z para baixo, a -90°.
        let giro = if self.invertida { -90.0 } else { 90.0 };
        let r = |(x, y): (f64, f64)| (y, -x);
        Self {
            contorno: self.contorno.iter().copied().map(r).collect(),
            graus: self.graus + giro,
            axis: self.axis.map(|[a, b]| [r(a), r(b)]),
            uso: match self.uso {
                Uso::NaParede("AXIS1") => Uso::NaParede("AXIS2"),
                Uso::NaParede("AXIS2") => Uso::NaParede("AXIS1"),
                // Os outros não são usados com o oráculo.
                outro => outro,
            },
            vaos: self
                .vaos
                .iter()
                .map(|v| VaoTeste {
                    centro: r(v.centro),
                    medidas: (v.medidas.1, v.medidas.0),
                    // O X da porta continua no mesmo lugar no mundo: -90° no referencial novo.
                    folha: match v.folha {
                        Folha::Porta(op, g) => Folha::Porta(op, g - 90.0),
                        outra => outra,
                    },
                    ..*v
                })
                .collect(),
            malhas: self
                .malhas
                .iter()
                .map(|m| MalhaTeste {
                    pontos: m.pontos.iter().map(|p| [p[1], -p[0], p[2]]).collect(),
                    ..m.clone()
                })
                .collect(),
            ..self.clone()
        }
    }

    /// Cantos do contorno no mundo, em mm.
    pub fn cantos_no_mundo(&self) -> Vec<[f64; 2]> {
        let (s, c) = self.graus.to_radians().sin_cos();
        // Com o Z local para baixo, o Y local é o X do mundo girado -90°.
        let y = if self.invertida { (s, -c) } else { (-s, c) };
        self.contorno
            .iter()
            .map(|(a, b)| {
                [
                    self.origem.0 + a * c + b * y.0,
                    self.origem.1 + a * s + b * y.1,
                ]
            })
            .collect()
    }
}

/// GlobalId da parede `i` (a partir de zero) do arquivo.
pub fn guid_da_parede(i: usize) -> String {
    format!("1ParedeEixo{i:011}")
}

/// Um IFC4 (mm) com um pavimento no zero e as paredes dadas.
pub fn ifc_de_paredes(paredes: &[ParedeTeste]) -> Vec<u8> {
    let mut d = String::from(
        "#1=IFCPROJECT('0YvctVUKr0kugbFTf53O9L',$,'p',$,$,$,$,(#3),#2);\n\
#2=IFCUNITASSIGNMENT((#4));\n#4=IFCSIUNIT(*,.LENGTHUNIT.,.MILLI.,.METRE.);\n\
#3=IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-5,#5,$);\n\
#5=IFCAXIS2PLACEMENT3D(#6,$,$);\n#6=IFCCARTESIANPOINT((0.,0.,0.));\n\
#7=IFCDIRECTION((0.,0.,1.));\n#8=IFCDIRECTION((0.,0.,-1.));\n#9=IFCLOCALPLACEMENT($,#5);\n\
#10=IFCBUILDINGSTOREY('1xS3BCk291UvhgP2dvNMKI',$,'Terreo',$,$,#9,$,$,.ELEMENT.,0.);\n",
    );
    let mut nas_paredes = Vec::new();
    for (i, p) in paredes.iter().enumerate() {
        let b = 1000 * (i + 1);
        nas_paredes.push(format!("#{b}"));
        let (s, c) = p.graus.to_radians().sin_cos();
        // Placement e sentido da extrusão: com o Z local para baixo, a parede sobe em -Z.
        let (z, sobe, sinal) = if p.invertida {
            ("#8", "#8", -1.0)
        } else {
            ("$", "#7", 1.0)
        };
        write!(
            d,
            "#{}=IFCCARTESIANPOINT(({:.9},{:.9},0.));\n#{}=IFCDIRECTION(({c:.15},{s:.15},0.));\n\
#{}=IFCAXIS2PLACEMENT3D(#{},{z},#{});\n#{}=IFCLOCALPLACEMENT(#9,#{});\n",
            b + 1,
            p.origem.0,
            p.origem.1,
            b + 2,
            b + 3,
            b + 1,
            b + 2,
            b + 4,
            b + 3
        )
        .expect("texto");
        let mut pontos = Vec::new();
        for (k, (x, y)) in p.contorno.iter().enumerate() {
            writeln!(d, "#{}=IFCCARTESIANPOINT(({x:.9},{y:.9}));", b + 10 + k).expect("texto");
            pontos.push(format!("#{}", b + 10 + k));
        }
        pontos.push(pontos[0].clone());
        write!(
            d,
            "#{}=IFCPOLYLINE(({}));\n#{}=IFCARBITRARYCLOSEDPROFILEDEF(.AREA.,$,#{});\n\
#{}=IFCEXTRUDEDAREASOLID(#{},#5,{sobe},{:.9});\n#{}=IFCSHAPEREPRESENTATION(#3,'Body','SweptSolid',(#{}));\n",
            b + 5,
            pontos.join(","),
            b + 6,
            b + 5,
            b + 7,
            b + 6,
            p.altura,
            b + 8,
            b + 7
        )
        .expect("texto");
        let mut representacoes = format!("#{}", b + 8);
        if let Some([a, f]) = p.axis {
            write!(
                d,
                "#{}=IFCCARTESIANPOINT(({:.9},{:.9}));\n#{}=IFCCARTESIANPOINT(({:.9},{:.9}));\n\
#{}=IFCPOLYLINE((#{},#{}));\n#{}=IFCSHAPEREPRESENTATION(#3,'Axis','Curve2D',(#{}));\n",
                b + 40,
                a.0,
                a.1,
                b + 41,
                f.0,
                f.1,
                b + 42,
                b + 40,
                b + 41,
                b + 43,
                b + 42
            )
            .expect("texto");
            representacoes = format!("#{},{representacoes}", b + 43);
        }
        write!(
            d,
            "#{}=IFCPRODUCTDEFINITIONSHAPE($,$,({representacoes}));\n\
#{b}=IFCWALL('{}',$,'Parede {i}',$,$,#{},#{},$,.STANDARD.);\n",
            b + 9,
            guid_da_parede(i),
            b + 4,
            b + 9
        )
        .expect("texto");
        material(&mut d, b, i, p.uso);
        for (k, v) in p.vaos.iter().enumerate() {
            vao(&mut d, b, i, k, v, sobe, sinal);
        }
        for (k, m) in p.malhas.iter().enumerate() {
            vao_em_malha(&mut d, b, i, k, m, sinal);
        }
    }
    format!(
        "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('ViewDefinition [CoordinationView]'),'2;1');\n\
FILE_NAME('eixo.ifc','2026-01-01T00:00:00',(''),(''),'','Teste','');\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n\
{d}#11=IFCRELCONTAINEDINSPATIALSTRUCTURE('1OnF7j$Fj2cP4Xy3mK4kIj',$,$,$,({}),#10);\n\
ENDSEC;\nEND-ISO-10303-21;\n",
        nas_paredes.join(",")
    )
    .into_bytes()
}

/// O material da parede `i` (registros a partir de `b + 50`).
fn material(d: &mut String, b: usize, i: usize, uso: Uso) {
    let m = b + 50;
    let tipo = m + 10;
    // (alvo, material associado a ele), na ordem do arquivo.
    let na_parede = |e| (b, Some(e));
    let no_tipo = |e| (tipo, Some(e));
    let mut so_material = false;
    let associacoes: Vec<(usize, Option<&str>)> = match uso {
        Uso::Nenhum => return,
        Uso::NaParede(e) => vec![na_parede(e)],
        Uso::NoTipo(e) => vec![no_tipo(e)],
        Uso::NoTipoComMaterialNaParede(e) => {
            so_material = true;
            vec![no_tipo(e)]
        }
        Uso::NaParedeENoTipo(p, t) => vec![no_tipo(t), na_parede(p)],
        Uso::SoAsCamadas => vec![(b, None)],
    };
    write!(
        d,
        "#{m}=IFCMATERIAL('Tijolo',$,$);\n#{}=IFCMATERIALLAYER(#{m},200.,$,$,$,$,$);\n\
#{}=IFCMATERIALLAYERSET((#{}),'Camadas',$);\n",
        m + 1,
        m + 2,
        m + 1
    )
    .expect("texto");
    if so_material {
        writeln!(
            d,
            "#{}=IFCRELASSOCIATESMATERIAL('1MatProprio{i:011}',$,$,$,(#{b}),#{m});",
            m + 3
        )
        .expect("texto");
    }
    for (k, (alvo, direcao)) in associacoes.iter().enumerate() {
        let relacionado = match direcao {
            Some(e) => {
                writeln!(
                    d,
                    "#{}=IFCMATERIALLAYERSETUSAGE(#{},.{e}.,.POSITIVE.,0.,$);",
                    m + 4 + 2 * k,
                    m + 2
                )
                .expect("texto");
                m + 4 + 2 * k
            }
            None => m + 2,
        };
        writeln!(
            d,
            "#{}=IFCRELASSOCIATESMATERIAL('{k}MatDaParede{i:010}',$,$,$,(#{alvo}),#{relacionado});",
            m + 5 + 2 * k
        )
        .expect("texto");
    }
    if associacoes.iter().any(|(alvo, _)| *alvo == tipo) {
        write!(
            d,
            "#{tipo}=IFCWALLTYPE('1TipoParede{i:011}',$,'Tipo',$,$,$,$,$,$,.STANDARD.);\n\
#{}=IFCRELDEFINESBYTYPE('1RelDoTipo_{i:011}',$,$,$,(#{b}),#{tipo});\n",
            tipo + 1
        )
        .expect("texto");
    }
}

/// O vão `k` da parede `i` (registros a partir de `b + 100 + 30 k`).
fn vao(d: &mut String, b: usize, i: usize, k: usize, v: &VaoTeste, sobe: &str, sinal: f64) {
    let o = b + 100 + 30 * k;
    let n = i * 100 + k;
    let (mx, my) = (v.medidas.0 / 2.0, v.medidas.1 / 2.0);
    write!(
        d,
        "#{}=IFCCARTESIANPOINT(({:.9},{:.9},{:.9}));\n#{}=IFCAXIS2PLACEMENT3D(#{},$,$);\n\
#{}=IFCLOCALPLACEMENT(#{},#{});\n",
        o + 1,
        v.centro.0,
        v.centro.1,
        sinal * v.z,
        o + 2,
        o + 1,
        o + 3,
        b + 4,
        o + 2
    )
    .expect("texto");
    for (j, (x, y)) in [(-mx, -my), (mx, -my), (mx, my), (-mx, my)]
        .into_iter()
        .enumerate()
    {
        writeln!(d, "#{}=IFCCARTESIANPOINT(({x:.9},{y:.9}));", o + 4 + j).expect("texto");
    }
    write!(
        d,
        "#{}=IFCPOLYLINE((#{},#{},#{},#{},#{}));\n#{}=IFCARBITRARYCLOSEDPROFILEDEF(.AREA.,$,#{});\n\
#{}=IFCEXTRUDEDAREASOLID(#{},#5,{sobe},{:.9});\n#{}=IFCSHAPEREPRESENTATION(#3,'Body','SweptSolid',(#{}));\n\
#{}=IFCPRODUCTDEFINITIONSHAPE($,$,(#{}));\n\
#{o}=IFCOPENINGELEMENT('1VaoDoEixo_{n:011}',$,'Vao',$,$,#{},#{},$,.OPENING.);\n\
#{}=IFCRELVOIDSELEMENT('1RelDoVao__{n:011}',$,$,$,#{b},#{o});\n",
        o + 8,
        o + 4,
        o + 5,
        o + 6,
        o + 7,
        o + 4,
        o + 9,
        o + 8,
        o + 10,
        o + 9,
        v.altura,
        o + 11,
        o + 10,
        o + 12,
        o + 11,
        o + 3,
        o + 12,
        o + 13
    )
    .expect("texto");
    preencher(d, o, n, v.folha, v.altura, v.medidas.0.max(v.medidas.1));
}

/// A face em leque, a partir de um canto que enxergue todos os outros: de um canto qualquer, a face que não é
/// convexa sairia com triângulo dobrado.
fn triangulos_da_face(pontos: &[[f64; 3]], face: &[usize]) -> Vec<[usize; 3]> {
    let normal = |[a, b, c]: [usize; 3]| {
        let v = |i: usize| -> [f64; 3] { std::array::from_fn(|k| pontos[i][k] - pontos[a][k]) };
        let (u, w) = (v(b), v(c));
        [
            u[1] * w[2] - u[2] * w[1],
            u[2] * w[0] - u[0] * w[2],
            u[0] * w[1] - u[1] * w[0],
        ]
    };
    let mesmo_lado = |p: [f64; 3], q: [f64; 3]| p.iter().zip(q).map(|(a, b)| a * b).sum::<f64>();
    (0..face.len())
        .map(|inicio| {
            let mut f = face.to_vec();
            f.rotate_left(inicio);
            (2..f.len())
                .map(|j| [f[0], f[j - 1], f[j]])
                .collect::<Vec<_>>()
        })
        .find(|leque| {
            let total = leque
                .iter()
                .map(|t| normal(*t))
                .fold([0.0; 3], |s, n| std::array::from_fn(|k| s[k] + n[k]));
            leque.iter().all(|t| mesmo_lado(normal(*t), total) > 1.0)
        })
        .expect("nenhum canto enxerga a face inteira")
}

/// O vão em malha `k` da parede `i`, com o placement da parede.
fn vao_em_malha(d: &mut String, b: usize, i: usize, k: usize, m: &MalhaTeste, sinal: f64) {
    let o = 1_000_000 + 10_000 * i + 1_000 * k;
    let n = i * 100 + 50 + k;
    let lista = |itens: Vec<String>| itens.join(",");
    let pontos = lista(
        m.pontos
            .iter()
            .map(|[x, y, z]| format!("({x:.9},{y:.9},{:.9})", sinal * z))
            .collect(),
    );
    let indices = |f: &[usize]| {
        let f = f.iter().map(|i| (i + 1).to_string()).collect();
        format!("({})", lista(f))
    };
    writeln!(
        d,
        "#{}=IFCLOCALPLACEMENT(#{},#5);\n#{}=IFCCARTESIANPOINTLIST3D(({pontos}));",
        o + 3,
        b + 4,
        o + 4
    )
    .expect("texto");
    if m.em_triangulos {
        let triangulos = m
            .faces
            .iter()
            .flat_map(|f| triangulos_da_face(&m.pontos, f))
            .map(|t| indices(&t))
            .collect();
        writeln!(
            d,
            "#{}=IFCTRIANGULATEDFACESET(#{},$,.T.,({}),$);",
            o + 5,
            o + 4,
            lista(triangulos)
        )
        .expect("texto");
    } else {
        for (j, f) in m.faces.iter().enumerate() {
            let face = o + 100 + j;
            writeln!(d, "#{face}=IFCINDEXEDPOLYGONALFACE({});", indices(f)).expect("texto");
        }
        let faces = (0..m.faces.len()).map(|j| format!("#{}", o + 100 + j));
        writeln!(
            d,
            "#{}=IFCPOLYGONALFACESET(#{},.T.,({}),$);",
            o + 5,
            o + 4,
            lista(faces.collect())
        )
        .expect("texto");
    }
    write!(
        d,
        "#{}=IFCSHAPEREPRESENTATION(#3,'Body','Tessellation',(#{}));\n\
#{}=IFCPRODUCTDEFINITIONSHAPE($,$,(#{}));\n\
#{o}=IFCOPENINGELEMENT('{}',$,'Vao em malha',$,$,#{},#{},$,.OPENING.);\n\
#{}=IFCRELVOIDSELEMENT('1RelDoVao__{n:011}',$,$,$,#{b},#{o});\n",
        o + 11,
        o + 5,
        o + 12,
        o + 11,
        guid_do_vao_em_malha(i, k),
        o + 3,
        o + 12,
        o + 13
    )
    .expect("texto");
    preencher(d, o, n, m.folha, 1000.0, 1000.0);
}

/// GlobalId do vão em malha `k` da parede `i`.
pub fn guid_do_vao_em_malha(i: usize, k: usize) -> String {
    format!("1VaoDoEixo_{:011}", i * 100 + 50 + k)
}

/// GlobalId da janela que preenche o vão em malha `k` da parede `i`.
pub fn guid_da_janela_da_malha(i: usize, k: usize) -> String {
    format!("1Janela____{:011}", i * 100 + 50 + k)
}

/// A porta ou janela `n` do vão `o`, cujo placement é o registro `o + 3`.
fn preencher(d: &mut String, o: usize, n: usize, folha: Folha, altura: f64, largura: f64) {
    let folha = match folha {
        Folha::Nenhuma => return,
        Folha::Janela => format!(
            "#{}=IFCWINDOW('1Janela____{n:011}',$,'Janela',$,$,#{},$,$,{:.1},{:.1},.WINDOW.,$,$);\n",
            o + 14,
            o + 3,
            altura,
            largura
        ),
        Folha::Porta(operacao, graus) => {
            let (s, c) = graus.to_radians().sin_cos();
            format!(
                "#{}=IFCDIRECTION(({c:.15},{s:.15},0.));\n#{}=IFCAXIS2PLACEMENT3D(#6,$,#{});\n\
#{}=IFCLOCALPLACEMENT(#{},#{});\n\
#{}=IFCDOOR('1Porta_____{n:011}',$,'Porta',$,$,#{},$,$,{:.1},{:.1},.DOOR.,.{operacao}.,$);\n",
                o + 15,
                o + 16,
                o + 15,
                o + 17,
                o + 3,
                o + 16,
                o + 14,
                o + 17,
                altura,
                largura
            )
        }
    };
    d.push_str(&folha);
    writeln!(
        d,
        "#{}=IFCRELFILLSELEMENT('1RelDaFolha{n:011}',$,$,$,#{o},#{});",
        o + 18,
        o + 14
    )
    .expect("texto");
}

/// Converte com as opções do Revit dadas, e confere que o resultado entra num projeto válido.
pub fn converter_com(ifc: Vec<u8>, revit: OpcoesDoRevit) -> Conversao {
    let oc = OpcoesConversao {
        leituras_simultaneas_maximas: usize::MAX,
        revit,
        ..OpcoesConversao::default()
    };
    let c = converter_bytes(ifc, &opcoes(false), &oc).expect("converter");
    aplicar_e_validar("parede sintética", &c).expect("aplicar e validar");
    c
}

/// A única parede nativa da conversão.
pub fn unica(c: &Conversao) -> &Parede {
    assert_eq!(c.paredes.len(), 1, "{:?}", c.avisos);
    &c.paredes[0].1
}

/// Comprimento do eixo, mm.
pub fn comprimento(p: &Parede) -> f64 {
    (p.fim.x - p.inicio.x).hypot(p.fim.y - p.inicio.y)
}

pub fn perto(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-5
}

/// Quantos avisos com este código.
pub fn avisos(c: &Conversao, codigo: &str) -> usize {
    c.avisos.iter().filter(|a| a.codigo == codigo).count()
}

/// Os quatro cantos da parede do modelo, no mundo.
pub fn cantos(p: &Parede) -> Vec<[f64; 2]> {
    let l = comprimento(p);
    let u = [(p.fim.x - p.inicio.x) / l, (p.fim.y - p.inicio.y) / l];
    let e = p.espessura;
    let (lo, hi) = match p.lado_referencia {
        LadoReferencia::Centro => (-e / 2.0, e / 2.0),
        LadoReferencia::Esquerdo => (-e, 0.0),
        LadoReferencia::Direito => (0.0, e),
    };
    [(0.0, lo), (l, lo), (l, hi), (0.0, hi)]
        .iter()
        .map(|(s, n)| {
            [
                p.inicio.x + s * u[0] - n * u[1],
                p.inicio.y + s * u[1] + n * u[0],
            ]
        })
        .collect()
}

/// Compara as paredes e as aberturas de duas conversões, campo a campo.
pub fn mesma_conversao(a: &Conversao, b: &Conversao, caso: &str) {
    assert_eq!(a.paredes.len(), b.paredes.len(), "{caso}: paredes");
    for ((ia, p), (ib, q)) in a.paredes.iter().zip(&b.paredes) {
        assert_eq!(ia, ib, "{caso}");
        assert!(
            perto(p.inicio.x, q.inicio.x)
                && perto(p.inicio.y, q.inicio.y)
                && perto(p.fim.x, q.fim.x)
                && perto(p.fim.y, q.fim.y)
                && perto(p.espessura, q.espessura)
                && perto(p.altura, q.altura)
                && p.lado_referencia == q.lado_referencia,
            "{caso}:\n{p:?}\n{q:?}"
        );
    }
    assert_eq!(a.aberturas.len(), b.aberturas.len(), "{caso}: aberturas");
    for ((ia, p), (ib, q)) in a.aberturas.iter().zip(&b.aberturas) {
        assert_eq!((ia, p.parede, p.tipo), (ib, q.parede, q.tipo), "{caso}");
        assert!(
            perto(p.posicao, q.posicao)
                && perto(p.largura, q.largura)
                && perto(p.altura, q.altura)
                && perto(p.peitoril, q.peitoril)
                && p.sentido == q.sentido
                && p.detalhe == q.detalhe,
            "{caso}:\n{p:?}\n{q:?}"
        );
    }
    assert_eq!(a.avisos, b.avisos, "{caso}: avisos");
    assert_eq!(a.relatorio.contagens, b.relatorio.contagens, "{caso}");
}

/// Troca um trecho que tem de aparecer uma vez só no arquivo.
pub fn trocar(ifc: String, de: &str, para: &str) -> String {
    assert_eq!(ifc.matches(de).count(), 1, "{de}");
    ifc.replacen(de, para, 1)
}
