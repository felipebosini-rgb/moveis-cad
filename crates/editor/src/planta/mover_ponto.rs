//! Mover o ponto de instalação pela planta, arrastando com o mouse. A parede corre pela própria
//! parede (projetada no eixo, presa nas pontas); o piso e o forro andam dentro do cômodo.
//!
//! [`apoio_levado`] é função pura: diz o apoio novo que um deslocamento leva ao ponto, sem gravar.
//! O arrasto (`entrada`) mostra a prévia com [`Planta::previa_do_ponto`] e, ao soltar, grava uma
//! transação só com [`Planta::soltar_ponto`]. O comando `M` não usa esta função: faz a sua própria
//! conta em `objeto_do_modelo` (a parede projetada no eixo; o piso e o forro com o cômodo).

use cad2d::exibicao::FormaPrimitiva;
use cad2d::selecao::Cenario;
use cad2d::vistas::Escopo;
use modelo::{ApoioDoPonto, Id, Ponto, Ponto2D, PontoPlanta, Projeto, ponto_no_poligono};

use super::maquina::Segmento;
use super::{Mundo, Planta};
use crate::selecao::Item;

/// O apoio do ponto levado por `d` (mm). Parede: `d` é projetado no eixo e a posição para nas pontas.
/// Piso e forro: `ponto + d`, que tem de ficar dentro do mesmo cômodo.
pub(crate) fn apoio_levado(
    projeto: &Projeto,
    ponto: Id<Ponto>,
    d: (f64, f64),
) -> Result<ApoioDoPonto, String> {
    if !(d.0.is_finite() && d.1.is_finite()) {
        return Err("Ponto inválido.".to_owned());
    }
    let Some(pt) = projeto.pontos().obter(ponto) else {
        return Err("Esse ponto não existe mais.".to_owned());
    };
    match &pt.apoio {
        ApoioDoPonto::Parede {
            parede,
            posicao,
            lado_referencia,
        } => {
            let Some(w) = projeto.paredes().obter(*parede) else {
                return Err("Esse ponto não existe mais.".to_owned());
            };
            let (dx, dy) = (w.fim.x - w.inicio.x, w.fim.y - w.inicio.y);
            let comprimento = dx.hypot(dy);
            if comprimento <= 1e-9 {
                return Ok(pt.apoio.clone());
            }
            let u = (dx / comprimento, dy / comprimento);
            let nova = (posicao + d.0 * u.0 + d.1 * u.1).clamp(0.0, comprimento);
            Ok(ApoioDoPonto::Parede {
                parede: *parede,
                posicao: nova,
                lado_referencia: *lado_referencia,
            })
        }
        ApoioDoPonto::Piso { comodo, ponto: p } => {
            let novo = levar_no_comodo(projeto, *comodo, *p, d)?;
            Ok(ApoioDoPonto::Piso {
                comodo: *comodo,
                ponto: novo,
            })
        }
        ApoioDoPonto::Forro { comodo, ponto: p } => {
            let novo = levar_no_comodo(projeto, *comodo, *p, d)?;
            Ok(ApoioDoPonto::Forro {
                comodo: *comodo,
                ponto: novo,
            })
        }
    }
}

/// Tolerância (mm) com que dois apoios, ou duas posições, são o mesmo: um arredondamento não conta.
const TOL_DO_APOIO: f64 = 1e-6;

/// Dois apoios são o mesmo ponto no mesmo lugar (com `TOL_DO_APOIO`).
pub(crate) fn mesmo_apoio(a: &ApoioDoPonto, b: &ApoioDoPonto) -> bool {
    match (a, b) {
        (
            ApoioDoPonto::Parede {
                parede: pa,
                posicao: xa,
                lado_referencia: la,
            },
            ApoioDoPonto::Parede {
                parede: pb,
                posicao: xb,
                lado_referencia: lb,
            },
        ) => pa == pb && la == lb && (xa - xb).abs() <= TOL_DO_APOIO,
        (
            ApoioDoPonto::Piso {
                comodo: ca,
                ponto: qa,
            },
            ApoioDoPonto::Piso {
                comodo: cb,
                ponto: qb,
            },
        )
        | (
            ApoioDoPonto::Forro {
                comodo: ca,
                ponto: qa,
            },
            ApoioDoPonto::Forro {
                comodo: cb,
                ponto: qb,
            },
        ) => ca == cb && (qa.x - qb.x).abs() <= TOL_DO_APOIO && (qa.y - qb.y).abs() <= TOL_DO_APOIO,
        _ => false,
    }
}

