//! Regras das tabelas da ponte com o arquiteto: remessa, item, justificativa e aprovação.

use std::collections::{BTreeSet, HashSet};

use crate::erro::Erro;
use crate::id::Id;
use crate::indice_de_blocos::MAX_BLOCOS_DO_INDICE;
use crate::malha::LIMITE_NOME_DO_ARQUIVO;
use crate::movel::Movel;
use crate::objeto::IdQualquer;
use crate::ponte::{
    AlvoDaJustificativa, EXTENSAO_DO_INDICE, MAX_CARACTERES_DA_PESSOA,
    MAX_CARACTERES_DO_TEXTO_DA_PONTE, MAX_REMESSAS, RefBloco, Remessa, TipoDeDiferenca,
};
use crate::prancha::data_valida;
use crate::projeto::Dados;

const MAX_CARACTERES_DA_IMPRESSAO: usize = 64;
const MAX_CARACTERES_DO_NOME_DO_MOVEL_APROVADO: usize = 1_000;
const TOLERANCIA_MAXIMA_MM: f64 = 1_000.0;

impl super::Validador<'_> {
    /// As quatro tabelas da ponte. Se as quatro estão vazias, sai na hora.
    pub(super) fn ponte(&self) -> super::R {
        let d = self.d;
        if d.remessas.is_empty()
            && d.itens_da_ponte.is_empty()
            && d.justificativas_da_ponte.is_empty()
            && d.aprovacoes_da_ponte.is_empty()
        {
            return Ok(());
        }
        validar_remessas(d)?;
        validar_itens(d)?;
        validar_justificativas(d)?;
        validar_aprovacoes(d)
    }
}

fn data(objeto: IdQualquer, valor: &str) -> super::R {
    if data_valida(valor) {
        Ok(())
    } else {
        Err(Erro::TextoInvalido {
            objeto,
            campo: "data".to_owned(),
            motivo: "não é uma data AAAA-MM-DD",
        })
    }
}

/// Se seguir `primeiro` pela substituição chega de volta a `id` (ou se `primeiro` é `id`).
fn forma_ciclo(d: &Dados, id: Id<Remessa>, primeiro: Id<Remessa>) -> bool {
    let mut atual = Some(primeiro);
    for _ in 0..=d.remessas.len() {
        match atual {
            Some(a) if a == id => return true,
            Some(a) => atual = d.remessas.obter(a).and_then(|r| r.substitui),
            None => return false,
        }
    }
    false
}

fn validar_remessas(d: &Dados) -> super::R {
    if d.remessas.len() > MAX_REMESSAS {
        return Err(Erro::ListaGrandeDemais {
            objeto: IdQualquer::meta(),
            campo: "remessas".to_owned(),
            maximo: MAX_REMESSAS,
        });
    }
    let mut malhas = HashSet::new();
    let mut substituidas = HashSet::new();
    for (id, r) in d.remessas.iter() {
        let o = IdQualquer::de(id);
        super::arquivo_recebido(o, "arquivo", &r.arquivo)?;
        data(o, &r.data)?;
        super::texto(
            o,
            "de_quem",
            &r.de_quem,
            MAX_CARACTERES_DA_PESSOA,
            false,
            false,
        )?;
        super::texto(
            o,
            "observacao",
            &r.observacao,
            MAX_CARACTERES_DO_TEXTO_DA_PONTE,
            false,
            true,
        )?;
        super::referencia(d, o, "indice", r.indice)?;
        if d.recursos
            .obter(r.indice)
            .is_some_and(|recurso| recurso.extensao != EXTENSAO_DO_INDICE)
        {
            return Err(Erro::ValorNaoAceito {
                objeto: o,
                campo: "indice".to_owned(),
                aceitos: EXTENSAO_DO_INDICE.to_owned(),
            });
        }
        if let Some(malha) = r.malha {
            super::referencia(d, o, "malha", malha)?;
            if !malhas.insert(malha) {
                return Err(Erro::TextoInvalido {
                    objeto: o,
                    campo: "malha".to_owned(),
                    motivo: "outra remessa já usa este objeto",
                });
            }
        }
        super::finito(o, "deslocamento.x", r.deslocamento.x)?;
        super::finito(o, "deslocamento.y", r.deslocamento.y)?;
        super::finito(o, "deslocamento.z", r.deslocamento.z)?;
        if let Some(encaixe) = &r.encaixe {
            super::transformacao(o, "encaixe", encaixe)?;
            let m = &encaixe.rotacao;
            let so_gira_em_z = (m[2][2] - 1.0).abs() <= 1e-6
                && m[0][2].abs() <= 1e-6
                && m[1][2].abs() <= 1e-6
                && m[2][0].abs() <= 1e-6
                && m[2][1].abs() <= 1e-6;
            if !so_gira_em_z {
                return Err(Erro::RotacaoInvalida {
                    objeto: o,
                    campo: "encaixe.rotacao".to_owned(),
                });
            }
        }
        // Encaixe mais deslocamento pode estourar mesmo com cada parte finita.
        if r.posicao_da_malha_na_obra()
            .is_some_and(|posicao| !posicao.e_finita())
        {
            return Err(Erro::NumeroInvalido {
                objeto: o,
                campo: "encaixe".to_owned(),
            });
        }
        if r.travada && r.encaixe.is_none() {
            return Err(Erro::TextoInvalido {
                objeto: o,
                campo: "travada".to_owned(),
                motivo: "a referência só trava depois de encaixada",
            });
        }
        if r.quantidade_de_blocos as usize > MAX_BLOCOS_DO_INDICE {
            return Err(Erro::ForaDaFaixa {
                objeto: o,
                campo: "quantidade_de_blocos".to_owned(),
                minimo: 0.0,
                maximo: MAX_BLOCOS_DO_INDICE as f64,
            });
        }
        let maximo_do_bloco = f64::from(r.quantidade_de_blocos.saturating_sub(1));
        let mut anterior: Option<u32> = None;
        for (i, bloco) in r.blocos_da_marcenaria.iter().enumerate() {
            if anterior.is_some_and(|a| *bloco <= a) {
                return Err(Erro::ListaForaDeOrdem {
                    objeto: o,
                    campo: "blocos_da_marcenaria".to_owned(),
                });
            }
            anterior = Some(*bloco);
            if *bloco >= r.quantidade_de_blocos {
                return Err(Erro::ForaDaFaixa {
                    objeto: o,
                    campo: format!("blocos_da_marcenaria[{i}]"),
                    minimo: 0.0,
                    maximo: maximo_do_bloco,
                });
            }
        }
        if let Some(alvo) = r.substitui {
            super::referencia(d, o, "substitui", alvo)?;
            if forma_ciclo(d, id, alvo) {
                return Err(Erro::TextoInvalido {
                    objeto: o,
                    campo: "substitui".to_owned(),
                    motivo: "a substituição forma um ciclo",
                });
            }
            if !substituidas.insert(alvo) {
                return Err(Erro::TextoInvalido {
                    objeto: o,
                    campo: "substitui".to_owned(),
                    motivo: "outra remessa já substitui esta",
                });
            }
        }
    }
    Ok(())
}

