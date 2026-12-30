//! A importação de um IFC na sessão: a conversão do `leitor_ifc` entra no projeto numa transação
//! só (um desfazer), e as malhas de referência ganham a cena para a vista 3D. A leitura
//! ([`ler_ifc`]) é pesada: quem chama põe numa thread de trabalho, como a importação de modelos.

use std::collections::{BTreeSet, HashSet};
use std::convert::Infallible;
use std::sync::Arc;

use leitor_ifc::{
    Conversao, ErroAplicacao, ObjetoAConferir, OpcoesConversao, OpcoesDoRevit, ResumoAplicacao,
    SuspeitaDoRevit,
};
use modelo::{Projeto, Recurso};
use vista3d::ChaveCena;

use super::a_conferir::marcas_novas;
use super::{ErroImportar, Sessao};
use crate::recurso_arquivo::hash_sha256;

/// Lê um IFC (ou .ifczip) e o converte para os objetos do modelo, com os limites e o prazo do
/// leitor. Não mexe em projeto nenhum: quem aplica é [`Sessao::aplicar_ifc`].
pub fn ler_ifc(bytes: Vec<u8>) -> Result<Conversao, leitor_ifc::Erro> {
    leitor_ifc::converter_bytes(
        bytes,
        &leitor_ifc::Opcoes::default(),
        &OpcoesConversao::default(),
    )
}

/// Como [`ler_ifc`], mas lê o arquivo `caminho` do disco. Confere o tamanho antes de ler: um arquivo acima do limite
/// do leitor é recusado sem entrar na memória.
pub fn ler_ifc_do_disco(caminho: &std::path::Path) -> Result<Conversao, leitor_ifc::Erro> {
    leitor_ifc::converter_arquivo(
        caminho,
        &leitor_ifc::Opcoes::default(),
        &OpcoesConversao::default(),
    )
}

/// Como [`ler_ifc`], para o IFC que o `leitor_rvt` escreveu a partir de um `.rvt`: liga as regras do Revit e
/// marca "A CONFERIR" o que as `suspeitas` (o relatório daquela leitura) apontam.
pub fn ler_ifc_do_revit(
    bytes: Vec<u8>,
    suspeitas: Vec<SuspeitaDoRevit>,
) -> Result<Conversao, leitor_ifc::Erro> {
    leitor_ifc::converter_bytes(
        bytes,
        &leitor_ifc::Opcoes::default(),
        &OpcoesConversao {
            revit: OpcoesDoRevit::ligadas(),
            suspeitas_do_revit: suspeitas,
            ..OpcoesConversao::default()
        },
    )
}

/// O que a importação da `conversao` acrescentaria agora à lista "A conferir" deste projeto: um item por objeto e
/// motivo. O que já estava na lista, e o que o arquivo traz e não muda no projeto, não entram. Aplica numa cópia, como
/// `Conversao::comparar`. Vazio se o projeto recusa a importação.
pub fn novos_a_conferir(conversao: &Conversao, projeto: &Projeto) -> Vec<ObjetoAConferir> {
    // Como em `comparar`: o hash custa a leitura do .glb inteiro, e só conta onde o projeto já tem a malha.
    let comparados: HashSet<*const u8> = conversao
        .referencias
        .iter()
        .filter(|r| projeto.obter(r.id).is_some())
        .map(|r| r.glb.as_ptr())
        .collect();
    let mut registrar = |bytes: &[u8], nome: &str| -> Result<Recurso, Infallible> {
        Ok(Recurso {
            hash: if comparados.contains(&bytes.as_ptr()) {
                hash_sha256(bytes)
            } else {
                format!("ensaio-{:p}", bytes.as_ptr())
            },
            extensao: "glb".into(),
            nome_original: nome.to_string(),
        })
    };
    let mut copia = projeto.clone();
    let ensaio = copia.transacao("prévia do IFC", |tx| {
        conversao
            .aplicar_reimportacao(tx, &mut registrar)
            .map(|_| ())
            .map_err(|e| match e {
                ErroAplicacao::Modelo(m) => m,
                ErroAplicacao::Registro(nunca) => match nunca {},
            })
    });
    if ensaio.is_err() {
        return Vec::new();
    }
    marcas_novas(projeto, &copia)
        .into_iter()
        .map(|(objeto, motivo)| ObjetoAConferir { objeto, motivo })
        .collect()
}

