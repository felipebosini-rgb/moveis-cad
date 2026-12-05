//! A cota linear e a alinhada na edição: o que cada alça faz, o esboço da tela e o texto.
//!
//! # Semântica das alças, medida no AutoCAD 2020
//!
//! (`tests/dxf/gerar-autocad-cad15.scr`, STRETCH e DIMTEDIT, que são o que a alça faz; os DXF
//! `autocad-2020-cad15-antes/depois` são a referência dos testes.)
//!
//! - **Origens 13 e 14**: muda a origem; a medida muda; o ponto 10 vai para o pé da nova origem e o
//!   texto não movido volta ao meio; texto movido fica onde está (cad15, cota 8). O redesenho
//!   ([`crate::cotas`]) é quem recalcula o ponto 10 e o texto.
//! - **Ponta da linha de cota**: a linha passa a passar pelo ponto (só a componente perpendicular
//!   conta); texto movido anda junto com a linha (cad15, cota 9).
//! - **Texto** (DIMTMOVE 0): o grupo 11 vai para o ponto, a linha de cota passa por ele e a cota fica
//!   com o texto movido (bit 128); com DIMTAD 1 o texto fica acima da linha que passa pelo ponto
//!   (cad15, cotas 5, 6, 10, 12, 13 e 14). DIMTMOVE 1 e 2: a linha não anda [CONFERIR: nenhum
//!   arquivo do AutoCAD mede].
//! - **Texto no lugar padrão** (DIMTEDIT Home): tira o bit 128; a linha de cota fica onde está
//!   (cad15, cota 7).
//!
//! Raio, diâmetro, angular e ordenada **não têm alça** (o programa não os redesenha): só o texto
//! muda, direto no desenho do AutoCAD (ver [`mudar_texto_cota`]).
//!
//! # Cota ligada
//!
//! A origem arrastada solta a ligação dela com a entidade (a ponta fica solta, como no AutoCAD): a
//! origem 1 solta a ponta 0 e a origem 2 solta a ponta 1 ([`mover_alca_da_cota`]); as outras alças
//! não mexem na ligação. As cotas que **acompanham** a entidade ligada estão em [`super::ligacao`] e
//! [`super::mover_alca`].

use modelo::{
    Cota, Documento2D, Entidade2D, Forma2D, Id, LigacaoCota, Ponto2D, TextoMultilinha, TipoCota,
    Vetor3D,
};

use super::alcas::{Alca, TipoAlca, cota_com_alcas, entidade_editavel, recusa_se_travada};
use super::geometria::{distancia, p2};
use super::redesenho::{Salvaguarda, redesenhar_cotas_marcadas, usos_do_bloco};
use super::{Recusa, ResultadoEdicao, Segmento};
use crate::cotas::{texto_da_cota, variavel_inteira};
use crate::documento::{CotaExt, Ganchos};
use crate::indice::IndiceEntidades;
use crate::selecao::Selecao;

/// Os pontos da cota depois de uma alça.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PontosDaCota {
    pub ponto13: Vetor3D,
    pub ponto14: Vetor3D,
    pub ponto_definicao: Vetor3D,
    pub ponto_texto: Vetor3D,
    pub texto_movido: bool,
}

/// A direção (unitária) da linha de cota: a da rotação na cota linear, a dos dois pontos na
/// alinhada (com os dois pontos iguais, ou números que não são finitos: horizontal).
pub fn direcao_da_cota(tipo: TipoCota, rotacao: f64, p13: Vetor3D, p14: Vetor3D) -> (f64, f64) {
    if tipo == TipoCota::Linear {
        let r = rotacao.to_radians();
        return (r.cos(), r.sin());
    }
    let (dx, dy) = (p14.x - p13.x, p14.y - p13.y);
    let l = dx.hypot(dy);
    if l > 0.0 && l.is_finite() {
        (dx / l, dy / l)
    } else {
        (1.0, 0.0)
    }
}

