//! Fase da reforma no 3D (I7). O que será demolido (`Fase::Demolir`) não aparece no 3D por padrão:
//! sai da cena, e por isso não é clicável, não entra no enquadrar, nas imagens exportadas, nos passes
//! de IA nem no corte 3D. Com `mostrar_a_demolir`, o que sai a demolir aparece numa aparência própria,
//! avermelhada ("A demolir"), para não se confundir com o que fica.
//!
//! Quem usa a cena para posicionar (móvel ao lado da obra, importação) usa a cena com tudo, inclusive
//! o que será demolido: o lugar não muda com o item "Mostrar o que será demolido" (MEN-3).
//! A cena filtrada serve só para exibir; a posição sai da cena completa.

use std::collections::HashSet;

use modelo::{Fase, Projeto};

use crate::cena::{Aparencia, CenaVista, ReferenciaObjeto};

/// Cor (RGBA) de um objeto a demolir na maquete, e cor base da aparência "A demolir" no Realista.
const COR_A_DEMOLIR: [u8; 4] = [200, 70, 60, 255];

/// Quanto a face "A demolir" sai da própria superfície, na direção da normal, em mm. Com a nova geometria
/// no mesmo lugar, a face vermelha fica sempre por cima dela, sem piscar (item 5 da revisão do PR 3). É só
/// do desenho (`ObjetoVista::afastamento_do_desenho_mm`): a malha fica exata, e a medida e o corte 2D dão a
/// espessura real (BLOQ-1 da revisão do PR 3).
const AFASTAMENTO_A_DEMOLIR_MM: f64 = 2.0;

/// A fase do objeto do projeto que `referencia` cita. `None` para o que não tem fase (chapas, móveis,
/// decorações, bancadas) e para o que já não existe no projeto.
pub fn fase_do_objeto(projeto: &Projeto, referencia: &ReferenciaObjeto) -> Option<Fase> {
    match *referencia {
        ReferenciaObjeto::Parede { parede } => projeto.obter(parede).map(|o| o.fase),
        // A esquadria segue a parede da abertura quando ela é a demolir (sem isso a parede some e a porta fica
        // flutuando, I2 da revisão do PR 8); senão vale a fase da própria abertura.
        ReferenciaObjeto::Abertura { abertura } => {
            let ab = projeto.aberturas().obter(abertura)?;
            if projeto
                .obter(ab.parede)
                .is_some_and(|p| p.fase == Fase::Demolir)
            {
                return Some(Fase::Demolir);
            }
            Some(ab.fase)
        }
        ReferenciaObjeto::Pilar { pilar } => projeto.obter(pilar).map(|o| o.fase),
        ReferenciaObjeto::Viga { viga } => projeto.obter(viga).map(|o| o.fase),
        ReferenciaObjeto::Laje { laje } => projeto.obter(laje).map(|o| o.fase),
        ReferenciaObjeto::Cobertura { cobertura } => projeto.obter(cobertura).map(|o| o.fase),
        ReferenciaObjeto::Piso { piso } => projeto.obter(piso).map(|o| o.fase),
        ReferenciaObjeto::Forro { forro } => projeto.obter(forro).map(|o| o.fase),
        ReferenciaObjeto::Ponto { ponto } => projeto.obter(ponto).map(|o| o.fase),
        ReferenciaObjeto::Escada { escada } => projeto.obter(escada).map(|o| o.fase),
        _ => None,
    }
}

/// Se o projeto tem algo a demolir (qualquer objeto de obra com `Fase::Demolir`). Diz se o item
/// "Mostrar o que será demolido" fica habilitado.
pub fn projeto_tem_a_demolir(projeto: &Projeto) -> bool {
    projeto
        .paredes()
        .iter()
        .any(|(_, o)| o.fase == Fase::Demolir)
        || projeto
            .pilares()
            .iter()
            .any(|(_, o)| o.fase == Fase::Demolir)
        || projeto.vigas().iter().any(|(_, o)| o.fase == Fase::Demolir)
        || projeto.lajes().iter().any(|(_, o)| o.fase == Fase::Demolir)
        || projeto
            .coberturas()
            .iter()
            .any(|(_, o)| o.fase == Fase::Demolir)
        || projeto
            .escadas()
            .iter()
            .any(|(_, o)| o.fase == Fase::Demolir)
        || projeto.pisos().iter().any(|(_, o)| o.fase == Fase::Demolir)
        || projeto
            .forros()
            .iter()
            .any(|(_, o)| o.fase == Fase::Demolir)
        || projeto
            .pontos()
            .iter()
            .any(|(_, o)| o.fase == Fase::Demolir)
        || projeto
            .aberturas()
            .iter()
            .any(|(_, o)| o.fase == Fase::Demolir)
}

/// Aplica a fase da reforma à cena (I7). Sem nada a demolir, a cena fica como está.
///
/// - `mostrar_a_demolir = false` (o padrão): tira da cena os objetos a demolir. Os ids da cena são
///   renumerados (a posição mais 1), como em [`CenaVista::filtrada`].
/// - `mostrar_a_demolir = true`: os objetos a demolir ficam, com a aparência "A demolir" (no Realista)
///   e a cor avermelhada da maquete.
pub fn aplicar_fase_da_reforma(cena: &mut CenaVista, projeto: &Projeto, mostrar_a_demolir: bool) {
    let a_demolir: HashSet<u32> = cena
        .objetos
        .iter()
        .filter(|o| fase_do_objeto(projeto, &o.referencia) == Some(Fase::Demolir))
        .map(|o| o.id)
        .collect();
    if a_demolir.is_empty() {
        return;
    }
    if !mostrar_a_demolir {
        *cena = cena.filtrada(|o| !a_demolir.contains(&o.id));
        return;
    }
    let aparencia =
        cena.adicionar_aparencia(Aparencia::opaca("A demolir", [200, 70, 60], 0.8, 0.0));
    // As ferragens de uma porta a demolir (dobradiça, maçaneta e pino) seguem com a aparência de metal: a
    // vista 2D do corte as reconhece por ela (M3 da revisão do PR 8). O resto do objeto fica "A demolir".
    let metal = CenaVista::id_da_aparencia_metal(&cena.aparencias);
    for o in cena
        .objetos
        .iter_mut()
        .filter(|o| a_demolir.contains(&o.id))
    {
        o.afastamento_do_desenho_mm = AFASTAMENTO_A_DEMOLIR_MM;
        // Uma malha-base na GPU (instanciada) não leva o afastamento: o objeto volta para os blocos diretos, que
        // o levam. Hoje a obra não tem objeto a demolir instanciado (só decoração é), mas o afastamento não pode
        // ficar de fora.
        o.instancia = None;
        // Os grupos internos são da malha antiga: sem eles, o desenho usa a malha inteira.
        o.grupos_internos.clear();
        let n = o.malha.triangulos.len();
        let e_esquadria = matches!(o.referencia, ReferenciaObjeto::Abertura { .. });
        let antigas_ap = o.malha.aparencias.clone();
        let antigas_cor = o.malha.cores.clone();
        let de_metal =
            |i: usize| e_esquadria && metal.is_some() && antigas_ap.get(i).copied() == metal;
        o.malha.cores = (0..n)
            .map(|i| {
                if de_metal(i) {
                    antigas_cor.get(i).copied().unwrap_or(COR_A_DEMOLIR)
                } else {
                    COR_A_DEMOLIR
                }
            })
            .collect();
        o.malha.aparencias = (0..n)
            .map(|i| {
                if de_metal(i) {
                    antigas_ap[i]
                } else {
                    aparencia
                }
            })
            .collect();
    }
}
