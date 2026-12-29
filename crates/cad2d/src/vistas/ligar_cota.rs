//! Ligar uma cota feita à mão a um objeto do projeto (parede, abertura ou móvel) pelo ponto que
//! ela captura na planta, e religar o desenho livre quando o projeto muda.
//!
//! A referência que vale é a que a planta põe a até 1,0 mm do ponto capturado. A primeira busca
//! é o objeto capturado (se é parede, as aberturas dela; se é abertura, a parede dela). A segunda
//! busca, só se a primeira não achou, são as outras paredes do mesmo nível e as aberturas delas
//! (canto e T: o ponto pode ser a ponta de outra parede).
//!
//! Empate (diferença de até 1e-6 mm entre duas distâncias): vale a primeira na ordem fixa das
//! referências: paredes, meios de parede, aberturas e móveis.

use modelo::{
    Abertura, Documento2D, Forma2D, Id, IdQualquer, Laje, LigacaoObjeto, Movel, Nivel, Parede,
    Pilar, Ponto2D, Projeto, ReferenciaObjeto, Uuid, Viga,
};

use super::avaliador::{Avaliador, ProjecaoDaVista};
use super::{ParametrosVista, nivel_de_planta_da_parede, religar_cotas};
use crate::edicao::ponta_ligada_a_objeto;
use crate::exibicao::mm_por_unidade;

/// Distância máxima, em mm, entre a referência e o ponto capturado (inclusive).
const RAIO_DA_REFERENCIA_MM: f64 = 1.0;

/// Diferença, em mm, abaixo da qual duas distâncias empatam.
const EMPATE_MM: f64 = 1e-6;

/// Os objetos cujas referências entram numa busca.
#[derive(Default)]
struct Conjunto {
    paredes: Vec<Id<Parede>>,
    aberturas: Vec<Id<Abertura>>,
    moveis: Vec<Id<Movel>>,
}

/// A ligação de uma ponta de cota ao objeto do projeto cuja referência de planta cai a até 1,0
/// mm de `ponto`. `capturado` é o uuid do objeto que gerou a entidade capturada: parede,
/// abertura ou móvel, nessa ordem de procura. Outro tipo ou um uuid que não existe: `None`.
/// Ponto que não é finito: `None`.
pub fn ligacao_do_ponto_na_planta(
    projeto: &Projeto,
    capturado: Uuid,
    ponto: Ponto2D,
) -> Option<LigacaoObjeto> {
    if !(ponto.x.is_finite() && ponto.y.is_finite()) {
        return None;
    }
    let (primeira, segunda) = buscas(projeto, capturado)?;
    let parametros = ParametrosVista::default();
    let mut av = Avaliador::novo(projeto, &parametros);
    let achou = melhor(&mut av, &referencias(&primeira), ponto);
    achou.or_else(|| {
        let segunda = segunda?;
        melhor(&mut av, &referencias(&segunda), ponto)
    })
}

/// Solta as pontas de cota ligadas a objeto que a pessoa moveu. O documento de partida já vem
/// religado às posições atuais do projeto, então a diferença entre a ponta da cota e a referência
/// avaliada na planta só pode vir do que se fez com a cota (mover, girar, espelhar ou copiar): a
/// ponta que cai a mais de 1,0 mm da referência fica solta (`LigacaoCota::default()`), e a cota
/// não volta sozinha para o lugar antigo. Ponta cujo objeto não se avalia: não mexe. Só as pontas
/// 0 e 1 (origens 13 e 14) são de cota ligada a objeto.
pub fn soltar_cotas_arrastadas(projeto: &Projeto, documento: &mut Documento2D) {
    let parametros = ParametrosVista::default();
    let mut av = Avaliador::novo(projeto, &parametros);
    for e in &mut documento.modelo {
        let Forma2D::Cota(c) = &mut e.forma else {
            continue;
        };
        for ponta in 0..2usize {
            let Some(l) = ponta_ligada_a_objeto(c, ponta) else {
                continue;
            };
            let Some(p) = av.no_desenho(&ProjecaoDaVista::Planta, &l) else {
                continue;
            };
            let atual = if ponta == 0 { c.ponto13 } else { c.ponto14 };
            if (p.0 - atual.x).hypot(p.1 - atual.y) > RAIO_DA_REFERENCIA_MM {
                c.ligacoes[ponta] = modelo::LigacaoCota::default();
            }
        }
    }
}