/// Os pés das origens na linha de cota (que passa pelo ponto 10), com a direção `(ux, uy)`.
pub fn pes_da_cota(
    p13: Vetor3D,
    p14: Vetor3D,
    p10: Vetor3D,
    ux: f64,
    uy: f64,
) -> (Ponto2D, Ponto2D) {
    let t1 = (p13.x - p10.x) * ux + (p13.y - p10.y) * uy;
    let t2 = (p14.x - p10.x) * ux + (p14.y - p10.y) * uy;
    (
        Ponto2D::novo(p10.x + ux * t1, p10.y + uy * t1),
        Ponto2D::novo(p10.x + ux * t2, p10.y + uy * t2),
    )
}

/// DIMTMOVE da cota (ajuste da cota, senão estilo, senão 0, o padrão do AutoCAD).
fn tmove_da_cota(documento: &Documento2D, cota: &Cota) -> i32 {
    variavel_inteira(documento, cota, 279, 0)
}

/// Os pontos 13, 14, 10 e 11 da cota e o bit 128 depois de levar a alça `tipo` a `para` (não muda
/// a cota). Serve também à prévia da tela. Um `tipo` que não é de cota devolve a cota como está.
pub fn pontos_depois_da_alca(
    documento: &Documento2D,
    cota: &Cota,
    tipo: TipoAlca,
    para: Ponto2D,
) -> PontosDaCota {
    let mut r = PontosDaCota {
        ponto13: cota.ponto13,
        ponto14: cota.ponto14,
        ponto_definicao: cota.ponto_definicao,
        ponto_texto: cota.ponto_texto,
        texto_movido: cota.texto_movido,
    };
    // Desloca o ponto 10 para a linha de cota passar por `para` (só a perpendicular conta).
    let perpendicular = |ponto10: Vetor3D| -> (f64, f64, f64) {
        let (ux, uy) = direcao_da_cota(cota.tipo, cota.rotacao, cota.ponto13, cota.ponto14);
        let (nx, ny) = (-uy, ux);
        let d = (para.x - ponto10.x) * nx + (para.y - ponto10.y) * ny;
        (nx, ny, d)
    };
    match tipo {
        TipoAlca::Origem1 => r.ponto13 = Vetor3D::novo(para.x, para.y, cota.ponto13.z),
        TipoAlca::Origem2 => r.ponto14 = Vetor3D::novo(para.x, para.y, cota.ponto14.z),
        TipoAlca::LinhaCota1 | TipoAlca::LinhaCota2 => {
            let (nx, ny, d) = perpendicular(r.ponto_definicao);
            r.ponto_definicao = Vetor3D::novo(
                r.ponto_definicao.x + nx * d,
                r.ponto_definicao.y + ny * d,
                r.ponto_definicao.z,
            );
            // Texto movido anda com a linha (cad15, cota 9). [CONFERIR] só a perpendicular.
            if r.texto_movido {
                r.ponto_texto = Vetor3D::novo(
                    r.ponto_texto.x + nx * d,
                    r.ponto_texto.y + ny * d,
                    r.ponto_texto.z,
                );
            }
        }
        TipoAlca::Texto => {
            r.ponto_texto = Vetor3D::novo(para.x, para.y, cota.ponto_texto.z);
            r.texto_movido = true;
            // DIMTMOVE 0: a linha de cota passa pelo ponto do texto (cad15).
            if tmove_da_cota(documento, cota) == 0 {
                let (nx, ny, d) = perpendicular(r.ponto_definicao);
                r.ponto_definicao = Vetor3D::novo(
                    r.ponto_definicao.x + nx * d,
                    r.ponto_definicao.y + ny * d,
                    r.ponto_definicao.z,
                );
            }
        }
        _ => {}
    }
    r
}

/// Os segmentos do esboço da cota com a alça `tipo` em `para`: as duas linhas de chamada e a linha
/// de cota (três segmentos). Para a prévia da tela durante o arrasto; não muda nada.
pub fn esboco_da_cota(
    documento: &Documento2D,
    cota: &Cota,
    tipo: TipoAlca,
    para: Ponto2D,
) -> Vec<Segmento> {
    let n = pontos_depois_da_alca(documento, cota, tipo, para);
    // Alinhada: a direção vem das origens novas.
    let (ux, uy) = direcao_da_cota(cota.tipo, cota.rotacao, n.ponto13, n.ponto14);
    let (f1, f2) = pes_da_cota(n.ponto13, n.ponto14, n.ponto_definicao, ux, uy);
    vec![(p2(n.ponto13), f1), (p2(n.ponto14), f2), (f1, f2)]
}

