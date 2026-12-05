//! Espelhos planos: quais planos da cena são espelho, quais valem ser refletidos no quadro, e a
//! vista espelhada (a câmera refletida pelo plano, com o plano de corte oblíquo de Lengyel).
//!
//! Um espelho é um grupo de triângulos coplanares cuja aparência tem `reflexo` acima de
//! [`LIMIAR_ESPELHO`](super::materiais::LIMIAR_ESPELHO). O Realista desenha a cena de novo, vista
//! pelo espelho, para os maiores espelhos visíveis (1 na navegação, até 2 na imagem final); os
//! demais refletem só o céu (IBL). Só vale para a projeção em perspectiva.
//!
//! Tudo em `f64`; o plano de cada espelho é `n · p + d = 0` (mundo absoluto, em mm).

use crate::camera::CameraVista;
use crate::cena::CenaVista;
use crate::matematica::{
    IDENTIDADE, Mat4, V3, cruz, dot, escalar, inversa, multiplicar, normalizar, olhar_para,
    subtrair,
};

use super::materiais::{CAPACIDADE, LIMIAR_ESPELHO};

/// Tolerância (mm) entre dois triângulos para serem do mesmo plano.
const TOLERANCIA_PLANO_MM: f64 = 0.5;
/// Cosseno mínimo entre normais para serem do mesmo plano.
const COS_MESMO_PLANO: f64 = 0.99995;
/// Distância (mm) abaixo da qual um plano paralelo do mesmo lado é o "fundo" do mesmo espelho.
const ESPESSURA_MAXIMA_MM: f64 = 60.0;
/// O corte oblíquo fica este tanto (mm) à frente do plano, para o próprio espelho não se desenhar.
pub const FOLGA_DO_CORTE_MM: f64 = 1.0;

/// Um plano de espelho da cena.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlanoEspelho {
    /// Normal unitária (o sinal é arbitrário até [`escolher`] virá-la para a câmera).
    pub normal: V3,
    /// `normal · p + d = 0`.
    pub d: f64,
    /// Soma das áreas dos triângulos (mm²).
    pub area_mm2: f64,
    /// Centro dos triângulos, ponderado pela área.
    pub centro: V3,
}

/// Os planos de espelho da cena (sem repetir plano).
pub fn planos_da_cena(cena: &CenaVista) -> Vec<PlanoEspelho> {
    let mut planos: Vec<PlanoEspelho> = Vec::new();
    for o in &cena.objetos {
        for i in 0..o.malha.triangulos.len() {
            let id = o.malha.aparencia_do_triangulo(i) as usize;
            if id == 0 || id > cena.aparencias.len().min(CAPACIDADE) {
                continue;
            }
            if cena.aparencias[id - 1].reflexo <= LIMIAR_ESPELHO {
                continue;
            }
            let v = o.malha.vertices_do_triangulo(i);
            let c = cruz(subtrair(v[1], v[0]), subtrair(v[2], v[0]));
            let dobro_area = dot(c, c).sqrt();
            if dobro_area < 1e-9 {
                continue;
            }
            let area = 0.5 * dobro_area;
            let n = escalar(c, 1.0 / dobro_area);
            let centro = [
                (v[0][0] + v[1][0] + v[2][0]) / 3.0,
                (v[0][1] + v[1][1] + v[2][1]) / 3.0,
                (v[0][2] + v[1][2] + v[2][2]) / 3.0,
            ];
            // Normal canônica (o primeiro componente não nulo é positivo): as duas faces de uma
            // chapa dão o mesmo plano; quem vira o plano para a câmera é `escolher`.
            let n = if canonica(n) { n } else { escalar(n, -1.0) };
            let d = -dot(n, centro);
            match planos.iter_mut().find(|p| {
                dot(p.normal, n) > COS_MESMO_PLANO && (p.d - d).abs() < TOLERANCIA_PLANO_MM
            }) {
                Some(p) => {
                    let total = p.area_mm2 + area;
                    for (k, c) in p.centro.iter_mut().enumerate() {
                        *c = (*c * p.area_mm2 + centro[k] * area) / total;
                    }
                    p.area_mm2 = total;
                }
                None => planos.push(PlanoEspelho {
                    normal: n,
                    d,
                    area_mm2: area,
                    centro,
                }),
            }
        }
    }
    planos
}

