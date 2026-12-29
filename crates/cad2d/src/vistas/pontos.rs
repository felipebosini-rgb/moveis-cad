//! Desenho 2D dos pontos de instalação (NBR 5444) na planta e na elevação.
//!
//! Todos os símbolos vão na camada [`camadas::PONTOS`] (`AX-PONTOS`), com texto indicando a
//! altura em cm (ex.: `h=110cm`) ou `A DEFINIR` quando `Ponto::altura` for `None`.

use std::collections::HashMap;
use std::f64::consts::PI;

use modelo::{ApoioDoPonto, Id, Nivel, Parede, Ponto, Projeto, TipoDePonto};

use super::construtor::{Construtor, Padrao, camadas};
use super::parede::ParedeGeo;
use super::rotulos::{ALTURA_MINIMA_ETIQUETA_PAPEL_MM, Etiqueta, RotuloCandidato};
use super::vertical::Olhar;

/// Texto da altura: em cm quando informada, ou `"A DEFINIR"` quando ausente.
fn texto_altura(altura: Option<f64>) -> String {
    match altura {
        Some(mm) if mm.is_finite() => {
            let cm = (mm / 10.0).round() as i64;
            format!("h={cm}cm")
        }
        _ => "A DEFINIR".to_owned(),
    }
}

/// Nome do ponto no rótulo: a sigla. No quadro (QD) é a observação: a primeira linha, sem espaços nas
/// pontas, cortada em 12 caracteres (não bytes) e sem espaço no fim. Observação vazia: `QD`.
fn nome_no_rotulo(ponto: &Ponto) -> String {
    if ponto.tipo != TipoDePonto::Quadro {
        return ponto.tipo.sigla().to_owned();
    }
    let primeira = ponto.observacao.trim().lines().next().unwrap_or("").trim();
    if primeira.is_empty() {
        "QD".to_owned()
    } else {
        primeira
            .chars()
            .take(12)
            .collect::<String>()
            .trim_end()
            .to_owned()
    }
}

/// Desenha um círculo aproximado como polilinha fechada de 16 lados.
fn desenhar_circulo(
    c: &mut Construtor<'_>,
    base: modelo::Uuid,
    papel: &str,
    centro: (f64, f64),
    raio: f64,
) {
    let mut pts = Vec::with_capacity(16);
    for k in 0..16 {
        let ang = 2.0 * PI * (k as f64) / 16.0;
        pts.push((centro.0 + raio * ang.cos(), centro.1 + raio * ang.sin()));
    }
    let id = c.id(base, papel, 0);
    c.polilinha(id, camadas::PONTOS, &pts, true);
}