fn finito3(v: Vetor3D) -> bool {
    v.x.is_finite() && v.y.is_finite() && v.z.is_finite()
}

// ---------------------------------------------------------------------------------------
// Editar a cota e redesenhá-la
// ---------------------------------------------------------------------------------------

/// Muda a cota `id` com `mudar`, redesenha e confere. Recusada (documento como estava) se nada
/// mudou, se a mudança não cabe, ou se o desenho não pôde ser refeito.
fn editar_cota_redesenhando(
    documento: &mut Documento2D,
    id: Id<Entidade2D>,
    ganchos: &dyn Ganchos,
    mudar: impl FnOnce(&Documento2D, &mut Cota) -> Result<(), Recusa>,
) -> ResultadoEdicao {
    let indice = IndiceEntidades::novo(documento);
    let Some(antes) = indice.cota(documento, id).cloned() else {
        return ResultadoEdicao::recusado(Recusa::EntidadeForaDoDocumento);
    };
    if let Some(e) = indice.entidade(documento, id)
        && let Some(r) = recusa_se_travada(documento, e)
    {
        return ResultadoEdicao::recusado(r);
    }
    let salva = Salvaguarda::de(documento, &indice, &[id]);
    let mut nova = antes.clone();
    if let Err(r) = mudar(documento, &mut nova) {
        return ResultadoEdicao::recusado(r);
    }
    if !nova.desatualizada {
        return ResultadoEdicao::recusado(Recusa::NadaMudou);
    }
    if let Some(destino) = indice.cota_mut(documento, id) {
        *destino = nova;
    }
    let desenho = redesenhar_cotas_marcadas(documento, &[id], ganchos);
    let avisos = desenho.avisos();
    if !desenho.todas_feitas() {
        salva.restaurar(documento);
        let mut r = ResultadoEdicao::recusado(Recusa::CotaNaoRedesenhada);
        for a in avisos {
            r.avisar(a);
        }
        return r;
    }
    let mut r = ResultadoEdicao::feito();
    r.ids_afetados.push(id);
    r.cotas_a_redesenhar.push(id);
    r.cotas_refeitas = 1;
    for a in avisos {
        r.avisar(a);
    }
    r
}

/// Leva a alça `alca` da cota `id` a `para` e redesenha a cota (o `*D` é refeito no mesmo bloco, ou
/// num bloco próprio se o dela é dividido com outra cota). Clicar na alça sem arrastar, ou uma mudança
/// que deixa tudo igual, não muda nada. Medida zero (origens no mesmo lugar): o AutoCAD aceita; aqui
/// avisa.
pub fn mover_alca_da_cota(
    documento: &mut Documento2D,
    id: Id<Entidade2D>,
    alca: &Alca,
    para: Ponto2D,
    ganchos: &dyn Ganchos,
) -> ResultadoEdicao {
    if !(para.x.is_finite() && para.y.is_finite()) {
        return ResultadoEdicao::recusado(Recusa::NumeroNaoFinito);
    }
    // Soltar a alça onde ela já está (clique sem arrastar) não muda nada, em nenhuma alça.
    if distancia(para, alca.ponto) <= 1e-9 {
        return ResultadoEdicao::recusado(Recusa::NadaMudou);
    }
    if !matches!(
        alca.tipo,
        TipoAlca::Origem1
            | TipoAlca::Origem2
            | TipoAlca::LinhaCota1
            | TipoAlca::LinhaCota2
            | TipoAlca::Texto
    ) {
        return ResultadoEdicao::recusado(Recusa::AlcaNaoServe);
    }
    let tipo = alca.tipo;
    let mut r = editar_cota_redesenhando(documento, id, ganchos, |doc, c| {
        if !cota_com_alcas(c.tipo) {
            return Err(Recusa::CotaSemAlcas);
        }
        let n = pontos_depois_da_alca(doc, c, tipo, para);
        if ![n.ponto13, n.ponto14, n.ponto_definicao, n.ponto_texto]
            .into_iter()
            .all(finito3)
        {
            return Err(Recusa::NumeroNaoFinito);
        }
        // A origem arrastada deixa de seguir a entidade (como no AutoCAD, a ponta fica solta); o
        // desfazer devolve a ligação (o registro é o documento de antes). Só vale se a edição muda
        // algo: sem mudança a cota fica como estava, com a ligação.
        match tipo {
            TipoAlca::Origem1 => c.ligacoes[0] = LigacaoCota::default(),
            TipoAlca::Origem2 => c.ligacoes[1] = LigacaoCota::default(),
            _ => {}
        }
        c.mudar_ponto(13, n.ponto13);
        c.mudar_ponto(14, n.ponto14);
        c.mudar_ponto(10, n.ponto_definicao);
        c.mudar_ponto(11, n.ponto_texto);
        c.mudar_texto_movido(n.texto_movido);
        Ok(())
    });
    if r.mudou {
        let zero = IndiceEntidades::novo(documento)
            .cota(documento, id)
            .is_some_and(|c| c.medida.abs() < 1e-9);
        if zero {
            r.avisar(
                "Aviso: a medida da cota ficou 0 (as duas origens estão no mesmo lugar ou a cota \
                 linear não tem extensão na direção dela).",
            );
        }
    }
    r
}

