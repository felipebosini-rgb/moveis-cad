//! Busca da direção de espessura de uma chapa.
//!
//! A classificação dos triângulos em relação a uma direção usa critérios LINEARES
//! (em mm), que são estáveis com triângulos finos e ruído de f32: um triângulo é
//! "paralelo" quando sua extensão ao longo da direção cabe na tolerância linear e é
//! "lateral" quando, projetado no plano perpendicular, sua menor altura cabe nela.
//! A tolerância angular só serve para agrupar normais candidatas.

use super::grade::Grade;
use super::vetor::{
    Vetor3, canonizar, celula, comparar_total, cruz, escala, normalizar, ponto, soma, sub,
    vizinhas_proximas,
};
use super::{Tol, Util};

/// Máximo de direções efetivamente testadas (as de maior área acumulada).
const MAX_DIRECOES: usize = 64;
/// Menor lado de célula para agrupar normais (evita divisão por ~0 com tol. angular 0).
const LADO_MINIMO_NORMAIS: f64 = 1e-6;

/// Classificação de um triângulo em relação a uma direção de espessura.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Classe {
    /// Face paralela no plano mínimo (h0).
    Plano0,
    /// Face paralela no plano máximo (h1).
    Plano1,
    /// Face paralela em plano intermediário (rebaixo, degrau).
    Intermediaria,
    /// Face perpendicular à direção (lateral).
    Lateral,
    /// Lasca que não é paralela nem lateral: não reprova a direção, só entra nas
    /// alturas e no casco.
    Ignorada,
}

/// Resultado de testar uma direção que serve.
#[derive(Debug)]
pub(super) struct Analise {
    pub direcao: Vetor3,
    pub h0: f64,
    pub h1: f64,
    pub area_h0: f64,
    pub area_h1: f64,
    pub tem_intermediaria: bool,
    /// Uma classe por triângulo útil, na mesma ordem de `uteis`.
    pub classes: Vec<Classe>,
}

impl Analise {
    pub(super) fn espessura(&self) -> f64 {
        self.h1 - self.h0
    }
}

struct Grupo {
    representante: Vetor3,
    canonico: Vetor3,
    soma: Vetor3,
    area: f64,
}

