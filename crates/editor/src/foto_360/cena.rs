//! O piso e o teto que a foto 360° precisa em cada cômodo: a câmera olha para todos os lados, então
//! nenhum cômodo pode ficar sem chão nem sem teto. Não muda o projeto: só a cena da foto.

use modelo::{Comodo, Fase, Id, Parede, PontoPlanta, Projeto};
use vista3d::cena::{
    Aparencia, CenaVista, IdAparencia, PapelIa, ReferenciaObjeto, TipoIa, malha_laje,
};
use vista3d::reforma::fase_do_objeto;

use super::pe_seguro;

/// Piso automático: de `elevação - 12` a `elevação - 2`, em mm. Os 2 mm abaixo evitam que ele brigue
/// com um piso importado ou laje na mesma cota: esse ganha.
const PISO_Z0_MM: f64 = -12.0;
const PISO_Z1_MM: f64 = -2.0;
/// Teto automático: de `elevação + pé-direito - 20` a `- 15`, em mm. Os 20 mm deixam o teto abaixo
/// do piso automático do andar de cima.
const TETO_Z0_MM: f64 = -20.0;
const TETO_Z1_MM: f64 = -15.0;

/// O que uma laje automática é: o grupo (e o nome), a cor do vértice e a aparência dela.
struct Molde {
    grupo: &'static str,
    cor: [u8; 4],
    aparencia: Aparencia,
}

/// Acrescenta à cena o que a foto 360° precisa e devolve o que só a câmera vê.
///
/// a. Sem `ja_tem_pisos_e_forros` (marcenaria), acrescenta os pisos e forros do projeto e tira os que
///    estão a demolir. Os ids da cena renumeram, por isso as marcas usam a referência.
/// b. Cada cômodo válido sem piso na cena com contorno inteiro ganha um piso automático.
/// b2. Cada parede da cena que tem abertura ganha uma laje no vão (o fecho convexo da malha dela).
/// c. Cada cômodo válido sem forro na cena com contorno inteiro ganha um teto automático.
/// d. Cada um tem o papel de `obra.rs` (piso ou forro, ambiente). Cada aparência nasce só se usada.
///
/// Devolve as referências do que esta função acrescentou e cuja caixa começa a `z_do_olho` ou acima.
/// Acima do olho o teto só aparece para a câmera e para os reflexos: se fizesse sombra, escureceria o
/// cômodo. O que já estava na cena não entra na lista (o forro do modo Arquitetura segue fazendo sombra).
pub(crate) fn completar_cena(
    cena: &mut CenaVista,
    projeto: &Projeto,
    ja_tem_pisos_e_forros: bool,
    z_do_olho: f64,
) -> Vec<ReferenciaObjeto> {
    let mut acrescentados: Vec<ReferenciaObjeto> = Vec::new();
    if !ja_tem_pisos_e_forros {
        let antes = cena.objetos.len();
        vista3d::acrescentar_pisos_e_forros(cena, projeto);
        acrescentados.extend(cena.objetos[antes..].iter().map(|o| o.referencia));
        tirar_os_a_demolir(cena, projeto);
        acrescentados.retain(|r| tem_objeto(cena, r));
    }

    let mut ap_piso: Option<IdAparencia> = None;
    let mut ap_teto: Option<IdAparencia> = None;
    let piso = Molde {
        grupo: "Piso",
        cor: [200, 200, 200, 255],
        aparencia: Aparencia::opaca("Piso", [200, 200, 200], 0.80, 0.0),
    };
    let teto = Molde {
        grupo: "Forro",
        cor: [246, 245, 241, 255],
        aparencia: Aparencia::opaca("Forro", [246, 245, 241], 0.90, 0.0),
    };

    lajes_dos_vaos(cena, projeto, &piso, &mut ap_piso, &mut acrescentados);

    for (id, comodo) in projeto.comodos().iter() {
        let Some(elevacao) = elevacao_do_comodo(projeto, comodo) else {
            continue;
        };
        if tem_piso_inteiro_na_cena(cena, projeto, id) {
            continue;
        }
        let referencia = ReferenciaObjeto::Piso {
            piso: Id::de_uuid(id.uuid()),
        };
        let z = (elevacao + PISO_Z0_MM, elevacao + PISO_Z1_MM);
        if laje_automatica(cena, &mut ap_piso, &piso, &comodo.contorno, z, referencia) {
            acrescentados.push(referencia);
        }
    }

    for (id, comodo) in projeto.comodos().iter() {
        let Some(elevacao) = elevacao_do_comodo(projeto, comodo) else {
            continue;
        };
        if tem_forro_inteiro_na_cena(cena, projeto, id) {
            continue;
        }
        let pe = pe_seguro(projeto.pe_direito_efetivo(id));
        let referencia = ReferenciaObjeto::Forro {
            forro: Id::de_uuid(id.uuid()),
        };
        let z = (elevacao + pe + TETO_Z0_MM, elevacao + pe + TETO_Z1_MM);
        if laje_automatica(cena, &mut ap_teto, &teto, &comodo.contorno, z, referencia) {
            acrescentados.push(referencia);
        }
    }

    acrescentados.retain(|r| {
        cena.objetos
            .iter()
            .find(|o| o.referencia == *r)
            .is_some_and(|o| o.caixa.min[2] >= z_do_olho)
    });
    acrescentados
}