// ---------------------------------------------------------------------------------------
// Texto
// ---------------------------------------------------------------------------------------

/// A única cota selecionada, pelo índice; senão a recusa que explica.
fn cota_selecionada(
    documento: &Documento2D,
    indice: &IndiceEntidades,
    selecao: &Selecao,
) -> Result<Id<Entidade2D>, Recusa> {
    let quantidade = selecao.quantidade();
    if quantidade == 0 {
        return Err(Recusa::NadaSelecionado);
    }
    let Some(id) = selecao.unica() else {
        return Err(Recusa::VariasSelecionadas { quantidade });
    };
    match entidade_editavel(documento, indice, id) {
        Some(Entidade2D {
            forma: Forma2D::Cota(_),
            ..
        }) => Ok(id),
        Some(_) => Err(Recusa::NaoECota),
        None => Err(Recusa::EntidadeForaDoDocumento),
    }
}

/// Muda o texto (grupo 1) da cota selecionada: `""` = a medida; `<>` marca onde entra a medida.
/// Só com exatamente uma cota selecionada.
///
/// - Cota linear ou alinhada: a cota é redesenhada (no mesmo bloco `*D`, ou num bloco próprio, com
///   aviso, se o dela é dividido com outra cota ou inserção).
/// - Raio, diâmetro, angular, ordenada (que o programa não redesenha): troca o grupo 1 e o texto do
///   desenho atual da cota (a posição e o tamanho ficam os antigos). Se o bloco é dividido com outra
///   entidade, **recusa** (mudaria as duas); se a cota não tem texto no desenho, recusa.
pub fn mudar_texto_cota(
    documento: &mut Documento2D,
    selecao: &Selecao,
    novo: &str,
    ganchos: &dyn Ganchos,
) -> ResultadoEdicao {
    let indice = IndiceEntidades::novo(documento);
    let id = match cota_selecionada(documento, &indice, selecao) {
        Ok(id) => id,
        Err(r) => return ResultadoEdicao::recusado(r),
    };
    let tipo = indice.cota(documento, id).map(|c| c.tipo);
    drop(indice);
    if tipo.is_some_and(cota_com_alcas) {
        return editar_cota_redesenhando(documento, id, ganchos, |_, c| {
            c.mudar_texto(novo);
            Ok(())
        });
    }
    mudar_texto_sem_redesenho(documento, id, novo)
}

/// O valor que o MTEXT do bloco mostra no lugar de `<>` (a medida como está no desenho).
fn medida_mostrada(documento: &Documento2D, cota: &Cota, atual: &str) -> String {
    if cota.texto.is_empty() {
        return atual.to_owned();
    }
    if let Some(k) = cota.texto.find("<>") {
        let (pre, pos) = (&cota.texto[..k], &cota.texto[k + 2..]);
        if atual.starts_with(pre) && atual.len() >= pre.len() + pos.len() && atual.ends_with(pos) {
            return atual[pre.len()..atual.len() - pos.len()].to_owned();
        }
    }
    // [CONFERIR] Sem a medida no desenho: o número pelo estilo, com o prefixo do tipo.
    let mut c = cota.clone();
    c.texto.clear();
    match c.tipo {
        TipoCota::Angular2Linhas | TipoCota::Angular3Pontos => {
            format!("{}%%d", ate_duas_casas(c.medida.to_degrees()))
        }
        TipoCota::Raio => format!("R{}", texto_da_cota(documento, &c)),
        TipoCota::Diametro => format!("%%c{}", texto_da_cota(documento, &c)),
        _ => texto_da_cota(documento, &c),
    }
}