fn canonica(n: V3) -> bool {
    for c in n {
        if c.abs() > 1e-9 {
            return c > 0.0;
        }
    }
    true
}

/// Os até `maximo` espelhos mais importantes para esta câmera: do lado de frente do plano (a
/// câmera vê a face espelhada), à frente dela, ordenados por área aparente (`área · cos / dist²`).
/// Os planos devolvidos têm a normal virada para a câmera. O fundo de uma chapa-espelho (um plano
/// paralelo a menos de [`ESPESSURA_MAXIMA_MM`] do já escolhido) fica de fora.
pub fn escolher(planos: &[PlanoEspelho], camera: &CameraVista, maximo: usize) -> Vec<PlanoEspelho> {
    if maximo == 0 || !matches!(camera.projecao, modelo::Projecao::Perspectiva { .. }) {
        return Vec::new();
    }
    let frente = camera.direcao_de_visao();
    let mut candidatos: Vec<(f64, PlanoEspelho)> = Vec::new();
    for p in planos {
        let lado = dot(p.normal, camera.olho) + p.d;
        let mut p = *p;
        if lado < 0.0 {
            p.normal = escalar(p.normal, -1.0);
            p.d = -p.d;
        }
        let distancia_ao_plano = lado.abs();
        if distancia_ao_plano < FOLGA_DO_CORTE_MM + 0.5 {
            continue;
        }
        let ate = subtrair(p.centro, camera.olho);
        let dist = dot(ate, ate).sqrt().max(1.0);
        let cos_face = distancia_ao_plano / dist;
        // Centro bem atrás da câmera: o espelho não está no quadro.
        if dot(escalar(ate, 1.0 / dist), frente) < -0.3 {
            continue;
        }
        candidatos.push((p.area_mm2 * cos_face / (dist * dist), p));
    }
    candidatos.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut escolhidos: Vec<PlanoEspelho> = Vec::new();
    for (_, p) in candidatos {
        if escolhidos.len() >= maximo {
            break;
        }
        let e_fundo = escolhidos.iter().any(|e| {
            dot(e.normal, p.normal) > COS_MESMO_PLANO && (e.d - p.d).abs() < ESPESSURA_MAXIMA_MM
        });
        if !e_fundo {
            escolhidos.push(p);
        }
    }
    escolhidos
}

/// Reflexão pelo plano `n · p + d = 0` (`n` unitária): `p − 2 (n · p + d) n`.
pub fn matriz_de_reflexao(n: V3, d: f64) -> Mat4 {
    [
        1.0 - 2.0 * n[0] * n[0],
        -2.0 * n[1] * n[0],
        -2.0 * n[2] * n[0],
        0.0,
        -2.0 * n[0] * n[1],
        1.0 - 2.0 * n[1] * n[1],
        -2.0 * n[2] * n[1],
        0.0,
        -2.0 * n[0] * n[2],
        -2.0 * n[1] * n[2],
        1.0 - 2.0 * n[2] * n[2],
        0.0,
        -2.0 * d * n[0],
        -2.0 * d * n[1],
        -2.0 * d * n[2],
        1.0,
    ]
}

fn transposta(m: &Mat4) -> Mat4 {
    let mut t = IDENTIDADE;
    for c in 0..4 {
        for l in 0..4 {
            t[l * 4 + c] = m[c * 4 + l];
        }
    }
    t
}

