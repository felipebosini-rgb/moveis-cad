//! A entidade comum que anda e as cotas ligadas que acompanham (mover alça de linha, polilinha,
//! círculo, arco, texto, inserção e ponto).
//!
//! As cotas lineares e alinhadas ligadas aos pontos que andaram vão junto, **no mesmo passo** da
//! edição (um desfazer volta a entidade e as cotas). A regra de quais cotas são ligadas está em
//! [`super::ligacao`]; aqui está a conta dos pontos novos da cota, como a cota associativa do
//! AutoCAD 2020 (cad16, cad22 e o ensaio da etapa 16 do original):
//!
//! - a origem em cima de um ponto que andou vai com ele (com associação: para o ponto novo da
//!   ligação, pela geometria da entidade depois da mudança; se o osnap não é tratado, vale o ponto
//!   movido que estava em cima da origem);
//! - **linear**: ao longo da medida, o ponto 10 anda o mesmo que a origem 2 (14); na perpendicular, a
//!   linha de cota guarda a distância à origem **mais próxima** dela (do lado em que ela está),
//!   qualquer que seja a origem que andou;
//! - **alinhada**: o 10 fica à mesma distância da reta 13-14 nova, do mesmo lado da origem 2;
//! - texto movido (bit 128): anda o mesmo que o 10 `[CONFERIR]`.
//!
//! - **arco que inverte o sentido** (a alça da ponta e a do meio o refazem por três pontos, e
//!   quando os pontos ficam no sentido horário início e fim se trocam): as ligações das cotas ao
//!   arco em osnap 1 (fim) e 13 (início) trocam, e o parâmetro passa a ser o ângulo da ponta nova,
//!   no mesmo passo. A cota continua na **mesma ponta física** (`[CONFERIR]` no AutoCAD: nenhum
//!   arquivo de referência mede este caso, e o Pascal original não trocava).
//!
//! As cotas de raio, diâmetro, angular e ordenada presas à entidade **não** são refeitas (o programa
//! não as redesenha): a edição avisa quantas ficaram para trás.
//!
//! Se alguma cota ligada não puder ser redesenhada, a edição inteira é recusada e o documento fica
//! como estava (tudo ou nada).

use std::collections::{HashMap, HashSet};

use modelo::{Cota, Documento2D, Entidade2D, Forma2D, Id, LigacaoCota, Ponto2D, TipoCota, Vetor3D};

use super::alcas::{Alca, TipoAlca, cota_com_alcas};
use super::cota::direcao_da_cota;
use super::entidades::{PontoMovido, aplicar_alca};
use super::geometria::{distancia, p2, ponto_do_arco, tolerancia_de_coincidencia};
use super::ligacao::{
    alguma_ponta_ligada_a, cotas_ligadas_a_todas, lista_tem_ligacao, ponta_ligada_a,
    ponto_da_ligacao,
};
use super::redesenho::{Redesenho, Salvaguarda, redesenhar_cotas_marcadas};
use super::{Recusa, ResultadoEdicao};
use crate::documento::{CotaExt, Ganchos};
use crate::exibicao::{OpcoesExibicao, ajustar_janelas_do_contorno, mm_por_unidade};
use crate::indice::{IndiceEntidades, ListaRef};