/// O desenho livre religado às posições atuais do projeto, se ele tem cota com ponta ligada a
/// objeto. `None` se a unidade dele não é o mm (a ligação mede em mm) ou se nenhuma cota tem
/// essa ponta. Os avisos da religação são descartados: a ponta cujo objeto sumiu fica solta,
/// sem erro.
pub fn desenho_livre_religado(projeto: &Projeto, documento: &Documento2D) -> Option<Documento2D> {
    if (mm_por_unidade(documento.unidade) - 1.0).abs() > 1e-9 {
        return None;
    }
    let tem_ponta_em_objeto = documento.modelo.iter().any(|e| match &e.forma {
        Forma2D::Cota(c) => (0..c.ligacoes.len()).any(|p| ponta_ligada_a_objeto(c, p).is_some()),
        _ => false,
    });
    if !tem_ponta_em_objeto {
        return None;
    }
    let mut copia = documento.clone();
    let _avisos = religar_cotas(
        projeto,
        &mut copia,
        &ProjecaoDaVista::Planta,
        &ParametrosVista::default(),
    );
    Some(copia)
}

/// A primeira busca e, se o capturado é parede ou abertura, a segunda. `None` se o uuid não é de
/// parede, abertura nem móvel do projeto.
fn buscas(projeto: &Projeto, capturado: Uuid) -> Option<(Conjunto, Option<Conjunto>)> {
    let parede: Id<Parede> = Id::de_uuid(capturado);
    if projeto.paredes().contem(parede) {
        let primeira = Conjunto {
            paredes: vec![parede],
            aberturas: aberturas_das(projeto, &[parede]),
            moveis: vec![],
        };
        return Some((primeira, vizinhas(projeto, parede)));
    }
    let abertura: Id<Abertura> = Id::de_uuid(capturado);
    if let Some(ab) = projeto.aberturas().obter(abertura) {
        let dona = ab.parede;
        let primeira = Conjunto {
            paredes: vec![dona],
            aberturas: vec![abertura],
            moveis: vec![],
        };
        return Some((primeira, vizinhas(projeto, dona)));
    }
    let movel: Id<Movel> = Id::de_uuid(capturado);
    if projeto.moveis().contem(movel) {
        let primeira = Conjunto {
            moveis: vec![movel],
            ..Conjunto::default()
        };
        return Some((primeira, None));
    }
    let nivel = nivel_sem_referencia(projeto, capturado)?;
    Some((
        Conjunto::default(),
        Some(vizinhas_do_nivel(projeto, Some(nivel), None)),
    ))
}

/// As aberturas de `paredes`, em ordem de `Id`.
fn aberturas_das(projeto: &Projeto, paredes: &[Id<Parede>]) -> Vec<Id<Abertura>> {
    let mut ids: Vec<Id<Abertura>> = projeto
        .aberturas()
        .iter()
        .filter(|(_, a)| paredes.contains(&a.parede))
        .map(|(id, _)| id)
        .collect();
    ids.sort();
    ids
}

/// As outras paredes do nível de `parede`, em ordem de `Id`, com as aberturas delas. `None` se a
/// parede não existe.
fn vizinhas(projeto: &Projeto, parede: Id<Parede>) -> Option<Conjunto> {
    let nivel = nivel_de_planta_da_parede(projeto, projeto.paredes().obter(parede)?);
    Some(vizinhas_do_nivel(projeto, nivel, Some(parede)))
}