/// O ponto de piso ou de forro levado por `d`, se continua dentro do contorno do seu cômodo.
fn levar_no_comodo(
    projeto: &Projeto,
    comodo: Id<modelo::Comodo>,
    ponto: PontoPlanta,
    d: (f64, f64),
) -> Result<PontoPlanta, String> {
    let Some(c) = projeto.comodos().obter(comodo) else {
        return Err("Esse ponto não existe mais.".to_owned());
    };
    let novo = PontoPlanta {
        x: ponto.x + d.0,
        y: ponto.y + d.1,
    };
    if !ponto_no_poligono(novo, &c.contorno) {
        return Err("O ponto sairia do cômodo.".to_owned());
    }
    Ok(novo)
}

/// Quanto o símbolo anda (mm, em planta) quando o apoio passa de `antigo` para `novo`. Na parede,
/// é a diferença de posição no eixo; no piso e no forro, a diferença dos pontos.
pub(crate) fn deslocamento_do_apoio(
    projeto: &Projeto,
    antigo: &ApoioDoPonto,
    novo: &ApoioDoPonto,
) -> (f64, f64) {
    match (antigo, novo) {
        (
            ApoioDoPonto::Parede {
                parede, posicao, ..
            },
            ApoioDoPonto::Parede {
                posicao: nova_posicao,
                ..
            },
        ) => {
            let Some(w) = projeto.paredes().obter(*parede) else {
                return (0.0, 0.0);
            };
            let (dx, dy) = (w.fim.x - w.inicio.x, w.fim.y - w.inicio.y);
            let comprimento = dx.hypot(dy);
            if comprimento <= 1e-9 {
                return (0.0, 0.0);
            }
            let t = nova_posicao - posicao;
            (t * dx / comprimento, t * dy / comprimento)
        }
        (
            ApoioDoPonto::Piso { ponto: a, .. } | ApoioDoPonto::Forro { ponto: a, .. },
            ApoioDoPonto::Piso { ponto: b, .. } | ApoioDoPonto::Forro { ponto: b, .. },
        ) => (b.x - a.x, b.y - a.y),
        _ => (0.0, 0.0),
    }
}

/// Um arco como segmentos: 24 por volta, no mínimo 4 (`circulo`: a volta inteira).
fn arco_em_segmentos(
    centro: Ponto2D,
    raio: f64,
    angulo_inicio: f64,
    angulo_fim: f64,
    circulo: bool,
) -> Vec<Segmento> {
    let varredura = if circulo {
        360.0
    } else {
        (angulo_fim - angulo_inicio).rem_euclid(360.0)
    };
    let n = (((24.0 * varredura) / 360.0).ceil() as usize).max(4);
    let ponto = |k: usize| {
        let a = (angulo_inicio + varredura * k as f64 / n as f64).to_radians();
        Ponto2D::novo(centro.x + raio * a.cos(), centro.y + raio * a.sin())
    };
    (0..n).map(|k| (ponto(k), ponto(k + 1))).collect()
}

/// Os anéis de um polígono (um só se `inicio_aneis` está vazio).
fn aneis<'a>(pontos: &'a [Ponto2D], inicio_aneis: &[usize]) -> Vec<&'a [Ponto2D]> {
    if inicio_aneis.is_empty() {
        return vec![pontos];
    }
    let mut saida = Vec::new();
    for (k, &ini) in inicio_aneis.iter().enumerate() {
        let fim = inicio_aneis.get(k + 1).copied().unwrap_or(pontos.len());
        if ini <= fim && fim <= pontos.len() {
            saida.push(&pontos[ini..fim]);
        }
    }
    saida
}

