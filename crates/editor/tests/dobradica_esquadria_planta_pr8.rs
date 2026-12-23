//! PR 8: o lado da dobradiça e o sentido de abertura da esquadria 3D são os da planta (o pivô e a folha
//! que `cad2d` desenha), nos quatro sentidos, nos três lados de referência e em parede girada.
//!
//! Compara três coisas no mesmo mundo: o pivô e o lado de abertura que a planta desenha; as dobradiças
//! que `objetos::esquadria` põe no vão (a função que a cena usa); e a caixa da esquadria que a cena de
//! fato monta (`CenaVista`), que tem de ser a da função levada ao mundo pelo referencial da parede.

use cad2d::vistas::{Escopo, ParametrosVista, camadas, gerar_planta};
use modelo::{
    Abertura, Ambiente, DetalheDaEsquadria, Fase, Forma2D, Id, LadoPorta, LadoReferencia, Parede,
    PontoPlanta, Projeto, SentidoAbertura, TipoAbertura, TipoDeFolha,
};
use objetos::esquadria::{EntradaDaEsquadria, Esquadria, esquadria};
use vista3d::{CenaVista, ReferenciaObjeto};

type P = (f64, f64);

const ESPESSURA: f64 = 150.0;
const POSICAO: f64 = 800.0;
const LARGURA: f64 = 900.0;

/// O referencial da parede, como a planta e a cena o montam: `u` ao longo do eixo, `n = (-u.y, u.x)`,
/// e as faces em `f0` (a face `-n`) e `f0 + espessura` (a face `+n`).
struct Quadro {
    inicio: P,
    u: P,
    n: P,
    f0: f64,
}

impl Quadro {
    fn novo(inicio: P, fim: P, lado: LadoReferencia) -> Self {
        let (dx, dy) = (fim.0 - inicio.0, fim.1 - inicio.1);
        let c = dx.hypot(dy);
        let u = (dx / c, dy / c);
        let f0 = match lado {
            LadoReferencia::Esquerdo => -ESPESSURA,
            LadoReferencia::Centro => -ESPESSURA / 2.0,
            LadoReferencia::Direito => 0.0,
        };
        Quadro {
            inicio,
            u,
            n: (-u.1, u.0),
            f0,
        }
    }

    /// O ponto do mundo em (s ao longo do eixo, f a partir do eixo).
    fn mundo(&self, s: f64, f: f64) -> P {
        (
            self.inicio.0 + self.u.0 * s + self.n.0 * f,
            self.inicio.1 + self.u.1 * s + self.n.1 * f,
        )
    }

    /// (s, f) de um ponto do mundo neste referencial.
    fn de_mundo(&self, p: P) -> (f64, f64) {
        let d = (p.0 - self.inicio.0, p.1 - self.inicio.1);
        (
            d.0 * self.u.0 + d.1 * self.u.1,
            d.0 * self.n.0 + d.1 * self.n.1,
        )
    }

    /// Meio da espessura, em f.
    fn meio(&self) -> f64 {
        self.f0 + ESPESSURA / 2.0
    }
}

/// Um projeto com uma parede e uma porta de giro de uma folha.
fn projeto_com_porta(
    inicio: P,
    fim: P,
    lado: LadoReferencia,
    dobradica: LadoPorta,
    abre_para_referencia: bool,
) -> (Projeto, Id<Ambiente>) {
    let mut projeto = Projeto::novo("dobradiça (PR 8)");
    let (amb, _) = projeto
        .transacao("ambiente, parede e porta", |tx| {
            let ambiente = tx.inserir(Ambiente {
                codigo: 1,
                nome: "Sala".into(),
                pe_direito: 2700.0,
                ordem: 1,
                nivel: None,
                etiquetas: vec![],
            });
            let parede = tx.inserir(Parede {
                ambiente,
                nivel: None,
                inicio: PontoPlanta {
                    x: inicio.0,
                    y: inicio.1,
                },
                fim: PontoPlanta { x: fim.0, y: fim.1 },
                espessura: ESPESSURA,
                altura: 2700.0,
                lado_referencia: lado,
                fase: Fase::Existente,
                etiquetas: vec![],
                material_face_esquerda: None,
                material_face_direita: None,
            });
            tx.inserir(Abertura {
                parede,
                tipo: TipoAbertura::Porta,
                posicao: POSICAO,
                largura: LARGURA,
                altura: 2100.0,
                peitoril: 0.0,
                sentido: Some(SentidoAbertura {
                    dobradica,
                    abre_para_referencia,
                }),
                detalhe: Some(DetalheDaEsquadria {
                    folha: TipoDeFolha::Giro,
                    folhas: 1,
                    material: None,
                    acabamento: String::new(),
                    codigo: None,
                }),
                fase: Fase::Existente,
                etiquetas: vec![],
            });
            Ok(ambiente)
        })
        .expect("transacao");
    (projeto, amb)
}

