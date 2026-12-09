//! Furos perto da borda (CH010) e furos de borda em chapa fina (CH004).
//!
//! # Sobra mínima (CH004)
//!
//! `limites.sobra_minima_furo_borda` do padrão construtivo (valor de fábrica 3 mm): um furo
//! na borda de uma chapa precisa deixar esse tanto de material entre a parede dele e cada face
//! da chapa. A conta usa a **posição** do furo na espessura (a coordenada `y` da face de
//! borda): sobra = o menor entre `y − raio` e `espessura − y − raio`. Com os valores de
//! fábrica, o furo da haste do minifix (Ø8) e o da cavilha (Ø8) no meio de uma chapa de 15 mm
//! deixam 3,5 mm de cada lado e passam; numa chapa de 12 mm, não; e um Ø8 a 5 mm de uma face
//! de chapa de 15 (1 mm de parede) também não. É uma proposta do programador, a conferir com o
//! fornecedor.
//!
//! # Leituras escolhidas (CH010)
//!
//! - Vale só para furo de **face** (principal ou verso): a distância é a da parede do furo
//!   (centro menos o raio) às quatro bordas da peça. Furo de borda não entra.
//! - Furo que já sai da peça (distância negativa) é erro do CH002 e **não** repete aqui.
//! - **O caneco da dobradiça tem uma isenção só.** O caneco Ø35 com o centro a 22,5 mm da
//!   borda da porta fica com a parede a 5 mm dessa borda por projeto da ferragem; acusá-lo
//!   faria todo armário com porta ter aviso. Fica isenta apenas a distância à **borda do lado
//!   das dobradiças** (a borda da porta voltada para a chapa que recebe o calço), e só quando
//!   ela é exatamente a da regra (`afastamento` da ferragem, ou `distancia_caneco_borda`,
//!   menos o raio). As outras três bordas continuam conferidas: um caneco levado a 20 mm da
//!   ponta da porta é aviso. Vale também quando a chapa do calço é de outro móvel (a
//!   dobradiça aplicada à mão entre móveis): ela é posta no sistema do móvel da porta.
//! - **A dobradiça de ligação tem a mesma isenção.** Seu caneco fica na folha de S, na borda
//!   voltada para a folha de P, a `distancia_caneco_borda` dela; a regra é a mesma da dobradiça
//!   comum (a borda voltada para a chapa que recebe o outro lado da ferragem).
//! - **A borda coberta pela chapa que chega fica de fora.** Os furos de face de uma junção
//!   (pino do minifix, cavilha, passante do parafuso) ficam, por projeto da regra, no eixo da
//!   espessura da chapa que chega. Quando ela chega rente à ponta da peça (a base no pé da
//!   lateral), o furo fica a meia espessura da borda: num MDF de 15 mm, a parede de um furo
//!   Ø8 fica a 3,5 mm dela. Não se acusa a distância às bordas cuja normal segue o eixo da
//!   espessura de outra chapa da mesma ferragem, quando o centro do furo cai dentro dessa
//!   espessura. A distância às outras bordas (ao longo da junção) continua conferida: um
//!   minifix reposicionado à mão perto da frente ainda é aviso. Vale só para chapas do mesmo
//!   móvel com rotação de 90° exata (geometria inteira de [`crate::geometria`]).
//! - Distância exatamente igual ao limite não é aviso.

use modelo::{Borda, Chapa, Face, Id, Medida, OrigemUsinagem, Papel, RegraFuracao, Usinagem};

use crate::geometria::{ChapaNoEspaco, Direcao, Eixo, sinal_centros};

use super::achado::Codigo;
use super::formas::dobro;
use super::saida::{Ocorrencias, Saida};
use super::texto::{mm, mm_um, nome_borda, rotulo};
use super::vista::{Conferencia, Vista, chapa_com_medidas_validas, objetos_da_usinagem};