/// O número com até duas casas, sem zeros à direita (o `0.##` do Pascal).
fn ate_duas_casas(v: f64) -> String {
    let s = format!("{v:.2}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() || s == "-0" {
        "0".to_owned()
    } else {
        s.to_owned()
    }
}

fn mudar_texto_sem_redesenho(
    documento: &mut Documento2D,
    id: Id<Entidade2D>,
    novo: &str,
) -> ResultadoEdicao {
    let indice = IndiceEntidades::novo(documento);
    let Some(cota) = indice.cota(documento, id).cloned() else {
        return ResultadoEdicao::recusado(Recusa::EntidadeForaDoDocumento);
    };
    if let Some(e) = indice.entidade(documento, id)
        && let Some(r) = recusa_se_travada(documento, e)
    {
        return ResultadoEdicao::recusado(r);
    }
    if cota.texto == novo {
        return ResultadoEdicao::recusado(Recusa::NadaMudou);
    }
    let Some(bloco) = documento.bloco(&cota.nome_bloco) else {
        return ResultadoEdicao::recusado(Recusa::CotaSemTextoNoDesenho);
    };
    let Some(atual) = bloco.entidades.iter().find_map(|e| match &e.forma {
        Forma2D::TextoMultilinha(t) => Some(t.valor.clone()),
        _ => None,
    }) else {
        return ResultadoEdicao::recusado(Recusa::CotaSemTextoNoDesenho);
    };
    if usos_do_bloco(documento, &cota.nome_bloco) > 1 {
        return ResultadoEdicao::recusado(Recusa::BlocoDivididoSemRedesenho);
    }
    let medido = medida_mostrada(documento, &cota, &atual);
    let valor = if novo.is_empty() {
        medido
    } else if novo.contains("<>") {
        novo.replacen("<>", &medido, 1)
    } else {
        novo.to_owned()
    };
    if let Some(destino) = indice.cota_mut(documento, id) {
        destino.texto = novo.to_owned();
    }
    if let Some(t) = documento
        .bloco_mut(&cota.nome_bloco)
        .and_then(|b| b.entidades.iter_mut().find_map(primeiro_mtexto))
    {
        t.valor = valor;
    }
    let mut r = ResultadoEdicao::feito();
    r.ids_afetados.push(id);
    r.avisar(
        "Texto trocado no desenho atual da cota; o programa não redesenha este tipo de cota \
         (posição e tamanho ficam os antigos).",
    );
    r
}

fn primeiro_mtexto(e: &mut Entidade2D) -> Option<&mut TextoMultilinha> {
    match &mut e.forma {
        Forma2D::TextoMultilinha(t) => Some(t),
        _ => None,
    }
}

/// Volta o texto da cota selecionada para o lugar padrão (tira o bit 128; a linha de cota fica onde
/// está). Só a cota linear e a alinhada (as outras o programa não redesenha).
pub fn texto_no_lugar_padrao(
    documento: &mut Documento2D,
    selecao: &Selecao,
    ganchos: &dyn Ganchos,
) -> ResultadoEdicao {
    let indice = IndiceEntidades::novo(documento);
    let id = match cota_selecionada(documento, &indice, selecao) {
        Ok(id) => id,
        Err(r) => return ResultadoEdicao::recusado(r),
    };
    let Some(c) = indice.cota(documento, id) else {
        return ResultadoEdicao::recusado(Recusa::EntidadeForaDoDocumento);
    };
    if !cota_com_alcas(c.tipo) {
        return ResultadoEdicao::recusado(Recusa::TipoDeCotaNaoRedesenhado);
    }
    if !c.texto_movido {
        return ResultadoEdicao::recusado(Recusa::TextoJaNoLugarPadrao);
    }
    drop(indice);
    editar_cota_redesenhando(documento, id, ganchos, |_, c| {
        c.mudar_texto_movido(false);
        Ok(())
    })
}
