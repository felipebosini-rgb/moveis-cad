//! Tamanho da peça: maior que a chapa inteira (CH001) e medida inválida (CH009).
//!
//! # Leituras escolhidas
//!
//! - **CH001 usa a medida de corte**, isto é, a medida final menos a fita das bordas (pela regra
//!   de desconto do padrão do móvel). A peça já sem fita é a que ocupa a chapa; usar a medida
//!   final acusaria peças que cabem.
//! - **A chapa útil** é a chapa inteira menos o refilo dos dois lados de cada dimensão.
//! - **O veio da chapa corre ao longo do comprimento dela.** Material com veio e peça com veio
//!   definido: o veio da peça tem de ficar ao longo do comprimento da chapa e a peça não pode
//!   girar. Peça com `Veio::Indiferente` ou material sem veio pode girar.
//! - **CH009 usa a medida final** (com fita) para o mínimo do fornecedor, pelo mesmo motivo
//!   inverso: a final é a maior e evita falso alarme. O mínimo vale para comprimento e
//!   largura; a espessura vem do material.

use modelo::{Borda, Chapa, Id, Material, PadraoConstrutivo, RefObjeto, TipoMaterial, Veio};

use super::achado::Codigo;
use super::saida::{Ocorrencias, Saida};
use super::texto::{mm, mm_um, rotulo};
use super::vista::{Conferencia, Vista};

pub(super) fn conferir(conf: &Conferencia<'_>, vista: &Vista<'_>, saida: &mut Saida<'_>) {
    let mut grandes = Ocorrencias::default();
    let mut medidas = Ocorrencias::default();
    for &(id, chapa) in &vista.chapas {
        let objetos = vec![RefObjeto::Chapa(id)];
        medida_invalida(vista.padrao, chapa, &objetos, &mut medidas);
        maior_que_a_chapa(conf, vista.padrao, chapa, &objetos, &mut grandes);
    }
    grandes.emitir(
        saida,
        Codigo::PecaMaiorQueChapa,
        vista.id,
        "Reduza a peça, troque o material por uma chapa maior ou divida a peça em duas.",
    );
    medidas.emitir(
        saida,
        Codigo::MedidaDaPeca,
        vista.id,
        "Corrija a medida: ela precisa ser positiva e não menor que o mínimo que o fornecedor corta.",
    );
}

fn medida_invalida(
    padrao: &PadraoConstrutivo,
    chapa: &Chapa,
    objetos: &[RefObjeto],
    medidas: &mut Ocorrencias,
) {
    let nome = rotulo(chapa);
    for (campo, valor) in [
        ("comprimento", chapa.comprimento),
        ("largura", chapa.largura),
        ("espessura", chapa.espessura),
    ] {
        let um = valor.um();
        if um == 0 {
            medidas.adicionar(
                objetos.to_vec(),
                format!("{nome}: o {campo} é zero ({})", mm(valor)),
            );
        } else if um < 0 {
            medidas.adicionar(
                objetos.to_vec(),
                format!("{nome}: o {campo} é negativo ({})", mm(valor)),
            );
        }
    }
    if let Some(minimo) = padrao.limites.medida_minima_peca {
        for (campo, valor) in [
            ("comprimento", chapa.comprimento),
            ("largura", chapa.largura),
        ] {
            if valor.um() > 0 && valor < minimo {
                medidas.adicionar(
                    objetos.to_vec(),
                    format!(
                        "{nome}: o {campo} de {} é menor que o mínimo de {} que o fornecedor corta",
                        mm(valor),
                        mm(minimo)
                    ),
                );
            }
        }
    }
}

/// Busca de material por identificador (o projeto, ou o catálogo do motor).
pub(crate) type BuscaMaterial<'a> = &'a dyn Fn(Id<Material>) -> Option<&'a Material>;