/// Agrupa normais a menos de sinal, dentro da tolerância angular, devolvendo para
/// cada grupo o representante (a normal do primeiro triângulo, o de maior área, pois
/// `uteis` vem ordenado), a soma ponderada pela área e a área acumulada.
///
/// A busca usa uma grade sobre a esfera unitária (células do tamanho da tolerância),
/// então o custo é linear no número de triângulos e nenhum grupo é descartado: o
/// resultado não depende de limites nem da ordem de entrada. Lascas não votam.
fn agrupar_normais(uteis: &[Util<'_>], tol: &Tol) -> Vec<Grupo> {
    let lado = (tol.angular_rad * 8.0).max(LADO_MINIMO_NORMAIS);
    let mut grupos: Vec<Grupo> = Vec::new();
    let mut grade = Grade::nova(uteis.len());
    for u in uteis.iter().filter(|u| !u.lasca) {
        let mut melhor: Option<(usize, f64)> = None;
        for c in vizinhas_proximas(u.normal, lado, tol.angular_rad) {
            for g in grade.valores(c) {
                let cos = ponto(u.normal, grupos[g].representante).abs();
                let melhora = match melhor {
                    None => true,
                    Some((mg, mc)) => cos > mc || (cos == mc && g < mg),
                };
                if cos >= tol.cos_angular && melhora {
                    melhor = Some((g, cos));
                }
            }
        }
        match melhor {
            Some((g, _)) => {
                let grupo = &mut grupos[g];
                let sinal = if ponto(u.normal, grupo.representante) < 0.0 {
                    -1.0
                } else {
                    1.0
                };
                grupo.soma = soma(grupo.soma, escala(u.normal, sinal * u.area));
                grupo.area += u.area;
            }
            None => {
                let indice = grupos.len();
                // Registra o grupo também na célula da normal oposta (a direção vale
                // a menos de sinal).
                let oposta = escala(u.normal, -1.0);
                grade.inserir(celula(u.normal, lado), indice);
                grade.inserir(celula(oposta, lado), indice);
                grupos.push(Grupo {
                    representante: u.normal,
                    canonico: u.normal_canonica,
                    soma: escala(u.normal, u.area),
                    area: u.area,
                });
            }
        }
    }
    grupos
}

/// Direções candidatas: a normal média de cada grupo de normais, das de maior área
/// acumulada para as de menor, no máximo [`MAX_DIRECOES`], cada uma canonizada.
pub(super) fn direcoes_candidatas(uteis: &[Util<'_>], tol: &Tol) -> Vec<Vetor3> {
    let mut grupos = agrupar_normais(uteis, tol);
    let ordem = |a: &Grupo, b: &Grupo| {
        b.area
            .total_cmp(&a.area)
            .then_with(|| comparar_total(a.canonico, b.canonico))
    };
    if grupos.len() > MAX_DIRECOES {
        // Só as maiores importam: evita ordenar milhões de grupos de uma esfera.
        grupos.select_nth_unstable_by(MAX_DIRECOES - 1, ordem);
        grupos.truncate(MAX_DIRECOES);
    }
    grupos.sort_by(ordem);
    grupos
        .iter()
        .filter_map(|g| normalizar(g.soma).map(canonizar))
        .collect()
}

/// Altura mínima do triângulo projetado no plano perpendicular a `d` (a "largura"
/// que ele tem vista ao longo de `d`). Zero se o triângulo projeta num ponto.
fn altura_projetada_minima(posicoes: &[Vetor3; 3], d: Vetor3) -> f64 {
    let projetar = |e: Vetor3| sub(e, escala(d, ponto(e, d)));
    let e1 = projetar(sub(posicoes[1], posicoes[0]));
    let e2 = projetar(sub(posicoes[2], posicoes[0]));
    let e3 = sub(e2, e1);
    let maior = ponto(e1, e1).max(ponto(e2, e2)).max(ponto(e3, e3)).sqrt();
    if maior > 0.0 {
        let n = cruz(e1, e2);
        ponto(n, n).sqrt() / maior
    } else {
        0.0
    }
}

/// Mínimo, máximo e média das alturas (projeção em `d`) dos três vértices.
fn alturas(posicoes: &[Vetor3; 3], d: Vetor3) -> (f64, f64, f64) {
    let h = posicoes.map(|p| ponto(p, d));
    (
        h[0].min(h[1]).min(h[2]),
        h[0].max(h[1]).max(h[2]),
        (h[0] + h[1] + h[2]) / 3.0,
    )
}

/// Classificação preliminar, antes de conhecer os planos externos.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Previa {
    Paralelo,
    Lateral,
    Ignorado,
}

/// Testa se `d` serve como direção de espessura. Todo triângulo que não é lasca
/// precisa ser paralelo ou lateral (critério linear); a espessura tem de passar da
/// tolerância linear; precisa haver área de face paralela nos dois planos externos e
/// alguma face lateral; a área de faces em planos intermediários não pode passar da
/// menor das áreas externas e a menor área externa tem de ser pelo menos metade da
/// maior (senão é uma montagem, uma bandeja ou um corpo com degraus, não uma chapa).
/// Sai cedo no primeiro triângulo que falha.
pub(super) fn analisar(uteis: &[Util<'_>], d: Vetor3, tol: &Tol) -> Option<Analise> {
    let (previas, h0, h1) = classificar_previas(uteis, d, tol)?;
    let mut classes = Vec::with_capacity(uteis.len());
    let (mut area_h0, mut area_h1, mut area_intermediaria) = (0.0, 0.0, 0.0);
    let mut laterais = 0usize;
    let mut tem_intermediaria = false;
    for (u, previa) in uteis.iter().zip(&previas) {
        let classe = match previa {
            Previa::Lateral => {
                laterais += 1;
                Classe::Lateral
            }
            Previa::Ignorado => Classe::Ignorada,
            Previa::Paralelo => {
                let (_, _, media) = alturas(&u.tri.posicoes, d);
                if (media - h0).abs() <= tol.linear {
                    area_h0 += u.area;
                    Classe::Plano0
                } else if (media - h1).abs() <= tol.linear {
                    area_h1 += u.area;
                    Classe::Plano1
                } else {
                    area_intermediaria += u.area;
                    tem_intermediaria = true;
                    Classe::Intermediaria
                }
            }
        };
        classes.push(classe);
    }
    if !(area_h0 > 0.0 && area_h1 > 0.0 && laterais > 0) {
        return None;
    }
    let (menor, maior) = (area_h0.min(area_h1), area_h0.max(area_h1));
    if area_intermediaria > menor || menor / maior < 0.5 {
        return None;
    }
    Some(Analise {
        direcao: d,
        h0,
        h1,
        area_h0,
        area_h1,
        tem_intermediaria,
        classes,
    })
}

/// Primeira etapa de [`analisar`]: cada triângulo é paralelo, lateral ou (lasca)
/// ignorado, e a espessura passa da tolerância linear. Barata e com saída cedo;
/// serve também para descartar direções antes de remover duplicatas.
pub(super) fn direcao_serve_geometricamente(uteis: &[Util<'_>], d: Vetor3, tol: &Tol) -> bool {
    classificar_previas(uteis, d, tol).is_some()
}

fn classificar_previas(
    uteis: &[Util<'_>],
    d: Vetor3,
    tol: &Tol,
) -> Option<(Vec<Previa>, f64, f64)> {
    let mut h0 = f64::INFINITY;
    let mut h1 = f64::NEG_INFINITY;
    let mut previas = Vec::with_capacity(uteis.len());
    for u in uteis {
        let (minimo, maximo, _) = alturas(&u.tri.posicoes, d);
        h0 = h0.min(minimo);
        h1 = h1.max(maximo);
        let previa = if maximo - minimo <= tol.linear {
            Previa::Paralelo
        } else if altura_projetada_minima(&u.tri.posicoes, d) <= tol.linear {
            Previa::Lateral
        } else if u.lasca {
            Previa::Ignorado
        } else {
            return None;
        };
        previas.push(previa);
    }
    let espessura = h1 - h0;
    if !espessura.is_finite() || espessura <= tol.linear {
        return None;
    }

    Some((previas, h0, h1))
}

/// Base ortonormal `(a, b)` do plano perpendicular a `d`, com `(a, b, d)` à direita.
/// `a` é o eixo canônico menos alinhado com `d`, projetado no plano.
pub(super) fn base_do_plano(d: Vetor3) -> Option<(Vetor3, Vetor3)> {
    let mut indice = 0;
    for i in 1..3 {
        if d[i].abs() < d[indice].abs() {
            indice = i;
        }
    }
    let mut auxiliar = [0.0; 3];
    auxiliar[indice] = 1.0;
    let a = normalizar(sub(auxiliar, escala(d, ponto(auxiliar, d))))?;
    let b = normalizar(cruz(d, a))?;
    Some((a, b))
}

#[cfg(test)]
mod testes {
    use super::super::preparo::preparar;
    use super::*;
    use crate::candidatas::{Tolerancias, Triangulo};

    #[test]
    fn base_do_plano_e_ortonormal() {
        for d in [
            [0.0, 0.0, 1.0],
            [0.0, 1.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.6, 0.0, 0.8],
            [0.48, 0.6, 0.64],
        ] {
            let (a, b) = base_do_plano(d).expect("base");
            assert!(ponto(a, d).abs() < 1e-12);
            assert!(ponto(b, d).abs() < 1e-12);
            assert!(ponto(a, b).abs() < 1e-12);
            assert!((ponto(a, a) - 1.0).abs() < 1e-12);
            assert!((ponto(b, b) - 1.0).abs() < 1e-12);
        }
    }

    #[test]
    fn base_do_plano_recusa_direcao_nula() {
        assert!(base_do_plano([0.0, 0.0, 0.0]).is_none());
    }

    /// Triângulo cuja normal está a `graus` de +z, girado em torno de x.
    fn triangulo_inclinado(graus: f64) -> Triangulo {
        let (s, c) = graus.to_radians().sin_cos();
        // Aresta ao longo de x e aresta no plano yz girada em torno de x.
        Triangulo {
            posicoes: [[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [0.0, c * 10.0, s * 10.0]],
            uvs: None,
            uv_para_veio: true,
            material: None,
        }
    }

    fn contar_grupos(graus: &[f64], tolerancia_angular: f64) -> usize {
        // Cada triângulo vai para um lugar diferente, para não virar duplicata.
        let triangulos: Vec<Triangulo> = graus
            .iter()
            .enumerate()
            .map(|(i, g)| {
                let t = triangulo_inclinado(*g);
                Triangulo {
                    posicoes: t.posicoes.map(|p| [p[0] + 100.0 * i as f64, p[1], p[2]]),
                    ..t
                }
            })
            .collect();
        let tol = Tol::nova(&Tolerancias {
            angular_graus: tolerancia_angular,
            ..Tolerancias::default()
        })
        .expect("tolerâncias válidas");
        let uteis = preparar(&triangulos, &tol).expect("malha válida");
        agrupar_normais(&uteis, &tol).len()
    }

    #[test]
    fn limite_da_tolerancia_angular_no_agrupamento() {
        // Normais a 0,04 grau agrupam com tolerância de 0,05; a 0,06 não.
        assert_eq!(contar_grupos(&[0.0, 0.04], 0.05), 1);
        assert_eq!(contar_grupos(&[0.0, 0.06], 0.05), 2);
        // Com tolerância maior, agrupa de novo.
        assert_eq!(contar_grupos(&[0.0, 0.06], 0.1), 1);
        // Tolerância zero: só normais idênticas.
        assert_eq!(contar_grupos(&[0.0, 0.0], 0.0), 1);
        assert_eq!(contar_grupos(&[0.0, 0.001], 0.0), 2);
    }

    #[test]
    fn agrupamento_ignora_o_sinal_da_normal() {
        let a = triangulo_inclinado(0.0);
        let b = Triangulo {
            posicoes: [a.posicoes[0], a.posicoes[2], a.posicoes[1]],
            ..a
        };
        let triangulos = [a, b];
        let tol = Tol::nova(&Tolerancias::default()).expect("tolerâncias");
        let uteis = preparar(&triangulos, &tol).expect("malha válida");
        // São o mesmo triângulo com sentido invertido: duplicata removida, 1 grupo.
        assert_eq!(agrupar_normais(&uteis, &tol).len(), 1);
        // Com um deslocamento, deixam de ser duplicatas, mas continuam um grupo só.
        let c = Triangulo {
            posicoes: b.posicoes.map(|p| [p[0], p[1], p[2] + 5.0]),
            ..b
        };
        let triangulos = [a, c];
        let uteis = preparar(&triangulos, &tol).expect("malha válida");
        assert_eq!(uteis.len(), 2);
        assert_eq!(agrupar_normais(&uteis, &tol).len(), 1);
    }

    #[test]
    fn lascas_nao_votam_nas_direcoes() {
        let boa = triangulo_inclinado(0.0);
        // Lasca: 0,01 mm de altura, normal bem diferente.
        let lasca = Triangulo {
            posicoes: [[0.0, 0.0, 0.0], [100.0, 0.0, 0.0], [50.0, 0.0, 0.01]],
            uvs: None,
            uv_para_veio: true,
            material: None,
        };
        let triangulos = [boa, lasca];
        let tol = Tol::nova(&Tolerancias::default()).expect("tolerâncias");
        let uteis = preparar(&triangulos, &tol).expect("malha válida");
        assert_eq!(uteis.len(), 2);
        assert_eq!(uteis.iter().filter(|u| u.lasca).count(), 1);
        assert_eq!(agrupar_normais(&uteis, &tol).len(), 1);
    }
}
