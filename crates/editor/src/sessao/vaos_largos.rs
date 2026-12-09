//! As tentativas do botão "Dividir vãos largos" (F2c-3, §2.3): para cada vão largo, a primeira
//! configuração que o motor gera sem pendência nova e sem deixar vão largo.

use chapas::{ChapaGerada, Geracao};
use modelo::{Chapa, Id, Medida, Movel, Papel, Receita, TipoFrente};

use super::Sessao;
use crate::movel::{ErroEdicao, MAXIMO_DE_PARTES, dividir_vao_largo, par_na_frente_do_vao};
use crate::vaos_largos::{
    VaoLargo, frente_propria, largura_da_porta, vaos_com_chapa_larga_das_chapas, vaos_largos,
};

/// Menor folha aceita num par de portas criado junto com uma divisão: abaixo disto, vale mais
/// uma divisória e portas únicas. (Proposta do programador: 350 mm.)
const FOLHA_MINIMA_DO_PAR: Medida = Medida::de_decimos(3500);

/// Folga em mm para comparar medidas.
const TOLERANCIA: f64 = 1e-6;

impl Sessao {
    /// A receita do móvel com os vãos largos divididos (o que o botão grava). Erro, sem mudar
    /// nada, se não há vão largo, se o motor não gera o móvel, ou se nenhum vão pôde ser dividido
    /// sem pendência nova.
    pub(super) fn receita_com_os_vaos_largos_divididos(
        &self,
        movel: Id<Movel>,
        atual: &Movel,
    ) -> Result<Receita, ErroEdicao> {
        let original = atual.receita.clone().ok_or(ErroEdicao::MovelLivre)?;
        let largos = vaos_largos(&self.projeto, movel);
        if largos.is_empty() {
            return Err(ErroEdicao::SemAlvo(
                "o móvel não tem vão largo para dividir",
            ));
        }
        let base = self.simular(movel, atual).ok_or(ErroEdicao::SemAlvo(
            "o motor não consegue gerar o móvel agora",
        ))?;
        let pendencias_base = base.pendencias.len();
        let mut acumulada = original;
        let mut algum_mudou = false;
        for vao in largos {
            if let Some(nova) =
                self.primeira_tentativa_limpa(movel, atual, &acumulada, pendencias_base, vao)
            {
                acumulada = nova;
                algum_mudou = true;
            }
        }
        if !algum_mudou {
            return Err(ErroEdicao::SemAlvo(
                "não foi possível dividir os vãos largos sem pendência",
            ));
        }
        Ok(acumulada)
    }

    /// A primeira configuração limpa para o vão `vao`, na ordem: a) par na frente própria, sem
    /// dividir; b) para `n` = 2 a 12 partes, portas únicas (ou sem frente); c) para `n`, par de
    /// portas na frente própria, com a menor folha de [`FOLHA_MINIMA_DO_PAR`].
    fn primeira_tentativa_limpa(
        &self,
        movel: Id<Movel>,
        atual: &Movel,
        acumulada: &Receita,
        pendencias_base: usize,
        vao: VaoLargo,
    ) -> Option<Receita> {
        let propria = acumulada
            .trecho(vao.trecho)
            .and_then(|t| frente_propria(t, vao.no))
            .map(|f| f.tipo);
        if let Some(TipoFrente::Porta { .. }) = propria {
            let mut t = acumulada.clone();
            if par_na_frente_do_vao(&mut t, vao.no).is_ok()
                && self
                    .tentativa_limpa(movel, atual, &t, pendencias_base, vao, &[])
                    .is_some()
            {
                return Some(t);
            }
        }
        for n in 2..=MAXIMO_DE_PARTES {
            // b) portas únicas (ou sem frente, se o vão não tem frente própria).
            let mut t = acumulada.clone();
            if let Ok(partes) = dividir_vao_largo(&mut t, vao.no, n, propria.map(|_| false))
                && self
                    .tentativa_limpa(movel, atual, &t, pendencias_base, vao, &partes)
                    .is_some()
            {
                return Some(t);
            }
            // c) par de portas, com a folha mínima.
            if propria.is_some() {
                let mut t = acumulada.clone();
                if let Ok(partes) = dividir_vao_largo(&mut t, vao.no, n, Some(true))
                    && let Some(geracao) =
                        self.tentativa_limpa(movel, atual, &t, pendencias_base, vao, &partes)
                    && folha_minima_do_par_ok(&geracao.chapas, &t, vao.trecho, &partes)
                {
                    return Some(t);
                }
            }
        }
        None
    }

    /// A tentativa é limpa: o motor a gera, sem mais pendências que o móvel de antes, e nenhum
    /// vão com chapa larga sobra no vão `vao` nem nas partes `partes` criadas. Essa conferência
    /// olha **todas** as chapas (sem o filtro de candidato): a parte no nível máximo, que o botão
    /// não divide de novo, também reprova a tentativa se a prateleira ou a porta dela ficar larga.
    /// Devolve a geração.
    fn tentativa_limpa(
        &self,
        movel: Id<Movel>,
        atual: &Movel,
        tentativa: &Receita,
        pendencias_base: usize,
        vao: VaoLargo,
        partes: &[u32],
    ) -> Option<Geracao> {
        let mut nova = atual.clone();
        nova.receita = Some(tentativa.clone());
        let geracao = self.simular(movel, &nova)?;
        if geracao.pendencias.len() > pendencias_base {
            return None;
        }
        let largos =
            vaos_com_chapa_larga_das_chapas(tentativa, geracao.chapas.iter().map(|c| &c.chapa));
        let sobrou = largos
            .iter()
            .any(|l| l.no == vao.no || partes.contains(&l.no));
        (!sobrou).then_some(geracao)
    }
}

/// As portas que a divisão criou (as frentes do trecho que cobrem as partes) têm a folha mínima
/// do par? A menor folha, medida como a porta da verificação, passa de [`FOLHA_MINIMA_DO_PAR`].
fn folha_minima_do_par_ok(
    chapas: &[ChapaGerada],
    tentativa: &Receita,
    trecho: usize,
    partes: &[u32],
) -> bool {
    let Some(t) = tentativa.trecho(trecho) else {
        return false;
    };
    let criadas: Vec<u32> = t
        .frentes
        .iter()
        .filter(|f| f.cobre.iter().any(|n| partes.contains(n)))
        .map(|f| f.no)
        .collect();
    let menor = chapas
        .iter()
        .map(|c| &c.chapa)
        .filter(|c: &&Chapa| c.papel == Papel::Porta)
        .filter(|c| c.chave().is_some_and(|k| criadas.contains(&k.no)))
        .filter_map(largura_da_porta)
        .reduce(f64::min);
    menor.is_some_and(|m| m + TOLERANCIA >= FOLHA_MINIMA_DO_PAR.mm())
}
