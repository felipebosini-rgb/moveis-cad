//! Furos perto da borda (CH010) e furos de borda em chapa fina (CH004).
//!
//! # Constante proposta
//!
//! [`SOBRA_MINIMA_DE_CADA_LADO`]: um furo na borda de uma chapa precisa deixar 3 mm de
//! material de cada lado dele na espessura, isto é, `diâmetro + 2 × 3 mm ≤ espessura`. Com
//! os valores de fábrica, o furo da haste do minifix (Ø8) e o da cavilha (Ø8) cabem em
//! chapa de 15 mm (8 + 6 = 14), mas não em chapa de 12 mm. É uma proposta do programador, a
//! conferir com o fornecedor.
//!
//! # Leituras escolhidas (CH010)
//!
//! - Vale só para furo de **face** (principal ou verso): a distância é a da parede do furo
//!   (centro menos o raio) às quatro bordas da peça. Furo de borda não entra.
//! - Furo que já sai da peça (distância negativa) é erro do CH002 e **não** repete aqui.
//! - **O caneco da dobradiça fica de fora.** O caneco Ø35 com o centro a 22,5 mm da borda
//!   da porta fica com a parede a 5 mm da borda por projeto da ferragem; acusá-lo faria todo
//!   armário com porta ter aviso. Vale para o furo gerado por uma ferragem de regra
//!   `DobradicaCaneco` com o diâmetro do caneco da regra.
//! - Distância exatamente igual ao limite não é aviso.

use modelo::{Borda, Chapa, Face, Medida, OrigemUsinagem, RegraFuracao, Usinagem};

use super::achado::Codigo;
use super::formas::dobro;
use super::saida::{Ocorrencias, Saida};
use super::texto::{mm, mm_um, nome_borda, rotulo};
use super::vista::{Conferencia, Vista, chapa_com_medidas_validas, objetos_da_usinagem};

/// Material mínimo que sobra de cada lado de um furo de borda, na espessura da chapa.
pub const SOBRA_MINIMA_DE_CADA_LADO: Medida = Medida::de_decimos(30);

pub(super) fn conferir(conf: &Conferencia<'_>, vista: &Vista<'_>, saida: &mut Saida<'_>) {
    let mut finos = Ocorrencias::default();
    let mut perto = Ocorrencias::default();
    let limite = vista.padrao.limites.distancia_minima_furo_borda;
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
                if let Some(texto) = furo_de_borda_fino(chapa, *face, *diametro) {
                    finos.adicionar(objetos_da_usinagem(id, u), texto);
                }
            } else if !e_caneco(conf, *origem, *diametro)
                && let Some(texto) = furo_perto(chapa, *face, *x, *y, *diametro, limite)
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

fn furo_de_borda_fino(chapa: &Chapa, face: Face, diametro: Medida) -> Option<String> {
    let necessario = i64::from(diametro.um()) + 2 * i64::from(SOBRA_MINIMA_DE_CADA_LADO.um());
    let espessura = i64::from(chapa.espessura.um());
    if necessario <= espessura {
        return None;
    }
    let sobra = (espessura - i64::from(diametro.um())).max(0) / 2;
    Some(format!(
        "{}: furo de Ø{} na {} de uma chapa de {} de espessura deixa só {} de material de cada lado \
         (o mínimo é {})",
        rotulo(chapa),
        mm(diametro),
        super::texto::nome_face(face),
        mm(chapa.espessura),
        mm_um(sobra),
        mm(SOBRA_MINIMA_DE_CADA_LADO),
    ))
}

fn furo_perto(
    chapa: &Chapa,
    face: Face,
    x: Medida,
    y: Medida,
    diametro: Medida,
    limite: Medida,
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
    let (borda, menor) = distancias.into_iter().min_by_key(|(_, v)| *v)?;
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

/// Se o furo é o caneco de uma dobradiça (a regra do item fixa a distância dele à borda).
fn e_caneco(conf: &Conferencia<'_>, origem: OrigemUsinagem, diametro: Medida) -> bool {
    let OrigemUsinagem::Ferragem(f) = origem else {
        return false;
    };
    conf.projeto
        .ferragens()
        .obter(f)
        .and_then(|ferragem| conf.item(ferragem))
        .is_some_and(|item| {
            matches!(&item.regra, RegraFuracao::DobradicaCaneco(r) if r.diametro_caneco == diametro)
        })
}
