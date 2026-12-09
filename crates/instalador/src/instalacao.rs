//! O registro de instalação `instalacao.json`, na pasta de instalação. Só o que o instalador
//! colocou está aqui: é a lista de arquivos que a atualização, o reparo e a desinstalação mexem.
//! Arquivo que não está aqui nunca é apagado nem trocado.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::diario;
use crate::erro::{Codigo, Erro, Resultado};
use crate::local::{Ambiente, Escopo};
use crate::pacote::{NOME_INSTALACAO, PRODUTO, caminho_no_disco, validar_caminho_relativo};

/// Versão do formato do registro.
pub const FORMATO_REGISTRO: u32 = 1;

/// Um arquivo instalado: caminho relativo com `/`, tamanho e SHA-256.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ArquivoInstalado {
    pub caminho: String,
    pub tamanho: u64,
    pub sha256: String,
}

/// A associação de `.axarq` feita pela instalação, com o valor que estava antes (se havia).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AssociacaoInstalada {
    pub anterior: Option<String>,
}

/// O registro de instalação.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Instalacao {
    pub formato: u32,
    pub produto: String,
    pub versao: String,
    pub escopo: Escopo,
    pub componentes: Vec<String>,
    pub arquivos: Vec<ArquivoInstalado>,
    pub atalhos: Vec<PathBuf>,
    pub associacao: Option<AssociacaoInstalada>,
}

impl Instalacao {
    /// Lê o registro da pasta. Pasta sem registro devolve `None`; registro ilegível ou que não é
    /// nosso é erro (e nada é apagado por causa disso).
    pub fn ler(pasta: &Path) -> Resultado<Option<Instalacao>> {
        let caminho = pasta.join(NOME_INSTALACAO);
        if !caminho.is_file() {
            return Ok(None);
        }
        let bytes = std::fs::read(&caminho).map_err(|e| Erro::arquivo(&caminho, &e))?;
        let registro: Instalacao = serde_json::from_slice(&bytes).map_err(|e| {
            Erro::new(
                Codigo::Registro,
                format!("O registro de instalação está ilegível: {e}"),
            )
            .em(&caminho)
        })?;
        registro.conferir(&caminho)?;
        Ok(Some(registro))
    }

    fn conferir(&self, caminho: &Path) -> Resultado<()> {
        let recusa = |motivo: String| {
            Erro::new(
                Codigo::Registro,
                format!("O registro de instalação não é válido: {motivo}"),
            )
            .em(caminho)
        };
        if self.formato != FORMATO_REGISTRO || self.produto != PRODUTO {
            return Err(recusa("formato ou produto desconhecido".into()));
        }
        for a in &self.arquivos {
            validar_caminho_relativo(&a.caminho).map_err(recusa)?;
            if a.sha256.len() != 64 {
                return Err(recusa(format!("SHA-256 inválido em {}", a.caminho)));
            }
        }
        Ok(())
    }

    /// Confere os atalhos do registro: só ficam os que são exatamente os atalhos conhecidos do
    /// programa (Menu Iniciar ou área de trabalho). Os outros são tirados da lista, com aviso, e
    /// nunca são apagados. Chamada no começo de cada operação que lê o registro.
    pub fn conferir_atalhos(&mut self, ambiente: &Ambiente, avisos: &mut Vec<String>) {
        self.atalhos.retain(|atalho| {
            let conhecido = diario::atalho_conhecido(atalho, ambiente);
            if !conhecido {
                avisos.push(format!(
                    "Ignorei um atalho que não é do programa ({}); ele não foi mexido.",
                    atalho.display()
                ));
            }
            conhecido
        });
    }

    /// O conteúdo do arquivo, pronto para gravar.
    pub fn para_bytes(&self) -> Vec<u8> {
        serde_json::to_vec_pretty(self).expect("o registro de instalação sempre serializa")
    }

    /// O caminho de um arquivo instalado na pasta.
    pub fn no_disco(pasta: &Path, arquivo: &ArquivoInstalado) -> PathBuf {
        caminho_no_disco(pasta, &arquivo.caminho)
    }

    /// Soma dos tamanhos, em KB (o `EstimatedSize` do registro do Windows).
    pub fn tamanho_kb(&self) -> u32 {
        let total: u64 = self.arquivos.iter().map(|a| a.tamanho).sum();
        u32::try_from(total / 1024).unwrap_or(u32::MAX)
    }
}