fn aplicar_ao_plano(m: &Mat4, p: [f64; 4]) -> [f64; 4] {
    let mut r = [0.0; 4];
    for (l, v) in r.iter_mut().enumerate() {
        *v = (0..4).map(|c| m[c * 4 + l] * p[c]).sum();
    }
    r
}

/// Troca a terceira linha da projeção pelo plano de corte `plano` (espaço da câmera,
/// `plano · (x, y, z, 1) >= 0` fica): o plano vira o plano próximo (profundidade 0..1), como em
/// Lengyel (2005), adaptado à profundidade de 0 a `w`. A câmera precisa estar do lado cortado.
pub fn projecao_obliqua(proj: &Mat4, plano: [f64; 4]) -> Option<Mat4> {
    let inv = inversa(proj)?;
    // Canto do plano distante mais oposto ao plano de corte (em coordenadas homogêneas).
    let canto = [plano[0].signum(), plano[1].signum(), 1.0, 1.0];
    let q = aplicar_ao_plano(&inv, canto);
    let c_q: f64 = (0..4).map(|k| plano[k] * q[k]).sum();
    if c_q.abs() < 1e-18 {
        return None;
    }
    let mut m = *proj;
    for k in 0..4 {
        m[k * 4 + 2] = plano[k] / c_q;
    }
    Some(m)
}

/// A câmera vista pelo espelho: as matrizes e o olho e a frente refletidos, tudo relativo a
/// `origem` (a da GPU).
#[derive(Clone, Copy, Debug)]
pub struct VistaEspelhada {
    /// Projeção oblíqua · visão · reflexão (para a geometria).
    pub vp: Mat4,
    /// Projeção comum · visão · reflexão (para o céu: o raio de cada pixel não pode ser oblíquo).
    pub vp_sem_corte: Mat4,
    /// Olho refletido (relativo).
    pub olho: V3,
    /// Direção de visão refletida.
    pub frente: V3,
    /// O plano relativo `(normal, d)` com a normal para a câmera.
    pub plano: (V3, f64),
}