/// Uma laje no vão de cada parede da cena que tem abertura (porta ou passagem), sobre o fecho convexo
/// em planta da malha dela. O contorno do cômodo sai da face interna das paredes: sem isso, o vão
/// mostraria o céu no chão. Só entra se o projeto tem cômodo válido. Fica 2 mm abaixo do piso
/// automático, que ganha onde os dois se encontram.
fn lajes_dos_vaos(
    cena: &mut CenaVista,
    projeto: &Projeto,
    molde: &Molde,
    ap: &mut Option<IdAparencia>,
    acrescentados: &mut Vec<ReferenciaObjeto>,
) {
    if !projeto
        .comodos()
        .iter()
        .any(|(_, c)| elevacao_do_comodo(projeto, c).is_some())
    {
        return;
    }
    let paredes: Vec<Id<Parede>> = cena
        .objetos
        .iter()
        .filter_map(|o| match o.referencia {
            ReferenciaObjeto::Parede { parede } => Some(parede),
            _ => None,
        })
        .collect();
    for id in paredes {
        let Some(parede) = projeto.paredes().obter(id) else {
            continue;
        };
        if !projeto.aberturas().iter().any(|(_, a)| a.parede == id) {
            continue;
        }
        let Some(fecho) = fecho_da_parede(cena, id) else {
            continue;
        };
        let cota = projeto.vista().cota_da_parede(parede);
        let referencia = ReferenciaObjeto::Piso {
            piso: Id::de_uuid(id.uuid()),
        };
        if laje_automatica(
            cena,
            ap,
            molde,
            &fecho,
            (cota - 14.0, cota - 4.0),
            referencia,
        ) {
            acrescentados.push(referencia);
        }
    }
}

/// O fecho convexo em planta dos vértices finitos da malha da parede na cena (`None` se tem menos de
/// 3 pontos).
fn fecho_da_parede(cena: &CenaVista, parede: Id<Parede>) -> Option<Vec<PontoPlanta>> {
    let objeto = cena
        .objetos
        .iter()
        .find(|o| o.referencia == ReferenciaObjeto::Parede { parede })?;
    let pontos: Vec<[f64; 2]> = objeto
        .malha
        .posicoes
        .iter()
        .filter(|p| p.iter().all(|c| c.is_finite()))
        .map(|p| [p[0], p[1]])
        .collect();
    let fecho = super::obstaculos::fecho_convexo(&pontos);
    (fecho.len() >= 3).then(|| {
        fecho
            .iter()
            .map(|q| PontoPlanta::novo(q[0], q[1]))
            .collect()
    })
}

/// A elevação do nível do cômodo, se ele é válido (nível existe e contorno com 3 pontos ou mais).
fn elevacao_do_comodo(projeto: &Projeto, comodo: &Comodo) -> Option<f64> {
    if comodo.contorno.len() < 3 {
        return None;
    }
    projeto.niveis().obter(comodo.nivel).map(|n| n.elevacao)
}

/// Tira da cena os pisos e forros cuja fase é a demolir. Sem nenhum, a cena fica como está.
fn tirar_os_a_demolir(cena: &mut CenaVista, projeto: &Projeto) {
    let a_tirar = |r: &ReferenciaObjeto| {
        matches!(
            r,
            ReferenciaObjeto::Piso { .. } | ReferenciaObjeto::Forro { .. }
        ) && fase_do_objeto(projeto, r) == Some(Fase::Demolir)
    };
    if cena.objetos.iter().any(|o| a_tirar(&o.referencia)) {
        *cena = cena.filtrada(|o| !a_tirar(&o.referencia));
    }
}

fn tem_objeto(cena: &CenaVista, referencia: &ReferenciaObjeto) -> bool {
    cena.objetos.iter().any(|o| o.referencia == *referencia)
}

/// Se a cena já tem um piso do cômodo que cubra o contorno inteiro. Um piso automático do cômodo
/// (id igual ao do cômodo) também conta, para não duplicar numa segunda passagem.
fn tem_piso_inteiro_na_cena(cena: &CenaVista, projeto: &Projeto, comodo: Id<Comodo>) -> bool {
    cena.objetos.iter().any(|o| match o.referencia {
        ReferenciaObjeto::Piso { piso } => {
            piso.uuid() == comodo.uuid()
                || projeto
                    .pisos()
                    .obter(piso)
                    .is_some_and(|p| p.comodo == comodo && p.contorno.is_none())
        }
        _ => false,
    })
}

/// Se a cena já tem um forro do cômodo que cubra o contorno inteiro (ou um teto automático dele).
fn tem_forro_inteiro_na_cena(cena: &CenaVista, projeto: &Projeto, comodo: Id<Comodo>) -> bool {
    cena.objetos.iter().any(|o| match o.referencia {
        ReferenciaObjeto::Forro { forro } => {
            forro.uuid() == comodo.uuid()
                || projeto
                    .forros()
                    .obter(forro)
                    .is_some_and(|f| f.comodo == comodo && f.contorno.is_none())
        }
        _ => false,
    })
}

/// Acrescenta uma laje automática sobre o contorno, entre `z.0` e `z.1`. Malha vazia (sem área) não
/// entra e não cria a aparência. Devolve se entrou.
fn laje_automatica(
    cena: &mut CenaVista,
    ap: &mut Option<IdAparencia>,
    molde: &Molde,
    contorno: &[PontoPlanta],
    z: (f64, f64),
    referencia: ReferenciaObjeto,
) -> bool {
    if malha_laje(contorno, &[], z.0, z.1, molde.cor, 0)
        .triangulos
        .is_empty()
    {
        return false;
    }
    let ap_id = *ap.get_or_insert_with(|| cena.adicionar_aparencia(molde.aparencia.clone()));
    let malha = malha_laje(contorno, &[], z.0, z.1, molde.cor, ap_id);
    let oid = cena.adicionar(referencia, molde.grupo.to_string(), malha);
    cena.definir_papel(
        oid,
        PapelIa {
            grupo: molde.grupo.to_string(),
            tipo: TipoIa::Ambiente,
        },
    );
    true
}