/// Pivô e ponto da folha aberta, como a planta os desenha (vértices 0 e 1 da folha de giro).
fn folha_da_planta(projeto: &Projeto, amb: Id<Ambiente>) -> (P, P) {
    let v = gerar_planta(projeto, Escopo::Ambiente(amb), &ParametrosVista::default());
    let vertices = v
        .documento
        .modelo
        .iter()
        .filter(|e| e.comuns.camada == camadas::ABERTURA)
        .find_map(|e| match &e.forma {
            Forma2D::Polilinha(pl) => {
                Some(pl.vertices.iter().map(|q| (q.x, q.y)).collect::<Vec<_>>())
            }
            _ => None,
        })
        .expect("folha da porta na planta");
    (vertices[0], vertices[1])
}

/// Centro de cada dobradiça da esquadria, em (x do vão, y a partir da face -n): a média dos centroides
/// dos triângulos da peça (cada triângulo fica dentro da caixa da dobradiça).
fn centros_das_dobradicas(e: &Esquadria) -> Vec<(f64, f64)> {
    let mut centros = Vec::new();
    for peca in e.pecas.iter().filter(|p| p.nome == "Dobradiça") {
        for tri in &peca.triangulos {
            let x = (tri[0][0] + tri[1][0] + tri[2][0]) / 3.0;
            let y = (tri[0][1] + tri[1][1] + tri[2][1]) / 3.0;
            centros.push((x, y));
        }
    }
    centros
}