/// Os pontos novos da cota ligada: 10 e 11, a partir das origens novas `n13` e `n14` e da cota como
/// está (ver o módulo).
pub(crate) fn completar_cota_ligada(c: &Cota, n13: Vetor3D, n14: Vetor3D) -> (Vetor3D, Vetor3D) {
    let p10 = c.ponto_definicao;
    let n10 = if c.tipo == TipoCota::Linear {
        let (ux, uy) = direcao_da_cota(c.tipo, c.rotacao, c.ponto13, c.ponto14);
        let (vx, vy) = (-uy, ux);
        let ao = p10.x * ux + p10.y * uy + (n14.x - c.ponto14.x) * ux + (n14.y - c.ponto14.y) * uy;
        let pe = p10.x * vx + p10.y * vy;
        // `s`: o lado da linha de cota em relação às origens; `d`: a distância dela à origem mais
        // próxima.
        let meio = ((c.ponto13.x + c.ponto14.x) * vx + (c.ponto13.y + c.ponto14.y) * vy) / 2.0;
        let s = if pe >= meio { 1.0 } else { -1.0 };
        let d = s * pe
            - (s * (c.ponto13.x * vx + c.ponto13.y * vy))
                .max(s * (c.ponto14.x * vx + c.ponto14.y * vy));
        let pe = s * ((s * (n13.x * vx + n13.y * vy)).max(s * (n14.x * vx + n14.y * vy)) + d);
        Vetor3D::novo(ao * ux + pe * vx, ao * uy + pe * vy, p10.z)
    } else {
        // Distância com sinal do 10 à reta antiga (normal à esquerda de 13 -> 14).
        let (mut ux, mut uy) = direcao_da_cota(c.tipo, c.rotacao, c.ponto13, c.ponto14);
        let d = (p10.x - c.ponto14.x) * -uy + (p10.y - c.ponto14.y) * ux;
        let (vx, vy) = (n14.x - n13.x, n14.y - n13.y);
        let l = vx.hypot(vy);
        if l > 0.0 {
            ux = vx / l;
            uy = vy / l;
        }
        Vetor3D::novo(n14.x - uy * d, n14.y + ux * d, p10.z)
    };
    let mut n11 = c.ponto_texto;
    if c.texto_movido {
        n11 = Vetor3D::novo(n11.x + n10.x - p10.x, n11.y + n10.y - p10.y, n11.z);
    }
    (n10, n11)
}

/// O índice do ponto movido cujo "antes" está em cima de `q`, ou `None`. O primeiro vale.
pub(crate) fn ponto_em_cima(pontos: &[PontoMovido], q: Vetor3D) -> Option<usize> {
    pontos.iter().position(|m| {
        (q.x - m.antes.x).hypot(q.y - m.antes.y) <= tolerancia_de_coincidencia(m.antes)
    })
}

/// A origem `q` depois da mudança: o ponto novo de onde ela estava, ou ela mesma.
pub(crate) fn origem_movida(pontos: &[PontoMovido], q: Vetor3D) -> Vetor3D {
    match ponto_em_cima(pontos, q) {
        Some(k) => Vetor3D::novo(pontos[k].depois.x, pontos[k].depois.y, q.z),
        None => q,
    }
}

/// Os pontos 13 e 14 da cota depois da mudança da entidade `e` (já mudada). Sem associação: a
/// origem em cima de um ponto que andou vai com ele. Com associação: só as pontas ligadas a `e`
/// andam, para o ponto novo da ligação; se o osnap não é tratado, vale o ponto movido que estava em
/// cima da origem.
fn origens_novas(
    cota: &Cota,
    e: &Entidade2D,
    pontos: &[PontoMovido],
    associativa: bool,
) -> (Vetor3D, Vetor3D) {
    if !associativa {
        return (
            origem_movida(pontos, cota.ponto13),
            origem_movida(pontos, cota.ponto14),
        );
    }
    let nova = |ponta: usize, q: Vetor3D| -> Vetor3D {
        if !ponta_ligada_a(cota, ponta, e.id) {
            return q;
        }
        match ponto_da_ligacao(e, &cota.ligacoes[ponta]) {
            Some(p) => Vetor3D::novo(p.x, p.y, q.z),
            None => origem_movida(pontos, q),
        }
    };
    (nova(0, cota.ponto13), nova(1, cota.ponto14))
}