pub(super) fn conferir(conf: &Conferencia<'_>, vista: &Vista<'_>, saida: &mut Saida<'_>) {
    let mut finos = Ocorrencias::default();
    let mut perto = Ocorrencias::default();
    let limite = vista.padrao.limites.distancia_minima_furo_borda;
    let sobra = vista.padrao.limites.sobra_minima_furo_borda;
    for &(id, chapa) in &vista.chapas {
        if !chapa_com_medidas_validas(chapa) {
            continue;
        }
        for u in &chapa.usinagens {
            let Usinagem::Furo {
                face,
                x,
                y,
                diametro,
                origem,
                ..
            } = u
            else {
                continue;
            };
            if face.borda().is_some() {
                if let Some(texto) = furo_de_borda_fino(chapa, *face, *y, *diametro, sobra) {
                    finos.adicionar(objetos_da_usinagem(id, u), texto);
                }
            } else if !caneco_de_porta_diagonal(conf, chapa, *face, *origem, *diametro)
                && let Some(texto) = furo_perto(
                    chapa,
                    *face,
                    (*x, *y, *diametro),
                    limite,
                    &eixos_cobertos(conf, id, chapa, *origem, *face, *x, *y),
                    isencao_do_caneco(conf, id, chapa, *origem, *diametro),
                )
            {
                perto.adicionar(objetos_da_usinagem(id, u), texto);
            }
        }
    }
    finos.emitir(
        saida,
        Codigo::FuroDeBordaEmChapaFina,
        vista.id,
        "Use uma broca menor, uma chapa mais grossa ou outra junção. Se o furo vem de uma \
         ferragem, troque a ferragem.",
    );
    perto.emitir(
        saida,
        Codigo::FuroPertoDaBorda,
        vista.id,
        "Afaste a ferragem ou o furo da borda, ou aceite o aviso.",
    );
}

fn furo_de_borda_fino(
    chapa: &Chapa,
    face: Face,
    y: Medida,
    diametro: Medida,
    sobra_minima: Medida,
) -> Option<String> {
    // Em dobro (o raio pode cair no meio de um micrômetro).
    let d = i64::from(diametro.um());
    let espessura = dobro(chapa.espessura);
    let sobra = (dobro(y) - d).min(espessura - dobro(y) - d);
    if sobra >= dobro(sobra_minima) {
        return None;
    }
    Some(format!(
        "{}: furo de Ø{} na {} de uma chapa de {} de espessura, a {} de uma face, deixa só {} \
         de material até a face (o mínimo é {})",
        rotulo(chapa),
        mm(diametro),
        super::texto::nome_face(face),
        mm(chapa.espessura),
        mm(y.min(chapa.espessura - y)),
        mm_um(sobra.max(0) / 2),
        mm(sobra_minima),
    ))
}

fn furo_perto(
    chapa: &Chapa,
    face: Face,
    (x, y, diametro): (Medida, Medida, Medida),
    limite: Medida,
    cobertas: &[Borda],
    isenta: Option<(Borda, i64)>,
) -> Option<String> {
    let (fx, fy) = face.tamanho(chapa.dimensoes());
    let d = i64::from(diametro.um());
    // Distâncias da parede do furo a cada borda, em dobro (o raio pode cair no meio de um
    // micrômetro).
    let distancias = [
        (Borda::L1, dobro(x) - d),
        (Borda::L2, dobro(fx) - dobro(x) - d),
        (Borda::C1, dobro(y) - d),
        (Borda::C2, dobro(fy) - dobro(y) - d),
    ];
    let (borda, menor) = distancias
        .into_iter()
        .filter(|(b, _)| !cobertas.contains(b))
        .filter(|(b, v)| isenta != Some((*b, *v)))
        .min_by_key(|(_, v)| *v)?;
    let limite2 = 2 * i64::from(limite.um());
    // Negativa: o furo sai da peça, assunto do CH002.
    if menor < 0 || menor >= limite2 {
        return None;
    }
    Some(format!(
        "{}: furo de Ø{} a {} da borda {}, e o mínimo é {}",
        rotulo(chapa),
        mm(diametro),
        mm_um(menor / 2),
        nome_borda(borda),
        mm(limite),
    ))
}