/// Desenha o símbolo NBR 5444 de um ponto na posição `centro`, apontando na direção normal `dir`
/// (unitária; em elevação aponta para cima `(0, 1)`).
fn desenhar_simbolo(
    c: &mut Construtor<'_>,
    base: modelo::Uuid,
    ponto: &Ponto,
    centro: (f64, f64),
    dir: (f64, f64),
    etiquetas: &mut Vec<Etiqueta>,
) {
    let esc = c.p.escala_valida();
    let r = 1.6 * esc; // ~80 mm em 1:50
    let perp = (-dir.1, dir.0);
    let pt = |dn: f64, dp: f64| {
        (
            centro.0 + dir.0 * dn + perp.0 * dp,
            centro.1 + dir.1 * dn + perp.1 * dp,
        )
    };

    match ponto.tipo {
        TipoDePonto::TomadaBaixa
        | TipoDePonto::TomadaMedia
        | TipoDePonto::TomadaAlta
        | TipoDePonto::TomadaDeUsoEspecifico => {
            // Haste saindo da face + triângulo NBR 5444.
            let id_h = c.id(base, "ponto.haste", 0);
            c.linha(id_h, camadas::PONTOS, centro, pt(r * 0.8, 0.0));
            let tri = [
                pt(r * 0.8, 0.0),
                pt(r * 2.2, r * 0.9),
                pt(r * 2.2, -r * 0.9),
            ];
            let id_t = c.id(base, "ponto.tri", 0);
            c.polilinha(id_t, camadas::PONTOS, &tri, true);
            if matches!(ponto.tipo, TipoDePonto::TomadaMedia) {
                let id_m = c.id(base, "ponto.meia", 0);
                c.linha(
                    id_m,
                    camadas::PONTOS,
                    pt(r * 1.5, r * 0.45),
                    pt(r * 1.5, -r * 0.45),
                );
            } else if matches!(
                ponto.tipo,
                TipoDePonto::TomadaAlta | TipoDePonto::TomadaDeUsoEspecifico
            ) {
                let id_a1 = c.id(base, "ponto.alta", 0);
                c.linha(
                    id_a1,
                    camadas::PONTOS,
                    pt(r * 1.3, r * 0.35),
                    pt(r * 1.3, -r * 0.35),
                );
                let id_a2 = c.id(base, "ponto.alta", 1);
                c.linha(
                    id_a2,
                    camadas::PONTOS,
                    pt(r * 1.8, r * 0.65),
                    pt(r * 1.8, -r * 0.65),
                );
            }
        }
        TipoDePonto::Interruptor | TipoDePonto::InterruptorParalelo => {
            let c_int = pt(r * 1.1, 0.0);
            desenhar_circulo(c, base, "ponto.int", c_int, r * 0.7);
            if matches!(ponto.tipo, TipoDePonto::InterruptorParalelo) {
                let id_p = c.id(base, "ponto.int_par", 0);
                c.linha(id_p, camadas::PONTOS, pt(r * 0.4, 0.0), pt(r * 1.8, 0.0));
            }
        }
        TipoDePonto::LuzDeTeto => {
            desenhar_circulo(c, base, "ponto.lum", centro, r);
            let id_1 = c.id(base, "ponto.lum_cruz", 0);
            c.linha(
                id_1,
                camadas::PONTOS,
                (centro.0 - r, centro.1),
                (centro.0 + r, centro.1),
            );
            let id_2 = c.id(base, "ponto.lum_cruz", 1);
            c.linha(
                id_2,
                camadas::PONTOS,
                (centro.0, centro.1 - r),
                (centro.0, centro.1 + r),
            );
        }
        TipoDePonto::LuzDeParede | TipoDePonto::Arandela => {
            let c_ar = pt(r * 1.0, 0.0);
            desenhar_circulo(c, base, "ponto.ar", c_ar, r * 0.75);
            let id_h = c.id(base, "ponto.ar_h", 0);
            c.linha(id_h, camadas::PONTOS, centro, pt(r * 0.25, 0.0));
        }
        TipoDePonto::Ralo => {
            let q = [
                (centro.0 - r, centro.1 - r),
                (centro.0 + r, centro.1 - r),
                (centro.0 + r, centro.1 + r),
                (centro.0 - r, centro.1 + r),
            ];
            let id_q = c.id(base, "ponto.ralo", 0);
            c.polilinha(id_q, camadas::PONTOS, &q, true);
            let id_x1 = c.id(base, "ponto.ralo_x", 0);
            c.linha(id_x1, camadas::PONTOS, q[0], q[2]);
            let id_x2 = c.id(base, "ponto.ralo_x", 1);
            c.linha(id_x2, camadas::PONTOS, q[1], q[3]);
        }
        TipoDePonto::AguaFria
        | TipoDePonto::AguaQuente
        | TipoDePonto::Esgoto
        | TipoDePonto::Gas
        | TipoDePonto::ArCondicionado
        | TipoDePonto::Dados
        | TipoDePonto::Tv => {
            let c_pt = pt(r * 1.0, 0.0);
            desenhar_circulo(c, base, "ponto.circ", c_pt, r * 0.8);
            let id_h = c.id(base, "ponto.lig", 0);
            c.linha(id_h, camadas::PONTOS, centro, pt(r * 0.2, 0.0));
        }
        TipoDePonto::Quadro => {
            // Retângulo com a metade preenchida (quadro de distribuição, QD).
            let q = [
                pt(0.0, -r * 1.2),
                pt(0.0, r * 1.2),
                pt(r * 1.2, r * 1.2),
                pt(r * 1.2, -r * 1.2),
            ];
            let id_q = c.id(base, "ponto.quadro", 0);
            c.polilinha(id_q, camadas::PONTOS, &q, true);
            let metade = [pt(0.0, -r * 1.2), pt(0.0, r * 1.2), pt(r * 1.2, -r * 1.2)];
            let id_c = c.id(base, "ponto.quadro_cheio", 0);
            c.hachura(id_c, camadas::PONTOS, &[metade.to_vec()], Padrao::Solido);
        }
        TipoDePonto::RegistroDeAgua | TipoDePonto::RegistroDeGas => {
            // Haste até o corpo + dois triângulos ponta com ponta (símbolo de válvula).
            let id_h = c.id(base, "ponto.lig", 0);
            c.linha(id_h, camadas::PONTOS, centro, pt(r * 0.2, 0.0));
            let valvula = [
                pt(r * 0.2, r * 0.8),
                pt(r * 1.8, -r * 0.8),
                pt(r * 1.8, r * 0.8),
                pt(r * 0.2, -r * 0.8),
            ];
            let id_v = c.id(base, "ponto.reg", 0);
            c.polilinha(id_v, camadas::PONTOS, &valvula, true);
        }
    }

    // Rótulo com sigla + altura em cm ou "A DEFINIR".
    let rotulo = format!("{} {}", nome_no_rotulo(ponto), texto_altura(ponto.altura));
    // D7: a etiqueta vai para o fim da vista, para desviar de textos e cotas (rotulos.rs). Altura
    // mínima de 2,5 mm de papel; "A DEFINIR" sai em vermelho.
    etiquetas.push(Etiqueta {
        base,
        papel: "ponto.texto",
        indice: 0,
        cand: RotuloCandidato {
            rotacao: 0.0,
            ancora: pt(r * 3.0, 0.0),
            texto: rotulo,
            altura_modelo: ALTURA_MINIMA_ETIQUETA_PAPEL_MM * esc,
            reduzido: None,
            quebra: Vec::new(),
        },
        vermelha: ponto.altura.is_none(),
    });
}