fn validar_itens(d: &Dados) -> super::R {
    let mut blocos_usados: BTreeSet<RefBloco> = BTreeSet::new();
    let mut moveis_usados: HashSet<Id<Movel>> = HashSet::new();
    for (id, item) in d.itens_da_ponte.iter() {
        let o = IdQualquer::de(id);
        if item.blocos.is_empty() {
            return Err(Erro::TabelaVazia {
                objeto: o,
                campo: "blocos".to_owned(),
            });
        }
        for (i, rb) in item.blocos.iter().enumerate() {
            let campo = format!("blocos[{i}]");
            let Some(remessa) = d.remessas.obter(rb.remessa) else {
                return Err(Erro::ReferenciaInexistente {
                    objeto: o,
                    campo,
                    alvo: IdQualquer::de(rb.remessa),
                });
            };
            if rb.bloco >= remessa.quantidade_de_blocos {
                return Err(Erro::ForaDaFaixa {
                    objeto: o,
                    campo,
                    minimo: 0.0,
                    maximo: f64::from(remessa.quantidade_de_blocos.saturating_sub(1)),
                });
            }
            if !remessa.e_da_marcenaria(rb.bloco) {
                return Err(Erro::TextoInvalido {
                    objeto: o,
                    campo,
                    motivo: "o bloco não está marcado como marcenaria",
                });
            }
            if !blocos_usados.insert(*rb) {
                return Err(Erro::TextoInvalido {
                    objeto: o,
                    campo,
                    motivo: "o bloco já está em um item",
                });
            }
        }
        super::referencias(d, o, "moveis", &item.moveis)?;
        for (i, movel) in item.moveis.iter().enumerate() {
            if !moveis_usados.insert(*movel) {
                return Err(Erro::TextoInvalido {
                    objeto: o,
                    campo: format!("moveis[{i}]"),
                    motivo: "o móvel já está em um item",
                });
            }
        }
    }
    Ok(())
}