/// Monta a vista espelhada de `camera` por `plano` (mundo absoluto, normal para a câmera), com o
/// mundo relativo a `origem`. `None` em projeção paralela ou matriz degenerada.
pub fn vista_espelhada(
    camera: &CameraVista,
    aspecto: f64,
    origem: V3,
    plano: &PlanoEspelho,
) -> Option<VistaEspelhada> {
    if !matches!(camera.projecao, modelo::Projecao::Perspectiva { .. }) {
        return None;
    }
    let n = normalizar(plano.normal);
    let d_rel = plano.d + dot(n, origem);
    let olho = subtrair(camera.olho, origem);
    let visao = olhar_para(olho, subtrair(camera.alvo, origem), camera.cima);
    let proj = camera.matriz_projecao(aspecto);
    let reflexao = matriz_de_reflexao(n, d_rel);
    let visao_refletida = multiplicar(&visao, &reflexao);
    // Plano de corte (fica o que está a mais de `FOLGA` do espelho, do lado da câmera) em
    // coordenadas da câmera: `(V R)^-T · (n, d - folga)`.
    let c_mundo = [n[0], n[1], n[2], d_rel - FOLGA_DO_CORTE_MM];
    let inv_vr = inversa(&visao_refletida)?;
    let c_vista = aplicar_ao_plano(&transposta(&inv_vr), c_mundo);
    let obliqua = projecao_obliqua(&proj, c_vista)?;
    let refletir_ponto = |p: V3| {
        let k = 2.0 * (dot(n, p) + d_rel);
        subtrair(p, escalar(n, k))
    };
    let refletir_direcao = |v: V3| subtrair(v, escalar(n, 2.0 * dot(n, v)));
    Some(VistaEspelhada {
        vp: multiplicar(&obliqua, &visao_refletida),
        vp_sem_corte: multiplicar(&proj, &visao_refletida),
        olho: refletir_ponto(olho),
        frente: refletir_direcao(camera.direcao_de_visao()),
        plano: (n, d_rel),
    })
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::cena::{Aparencia, MalhaMundo, ReferenciaObjeto};
    use crate::matematica::recortar;
    use modelo::{Id, Projecao, Transformacao};

    fn camera() -> CameraVista {
        CameraVista {
            olho: [0.0, -3000.0, 1200.0],
            alvo: [0.0, 0.0, 1000.0],
            cima: [0.0, 0.0, 1.0],
            projecao: Projecao::Perspectiva {
                campo_de_visao: 50.0,
            },
            perto: 100.0,
            longe: 30_000.0,
        }
    }

    fn cena_com_espelhos(espelhos: &[(f64, f64, f64)]) -> CenaVista {
        // Cada espelho: (x, y, largura) de uma chapa de 6 mm de espessura e 1 m de altura, com a
        // face larga voltada para -Y (a câmera está em -Y).
        let mut c = CenaVista::vazia();
        let mut a = Aparencia::opaca("espelho", [230; 3], 0.02, 0.0);
        a.reflexo = 1.0;
        let id = c.adicionar_aparencia(a);
        let comum = c.adicionar_aparencia(Aparencia::opaca("parede", [200; 3], 0.8, 0.0));
        for (x, y, l) in espelhos {
            c.adicionar(
                ReferenciaObjeto::Decoracao { malha: Id::novo() },
                "espelho".into(),
                MalhaMundo::caixa_orientada(
                    &Transformacao::translacao(*x, *y, 500.0),
                    *l,
                    6.0,
                    1000.0,
                    [230; 4],
                )
                .com_aparencia(id),
            );
        }
        c.adicionar(
            ReferenciaObjeto::Decoracao { malha: Id::novo() },
            "parede".into(),
            MalhaMundo::caixa_orientada(
                &Transformacao::translacao(-2000.0, 1000.0, 0.0),
                4000.0,
                50.0,
                2500.0,
                [200; 4],
            )
            .com_aparencia(comum),
        );
        c
    }

    #[test]
    fn a_reflexao_e_uma_involucao_e_leva_pontos_ao_outro_lado() {
        let n = normalizar([1.0, 2.0, 0.5]);
        let r = matriz_de_reflexao(n, -7.0);
        let rr = multiplicar(&r, &r);
        for (a, b) in rr.iter().zip(IDENTIDADE.iter()) {
            assert!((a - b).abs() < 1e-12);
        }
        let p = [3.0, -4.0, 9.0];
        let q = recortar(&r, p);
        let (dp, dq) = (dot(n, p) - 7.0, dot(n, [q[0], q[1], q[2]]) - 7.0);
        assert!((dp + dq).abs() < 1e-9, "{dp} {dq}");
        // Um ponto do plano não se mexe.
        let no_plano = [7.0 * n[0], 7.0 * n[1], 7.0 * n[2]];
        let q = recortar(&r, no_plano);
        assert!(
            subtrair([q[0], q[1], q[2]], no_plano)
                .iter()
                .all(|v| v.abs() < 1e-9)
        );
    }

    #[test]
    fn so_o_que_tem_reflexo_e_espelho_e_a_chapa_vira_um_plano_so() {
        let c = cena_com_espelhos(&[(-500.0, 0.0, 1000.0)]);
        let planos = planos_da_cena(&c);
        // Duas faces largas paralelas (frente e fundo) e quatro faces finas: seis planos.
        assert_eq!(planos.len(), 6);
        let grande = planos
            .iter()
            .filter(|p| (p.area_mm2 - 1_000_000.0).abs() < 1.0)
            .count();
        assert_eq!(grande, 2, "{planos:?}");
        // Sem espelho na cena, não há plano.
        assert!(planos_da_cena(&cena_com_espelhos(&[])).is_empty());
        // Dois espelhos no mesmo plano somam a área num plano só.
        let dois = planos_da_cena(&cena_com_espelhos(&[
            (-1500.0, 0.0, 1000.0),
            (500.0, 0.0, 1000.0),
        ]));
        assert!(
            dois.iter().any(|p| (p.area_mm2 - 2_000_000.0).abs() < 1.0),
            "{dois:?}"
        );
    }

    #[test]
    fn escolhe_o_maior_visivel_vira_a_normal_e_ignora_o_fundo_da_chapa() {
        let c = cena_com_espelhos(&[(-500.0, 0.0, 1000.0), (1500.0, 800.0, 400.0)]);
        let planos = planos_da_cena(&c);
        let um = escolher(&planos, &camera(), 1);
        assert_eq!(um.len(), 1);
        assert!((um[0].area_mm2 - 1_000_000.0).abs() < 1.0);
        // A normal aponta para a câmera.
        assert!(dot(um[0].normal, camera().olho) + um[0].d > 0.0);
        // Com 2, o segundo é o espelho pequeno (e não o fundo da chapa grande).
        let dois = escolher(&planos, &camera(), 2);
        assert_eq!(dois.len(), 2);
        assert!((dois[1].area_mm2 - 400_000.0).abs() < 1.0, "{dois:?}");
        // Sem orçamento ou em projeção paralela, nenhum.
        assert!(escolher(&planos, &camera(), 0).is_empty());
        let mut orto = camera();
        orto.projecao = Projecao::Ortogonal { altura: 3000.0 };
        assert!(escolher(&planos, &orto, 2).is_empty());
        // Câmera atrás do espelho: vê só o fundo da chapa, que também é espelho (outro lado).
        let mut atras = camera();
        atras.olho[1] = 3000.0;
        atras.alvo = [0.0, 0.0, 1000.0];
        assert!(!escolher(&planos, &atras, 1).is_empty());
    }

    #[test]
    fn o_corte_obliquo_poe_o_plano_no_plano_proximo() {
        let cam = camera();
        let plano = PlanoEspelho {
            normal: [0.0, -1.0, 0.0],
            d: 0.0,
            area_mm2: 1.0,
            centro: [0.0; 3],
        };
        let aspecto = 16.0 / 9.0;
        let v = vista_espelhada(&cam, aspecto, [0.0; 3], &plano).expect("vista");
        // Um ponto de verdade a 10 cm à frente do espelho (y = -100, do lado da câmera), refletido
        // fica atrás do plano próximo? Não: o que se recorta é o que está ATRÁS do espelho
        // (y > 1 mm), que depois de refletido cai entre a câmera e o espelho.
        let atras = [0.0, 200.0, 1000.0];
        let a = recortar(&v.vp, atras);
        assert!(a[2] < 0.0, "atrás do espelho precisa ser cortado: z {a:?}");
        let na_frente = [0.0, -500.0, 1000.0];
        let f = recortar(&v.vp, na_frente);
        assert!(f[2] > 0.0 && f[2] < f[3], "à frente fica: {f:?}");
        // Na folga: z = 0 em cima do plano de corte (1 mm à frente do espelho, y = -1).
        let no_corte = [0.0, -FOLGA_DO_CORTE_MM, 1000.0];
        let k = recortar(&v.vp, no_corte);
        assert!((k[2] / k[3]).abs() < 1e-6, "{k:?}");
        // A vista sem corte dá a mesma posição xy.
        let s = recortar(&v.vp_sem_corte, na_frente);
        assert!((s[0] / s[3] - f[0] / f[3]).abs() < 0.2);
        // O olho refletido está atrás do espelho: y = +3000.
        assert!((v.olho[1] - 3000.0).abs() < 1e-9 && (v.olho[2] - 1200.0).abs() < 1e-9);
        // A frente reflete: ia para +Y, agora vai para -Y.
        assert!(v.frente[1] < -0.9);
    }
}