/// As paredes do `nivel` (todas, menos `excluir`), em ordem de `Id`, com as aberturas delas.
fn vizinhas_do_nivel(
    projeto: &Projeto,
    nivel: Option<Id<Nivel>>,
    excluir: Option<Id<Parede>>,
) -> Conjunto {
    let mut paredes: Vec<Id<Parede>> = projeto
        .paredes()
        .iter()
        .filter(|(id, p)| Some(*id) != excluir && nivel_de_planta_da_parede(projeto, p) == nivel)
        .map(|(id, _)| id)
        .collect();
    paredes.sort();
    let aberturas = aberturas_das(projeto, &paredes);
    Conjunto {
        paredes,
        aberturas,
        moveis: vec![],
    }
}

/// O nível de uma laje, viga ou pilar: o objeto que não tem referência de planta, mas cuja captura
/// (o canto de uma laje, por exemplo) pede as paredes do nível dele. `None` para os outros tipos.
fn nivel_sem_referencia(projeto: &Projeto, uuid: Uuid) -> Option<Id<Nivel>> {
    let laje: Id<Laje> = Id::de_uuid(uuid);
    if let Some(l) = projeto.lajes().obter(laje) {
        return Some(l.nivel);
    }
    let viga: Id<Viga> = Id::de_uuid(uuid);
    if let Some(v) = projeto.vigas().obter(viga) {
        return Some(v.nivel);
    }
    let pilar: Id<Pilar> = Id::de_uuid(uuid);
    projeto.pilares().obter(pilar).map(|p| p.nivel)
}

/// As referências de um conjunto, na ordem fixa: as de parede (`fim` falso e verdadeiro, faces 0,
/// 1 e 2), as de meio de parede (faces 0 e 1), as de abertura e as de móvel.
fn referencias(c: &Conjunto) -> Vec<LigacaoObjeto> {
    let mut v = Vec::new();
    for &p in &c.paredes {
        for fim in [false, true] {
            for face in 0..3u8 {
                v.push(ligacao(
                    IdQualquer::de(p),
                    ReferenciaObjeto::Parede {
                        fim,
                        face,
                        topo: false,
                    },
                ));
            }
        }
    }
    for &p in &c.paredes {
        for face in 0..2u8 {
            v.push(ligacao(
                IdQualquer::de(p),
                ReferenciaObjeto::ParedeNoMeio { face },
            ));
        }
    }
    for &a in &c.aberturas {
        for fim in [false, true] {
            for face in 0..3u8 {
                v.push(ligacao(
                    IdQualquer::de(a),
                    ReferenciaObjeto::Abertura {
                        fim,
                        face,
                        topo: false,
                    },
                ));
            }
        }
    }
    for &m in &c.moveis {
        for x_max in [false, true] {
            for y_max in [false, true] {
                v.push(ligacao(
                    IdQualquer::de(m),
                    ReferenciaObjeto::Movel {
                        x_max,
                        y_max,
                        z_max: false,
                    },
                ));
            }
        }
    }
    v
}

fn ligacao(objeto: IdQualquer, referencia: ReferenciaObjeto) -> LigacaoObjeto {
    LigacaoObjeto {
        objeto,
        referencia,
        vista: 0,
    }
}

/// A referência de `refs` que cai a até 1,0 mm de `ponto` na planta, a mais perto. Empate: a
/// primeira da lista.
fn melhor(av: &mut Avaliador<'_>, refs: &[LigacaoObjeto], ponto: Ponto2D) -> Option<LigacaoObjeto> {
    let mut escolhida: Option<(f64, LigacaoObjeto)> = None;
    for l in refs {
        let Some(p) = av.no_desenho(&ProjecaoDaVista::Planta, l) else {
            continue;
        };
        let d = (p.0 - ponto.x).hypot(p.1 - ponto.y);
        if d > RAIO_DA_REFERENCIA_MM {
            continue;
        }
        match escolhida {
            Some((m, _)) if d >= m - EMPATE_MM => {}
            _ => escolhida = Some((d, *l)),
        }
    }
    escolhida.map(|(_, l)| l)
}