/// Uma cota que o programa não refaz (raio, diâmetro, angular, ordenada) está presa a um ponto que
/// andou (ou ao círculo que mudou)? Sem associação, pela posição; com associação, pela ligação.
pub(crate) fn cota_presa_sem_refazer(
    c: &Cota,
    e: Id<Entidade2D>,
    antes: &Entidade2D,
    pontos: &[PontoMovido],
    associativa: bool,
) -> bool {
    if associativa {
        return alguma_ponta_ligada_a(c, e);
    }
    let presa = [
        c.ponto_definicao,
        c.ponto13,
        c.ponto14,
        c.ponto15,
        c.ponto16,
    ]
    .into_iter()
    .any(|q| ponto_em_cima(pontos, q).is_some());
    if presa {
        return true;
    }
    // Raio ou diâmetro: o ponto 15 (ou o 10, no diâmetro) em cima do círculo antigo.
    let (Forma2D::Circulo(g), TipoCota::Raio | TipoCota::Diametro) = (&antes.forma, c.tipo) else {
        return false;
    };
    let tol = tolerancia_de_coincidencia(p2(g.centro)) + 1e-9 * g.raio;
    let no_circulo =
        |q: Vetor3D| ((q.x - g.centro.x).hypot(q.y - g.centro.y) - g.raio).abs() <= tol;
    no_circulo(c.ponto15) || (c.tipo == TipoCota::Diametro && no_circulo(c.ponto_definicao))
}

/// O arco inverteu o sentido ao ser refeito por três pontos ([`super::geometria::arco_por_3_pontos`]
/// troca início e fim quando os três pontos ficam no sentido horário)? Isso acontece na alça da
/// ponta e na do meio: a ponta que o usuário não mexeu (ou, no meio, cada ponta) passa a ser o
/// outro extremo do arco. Compara onde ficou o novo início com onde ele ficaria sem a troca.
fn arco_inverteu(antes: &Entidade2D, depois: &Entidade2D, alca: &Alca, para: Ponto2D) -> bool {
    let (Forma2D::Arco(a0), Forma2D::Arco(a1)) = (&antes.forma, &depois.forma) else {
        return false;
    };
    let inicio_antes = ponto_do_arco(a0, a0.angulo_inicio);
    let fim_antes = ponto_do_arco(a0, a0.angulo_fim);
    // (onde o início fica sem a troca, onde fica com a troca)
    let (sem_troca, com_troca) = match (alca.tipo, alca.indice) {
        (TipoAlca::Ponta, 0) => (para, fim_antes),
        (TipoAlca::Ponta, _) => (inicio_antes, para),
        (TipoAlca::MeioArco, _) => (inicio_antes, fim_antes),
        _ => return false,
    };
    let inicio_depois = ponto_do_arco(a1, a1.angulo_inicio);
    distancia(inicio_depois, com_troca) < distancia(inicio_depois, sem_troca)
}

/// As ligações da cota depois de o arco `arco` (já mudado) inverter o sentido: as ligações a ele
/// em osnap 1 (fim) e 13 (início) trocam, para continuarem na **mesma ponta física** (a que não
/// andou fica ligada, agora com o outro osnap), e o parâmetro (o ângulo da ponta, em radianos) é o
/// da ponta nova. `None` se a cota não tem ligação a trocar.
fn ligacoes_depois_da_inversao(cota: &Cota, arco: &Entidade2D) -> Option<[LigacaoCota; 4]> {
    let Forma2D::Arco(a) = &arco.forma else {
        return None;
    };
    let mut novas = cota.ligacoes;
    let mut mudou = false;
    for l in novas.iter_mut() {
        if l.entidade != Some(arco.id) {
            continue;
        }
        match l.osnap {
            13 => {
                l.osnap = 1;
                l.parametro = a.angulo_fim.to_radians();
                mudou = true;
            }
            1 => {
                l.osnap = 13;
                l.parametro = a.angulo_inicio.to_radians();
                mudou = true;
            }
            _ => {}
        }
    }
    mudou.then_some(novas)
}