impl Planta {
    /// O deslocamento (mm) que o arrasto aplica ao apoio `apoio`, do `inicio` ao `atual` do cursor
    /// cru. Parede: a diferença toda, sem restrição (a parede já é a restrição). Piso e forro: o ORTO,
    /// o POLAR e o SALTO valem sobre o deslocamento, em relação à origem dele.
    pub(super) fn deslocamento_do_arrasto(
        &self,
        apoio: &ApoioDoPonto,
        inicio: Ponto2D,
        atual: Ponto2D,
    ) -> (f64, f64) {
        let bruto = Ponto2D::novo(atual.x - inicio.x, atual.y - inicio.y);
        match apoio {
            ApoioDoPonto::Parede { .. } => (bruto.x, bruto.y),
            ApoioDoPonto::Piso { .. } | ApoioDoPonto::Forro { .. } => {
                let r = self
                    .modos
                    .entrada
                    .modos
                    .restringir(Some(Ponto2D::novo(0.0, 0.0)), bruto);
                (r.x, r.y)
            }
        }
    }

    /// Os traços do símbolo do ponto `ponto`, deslocados pelo que o arrasto leva ao apoio. Vazio se
    /// a vista não é a do gesto (`escopo`), se o arrasto não pode gravar ou se o símbolo não aparece.
    pub(super) fn previa_do_ponto(
        &self,
        mundo: &Mundo<'_>,
        ponto: Id<Ponto>,
        apoio: &ApoioDoPonto,
        escopo: Escopo,
        inicio: Ponto2D,
        atual: Ponto2D,
    ) -> Vec<Segmento> {
        // As mesmas condições de `soltar_ponto`: sem prévia se o soltar não moveria.
        if self.maquina.is_some() || self.escopo_da_tela() != Some(escopo) {
            return Vec::new();
        }
        match mundo.projeto.pontos().obter(ponto) {
            Some(p) if mesmo_apoio(&p.apoio, apoio) => {}
            _ => return Vec::new(),
        }
        let Some((_, v)) = self.cache_gerada.as_ref() else {
            return Vec::new();
        };
        let Some(entidades) = v.objetos.entidades.get(&ponto.uuid()) else {
            return Vec::new();
        };
        let d = self.deslocamento_do_arrasto(apoio, inicio, atual);
        let Ok(novo) = apoio_levado(mundo.projeto, ponto, d) else {
            return Vec::new();
        };
        let (dx, dy) = deslocamento_do_apoio(mundo.projeto, apoio, &novo);
        let leva = |p: &Ponto2D| Ponto2D::novo(p.x + dx, p.y + dy);
        let mut saida: Vec<Segmento> = Vec::new();
        for p in &v.exibicao.primitivas {
            let Some(origem) = p.origem else { continue };
            if !entidades.contains(&origem) {
                continue;
            }
            match &p.forma {
                FormaPrimitiva::Segmento { a, b } => saida.push((leva(a), leva(b))),
                FormaPrimitiva::Arco {
                    centro,
                    raio,
                    angulo_inicio,
                    angulo_fim,
                    circulo,
                } => {
                    for (a, b) in
                        arco_em_segmentos(*centro, *raio, *angulo_inicio, *angulo_fim, *circulo)
                    {
                        saida.push((leva(&a), leva(&b)));
                    }
                }
                FormaPrimitiva::Poligono {
                    pontos,
                    inicio_aneis,
                } => {
                    for anel in aneis(pontos, inicio_aneis) {
                        if anel.len() < 2 {
                            continue;
                        }
                        // Cada ponto do anel com o seguinte; o último fecha com o primeiro.
                        for (a, b) in anel.iter().zip(anel.iter().cycle().skip(1)) {
                            saida.push((leva(a), leva(b)));
                        }
                    }
                }
                FormaPrimitiva::Texto(_) => {}
            }
        }
        saida
    }

