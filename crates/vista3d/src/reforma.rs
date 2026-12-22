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

use crate::cena::{Aparencia, CenaVista, MalhaMundo, ReferenciaObjeto};
use crate::matematica::{V3, cruz, escalar, normalizar, somar, subtrair};

/// Cor (RGBA) de um objeto a demolir na maquete, e cor base da aparência "A demolir" no Realista.
const COR_A_DEMOLIR: [u8; 4] = [200, 70, 60, 255];

/// Quanto a face "A demolir" sai da própria superfície, na direção da normal, em mm. Com a nova geometria
/// no mesmo lugar, a face vermelha fica sempre por cima dela, sem piscar (item 5 da revisão do PR 3).
const AFASTAMENTO_A_DEMOLIR_MM: f64 = 2.0;

/// Afasta cada triângulo da malha `mm` na direção da própria normal. Os vértices são soldados (um canto
/// é compartilhado por triângulos de normais diferentes), então cada triângulo ganha os seus três cantos
/// no fim da lista de posições. Os vértices antigos ficam, porque as arestas apontam para eles. Triângulo
/// degenerado não sai do lugar.
fn afastar_na_normal(malha: &mut MalhaMundo, mm: f64) {
    let base = malha.posicoes.len();
    let mut novas: Vec<V3> = Vec::with_capacity(malha.triangulos.len() * 3);
    let mut triangulos: Vec<[u32; 3]> = Vec::with_capacity(malha.triangulos.len());
    for t in &malha.triangulos {
        let a = malha.posicoes[t[0] as usize];
        let b = malha.posicoes[t[1] as usize];
        let c = malha.posicoes[t[2] as usize];
        let normal = normalizar(cruz(subtrair(b, a), subtrair(c, a)));
        let d = escalar(normal, mm);
        let i = (base + novas.len()) as u32;
        novas.extend([somar(a, d), somar(b, d), somar(c, d)]);
        triangulos.push([i, i + 1, i + 2]);
    }
    malha.posicoes.extend(novas);
    malha.triangulos = triangulos;
}

/// A fase do objeto do projeto que `referencia` cita. `None` para o que não tem fase (chapas, móveis,
/// decorações, bancadas) e para o que já não existe no projeto.
pub fn fase_do_objeto(projeto: &Projeto, referencia: &ReferenciaObjeto) -> Option<Fase> {
    match *referencia {
        ReferenciaObjeto::Parede { parede } => projeto.obter(parede).map(|o| o.fase),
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
    for o in cena
        .objetos
        .iter_mut()
        .filter(|o| a_demolir.contains(&o.id))
    {
        afastar_na_normal(&mut o.malha, AFASTAMENTO_A_DEMOLIR_MM);
        let n = o.malha.triangulos.len();
        o.malha.cores = vec![COR_A_DEMOLIR; n];
        o.malha.aparencias = vec![aparencia; n];
    }
}