/// A entidade `contorno` (já mudada) é contorno de recorte de janelas da folha `lista`: o retângulo e
/// a vista de cada janela seguem a caixa nova do contorno ([`ajustar_janelas_do_contorno`]). Devolve
/// as janelas que mudaram. O desfazer é o do passo (o `modelo` guarda o documento de antes).
pub(crate) fn ajustar_janelas(
    documento: &mut Documento2D,
    lista: ListaRef,
    contorno: Id<Entidade2D>,
) -> Vec<Id<Entidade2D>> {
    if !matches!(lista, ListaRef::Folha(_)) {
        return Vec::new();
    }
    let mm = mm_por_unidade(documento.unidade);
    let tolerancia = OpcoesExibicao::default().tolerancia_mm;
    let tolerancia = if mm > 0.0 {
        tolerancia / mm
    } else {
        tolerancia
    };
    let Some(entidades) = lista.em_mut(documento) else {
        return Vec::new();
    };
    ajustar_janelas_do_contorno(entidades, contorno, tolerancia)
        .into_iter()
        .map(|g| g.janela)
        .collect()
}

/// A recusa de uma edição cuja cota ligada não pôde ser redesenhada (o documento já voltou ao
/// que era): diz **qual** cota (o `Id` na recusa; a medida e as origens, nos avisos) e **por quê**
/// (os ganchos que não redesenham, ou o que o redesenho avisou).
fn recusa_da_cota_ligada(
    documento: &Documento2D,
    indice: &IndiceEntidades,
    ids: &[Id<Entidade2D>],
    desenho: &Redesenho,
    ganchos: &dyn Ganchos,
) -> ResultadoEdicao {
    let Some(k) = desenho.resultados.iter().position(|r| !r.feito) else {
        // Não acontece (só se chama com falha); sem cota para apontar, a recusa genérica.
        return ResultadoEdicao::recusado(Recusa::CotaLigadaNaoRedesenhada {
            cota: ids.first().copied().unwrap_or_else(Id::novo),
        });
    };
    let cota = ids[k];
    let mut r = ResultadoEdicao::recusado(Recusa::CotaLigadaNaoRedesenhada { cota });
    if let Some(c) = indice.cota(documento, cota) {
        r.avisar(format!(
            "A cota que falhou tem medida {} e origens ({}, {}) e ({}, {}).",
            c.medida, c.ponto13.x, c.ponto13.y, c.ponto14.x, c.ponto14.y
        ));
    }
    if !ganchos.redesenha_cotas() {
        r.avisar("Motivo: os ganchos desta edição não redesenham cotas.");
    } else if desenho.resultados[k].avisos.is_empty() {
        r.avisar(
            "Motivo: o desenho da cota não pôde ser refeito (número fora do limite ou desenho \
             que o programa não refaz).",
        );
    }
    for a in desenho.resultados.iter().flat_map(|x| x.avisos.iter()) {
        r.avisar(a.clone());
    }
    r
}

