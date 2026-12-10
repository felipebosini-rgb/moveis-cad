//! Matemática do conversor, em `f64`: transformações rígidas (placements), vetores e as
//! tolerâncias do conversor. Tudo aqui é puro (não toca o arquivo).
//!
//! As medidas entram já em milímetros (o conversor multiplica pelo fator da unidade do arquivo
//! antes de montar a transformação), e as direções são adimensionais.

/// Tolerância das medidas de obra, em milímetros: 0,1 mm, a mesma de [`modelo::TOLERANCIA_POLIGONO`]
/// com folga para o arredondamento do texto STEP.
pub(crate) const TOLERANCIA_MM: f64 = 0.1;

/// Tolerância para dizer que uma elevação do pavimento confere com o placement (1 mm).
pub(crate) const TOLERANCIA_ELEVACAO_MM: f64 = 1.0;

/// Tolerância angular, como a componente máxima que uma direção pode ter fora do eixo (1e-4
/// rad, ou 0,006°). Um vetor é "vertical" quando as componentes X e Y, depois de normalizado,
/// são ambas no máximo esse valor. Maior que o erro de arredondamento do texto (16 casas), menor
/// que qualquer inclinação de projeto.
pub(crate) const TOLERANCIA_ANGULAR: f64 = 1e-4;
/// Teto de espessura de parede, em milímetros (10 m): acima disso a parede vai para referência.
pub(crate) const TETO_ESPESSURA_MM: f64 = 10_000.0;
/// Teto de altura de parede, em milímetros (100 m): acima disso a parede vai para referência.
pub(crate) const TETO_ALTURA_MM: f64 = 100_000.0;

/// Transformação rígida (rotação e translação) em milímetros, no sistema do mundo do arquivo.
/// `aplicar(p)` dá `r · p + t`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Transformacao {
    /// Matriz de rotação por linhas: as colunas são os eixos locais X, Y e Z no mundo.
    pub r: [[f64; 3]; 3],
    /// Origem do sistema local, no mundo, em mm.
    pub t: [f64; 3],
}

impl Transformacao {
    pub(crate) const IDENTIDADE: Transformacao = Transformacao {
        r: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        t: [0.0, 0.0, 0.0],
    };

    /// Leva um ponto do sistema local para o mundo.
    pub(crate) fn aplicar(&self, p: [f64; 3]) -> [f64; 3] {
        let r = &self.r;
        [
            r[0][0] * p[0] + r[0][1] * p[1] + r[0][2] * p[2] + self.t[0],
            r[1][0] * p[0] + r[1][1] * p[1] + r[1][2] * p[2] + self.t[1],
            r[2][0] * p[0] + r[2][1] * p[1] + r[2][2] * p[2] + self.t[2],
        ]
    }

    /// `self ∘ interna`: primeiro a transformação interna, depois esta. É como um placement
    /// filho (relativo ao pai) vira coordenadas do mundo.
    pub(crate) fn compor(&self, interna: &Transformacao) -> Transformacao {
        let mut r = [[0.0; 3]; 3];
        for (i, linha) in r.iter_mut().enumerate() {
            for (j, c) in linha.iter_mut().enumerate() {
                *c = (0..3).map(|k| self.r[i][k] * interna.r[k][j]).sum();
            }
        }
        Transformacao {
            r,
            t: self.aplicar(interna.t),
        }
    }

    /// O eixo Z local aponta para cima ou para baixo, e o X e o Y ficam na horizontal. Só
    /// assim um corpo de sistema local vira prisma vertical no mundo.
    pub(crate) fn e_vertical(&self) -> bool {
        self.r[2][0].abs() <= TOLERANCIA_ANGULAR && self.r[2][1].abs() <= TOLERANCIA_ANGULAR
    }

    /// Todos os números são finitos.
    pub(crate) fn finita(&self) -> bool {
        self.r.iter().flatten().all(|v| v.is_finite()) && self.t.iter().all(|v| v.is_finite())
    }