    /// O ponto de instalação que um botão esquerdo em `cur` pega para arrastar: sem comando ativo,
    /// com a planta gerada na tela, sem nada selecionado no desenho livre, com exatamente um ponto
    /// selecionado no modelo, e alguma entidade dele entre as candidatas sob a mira (mesmo que outro
    /// objeto esteja por cima). Devolve o ponto, a vista e o apoio de agora.
    pub(super) fn ponto_para_arrastar(
        &mut self,
        mundo: &mut Mundo<'_>,
        cur: Ponto2D,
    ) -> Option<(Id<Ponto>, Escopo, ApoioDoPonto)> {
        if self.maquina.is_some() || !self.selecao.esta_vazia() {
            return None;
        }
        let escopo = self.escopo_da_tela()?;
        let ponto = match mundo.selecao_do_modelo.as_deref() {
            Some(s) if s.len() == 1 => match s.itens().next()? {
                Item::Ponto(id) => id,
                _ => return None,
            },
            _ => return None,
        };
        self.garantir_caches(mundo);
        let tol = self.meio_lado();
        let (_, v) = self
            .cache_gerada
            .as_ref()
            .filter(|_| self.e_planta_gerada())?;
        let entidades = v.objetos.entidades.get(&ponto.uuid())?;
        let candidatas = Cenario::sem_camadas(&v.exibicao).candidatas_na_mira(cur, tol);
        if !candidatas.iter().any(|c| entidades.contains(c)) {
            return None;
        }
        let apoio = mundo.projeto.pontos().obter(ponto)?.apoio.clone();
        Some((ponto, escopo, apoio))
    }

