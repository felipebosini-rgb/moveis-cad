//! Corrediça mais comprida que a profundidade interna (CH008) e lateral de gaveta sem
//! corrediça (CH022).
//!
//! # Leituras escolhidas
//!
//! - O comprimento conferido é o **nominal gravado na ferragem**
//!   (`FerragemAplicada::comprimento_nominal`, que o motor preenche com o que escolheu: o
//!   maior da faixa da regra que cabe; numa troca de item, o motor o recalcula pela regra do
//!   item novo). Ferragem sem ele (manual) usa **a menor corrediça da regra**
//!   (`comprimento_minimo`). É erro quando ele é **mais comprido** que a profundidade
//!   interna. Igual cabe. A folga traseira da regra não entra na conta, para não acusar caso
//!   que ainda se instala.
//! - Também é erro o nominal gravado que **a regra do item não oferece** (fora da faixa ou
//!   fora do passo do incremento): é o comprimento de outro item (o item foi trocado e o
//!   nominal ficou velho).
//! - **Profundidade interna** = profundidade da caixa menos o que o fundo ocupa na traseira
//!   (com fundo em rasgo, o recuo mais a espessura do fundo; com fundo sobreposto, a espessura
//!   do fundo) e menos a espessura da frente quando o gaveteiro fica atrás de frente embutida
//!   (uma frente embutida cobre o vão do gaveteiro ou um vão que o contém). Frente `Aberto`
//!   e frente recusada por conflito (`CH024`) não contam: o motor não as gera.
//! - O material do fundo e o da frente são chapas com espessura (a validação do modelo exige);
//!   se um deles não tiver, o CH008 não avalia o móvel em vez de supor espessura zero.
//! - Só avalia móvel com receita. No móvel livre a profundidade do móvel não é conhecida (a
//!   direção da profundidade na chapa depende de como o usuário a posicionou).
//! - **CH022**: toda lateral de gaveta gerada por receita precisa de uma ferragem de regra de
//!   corrediça. Sem ela a gaveta não corre (o motor não achou lugar para a corrediça, ou ela
//!   foi suprimida).

use modelo::{
    Chapa, Chave, Conteudo, Fundo, Id, Material, Medida, Papel, RefObjeto, RegraFuracao,
    Sobreposicao, TipoFrente, Trecho, Vao,
};

use super::achado::Codigo;
use super::saida::{Ocorrencias, Saida};
use super::texto::{mm, mm_um, rotulo};
use super::vista::{Conferencia, Vista};
use crate::motor::conflitos::{Ignorado, conflitos_do_trecho};

pub(super) fn conferir(conf: &Conferencia<'_>, vista: &Vista<'_>, saida: &mut Saida<'_>) {
    sem_corredica(conf, vista, saida);
    comprimento(conf, vista, saida);
}

fn espessura(conf: &Conferencia<'_>, material: Id<Material>) -> Option<Medida> {
    conf.projeto
        .materiais()
        .obter(material)
        .and_then(Material::espessura)
}

/// O vão (número de nó) em que está o item de número `item`, e os vãos que o contêm, do mais
/// de fora para o mais de dentro.
fn caminho_do_item(v: &Vao, item: u32, caminho: &mut Vec<u32>) -> bool {
    caminho.push(v.no);
    let achou = match &v.conteudo {
        Conteudo::Livre(itens) => itens.iter().any(|i| i.no() == item),
        Conteudo::Dividido { partes, .. } => partes
            .iter()
            .any(|p| caminho_do_item(&p.vao, item, caminho)),
    };
    if !achou {
        caminho.pop();
    }
    achou
}

/// Se o gaveteiro de número `item` fica atrás de frente embutida.
fn atras_de_embutida(trecho: &Trecho, item: u32) -> bool {
    let mut caminho = Vec::new();
    if !caminho_do_item(&trecho.interior, item, &mut caminho) {
        return false;
    }
    // As mesmas frentes que o motor usa: vão aberto não tem frente, e a frente recusada por
    // conflito (CH024) não é gerada.
    let ignoradas: Vec<Ignorado> = conflitos_do_trecho(trecho)
        .into_iter()
        .map(|c| c.ignorado)
        .collect();
    trecho.frentes.iter().any(|f| {
        f.sobreposicao == Sobreposicao::Embutida
            && f.tipo != TipoFrente::Aberto
            && !ignoradas.contains(&Ignorado::Frente(f.no))
            && f.cobre.iter().any(|n| caminho.contains(n))
    })
}