    /// Coluna `j` da rotação: o eixo local `j` no mundo.
    pub(crate) fn eixo(&self, j: usize) -> [f64; 3] {
        [self.r[0][j], self.r[1][j], self.r[2][j]]
    }

    /// Gira um vetor (sem a translação): `r · v`.
    pub(crate) fn girar(&self, v: [f64; 3]) -> [f64; 3] {
        let r = &self.r;
        [
            r[0][0] * v[0] + r[0][1] * v[1] + r[0][2] * v[2],
            r[1][0] * v[0] + r[1][1] * v[1] + r[1][2] * v[2],
            r[2][0] * v[0] + r[2][1] * v[1] + r[2][2] * v[2],
        ]
    }
}

/// Produto escalar.
pub(crate) fn produto(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Produto vetorial.
pub(crate) fn cruzado(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// Vetor unitário, ou `None` se o vetor é nulo ou não finito.
pub(crate) fn unitario(v: [f64; 3]) -> Option<[f64; 3]> {
    let m = produto(v, v).sqrt();
    if !(m.is_finite() && m > 0.0) {
        return None;
    }
    Some([v[0] / m, v[1] / m, v[2] / m])
}

/// Se a direção (unitária) é vertical, dentro de [`TOLERANCIA_ANGULAR`].
pub(crate) fn e_vertical_unitario(v: [f64; 3]) -> bool {
    v[0].abs() <= TOLERANCIA_ANGULAR && v[1].abs() <= TOLERANCIA_ANGULAR
}

/// Se dois números de medida de obra (mm) coincidem dentro de [`TOLERANCIA_MM`].
pub(crate) fn proximo(a: f64, b: f64) -> bool {
    (a - b).abs() <= TOLERANCIA_MM
}

/// Limite de sanidade das coordenadas **antes** do deslocamento: 1e12 mm. A origem de um
/// placement que passa disso é recusada. Depois do deslocamento vale o limite do modelo
/// (`modelo::COORDENADA_MAXIMA`, 1e9 mm).
pub(crate) const LIMITE_DE_SANIDADE_MM: f64 = 1.0e12;

/// Além disto, na origem do arquivo (edifício, site ou pavimento), o plano é deslocado (1 km).
pub(crate) const LIMITE_SEM_DESLOCAMENTO_MM: f64 = 1.0e6;

/// Deslocamento do arquivo: subtraído das coordenadas do plano (x, y) e da cota (z) de todos os
/// placements, antes de qualquer conferência de limite. Calculado uma vez, a partir da origem do
/// edifício (`IfcBuilding`), do site ou do primeiro pavimento, no mundo do arquivo.
///
/// Para o PR 3: é `pub` e reexportado em `conversao::Deslocamento`. As malhas de referência
/// (`MalhaLida`, com `origem_mm`) recebem o mesmo deslocamento: `ponto_mm(i) - (x, y, z)` cai sobre
/// a parede nativa. O relatório traz os mesmos números em `deslocamento_mm` e `zero_vertical_mm`.
///
/// Regra: x e y são arredondados ao metro e ficam em zero enquanto a origem está a até 1 km do
/// zero (no plano). z é a cota da origem, sem arredondar: é o zero vertical, então as elevações
/// dos pavimentos são medidas a partir do edifício. Sem `IfcBuilding` nem `IfcSite`, o z é 0 (ver
/// `Contexto::calcular_deslocamento`).
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Deslocamento {
    /// Deslocamento do plano em X, em mm (múltiplo de 1000, ou zero).
    pub x: f64,
    /// Deslocamento do plano em Y, em mm (múltiplo de 1000, ou zero).
    pub y: f64,
    /// Zero vertical, em mm no mundo do arquivo (cota da origem, ou zero).
    pub z: f64,
}

impl Deslocamento {
    /// Deslocamento a partir da origem (mm, no mundo do arquivo). `None` se a origem não é finita
    /// ou passa do limite de sanidade.
    pub fn da_origem(origem: [f64; 3]) -> Option<Deslocamento> {
        if !origem
            .iter()
            .all(|v| v.is_finite() && v.abs() <= LIMITE_DE_SANIDADE_MM)
        {
            return None;
        }
        let no_metro = |v: f64| {
            if v.abs() > LIMITE_SEM_DESLOCAMENTO_MM {
                (v / 1000.0).round() * 1000.0
            } else {
                0.0
            }
        };
        Some(Deslocamento {
            x: no_metro(origem[0]),
            y: no_metro(origem[1]),
            z: origem[2],
        })
    }

    /// Leva uma transformação do mundo do arquivo para o mundo deslocado (só a translação muda).
    pub(crate) fn trasladar(&self, mut m: Transformacao) -> Transformacao {
        m.t[0] -= self.x;
        m.t[1] -= self.y;
        m.t[2] -= self.z;
        m
    }
}

/// Transformação de um placement de eixos 3D (`IfcAxis2Placement3D`): origem, direção de Z e
/// direção de X, já com o fator de mm. Sem Z, vale `(0,0,1)`. Sem X: é a projeção do X global
/// sobre o plano perpendicular a Z (o X de um Z vertical é `(1,0,0)`); se Z for paralelo ao X
/// global, a projeção do Y. Nenhum desses valores é chute: é a regra do IFC para quando o atributo
/// vem vazio.
pub(crate) fn de_eixos_3d(
    origem: [f64; 3],
    eixo_z: Option<[f64; 3]>,
    ref_x: Option<[f64; 3]>,
) -> Option<Transformacao> {
    let z = unitario(eixo_z.unwrap_or([0.0, 0.0, 1.0]))?;
    let x_bruto = match ref_x {
        Some(x) => x,
        None => {
            let projecao = [1.0, 0.0, 0.0];
            let c = produto(projecao, z);
            let p = [
                projecao[0] - c * z[0],
                projecao[1] - c * z[1],
                projecao[2] - c * z[2],
            ];
            if produto(p, p) > 1e-12 {
                p
            } else {
                [0.0, 1.0, 0.0]
            }
        }
    };
    // Ortogonaliza o X contra Z (o RefDirection do arquivo pode não ser perpendicular).
    let c = produto(x_bruto, z);
    let x = unitario([
        x_bruto[0] - c * z[0],
        x_bruto[1] - c * z[1],
        x_bruto[2] - c * z[2],
    ])?;
    let y = cruzado(z, x);
    Some(Transformacao {
        r: [[x[0], y[0], z[0]], [x[1], y[1], z[1]], [x[2], y[2], z[2]]],
        t: origem,
    })
}

/// Transformação de um placement 2D (`IfcAxis2Placement2D`) no plano XY (Z zero).
pub(crate) fn de_eixos_2d(origem: [f64; 2], ref_x: Option<[f64; 2]>) -> Option<Transformacao> {
    let ref_x = ref_x.unwrap_or([1.0, 0.0]);
    let x = unitario([ref_x[0], ref_x[1], 0.0])?;
    let y = [-x[1], x[0], 0.0];
    Some(Transformacao {
        r: [[x[0], y[0], 0.0], [x[1], y[1], 0.0], [0.0, 0.0, 1.0]],
        t: [origem[0], origem[1], 0.0],
    })
}

#[cfg(test)]
mod testes {
    use super::*;

    fn perto(a: [f64; 3], b: [f64; 3]) -> bool {
        (0..3).all(|i| (a[i] - b[i]).abs() < 1e-9)
    }

    #[test]
    fn composicao_aplica_o_filho_antes_do_pai() {
        // Pai: gira 90° em torno de Z e anda (1000, 0, 0). Filho: anda (100, 0, 0).
        let pai = Transformacao {
            r: [[0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
            t: [1000.0, 0.0, 0.0],
        };
        let filho = Transformacao {
            t: [100.0, 0.0, 0.0],
            ..Transformacao::IDENTIDADE
        };
        // O filho leva a origem para (100,0,0); o pai gira para (0,100,0) e soma (1000,0,0).
        let mundo = pai.compor(&filho);
        assert!(perto(mundo.aplicar([0.0, 0.0, 0.0]), [1000.0, 100.0, 0.0]));
        assert!(perto(
            pai.aplicar(filho.aplicar([0.0, 0.0, 0.0])),
            mundo.aplicar([0.0, 0.0, 0.0])
        ));
    }

    #[test]
    fn eixos_3d_sem_x_usam_a_projecao_do_x_global() {
        // Z inclinado: o X sai da projeção de (1,0,0) no plano perpendicular a Z.
        let t = de_eixos_3d([0.0; 3], Some([0.0, 0.0, 2.0]), None).unwrap();
        assert!(perto(t.eixo(2), [0.0, 0.0, 1.0]));
        assert!(perto(t.eixo(0), [1.0, 0.0, 0.0]));
        assert!(perto(t.eixo(1), [0.0, 1.0, 0.0]));
        // Z paralelo a X: o X sai do Y global.
        let t = de_eixos_3d([0.0; 3], Some([1.0, 0.0, 0.0]), None).unwrap();
        assert!(perto(t.eixo(0), [0.0, 1.0, 0.0]));
    }

    #[test]
    fn eixos_3d_ortogonaliza_o_x_do_arquivo() {
        // RefDirection com uma parcela em Z: o X fica só na horizontal.
        let t = de_eixos_3d([0.0; 3], None, Some([1.0, 0.0, 1.0])).unwrap();
        assert!(perto(t.eixo(0), [1.0, 0.0, 0.0]));
        assert!(perto(t.eixo(2), [0.0, 0.0, 1.0]));
    }

    #[test]
    fn direcao_nula_nao_vira_placement() {
        assert!(de_eixos_3d([0.0; 3], Some([0.0, 0.0, 0.0]), None).is_none());
        assert!(unitario([f64::NAN, 0.0, 1.0]).is_none());
    }

    #[test]
    fn vertical_aceita_so_o_que_passa_da_tolerancia_angular() {
        assert!(e_vertical_unitario([0.0, 0.0, -1.0]));
        assert!(!e_vertical_unitario([0.02, 0.0, 0.9998]));
    }

    #[test]
    fn deslocamento_fica_zero_no_plano_perto_da_origem() {
        // A origem a até 1 km do zero não desloca x nem y; a cota z é o zero vertical, sempre.
        let d = Deslocamento::da_origem([999_000.0, -999_000.0, 14_300.0]).unwrap();
        assert_eq!((d.x, d.y, d.z), (0.0, 0.0, 14_300.0));
    }

    #[test]
    fn deslocamento_arredonda_ao_metro_quando_a_origem_esta_longe() {
        let d = Deslocamento::da_origem([538_451_170.0, 6_591_615_320.0, 14_300.0]).unwrap();
        assert_eq!((d.x, d.y, d.z), (538_451_000.0, 6_591_615_000.0, 14_300.0));
    }

    #[test]
    fn origem_fora_da_sanidade_ou_nao_finita_nao_desloca() {
        assert!(Deslocamento::da_origem([2.0e12, 0.0, 0.0]).is_none());
        assert!(Deslocamento::da_origem([0.0, f64::NAN, 0.0]).is_none());
        assert!(Deslocamento::da_origem([0.0, 0.0, f64::INFINITY]).is_none());
    }

    #[test]
    fn trasladar_so_mexe_na_translacao() {
        let d = Deslocamento {
            x: 1000.0,
            y: 2000.0,
            z: 300.0,
        };
        let m = Transformacao {
            r: [[0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
            t: [1500.0, 2500.0, 800.0],
        };
        let t = d.trasladar(m);
        assert_eq!(t.t, [500.0, 500.0, 500.0]);
        assert_eq!(t.r, m.r);
    }
}