/// Se o furo é o caneco de uma dobradiça (comum ou de ligação): a borda da porta do lado das
/// dobradiças e a distância (em dobro) que a regra fixa da parede do caneco a ela (ver o módulo).
fn isencao_do_caneco(
    conf: &Conferencia<'_>,
    id: Id<Chapa>,
    chapa: &Chapa,
    origem: OrigemUsinagem,
    diametro: Medida,
) -> Option<(Borda, i64)> {
    let OrigemUsinagem::Ferragem(f) = origem else {
        return None;
    };
    let ferragem = conf.projeto.ferragens().obter(f)?;
    let (diametro_caneco, distancia_caneco_borda) = match &conf.item(ferragem)?.regra {
        RegraFuracao::DobradicaCaneco(r) => (r.diametro_caneco, r.distancia_caneco_borda),
        RegraFuracao::DobradicaDeLigacao(r) => (r.diametro_caneco, r.distancia_caneco_borda),
        _ => return None,
    };
    if diametro_caneco != diametro {
        return None;
    }
    // A chapa do calço: a outra chapa da ferragem, que pode ser de outro móvel (posta no
    // sistema do móvel da porta).
    let outra = ferragem
        .chapas
        .iter()
        .find(|c| **c != id)
        .and_then(|c| conf.projeto.chapas().obter(*c))?;
    let (porta, lateral) = (
        ChapaNoEspaco::de_chapa(chapa).ok()?,
        crate::aplicacao::geo_no_movel(conf.projeto.vista(), outra, chapa.movel).ok()?,
    );
    let eixo = lateral.normal_principal().eixo;
    let lado = match sinal_centros(&lateral.caixa(), &porta.caixa(), eixo) {
        1 => Direcao::nova(eixo, true),
        -1 => Direcao::nova(eixo, false),
        _ => return None,
    };
    let borda = porta.face_com_normal(lado).borda()?;
    let afastamento = ferragem.afastamento.unwrap_or(distancia_caneco_borda);
    Some((borda, dobro(afastamento) - i64::from(diametro.um())))
}

/// O caneco de uma dobradiça numa porta que não está a múltiplos de 90° (o canto diagonal): a
/// geometria da chapa não fecha no quadro do móvel ([`ChapaNoEspaco::de_chapa`] falha), então não
/// dá para achar a borda do lado das dobradiças. Isenta o furo de caneco (o diâmetro da regra) na
/// face principal de uma porta cuja ferragem é `DobradicaCaneco`. Porta reta não entra aqui: segue
/// [`isencao_do_caneco`].
fn caneco_de_porta_diagonal(
    conf: &Conferencia<'_>,
    chapa: &Chapa,
    face: Face,
    origem: OrigemUsinagem,
    diametro: Medida,
) -> bool {
    if chapa.papel != Papel::Porta || face != Face::Principal {
        return false;
    }
    if ChapaNoEspaco::de_chapa(chapa).is_ok() {
        return false;
    }
    let OrigemUsinagem::Ferragem(f) = origem else {
        return false;
    };
    let Some(ferragem) = conf.projeto.ferragens().obter(f) else {
        return false;
    };
    matches!(
        conf.item(ferragem),
        Some(item) if matches!(
            &item.regra,
            RegraFuracao::DobradicaCaneco(r) if r.diametro_caneco == diametro
        )
    )
}

/// As bordas da chapa cobertas por outra chapa da mesma ferragem: as de normal no eixo da
/// espessura dela, quando o centro do furo cai dentro dessa espessura (ver o módulo).
fn eixos_cobertos(
    conf: &Conferencia<'_>,
    id: Id<Chapa>,
    chapa: &Chapa,
    origem: OrigemUsinagem,
    face: Face,
    x: Medida,
    y: Medida,
) -> Vec<Borda> {
    let OrigemUsinagem::Ferragem(f) = origem else {
        return Vec::new();
    };
    let Some(ferragem) = conf.projeto.ferragens().obter(f) else {
        return Vec::new();
    };
    let Ok(geo) = ChapaNoEspaco::de_chapa(chapa) else {
        return Vec::new();
    };
    let centro = geo.ponto_da_face(face, x, y);
    let mut eixos: Vec<Eixo> = Vec::new();
    for outra_id in ferragem.chapas.iter().filter(|c| **c != id) {
        let Some(outra) = conf.projeto.chapas().obter(*outra_id) else {
            continue;
        };
        if outra.movel != chapa.movel {
            continue;
        }
        let Ok(g) = ChapaNoEspaco::de_chapa(outra) else {
            continue;
        };
        let eixo = g.normal_principal().eixo;
        let (min, max) = g.caixa().faixa(eixo);
        let c = centro[eixo.indice()];
        if min <= c && c <= max {
            eixos.push(eixo);
        }
    }
    Borda::TODAS
        .into_iter()
        .filter(|b| eixos.contains(&geo.normal_da_face(b.face()).eixo))
        .collect()
}