fn comprimento(conf: &Conferencia<'_>, vista: &Vista<'_>, saida: &mut Saida<'_>) {
    let Some(receita) = vista.receita else {
        return;
    };
    let mut ocorrencias = Ocorrencias::default();
    for &(id, ferragem) in &vista.ferragens {
        let Some(item) = conf.item(ferragem) else {
            continue;
        };
        let RegraFuracao::CorredicaTelescopica(regra) = &item.regra else {
            continue;
        };
        // A frente embutida na frente do gaveteiro (pela chave da lateral da gaveta); o trecho
        // da gaveta é o das chaves das chapas dela.
        let chaves_laterais: Vec<&Chave> = ferragem
            .chapas
            .iter()
            .filter_map(|c| conf.projeto.chapas().obter(*c))
            .filter(|c| c.papel == Papel::LateralGaveta)
            .filter_map(Chapa::chave)
            .collect();
        let trecho_da_gaveta = chaves_laterais.first().map_or(0, |k| k.trecho);
        let Some(trecho) = receita.trecho(trecho_da_gaveta.into()) else {
            continue;
        };
        let (Some(espessura_fundo), Some(espessura_frente)) = (
            espessura(conf, trecho.caixa.material_fundo),
            espessura(conf, trecho.caixa.material_frente),
        ) else {
            continue;
        };
        let ocupado = match receita.padrao.fundo {
            Fundo::Rasgo { recuo, .. } => i64::from(recuo.um()) + i64::from(espessura_fundo.um()),
            Fundo::Sobreposto => i64::from(espessura_fundo.um()),
            // Sem fundo, nada ocupa o comprimento atrás da caixa.
            Fundo::SemFundo => 0,
        };
        let embutida = chaves_laterais
            .iter()
            .any(|k| atras_de_embutida(trecho, k.no));
        let frente = if embutida {
            i64::from(espessura_frente.um())
        } else {
            0
        };
        let interna = i64::from(trecho.caixa.profundidade.um()) - ocupado - frente;
        let mut objetos = vec![RefObjeto::Ferragem(id)];
        objetos.extend(ferragem.chapas.iter().map(|c| RefObjeto::Chapa(*c)));
        let (comprimento, qual) = match ferragem.comprimento_nominal {
            Some(n) => (n, "escolhida"),
            None => (regra.comprimento_minimo, "mais curta da regra"),
        };
        if !crate::regras::comprimento_oferecido(regra, comprimento) {
            ocorrencias.adicionar(
                objetos.clone(),
                format!(
                    "A corrediça «{}» está gravada com {}, que a regra do item não oferece \
                     (de {} a {}, de {} em {})",
                    item.nome,
                    mm(comprimento),
                    mm(regra.comprimento_minimo),
                    mm(regra.comprimento_maximo),
                    mm(regra.incremento),
                    mm(regra.incremento),
                ),
            );
        }
        if i64::from(comprimento.um()) <= interna {
            continue;
        }
        ocorrencias.adicionar(
            objetos,
            format!(
                "A corrediça «{}» {qual} tem {} e a profundidade interna do móvel é {} \
                 (profundidade de {} menos {} do fundo{})",
                item.nome,
                mm(comprimento),
                mm_um(interna),
                mm(trecho.caixa.profundidade),
                mm_um(ocupado),
                if embutida {
                    format!(" e {} da frente embutida", mm(espessura_frente))
                } else {
                    String::new()
                },
            ),
        );
    }
    ocorrencias.emitir(
        saida,
        Codigo::CorredicaMaisCompridaQueAProfundidade,
        vista.id,
        "Aumente a profundidade do móvel ou use uma corrediça mais curta; recalcule o móvel \
         depois de trocar o item.",
    );
}

fn sem_corredica(conf: &Conferencia<'_>, vista: &Vista<'_>, saida: &mut Saida<'_>) {
    if vista.receita.is_none() {
        return;
    }
    let mut ocorrencias = Ocorrencias::default();
    for &(id, chapa) in &vista.chapas {
        if chapa.papel != Papel::LateralGaveta || chapa.chave().is_none() {
            continue;
        }
        let tem = conf
            .ferragens_por_chapa
            .get(&id)
            .into_iter()
            .flatten()
            .filter_map(|f| conf.projeto.ferragens().obter(*f))
            .any(|f| {
                conf.item(f)
                    .is_some_and(|it| matches!(it.regra, RegraFuracao::CorredicaTelescopica(_)))
            });
        if !tem {
            ocorrencias.adicionar(
                vec![RefObjeto::Chapa(id)],
                format!("{}: a gaveta não tem corrediça deste lado", rotulo(chapa)),
            );
        }
    }
    ocorrencias.emitir(
        saida,
        Codigo::GavetaSemCorredica,
        vista.id,
        "Veja a pendência do motor (a corrediça pode não ter achado lugar) e mude o vão ou o \
         item da corrediça; se ela foi suprimida, desfaça o ajuste.",
    );
}