fn validar_justificativas(d: &Dados) -> super::R {
    let mut vistos: HashSet<(AlvoDaJustificativa, TipoDeDiferenca, String)> = HashSet::new();
    for (id, j) in d.justificativas_da_ponte.iter() {
        let o = IdQualquer::de(id);
        match j.alvo {
            AlvoDaJustificativa::Item { item } => super::referencia(d, o, "alvo", item)?,
            AlvoDaJustificativa::Movel { movel } => super::referencia(d, o, "alvo", movel)?,
            AlvoDaJustificativa::Bloco { remessa, bloco } => {
                let Some(r) = d.remessas.obter(remessa) else {
                    return Err(Erro::ReferenciaInexistente {
                        objeto: o,
                        campo: "alvo".to_owned(),
                        alvo: IdQualquer::de(remessa),
                    });
                };
                if bloco >= r.quantidade_de_blocos {
                    return Err(Erro::ForaDaFaixa {
                        objeto: o,
                        campo: "alvo".to_owned(),
                        minimo: 0.0,
                        maximo: f64::from(r.quantidade_de_blocos.saturating_sub(1)),
                    });
                }
                if !r.e_da_marcenaria(bloco) {
                    return Err(Erro::TextoInvalido {
                        objeto: o,
                        campo: "alvo".to_owned(),
                        motivo: "o bloco não está marcado como marcenaria",
                    });
                }
            }
        }
        let combina = match (&j.alvo, j.diferenca) {
            (AlvoDaJustificativa::Movel { .. }, TipoDeDiferenca::AMais) => true,
            (AlvoDaJustificativa::Movel { .. }, _) => false,
            (_, TipoDeDiferenca::AMais) => false,
            (AlvoDaJustificativa::Bloco { .. }, TipoDeDiferenca::FaltaFazer) => true,
            (AlvoDaJustificativa::Bloco { .. }, _) => false,
            (AlvoDaJustificativa::Item { .. }, _) => true,
        };
        if !combina {
            return Err(Erro::TextoInvalido {
                objeto: o,
                campo: "diferenca".to_owned(),
                motivo: "o tipo da diferença não combina com o alvo",
            });
        }
        super::texto(
            o,
            "impressao",
            &j.impressao,
            MAX_CARACTERES_DA_IMPRESSAO,
            true,
            false,
        )?;
        super::texto(
            o,
            "texto",
            &j.texto,
            MAX_CARACTERES_DO_TEXTO_DA_PONTE,
            true,
            true,
        )?;
        super::texto(o, "por", &j.por, MAX_CARACTERES_DA_PESSOA, false, false)?;
        data(o, &j.data)?;
        if !vistos.insert((j.alvo, j.diferenca, j.impressao.clone())) {
            return Err(Erro::TextoInvalido {
                objeto: o,
                campo: "alvo".to_owned(),
                motivo: "esta diferença já tem justificativa",
            });
        }
    }
    Ok(())
}

fn validar_aprovacoes(d: &Dados) -> super::R {
    for (id, a) in d.aprovacoes_da_ponte.iter() {
        let o = IdQualquer::de(id);
        data(o, &a.data)?;
        super::texto(o, "por", &a.por, MAX_CARACTERES_DA_PESSOA, true, false)?;
        let tolerancia = a.tolerancia.mm();
        if !(0.0..=TOLERANCIA_MAXIMA_MM).contains(&tolerancia) {
            return Err(Erro::ForaDaFaixa {
                objeto: o,
                campo: "tolerancia".to_owned(),
                minimo: 0.0,
                maximo: TOLERANCIA_MAXIMA_MM,
            });
        }
        if a.remessas.is_empty() {
            return Err(Erro::TabelaVazia {
                objeto: o,
                campo: "remessas".to_owned(),
            });
        }
        let mut remessas_vistas = HashSet::new();
        for r in &a.remessas {
            if !remessas_vistas.insert(r.remessa) {
                return Err(Erro::ElementoRepetido {
                    objeto: o,
                    campo: "remessas".to_owned(),
                });
            }
            super::texto(
                o,
                "remessas.nome",
                &r.nome,
                LIMITE_NOME_DO_ARQUIVO,
                true,
                false,
            )?;
            if !super::sha256_bom(&r.sha256) {
                return Err(Erro::TextoInvalido {
                    objeto: o,
                    campo: "remessas.sha256".to_owned(),
                    motivo: "o SHA-256 do arquivo precisa ter 64 caracteres hexadecimais minúsculos",
                });
            }
        }
        let mut moveis_vistos = HashSet::new();
        for m in &a.moveis {
            if !moveis_vistos.insert(m.movel) {
                return Err(Erro::ElementoRepetido {
                    objeto: o,
                    campo: "moveis".to_owned(),
                });
            }
            super::texto(
                o,
                "moveis.nome",
                &m.nome,
                MAX_CARACTERES_DO_NOME_DO_MOVEL_APROVADO,
                false,
                false,
            )?;
            super::texto(
                o,
                "moveis.impressao_de_fabricacao",
                &m.impressao_de_fabricacao,
                MAX_CARACTERES_DA_IMPRESSAO,
                true,
                false,
            )?;
            super::texto(
                o,
                "moveis.impressao_do_conferido",
                &m.impressao_do_conferido,
                MAX_CARACTERES_DA_IMPRESSAO,
                true,
                false,
            )?;
        }
    }
    Ok(())
}