/// Desenha todos os pontos do nível na planta.
pub(crate) fn desenhar_pontos_na_planta(
    c: &mut Construtor<'_>,
    projeto: &Projeto,
    nivel: Option<Id<Nivel>>,
    desenhadas: &[&ParedeGeo],
    etiquetas: &mut Vec<Etiqueta>,
) {
    let por_parede: HashMap<Id<Parede>, &ParedeGeo> =
        desenhadas.iter().map(|g| (g.id, *g)).collect();

    // A planta do conteúdo só desenha os pontos que ele mostra (ver `ConteudoDaPlanta::mostra_ponto`).
    let dados_em_folha = projeto.meta().dados_e_tv_em_folha_propria;
    for (id, ponto) in projeto.pontos().iter() {
        if !c
            .p
            .legenda
            .is_none_or(|conteudo| conteudo.mostra_ponto(ponto.tipo, dados_em_folha))
        {
            continue;
        }
        match ponto.apoio {
            ApoioDoPonto::Parede {
                parede,
                lado_referencia,
                ..
            } => {
                let Some(g) = por_parede.get(&parede) else {
                    continue;
                };
                let ref_pos = g.referencia_positiva();
                let para_mais_n = lado_referencia == ref_pos;
                let dir = if para_mais_n { g.n } else { (-g.n.0, -g.n.1) };
                let Some(no_plano) = modelo::posicao_do_ponto_em_planta(projeto, ponto) else {
                    continue;
                };
                let centro = (no_plano.x, no_plano.y);
                desenhar_simbolo(c, id.uuid(), ponto, centro, dir, etiquetas);
            }
            ApoioDoPonto::Forro { comodo, ponto: pt }
            | ApoioDoPonto::Piso { comodo, ponto: pt } => {
                let Some(cmd) = projeto.obter(comodo) else {
                    continue;
                };
                if let Some(n) = nivel
                    && cmd.nivel != n
                {
                    continue;
                }
                desenhar_simbolo(c, id.uuid(), ponto, (pt.x, pt.y), (0.0, 1.0), etiquetas);
            }
        }
    }
}

/// Altura, em mm, da faixa abaixo do piso onde saem os pontos sem altura na elevação (B4). Não é
/// uma medida: é só um lugar fora da parede para o símbolo e o rótulo "A DEFINIR".
const FAIXA_A_DEFINIR_MM: f64 = -500.0;

/// Desenha os pontos apoiados na parede da elevação, com cota de altura em cm ou `A DEFINIR`. Ponto
/// sem altura não ganha cota inventada: vai para a faixa abaixo do piso (B4).
pub(crate) fn desenhar_pontos_na_elevacao(
    c: &mut Construtor<'_>,
    projeto: &Projeto,
    g: &ParedeGeo,
    olhar: Olhar,
    etiquetas: &mut Vec<Etiqueta>,
) {
    let l = g.comprimento;
    let h = |s: f64| olhar.h(s, l);
    for (id, ponto) in projeto.pontos().iter() {
        let ApoioDoPonto::Parede {
            parede, posicao, ..
        } = ponto.apoio
        else {
            continue;
        };
        if parede != g.id {
            continue;
        }
        let x = h(posicao);
        let z = match ponto.altura {
            Some(mm) if mm.is_finite() => mm,
            _ => FAIXA_A_DEFINIR_MM,
        };
        desenhar_simbolo(c, id.uuid(), ponto, (x, z), (0.0, 1.0), etiquetas);
    }
}