/// Move a alça `alca` da entidade comum `alca.entidade` para `para` e leva junto as cotas ligadas
/// (ver o módulo). `ganchos` redesenha as cotas.
pub(crate) fn mover_entidade_e_cotas(
    documento: &mut Documento2D,
    alca: &Alca,
    entidade: Id<Entidade2D>,
    para: Ponto2D,
    ganchos: &dyn Ganchos,
) -> ResultadoEdicao {
    let indice = IndiceEntidades::novo(documento);
    let Some(posicao) = indice.posicao(entidade) else {
        return ResultadoEdicao::recusado(Recusa::EntidadeForaDoDocumento);
    };
    let (Some(antes), Some(lista)) = (
        indice.entidade(documento, entidade).cloned(),
        posicao.lista.em(documento),
    ) else {
        return ResultadoEdicao::recusado(Recusa::EntidadeForaDoDocumento);
    };
    // Soltar a alça onde ela já está (clique sem arrastar) não muda nada.
    if distancia(para, alca.ponto) <= 1e-9 {
        return ResultadoEdicao::recusado(Recusa::NadaMudou);
    }

    // As cotas que a entidade pode levar, antes de ela mudar: com associação do documento (ou de
    // alguma cota da lista), as ligadas a ela; sem, as que têm uma origem em cima de um ponto dela.
    let associativa = documento.tem_associacao || lista_tem_ligacao(lista);
    let alvo: HashSet<Id<Entidade2D>> = std::iter::once(entidade).collect();
    let candidatas: Vec<Id<Entidade2D>> = cotas_ligadas_a_todas(lista, &alvo, associativa)
        .into_iter()
        .map(|(_, cota)| cota)
        .collect();
    let outras: Vec<Id<Entidade2D>> = lista
        .iter()
        .filter(|e| matches!(&e.forma, Forma2D::Cota(c) if !cota_com_alcas(c.tipo)))
        .map(|e| e.id)
        .collect();

    // As cotas da lista (de qualquer tipo) ligadas a um arco que a alça pode refazer: se o arco
    // inverter o sentido, as ligações das pontas trocam (abaixo).
    let cotas_do_arco: Vec<Id<Entidade2D>> = if matches!(antes.forma, Forma2D::Arco(_))
        && matches!(alca.tipo, TipoAlca::Ponta | TipoAlca::MeioArco)
    {
        lista
            .iter()
            .filter(|x| matches!(&x.forma, Forma2D::Cota(c) if alguma_ponta_ligada_a(c, entidade)))
            .map(|x| x.id)
            .collect()
    } else {
        Vec::new()
    };

    // A entidade muda.
    let Some(e) = indice.entidade_mut(documento, entidade) else {
        return ResultadoEdicao::recusado(Recusa::EntidadeForaDoDocumento);
    };
    let pontos = match aplicar_alca(e, alca, para) {
        Ok(p) => p,
        Err(r) => return ResultadoEdicao::recusado(r),
    };
    if !e.numeros_finitos() {
        *e = antes;
        return ResultadoEdicao::recusado(Recusa::NumeroNaoFinito);
    }
    if *e == antes {
        return ResultadoEdicao::recusado(Recusa::NadaMudou);
    }
    let depois = e.clone();
    let desfazer_entidade = |documento: &mut Documento2D, indice: &IndiceEntidades| {
        if let Some(e) = indice.entidade_mut(documento, entidade) {
            *e = antes.clone();
        }
    };

    // Arco que inverteu o sentido (alça da ponta ou do meio): as ligações em osnap 1 e 13 trocam
    // para a cota continuar na mesma ponta física do arco (I5 da revisão do PR 34).
    let mut trocas: HashMap<Id<Entidade2D>, [LigacaoCota; 4]> = HashMap::new();
    if !cotas_do_arco.is_empty() && arco_inverteu(&antes, &depois, alca, para) {
        for &id in &cotas_do_arco {
            if let Some(cota) = indice.cota(documento, id)
                && let Some(novas) = ligacoes_depois_da_inversao(cota, &depois)
            {
                trocas.insert(id, novas);
            }
        }
    }

    // As cotas lineares e alinhadas que acompanham: os pontos novos de cada uma.
    let mut novas: Vec<(Id<Entidade2D>, Cota)> = Vec::new();
    for &id in &candidatas {
        let Some(cota_no_documento) = indice.cota(documento, id) else {
            continue;
        };
        // A cota com as ligações trocadas (se o arco inverteu): é a que vale para as origens.
        let trocada: Cota;
        let cota = match trocas.get(&id) {
            Some(ligacoes) => {
                let mut c = cota_no_documento.clone();
                c.ligacoes = *ligacoes;
                trocada = c;
                &trocada
            }
            None => cota_no_documento,
        };
        if !associativa
            && ponto_em_cima(&pontos, cota.ponto13).is_none()
            && ponto_em_cima(&pontos, cota.ponto14).is_none()
        {
            continue;
        }
        let (n13, n14) = origens_novas(cota, &depois, &pontos, associativa);
        let (n10, n11) = completar_cota_ligada(cota, n13, n14);
        let mut nova = cota.clone();
        let finito = [n13, n14, n10, n11]
            .iter()
            .all(|v| v.x.is_finite() && v.y.is_finite() && v.z.is_finite());
        if !finito {
            desfazer_entidade(documento, &indice);
            return ResultadoEdicao::recusado(Recusa::NumeroNaoFinito);
        }
        nova.mudar_ponto(13, n13);
        nova.mudar_ponto(14, n14);
        nova.mudar_ponto(10, n10);
        nova.mudar_ponto(11, n11);
        if nova.desatualizada {
            novas.push((id, nova));
        }
    }

    // As cotas que o programa não refaz e que ficaram para trás.
    let presas = outras
        .iter()
        .filter_map(|&id| indice.cota(documento, id))
        .filter(|c| cota_presa_sem_refazer(c, entidade, &antes, &pontos, associativa))
        .count();

    // Redesenha as cotas, tudo ou nada.
    let ids: Vec<Id<Entidade2D>> = novas.iter().map(|(id, _)| *id).collect();
    let mut avisos_do_desenho: Vec<String> = Vec::new();
    let mut zeradas = 0usize;
    if !novas.is_empty() {
        let salva = Salvaguarda::de(documento, &indice, &ids);
        for (id, nova) in novas {
            if let Some(destino) = indice.cota_mut(documento, id) {
                *destino = nova;
            }
        }
        let desenho = redesenhar_cotas_marcadas(documento, &ids, ganchos);
        if !desenho.todas_feitas() {
            salva.restaurar(documento);
            desfazer_entidade(documento, &indice);
            return recusa_da_cota_ligada(documento, &indice, &ids, &desenho, ganchos);
        }
        avisos_do_desenho = desenho.avisos();
        zeradas = ids
            .iter()
            .filter_map(|&id| indice.cota(documento, id))
            .filter(|c| c.medida.abs() < 1e-9)
            .count();
    }

    // As ligações trocadas das cotas que o redesenho não refez (as refeitas já as levam).
    let mut trocadas: Vec<Id<Entidade2D>> = Vec::new();
    for id in cotas_do_arco {
        if let Some(ligacoes) = trocas.remove(&id)
            && let Some(destino) = indice.cota_mut(documento, id)
        {
            destino.ligacoes = ligacoes;
            if !ids.contains(&id) {
                trocadas.push(id);
            }
        }
    }

    // Contorno de recorte de janela da folha: o retângulo e a vista das janelas seguem o contorno
    // novo. Não falha, então vem depois do redesenho (que ainda pode recusar a edição).
    let janelas = ajustar_janelas(documento, posicao.lista, entidade);

    let mut r = ResultadoEdicao::feito();
    r.ids_afetados.push(entidade);
    r.ids_afetados.extend(ids.iter().copied());
    r.ids_afetados.extend(trocadas);
    r.ids_afetados.extend(janelas);
    r.cotas_a_redesenhar = ids.clone();
    r.cotas_refeitas = ids.len();
    match ids.len() {
        0 => {}
        1 => r.avisar("1 cota ligada foi refeita."),
        n => r.avisar(format!("{n} cotas ligadas foram refeitas.")),
    }
    for a in avisos_do_desenho {
        r.avisar(a);
    }
    if presas > 0 {
        r.avisar(format!(
            "Aviso: {presas} cota(s) de raio, diâmetro, angular ou ordenada presa(s) a esta \
             entidade não foi(ram) refeita(s): o programa ainda não redesenha esse tipo."
        ));
    }
    if zeradas > 0 {
        r.avisar(format!(
            "Aviso: a medida de {zeradas} cota(s) ligada(s) ficou 0 (as duas origens estão no \
             mesmo lugar ou a cota linear não tem extensão na direção dela)."
        ));
    }
    r
}