#[test]
fn dobradica_e_sentido_da_esquadria_3d_seguem_o_arco_da_planta() {
    // Parede sul, e girada 30, 135 e 270 graus, todas com o mesmo vão.
    let comprimento = 4000.0;
    let mut casos = 0;
    for graus in [0.0f64, 30.0, 135.0, 270.0] {
        let (sen, cos) = graus.to_radians().sin_cos();
        let inicio = (1000.0, -500.0);
        let fim = (inicio.0 + comprimento * cos, inicio.1 + comprimento * sen);
        for lado in [
            LadoReferencia::Esquerdo,
            LadoReferencia::Centro,
            LadoReferencia::Direito,
        ] {
            let ref_pos = lado != LadoReferencia::Direito;
            for dobradica in [LadoPorta::Esquerda, LadoPorta::Direita] {
                for abre_ref in [true, false] {
                    casos += 1;
                    let ctx = format!(
                        "ângulo {graus}, lado {lado:?}, dobradiça {dobradica:?}, abre_ref {abre_ref}"
                    );
                    let (projeto, amb) = projeto_com_porta(inicio, fim, lado, dobradica, abre_ref);
                    let quadro = Quadro::novo(inicio, fim, lado);
                    let centro_do_vao = POSICAO + LARGURA / 2.0;

                    // 1) A planta: o pivô numa ponta do vão, do lado da dobradiça; a folha abre para o
                    //    lado que o sentido manda (`+n` quando `abre_para_referencia` coincide com o lado
                    //    de referência, o mesmo critério de `cad2d::planta::desenhar_porta_de_giro`).
                    let (pivo, ponta) = folha_da_planta(&projeto, amb);
                    let (s_pivo, f_pivo) = quadro.de_mundo(pivo);
                    let (dir_s, dir_f) = quadro.de_mundo(ponta);
                    let (dir_s, dir_f) = (dir_s - s_pivo, dir_f - f_pivo);
                    let abre_mais_n = dir_f > 0.0;
                    assert!(
                        dir_f.abs() > 1.0 || dir_s.abs() > 1.0,
                        "planta: folha com direção, {ctx}"
                    );
                    assert_eq!(
                        abre_mais_n,
                        abre_ref == ref_pos,
                        "planta: lado de abrir, {ctx}"
                    );
                    assert_eq!(
                        f_pivo > quadro.meio(),
                        abre_mais_n,
                        "planta: o pivô fica na face do lado de abrir, {ctx}"
                    );
                    let pivo_no_fim = (s_pivo - (POSICAO + LARGURA)).abs() < 1e-6;
                    let pivo_no_inicio = (s_pivo - POSICAO).abs() < 1e-6;
                    assert!(
                        pivo_no_fim || pivo_no_inicio,
                        "planta: pivô numa ponta do vão, {ctx}"
                    );
                    let no_fim = (dobradica == LadoPorta::Esquerda) == ref_pos;
                    assert_eq!(pivo_no_fim, no_fim, "planta: lado da dobradiça, {ctx}");

                    // 2) A função da esquadria (a que a cena usa): as dobradiças do mesmo lado que a planta.
                    let det = DetalheDaEsquadria {
                        folha: TipoDeFolha::Giro,
                        folhas: 1,
                        material: None,
                        acabamento: String::new(),
                        codigo: None,
                    };
                    let e = esquadria(&EntradaDaEsquadria {
                        tipo: TipoAbertura::Porta,
                        detalhe: Some(&det),
                        largura: LARGURA,
                        altura: 2100.0,
                        espessura: ESPESSURA,
                        sentido: Some(SentidoAbertura {
                            dobradica,
                            abre_para_referencia: abre_ref,
                        }),
                        referencia_positiva: ref_pos,
                    })
                    .expect("medidas válidas");
                    let centros = centros_das_dobradicas(&e);
                    assert!(!centros.is_empty(), "a porta tem dobradiça, {ctx}");
                    for (x, y) in centros {
                        let s_d = POSICAO + x;
                        let f_d = quadro.f0 + y;
                        assert_eq!(
                            s_d > centro_do_vao,
                            pivo_no_fim,
                            "função: lado da dobradiça, {ctx}"
                        );
                        assert_eq!(
                            f_d > quadro.meio(),
                            abre_mais_n,
                            "função: face da dobradiça, {ctx}"
                        );
                    }

                    // 3) A cena monta a esquadria onde a função a põe: a caixa no mundo é a da função
                    //    levada ao mundo pelo referencial da parede.
                    let cena = CenaVista::montar(&projeto, &Default::default());
                    let (id_ab, _) = projeto.aberturas().iter().next().expect("abertura");
                    let obj = cena
                        .objetos
                        .iter()
                        .find(|o| o.referencia == ReferenciaObjeto::Abertura { abertura: id_ab })
                        .expect("esquadria na cena");
                    let mut min = [f64::MAX; 2];
                    let mut max = [f64::MIN; 2];
                    for p in &obj.malha.posicoes {
                        for k in 0..2 {
                            min[k] = min[k].min(p[k]);
                            max[k] = max[k].max(p[k]);
                        }
                    }
                    let mut esperado_min = [f64::MAX; 2];
                    let mut esperado_max = [f64::MIN; 2];
                    for peca in &e.pecas {
                        for tri in &peca.triangulos {
                            for v in tri {
                                let w = quadro.mundo(POSICAO + v[0], quadro.f0 + v[1]);
                                for (k, val) in [w.0, w.1].into_iter().enumerate() {
                                    esperado_min[k] = esperado_min[k].min(val);
                                    esperado_max[k] = esperado_max[k].max(val);
                                }
                            }
                        }
                    }
                    for k in 0..2 {
                        assert!(
                            (min[k] - esperado_min[k]).abs() < 1e-3
                                && (max[k] - esperado_max[k]).abs() < 1e-3,
                            "cena: caixa no eixo {k}, {ctx}: cena {min:?}..{max:?}, função {esperado_min:?}..{esperado_max:?}"
                        );
                    }
                }
            }
        }
    }
    assert_eq!(casos, 4 * 3 * 2 * 2);
}