#[cfg(test)]
mod testes_da_posicao {
    use std::collections::HashSet;

    use crate::vistas::LimitesDaVista;
    use crate::vistas::parede::paredes_do_nivel;
    use modelo::{
        Ambiente, ApoioDoPonto, Fase, LadoReferencia, Nivel, Parede, Ponto, PontoPlanta, Projeto,
        TipoDePonto,
    };

    const POSICAO: f64 = 1234.5;

    /// A posição de `posicao_do_ponto_em_planta` é a de `ParedeGeo::ponto`, bit a bit, para os três
    /// lados de referência e para as duas faces, em parede inclinada.
    #[test]
    fn parede_inclinada_bate_bit_a_bit_com_parede_geo_ponto() {
        for lado_parede in [
            LadoReferencia::Centro,
            LadoReferencia::Esquerdo,
            LadoReferencia::Direito,
        ] {
            let mut projeto = Projeto::novo("inclinada");
            let (nivel, parede) = projeto
                .transacao("parede", |tx| {
                    let nivel = tx.inserir(Nivel {
                        nome: "Térreo".to_owned(),
                        elevacao: 0.0,
                        pe_direito: 2700.0,
                        ordem: 0,
                        etiquetas: vec![],
                    });
                    let amb = tx.inserir(Ambiente {
                        nome: "Sala".to_owned(),
                        pe_direito: 2700.0,
                        ordem: 0,
                        nivel: Some(nivel),
                        etiquetas: vec![],
                        codigo: 1,
                    });
                    let parede = tx.inserir(Parede {
                        ambiente: amb,
                        nivel: None,
                        inicio: PontoPlanta::novo(0.0, 0.0),
                        fim: PontoPlanta::novo(3000.0, 1700.0),
                        espessura: 150.0,
                        altura: 2700.0,
                        lado_referencia: lado_parede,
                        fase: Fase::Existente,
                        etiquetas: vec![],
                        material_face_esquerda: None,
                        material_face_direita: None,
                    });
                    Ok::<_, modelo::Erro>((nivel, parede))
                })
                .unwrap()
                .0;
            let limites = LimitesDaVista {
                max_paredes: usize::MAX,
                max_moveis: usize::MAX,
                max_entidades: usize::MAX,
                max_cotas: usize::MAX,
                max_trabalho: u64::MAX,
            };
            let mut avisos = Vec::new();
            let paredes = paredes_do_nivel(&projeto, Some(nivel), None, &limites, &mut avisos);
            let g = paredes
                .iter()
                .find(|g| g.id == parede)
                .expect("a parede tem corpo");
            let mut faces = HashSet::new();
            for lado_ponto in [true, false] {
                let ponto = Ponto {
                    tipo: TipoDePonto::Interruptor,
                    apoio: ApoioDoPonto::Parede {
                        parede,
                        posicao: POSICAO,
                        lado_referencia: lado_ponto,
                    },
                    altura: Some(1100.0),
                    cano: Vec::new(),
                    potencia_w: None,
                    comandos: Vec::new(),
                    circuito: None,
                    observacao: String::new(),
                    fase: Fase::Existente,
                    etiquetas: vec![],
                };
                let face = if lado_ponto == g.referencia_positiva() {
                    g.f[1]
                } else {
                    g.f[0]
                };
                faces.insert(face.to_bits());
                let (ex, ey) = g.ponto(POSICAO, face);
                let obtido = modelo::posicao_do_ponto_em_planta(&projeto, &ponto)
                    .expect("a parede tem corpo");
                assert_eq!(
                    obtido.x.to_bits(),
                    ex.to_bits(),
                    "x: {lado_parede:?}, lado {lado_ponto}"
                );
                assert_eq!(
                    obtido.y.to_bits(),
                    ey.to_bits(),
                    "y: {lado_parede:?}, lado {lado_ponto}"
                );
            }
            assert_eq!(faces.len(), 2, "{lado_parede:?}: as duas faces");
        }
    }
}
