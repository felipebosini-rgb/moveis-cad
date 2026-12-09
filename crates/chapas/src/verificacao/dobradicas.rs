//! Dobradiça que não serve à sobreposição da porta (CH007), porta com menos dobradiças que a
//! tabela pede (CH012) e porta sem dobradiça (CH021).
//!
//! # Leituras escolhidas
//!
//! - **A porta da dobradiça** é a chapa de papel de frente entre as duas que ela une (o motor
//!   grava a lateral primeiro e a porta depois; ver o módulo `ferragens`).
//! - **A frente da porta** é achada pelo número de nó da chave da chapa da porta (ou, na falta
//!   dela, pelo da ferragem) contra os nós das frentes da receita. Sem receita ou sem a frente,
//!   a sobreposição pedida é desconhecida e o CH007 não avalia.
//! - **CH007**: a sobreposição da regra `DobradicaCaneco` (a que ela serve) precisa ser igual à
//!   pedida pela frente da receita.
//! - **CH012, altura da porta**: a extensão da chapa no eixo Z do móvel (porta de abrir, com as
//!   dobradiças no lado vertical). Para frente `Basculante` as dobradiças correm no lado
//!   horizontal, e vale a largura (a maior extensão horizontal).
//! - **CH012, que tabela**: a da regra das dobradiças que a porta já tem (a maior exigência,
//!   se houver mais de uma regra). Porta sem nenhuma dobradiça usa a da dobradiça que a frente
//!   da receita pede; sem frente com dobradiça, não há tabela e não avalia.
//! - Quantidade igual à da tabela não é aviso; só a menor.
//! - **CH021 (erro)**: a porta gerada por receita sem nenhuma dobradiça (o motor não achou
//!   lugar para nenhuma, a tabela não cobre a altura, a frente não indica o item ou todas
//!   foram suprimidas), ou com dobradiça cuja tabela não tem faixa para a altura dela. Tabela
//!   sem faixa nunca vale "zero dobradiças". Porta de móvel livre sem dobradiça não é avaliada
//!   (o usuário monta a peça como quiser).

use modelo::{Chapa, Frente, Id, Papel, RefObjeto, RegraFuracao, TipoFrente};

use super::achado::Codigo;
use super::espaco::{caixa_da_chapa, um_de_mm};
use super::ferragens;
use super::saida::{Ocorrencias, Saida};
use super::texto::{mm_um, nome_sobreposicao, rotulo};
use super::vista::{Conferencia, Vista, chapa_com_medidas_validas};

pub(super) fn conferir(conf: &Conferencia<'_>, vista: &Vista<'_>, saida: &mut Saida<'_>) {
    sobreposicao(conf, vista, saida);
    quantidade(conf, vista, saida);
}

/// A frente da receita a que a chapa de porta pertence.
pub(super) fn frente_da_chapa<'a>(vista: &Vista<'a>, chapa: &Chapa) -> Option<&'a Frente> {
    let chave = chapa.chave()?;
    vista
        .receita?
        .trecho(chave.trecho.into())?
        .frentes
        .iter()
        .find(|f| f.no == chave.no)
}

fn sobreposicao(conf: &Conferencia<'_>, vista: &Vista<'_>, saida: &mut Saida<'_>) {
    let mut ocorrencias = Ocorrencias::default();
    for &(id, ferragem) in &vista.ferragens {
        let Some(item) = conf.item(ferragem) else {
            continue;
        };
        let RegraFuracao::DobradicaCaneco(regra) = &item.regra else {
            continue;
        };
        let (porta_com_id, _) = ferragens::porta_e_lateral(conf, ferragem);
        let porta = porta_com_id.map(|(_, c)| c);
        let frente = porta.and_then(|p| frente_da_chapa(vista, p)).or_else(|| {
            let chapas = &ferragem.chave()?.chapas;
            let chave = std::iter::once(&chapas.primeira)
                .chain(chapas.segunda.as_ref())
                .find(|k| k.papel == Papel::Porta)?;
            vista
                .receita?
                .trecho(chave.trecho.into())?
                .frentes
                .iter()
                .find(|f| f.no == chave.no)
        });
        let Some(frente) = frente else { continue };
        if frente.sobreposicao == regra.sobreposicao {
            continue;
        }
        let mut objetos = vec![RefObjeto::Ferragem(id)];
        objetos.extend(porta_com_id.map(|(c, _)| RefObjeto::Chapa(c)));
        ocorrencias.adicionar(
            objetos,
            format!(
                "A dobradiça «{}» serve a porta de sobreposição {}, mas a porta{} pede sobreposição {}",
                item.nome,
                nome_sobreposicao(regra.sobreposicao),
                porta.map_or_else(String::new, |p| format!(" «{}»", rotulo(p))),
                nome_sobreposicao(frente.sobreposicao),
            ),
        );
    }
    ocorrencias.emitir(
        saida,
        Codigo::DobradicaNaoServeASobreposicao,
        vista.id,
        "Troque a dobradiça por uma da sobreposição da porta, ou mude a sobreposição da porta.",
    );
}