impl Sessao {
    /// Aplica a conversão ao projeto, numa transação só. `reimportar` = o arquivo já foi
    /// importado antes: os objetos com o mesmo GlobalId são atualizados no lugar, em vez de
    /// entrar de novo (ver `Conversao::aplicar_reimportacao`). Recusa, sem mudar nada, se a sessão
    /// é só de leitura ou se o projeto não aceita a mudança.
    pub fn aplicar_ifc(
        &mut self,
        conversao: &Conversao,
        reimportar: bool,
        nome: &str,
    ) -> Result<ResumoAplicacao, ErroImportar> {
        self.sair_do_modo_antes_de_agir();
        if self.somente_leitura {
            return Err(ErroImportar::SomenteLeitura);
        }
        // Os limites de decoração (o mesmo teto da importação de modelo), antes de mexer no projeto.
        let mut conferidos: BTreeSet<String> = BTreeSet::new();
        let mut ja_somados: u64 = 0;
        for referencia in &conversao.referencias {
            let hash = hash_sha256(&referencia.glb);
            if !conferidos.insert(hash.clone())
                || self.projeto.recursos().iter().any(|(_, r)| r.hash == hash)
            {
                continue;
            }
            let tamanho = referencia.glb.len() as u64;
            self.conferir_limites_de_decoracao(
                &format!("{}.glb", referencia.nome),
                &hash,
                tamanho,
                ja_somados,
            )?;
            ja_somados = ja_somados.saturating_add(tamanho);
        }
        // Um .glb por conteúdo: (hash, bytes), para a cena da vista 3D e para o pacote `arquivo`.
        let mut glbs: Vec<(String, Vec<u8>)> = Vec::new();
        let resultado = self.projeto.transacao(&format!("Importar {nome}"), |tx| {
            let mut registrar = |bytes: &[u8], nome_glb: &str| -> Result<Recurso, Infallible> {
                let hash = hash_sha256(bytes);
                if !glbs.iter().any(|(h, _)| *h == hash) {
                    glbs.push((hash.clone(), bytes.to_vec()));
                }
                Ok(Recurso {
                    hash,
                    extensao: "glb".into(),
                    nome_original: nome_glb.to_string(),
                })
            };
            let aplicado = if reimportar {
                conversao.aplicar_reimportacao(tx, &mut registrar)
            } else {
                conversao.aplicar(tx, &mut registrar)
            };
            aplicado.map_err(|e| match e {
                ErroAplicacao::Modelo(m) => m,
                ErroAplicacao::Registro(nunca) => match nunca {},
            })
        });
        let (resumo, registro) = resultado.map_err(ErroImportar::Projeto)?;
        self.registrar_passo(registro);
        let mut erro_de_cena: Option<String> = None;
        for (hash, bytes) in glbs {
            let Some((id, recurso)) = self
                .projeto
                .recursos()
                .iter()
                .find(|(_, r)| r.hash == hash)
                .map(|(id, r)| (id, r.clone()))
            else {
                continue;
            };
            if self.importadas.contains_key(&ChaveCena::nova(id, None)) {
                continue;
            }
            match self.ler_recurso_do_arquivo(
                &recurso,
                &bytes,
                &[None],
                &importador::Acompanhamento::default(),
            ) {
                Ok((cenas, arquivos)) => {
                    for (unidade, cena) in cenas {
                        self.importadas
                            .insert(ChaveCena::nova(id, unidade), Arc::new(cena));
                    }
                    self.mudou_o_que_a_planta_le();
                    self.arquivos.entry(hash).or_insert(arquivos);
                }
                Err(motivo) => erro_de_cena = Some(motivo),
            }
        }
        self.invalidar_cena();
        self.mensagem = match erro_de_cena {
            Some(motivo) => format!("Malha de referência de {nome} ilegível: {motivo}"),
            None => format!("Importado: {nome}"),
        };
        Ok(resumo)
    }
}