    /// Solta o arrasto do ponto `ponto` com o deslocamento `d` (mm). Um passo de desfazer, só se o
    /// apoio mudou. Sem gravar e sem mensagem se o apoio mudou desde o começo do arrasto (um
    /// desfazer no meio, por exemplo) ou se há comando ativo. Com a vista trocada ou o ponto
    /// apagado no meio, nada muda.
    pub(super) fn soltar_ponto(
        &mut self,
        mundo: &mut Mundo<'_>,
        ponto: Id<Ponto>,
        escopo: Escopo,
        apoio_do_inicio: &ApoioDoPonto,
        d: (f64, f64),
    ) {
        if mundo.somente_leitura {
            self.linha
                .erro("O projeto está aberto somente para leitura.");
            return;
        }
        if self.maquina.is_some() || self.escopo_da_tela() != Some(escopo) {
            return;
        }
        let Some(antigo) = mundo.projeto.pontos().obter(ponto).map(|p| p.apoio.clone()) else {
            return;
        };
        if !mesmo_apoio(&antigo, apoio_do_inicio) {
            return;
        }
        let novo = match apoio_levado(mundo.projeto, ponto, d) {
            Ok(apoio) => apoio,
            Err(e) => {
                self.linha.erro(e);
                return;
            }
        };
        if mesmo_apoio(&novo, &antigo) {
            return;
        }
        match mundo.transacao("Mover ponto", |tx| {
            tx.alterar(ponto, |p: &mut Ponto| p.apoio = novo.clone())
        }) {
            Ok(()) => {
                self.mudancas += 1;
                self.linha.info("Ponto movido.");
            }
            Err(e) => self.linha.erro(e),
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use modelo::{Ambiente, Comodo, Fase, LadoReferencia, Nivel, Parede, Projeto};

    fn pt(x: f64, y: f64) -> PontoPlanta {
        PontoPlanta { x, y }
    }

    /// Uma parede (`inicio`..`fim`), um cômodo (0,0)-(4000,3000) e um ponto por apoio.
    struct Cena {
        projeto: Projeto,
        parede: Id<Parede>,
        comodo: Id<Comodo>,
    }

    fn cena(inicio: PontoPlanta, fim: PontoPlanta) -> Cena {
        let mut projeto = Projeto::novo("teste");
        let ((parede, comodo), _) = projeto
            .transacao("cena", |tx| {
                let nivel = tx.inserir(Nivel {
                    nome: "Térreo".into(),
                    elevacao: 0.0,
                    pe_direito: 2700.0,
                    ordem: 0,
                    etiquetas: Vec::new(),
                });
                let ambiente = tx.inserir(Ambiente {
                    nome: "Sala".into(),
                    pe_direito: 2700.0,
                    ordem: 0,
                    nivel: Some(nivel),
                    etiquetas: Vec::new(),
                    codigo: 1,
                });
                let parede = tx.inserir(Parede {
                    ambiente,
                    nivel: Some(nivel),
                    inicio,
                    fim,
                    espessura: 150.0,
                    altura: 2700.0,
                    lado_referencia: LadoReferencia::Centro,
                    fase: Fase::Existente,
                    etiquetas: Vec::new(),
                    material_face_esquerda: None,
                    material_face_direita: None,
                });
                let comodo = tx.inserir(Comodo {
                    nome: "Sala".into(),
                    nivel,
                    ambiente: Some(ambiente),
                    contorno: vec![
                        pt(0.0, 0.0),
                        pt(4000.0, 0.0),
                        pt(4000.0, 3000.0),
                        pt(0.0, 3000.0),
                    ],
                    pe_direito: None,
                    etiquetas: Vec::new(),
                    medidas_travadas: Vec::new(),
                });
                Ok((parede, comodo))
            })
            .unwrap();
        Cena {
            projeto,
            parede,
            comodo,
        }
    }

    fn ponto_na_parede(c: &mut Cena, posicao: f64) -> Id<Ponto> {
        let apoio = ApoioDoPonto::Parede {
            parede: c.parede,
            posicao,
            lado_referencia: true,
        };
        let (id, _) = c
            .projeto
            .transacao("ponto", move |tx| {
                Ok(tx.inserir(Ponto {
                    tipo: modelo::TipoDePonto::Interruptor,
                    apoio,
                    altura: None,
                    cano: Vec::new(),
                    potencia_w: None,
                    comandos: Vec::new(),
                    circuito: None,
                    observacao: String::new(),
                    fase: Fase::Existente,
                    etiquetas: Vec::new(),
                }))
            })
            .unwrap();
        id
    }

    fn ponto_no_piso(c: &mut Cena, ponto: PontoPlanta) -> Id<Ponto> {
        let apoio = ApoioDoPonto::Piso {
            comodo: c.comodo,
            ponto,
        };
        let (id, _) = c
            .projeto
            .transacao("ponto", move |tx| {
                Ok(tx.inserir(Ponto {
                    tipo: modelo::TipoDePonto::TomadaBaixa,
                    apoio,
                    altura: None,
                    cano: Vec::new(),
                    potencia_w: None,
                    comandos: Vec::new(),
                    circuito: None,
                    observacao: String::new(),
                    fase: Fase::Existente,
                    etiquetas: Vec::new(),
                }))
            })
            .unwrap();
        id
    }

    fn posicao_de(a: &ApoioDoPonto) -> f64 {
        match a {
            ApoioDoPonto::Parede { posicao, .. } => *posicao,
            outro => panic!("devia ser parede, veio {outro:?}"),
        }
    }

    fn parede_sul() -> Cena {
        cena(pt(0.0, 0.0), pt(4000.0, 0.0))
    }

    #[test]
    fn parede_anda_pela_projecao_do_deslocamento() {
        let mut c = parede_sul();
        let id = ponto_na_parede(&mut c, 1000.0);
        let a = apoio_levado(&c.projeto, id, (500.0, 900.0)).unwrap();
        assert_eq!(posicao_de(&a), 1500.0);
    }

    #[test]
    fn parede_para_nas_pontas() {
        let mut c = parede_sul();
        let id = ponto_na_parede(&mut c, 1000.0);
        assert_eq!(
            posicao_de(&apoio_levado(&c.projeto, id, (9000.0, 0.0)).unwrap()),
            4000.0
        );
        assert_eq!(
            posicao_de(&apoio_levado(&c.projeto, id, (-1200.0, 0.0)).unwrap()),
            0.0
        );
    }

    #[test]
    fn parede_no_sentido_contrario_usa_o_eixo_da_parede() {
        let mut c = cena(pt(0.0, 3000.0), pt(0.0, 0.0));
        let id = ponto_na_parede(&mut c, 1000.0);
        assert_eq!(
            posicao_de(&apoio_levado(&c.projeto, id, (0.0, 200.0)).unwrap()),
            800.0
        );
    }

    #[test]
    fn parede_nas_pontas_exatas_aceita_zero_e_comprimento() {
        let mut c = parede_sul();
        let id = ponto_na_parede(&mut c, 1000.0);
        assert_eq!(
            posicao_de(&apoio_levado(&c.projeto, id, (-1000.0, 0.0)).unwrap()),
            0.0
        );
        assert_eq!(
            posicao_de(&apoio_levado(&c.projeto, id, (3000.0, 0.0)).unwrap()),
            4000.0
        );
    }

    #[test]
    fn piso_anda_em_x_e_y_dentro_do_comodo() {
        let mut c = parede_sul();
        let id = ponto_no_piso(&mut c, pt(2000.0, 1500.0));
        let a = apoio_levado(&c.projeto, id, (-500.0, 300.0)).unwrap();
        assert_eq!(
            a,
            ApoioDoPonto::Piso {
                comodo: c.comodo,
                ponto: pt(1500.0, 1800.0)
            }
        );
    }

    #[test]
    fn borda_do_comodo_aceita_e_um_mm_fora_recusa() {
        let mut c = parede_sul();
        let id = ponto_no_piso(&mut c, pt(2000.0, 1500.0));
        assert!(apoio_levado(&c.projeto, id, (2000.0, 1500.0)).is_ok());
        assert_eq!(
            apoio_levado(&c.projeto, id, (2001.0, 0.0)).unwrap_err(),
            "O ponto sairia do cômodo."
        );
    }

    #[test]
    fn forro_segue_a_mesma_regra_do_piso() {
        let mut c = parede_sul();
        let apoio = ApoioDoPonto::Forro {
            comodo: c.comodo,
            ponto: pt(100.0, 100.0),
        };
        let (id, _) = c
            .projeto
            .transacao("forro", move |tx| {
                Ok(tx.inserir(Ponto {
                    tipo: modelo::TipoDePonto::LuzDeTeto,
                    apoio,
                    altura: None,
                    cano: Vec::new(),
                    potencia_w: None,
                    comandos: Vec::new(),
                    circuito: None,
                    observacao: String::new(),
                    fase: Fase::Existente,
                    etiquetas: Vec::new(),
                }))
            })
            .unwrap();
        assert_eq!(
            apoio_levado(&c.projeto, id, (-200.0, 0.0)).unwrap_err(),
            "O ponto sairia do cômodo."
        );
        assert_eq!(
            apoio_levado(&c.projeto, id, (300.0, 400.0)).unwrap(),
            ApoioDoPonto::Forro {
                comodo: c.comodo,
                ponto: pt(400.0, 500.0)
            }
        );
    }

    #[test]
    fn d_nao_finito_e_ponto_inexistente_recusam() {
        let mut c = parede_sul();
        let id = ponto_na_parede(&mut c, 1000.0);
        assert_eq!(
            apoio_levado(&c.projeto, id, (f64::NAN, 0.0)).unwrap_err(),
            "Ponto inválido."
        );
        assert_eq!(
            apoio_levado(&c.projeto, id, (0.0, f64::INFINITY)).unwrap_err(),
            "Ponto inválido."
        );
        let apagado = ponto_no_piso(&mut c, pt(10.0, 10.0));
        c.projeto
            .transacao("apagar ponto", |tx| tx.remover(apagado).map(|_| ()))
            .unwrap();
        assert_eq!(
            apoio_levado(&c.projeto, apagado, (1.0, 0.0)).unwrap_err(),
            "Esse ponto não existe mais."
        );
    }
}