/// A medida de corte (comprimento, largura) em micrômetros: a final menos a fita das bordas
/// que a regra manda descontar.
fn medida_de_corte(
    materiais: BuscaMaterial<'_>,
    padrao: &PadraoConstrutivo,
    chapa: &Chapa,
) -> (i64, i64) {
    let desconto = |borda: Borda| -> i64 {
        let Some(limite) = padrao.fita.desconta_a_partir_de else {
            return 0;
        };
        let Some(fita) = chapa.fitas.obter(borda) else {
            return 0;
        };
        match materiais(fita).and_then(|m| m.espessura()) {
            Some(espessura) if espessura >= limite => i64::from(espessura.um()),
            _ => 0,
        }
    };
    (
        i64::from(chapa.comprimento.um()) - desconto(Borda::L1) - desconto(Borda::L2),
        i64::from(chapa.largura.um()) - desconto(Borda::C1) - desconto(Borda::C2),
    )
}

/// A peça (de corte) comparada com a chapa útil do material.
struct Comparacao<'a> {
    material: &'a Material,
    corte: (i64, i64),
    util: (i64, i64),
    pode_girar: bool,
    cabe: bool,
}

fn comparar<'a>(
    materiais: BuscaMaterial<'a>,
    padrao: &PadraoConstrutivo,
    chapa: &Chapa,
) -> Option<Comparacao<'a>> {
    let material = materiais(chapa.material)?;
    let TipoMaterial::Chapa {
        comprimento,
        largura,
        tem_veio,
        refilo,
        ..
    } = &material.tipo
    else {
        return None;
    };
    let refilo2 = 2 * i64::from(refilo.um());
    let util_c = i64::from(comprimento.um()) - refilo2;
    let util_l = i64::from(largura.um()) - refilo2;
    let (pc, pl) = medida_de_corte(materiais, padrao, chapa);

    let direto = pc <= util_c && pl <= util_l;
    let girado = pc <= util_l && pl <= util_c;
    let pode_girar = !*tem_veio || chapa.veio == Veio::Indiferente;
    let cabe = if pode_girar {
        direto || girado
    } else if chapa.veio == Veio::Comprimento {
        direto
    } else {
        girado
    };
    Some(Comparacao {
        material,
        corte: (pc, pl),
        util: (util_c, util_l),
        pode_girar,
        cabe,
    })
}

/// Se a peça é maior que a chapa inteira do material, pela mesma conta do `CH001` (medida de
/// corte, refilo, veio). Material ausente ou que não é chapa: `false` (não se sabe). O motor
/// usa esta função para relatar a pendência em vez de gerar em silêncio uma peça que não se
/// corta.
pub(crate) fn maior_que_a_chapa_inteira(
    materiais: BuscaMaterial<'_>,
    padrao: &PadraoConstrutivo,
    chapa: &Chapa,
) -> bool {
    comparar(materiais, padrao, chapa).is_some_and(|c| !c.cabe)
}

fn maior_que_a_chapa(
    conf: &Conferencia<'_>,
    padrao: &PadraoConstrutivo,
    chapa: &Chapa,
    objetos: &[RefObjeto],
    grandes: &mut Ocorrencias,
) {
    let buscar = |id: Id<Material>| conf.projeto.materiais().obter(id);
    let Some(Comparacao {
        material,
        corte: (pc, pl),
        util: (util_c, util_l),
        pode_girar,
        cabe,
    }) = comparar(&buscar, padrao, chapa)
    else {
        return;
    };
    let TipoMaterial::Chapa {
        comprimento,
        largura,
        refilo,
        ..
    } = &material.tipo
    else {
        return;
    };
    if cabe {
        return;
    }
    let restricao = if pode_girar {
        "A peça pode girar e mesmo assim não cabe.".to_owned()
    } else {
        format!(
            "Com o veio {} a peça não pode girar.",
            super::texto::nome_veio(chapa.veio)
        )
    };
    grandes.adicionar(
        objetos.to_vec(),
        format!(
            "{}: a peça mede {} × {} (de corte) e a chapa útil de «{}» mede {} × {} \
             (chapa de {} × {} menos o refilo de {} de cada lado). {restricao}",
            rotulo(chapa),
            mm_um(pc),
            mm_um(pl),
            material.nome,
            mm_um(util_c),
            mm_um(util_l),
            mm(*comprimento),
            mm(*largura),
            mm(*refilo),
        ),
    );
}
