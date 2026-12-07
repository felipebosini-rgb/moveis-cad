//! Pôr o carimbo importado no desenho da prancha (etapa 6D, parte B5): a parte "de documento" de
//! aplicar o carimbo, sem editor nem projeto.
//!
//! [`incorporar_carimbo`] copia o bloco do carimbo e os blocos aninhados para a tabela de blocos do
//! documento, com `Id` novos, e leva as camadas, os tipos de linha e os estilos de texto que faltam:
//!
//! - **bloco** de mesmo nome e **mesmo conteúdo**: reaproveitado (aplicar duas vezes não duplica);
//!   de mesmo nome e conteúdo diferente: o novo entra com outro nome (`NOME_2`, `NOME_3`...) e as
//!   inserções dele apontam para o nome novo;
//! - **camada, tipo de linha e estilo de texto** de mesmo nome: o do desenho vale; se a definição é
//!   diferente, aviso. Os que não existem entram como vieram.
//!
//! Quem chama põe `carimbo.modelo = Bloco { nome }` com o nome devolvido, e faz tudo numa
//! transação (um passo do desfazer): ver `editor::prancha::operacoes`.

use std::collections::{HashMap, HashSet};

use modelo::{Bloco, Documento2D, Entidade2D, Forma2D, Id};

use super::importar::PacoteDoCarimbo;
use crate::saida::dxf::fusao::{mesma_camada, mesmo_conteudo, mesmo_estilo_de_texto, mesmo_tipo};

/// O resultado de [`incorporar_carimbo`].
#[derive(Clone, Debug, PartialEq)]
pub struct Incorporacao {
    /// O nome do bloco do carimbo **neste** documento (pode ter mudado por conflito).
    pub nome_do_bloco: String,
    /// Avisos (tabela com definição diferente, bloco renomeado).
    pub avisos: Vec<String>,
}

/// Um bloco com `Id` novos nas entidades (o validador do desenho não aceita `Id` repetido, e o
/// mesmo carimbo entra em vários desenhos).
fn com_ids_novos(mut b: Bloco) -> Bloco {
    let mut mapa: HashMap<Id<Entidade2D>, Id<Entidade2D>> = HashMap::new();
    for e in &mut b.entidades {
        let novo = Id::<Entidade2D>::novo();
        mapa.insert(e.id, novo);
        e.id = novo;
    }
    for e in &mut b.entidades {
        if let Forma2D::Cota(c) = &mut e.forma {
            for l in &mut c.ligacoes {
                l.entidade = l.entidade.and_then(|a| mapa.get(&a).copied());
            }
        }
    }
    b
}

/// Põe o carimbo em `doc` (ver o módulo).
pub fn incorporar_carimbo(doc: &mut Documento2D, pacote: &PacoteDoCarimbo) -> Incorporacao {
    let mut avisos = Vec::new();

    for c in &pacote.camadas {
        match doc.camada(&c.nome) {
            None => doc.camadas.push(c.clone()),
            Some(existente) if !mesma_camada(existente, c) => avisos.push(format!(
                "A camada «{}» já existe no desenho com outra definição (cor, tipo de linha...): \
                 vale a do desenho.",
                c.nome
            )),
            Some(_) => {}
        }
    }
    for t in &pacote.tipos_linha {
        match doc.tipo_linha(&t.nome) {
            None => doc.tipos_linha.push(t.clone()),
            Some(existente) if !mesmo_tipo(existente, t) => avisos.push(format!(
                "O tipo de linha «{}» já existe no desenho com outro padrão: vale o do desenho.",
                t.nome
            )),
            Some(_) => {}
        }
    }
    for s in &pacote.estilos_texto {
        match doc.estilo_texto(&s.nome) {
            None => doc.estilos_texto.push(s.clone()),
            Some(existente) if !mesmo_estilo_de_texto(existente, s) => avisos.push(format!(
                "O estilo de texto «{}» já existe no desenho com outra fonte ou forma: vale o do \
                 desenho.",
                s.nome
            )),
            Some(_) => {}
        }
    }

    // Os blocos: dependências primeiro, para o nome final de cada uma já valer quando a próxima
    // for comparada.
    let mut nome_final: HashMap<String, String> = HashMap::new();
    let mut nome_do_carimbo = String::new();
    let todos = pacote
        .dependencias
        .iter()
        .chain(std::iter::once(&pacote.bloco));
    for original in todos {
        let mut b = original.clone();
        for e in &mut b.entidades {
            if let Forma2D::Insercao(i) = &mut e.forma
                && let Some(novo) = nome_final.get(&i.nome_bloco.to_lowercase())
            {
                i.nome_bloco = novo.clone();
            }
        }
        let usados: HashSet<String> = doc.blocos.iter().map(|x| x.nome.to_lowercase()).collect();
        let mut candidato = b.nome.clone();
        let mut k = 1usize;
        let escolhido = loop {
            match doc.bloco(&candidato) {
                None => break Some(candidato.clone()),
                Some(existente) if mesmo_conteudo(existente, &b) => break None,
                Some(_) => {
                    k += 1;
                    let base: String = b.nome.chars().take(100).collect();
                    candidato = format!("{base}_{k}");
                    if !usados.contains(&candidato.to_lowercase()) {
                        break Some(candidato.clone());
                    }
                }
            }
        };
        let final_ = match escolhido {
            Some(nome) => {
                if nome != original.nome {
                    avisos.push(format!(
                        "O bloco «{}» já existe no desenho com outro conteúdo: o do carimbo entrou \
                         como «{nome}».",
                        original.nome
                    ));
                }
                let mut novo = com_ids_novos(b);
                novo.nome = nome.clone();
                doc.blocos.push(novo);
                nome
            }
            // Mesmo conteúdo: reaproveitado.
            None => candidato,
        };
        nome_final.insert(original.nome.to_lowercase(), final_.clone());
        nome_do_carimbo = final_;
    }
    Incorporacao {
        nome_do_bloco: nome_do_carimbo,
        avisos,
    }
}