fn quantidade(conf: &Conferencia<'_>, vista: &Vista<'_>, saida: &mut Saida<'_>) {
    let mut ocorrencias = Ocorrencias::default();
    let mut sem = Ocorrencias::default();
    for &(id, chapa) in &vista.chapas {
        if chapa.papel != Papel::Porta || !chapa_com_medidas_validas(chapa) {
            continue;
        }
        let Some(caixa) = caixa_da_chapa(chapa) else {
            continue;
        };
        let frente = frente_da_chapa(vista, chapa);
        let basculante = frente.is_some_and(|f| f.tipo == TipoFrente::Basculante);
        let altura_mm = if basculante {
            caixa.extensao(0).max(caixa.extensao(1))
        } else {
            caixa.extensao(2)
        };
        let altura = modelo::Medida::de_um(i32::try_from(um_de_mm(altura_mm)).unwrap_or(i32::MAX));
        let medida = if basculante { "largura" } else { "altura" };

        // Dobradiças de qualquer móvel que unem esta porta.
        let mut presentes: Vec<Id<modelo::FerragemAplicada>> = Vec::new();
        let mut exigida: Option<u8> = None;
        let mut fora_da_tabela: Vec<String> = Vec::new();
        for fid in conf.ferragens_por_chapa.get(&id).into_iter().flatten() {
            let Some(ferragem) = conf.projeto.ferragens().obter(*fid) else {
                continue;
            };
            let Some(item) = conf.item(ferragem) else {
                continue;
            };
            let tabela = match &item.regra {
                RegraFuracao::DobradicaCaneco(r) => Some(&r.quantidade),
                // A dobradiça de ligação segura a folha de S da porta de canto (a folha de P tem
                // o caneco da dobradiça comum): ela conta para a porta que é a `segunda` da
                // ferragem, que é a que `porta_e_lateral` devolve como porta.
                RegraFuracao::DobradicaDeLigacao(r)
                    if ferragens::porta_e_lateral(conf, ferragem).0.map(|(c, _)| c) == Some(id) =>
                {
                    Some(&r.quantidade)
                }
                _ => None,
            };
            if let Some(tabela) = tabela {
                presentes.push(*fid);
                match tabela.quantidade_para(altura) {
                    Some(q) => exigida = exigida.max(Some(q)),
                    None => fora_da_tabela.push(item.nome.clone()),
                }
            }
        }
        let gerada_por_receita = vista.receita.is_some() && chapa.chave().is_some();
        if presentes.is_empty() && gerada_por_receita {
            sem.adicionar(
                vec![RefObjeto::Chapa(id)],
                format!("{}: a porta não tem nenhuma dobradiça", rotulo(chapa)),
            );
            continue;
        }
        if !fora_da_tabela.is_empty() {
            let mut objetos = vec![RefObjeto::Chapa(id)];
            objetos.extend(presentes.iter().map(|f| RefObjeto::Ferragem(*f)));
            sem.adicionar(
                objetos,
                format!(
                    "{}: a tabela de quantidade de «{}» não tem faixa para {medida} de {}",
                    rotulo(chapa),
                    fora_da_tabela.join("», «"),
                    mm_um(um_de_mm(altura_mm)),
                ),
            );
            continue;
        }
        if presentes.is_empty() {
            exigida = frente
                .and_then(|f| f.dobradica)
                .and_then(|item| conf.projeto.itens_ferragem().obter(item))
                .and_then(|item| match &item.regra {
                    RegraFuracao::DobradicaCaneco(r) => r.quantidade.quantidade_para(altura),
                    _ => None,
                });
        }
        let Some(exigida) = exigida else { continue };
        if presentes.len() >= usize::from(exigida) {
            continue;
        }
        let mut objetos = vec![RefObjeto::Chapa(id)];
        objetos.extend(presentes.iter().map(|f| RefObjeto::Ferragem(*f)));
        ocorrencias.adicionar(
            objetos,
            format!(
                "{}: a porta tem {} dobradiça{} e a tabela pede {exigida} para {medida} de {}",
                rotulo(chapa),
                presentes.len(),
                if presentes.len() == 1 { "" } else { "s" },
                mm_um(um_de_mm(altura_mm)),
            ),
        );
    }
    ocorrencias.emitir(
        saida,
        Codigo::PortaComPoucasDobradicas,
        vista.id,
        "Acrescente dobradiças até a quantidade da tabela, ou aceite o aviso.",
    );
    sem.emitir(
        saida,
        Codigo::PortaSemDobradica,
        vista.id,
        "Indique a dobradiça na frente da receita, acerte a tabela de quantidade no cadastro do \
         item ou mude a porta para que as dobradiças achem lugar (veja as pendências do motor).",
    );
}
