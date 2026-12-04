//! Conversão de arquivos de versões antigas do formato, em cadeia (N → N+1), sobre o JSON
//! das entradas, antes de o modelo ler.
//!
//! Para subir a versão do formato: aumentar [`modelo::VERSAO_FORMATO`], escrever a função
//! que converte o JSON da versão anterior para a nova, pôr em [`CONVERSOES`] e guardar o
//! exemplo da versão nova em `tests/dados/` (os exemplos antigos continuam lá, provando que
//! ainda abrem).

use serde_json::{Map, Value};

use crate::erro::ErroPacote;

/// O JSON das entradas do pacote, como as conversões o veem.
#[derive(Clone, Debug, PartialEq)]
pub struct DadosJson {
    /// `manifesto.json`. A cadeia atualiza `versao_formato` depois de cada conversão.
    pub manifesto: Value,
    /// `projeto.json` (sem os desenhos).
    pub projeto: Value,
    /// Os desenhos, pelo identificador em texto (o nome da entrada sem pasta e extensão).
    pub desenhos: Map<String, Value>,
}

/// Uma conversão da versão `de` para `de + 1`.
#[derive(Clone, Copy, Debug)]
pub struct Conversao {
    pub de: u32,
    /// Recebe o JSON na versão `de` e deixa na versão `de + 1`. O erro é um texto para
    /// diagnóstico.
    pub converter: fn(&mut DadosJson) -> Result<(), String>,
}

/// As conversões reais, uma por versão antiga. Hoje vazia: a versão 1 é a primeira.
pub const CONVERSOES: &[Conversao] = &[];

/// Aplica as conversões de `de` até `ate`, uma versão por vez. A ordem da lista não importa;
/// vale a primeira conversão de cada versão.
pub fn converter_em_cadeia(
    dados: &mut DadosJson,
    de: u32,
    ate: u32,
    conversoes: &[Conversao],
) -> Result<(), ErroPacote> {
    if de > ate {
        return Err(ErroPacote::VersaoMaisNova {
            arquivo: de,
            programa: ate,
        });
    }
    for versao in de..ate {
        let conversao = conversoes
            .iter()
            .find(|c| c.de == versao)
            .ok_or(ErroPacote::ConversaoAusente { de: versao })?;
        (conversao.converter)(dados)
            .map_err(|motivo| ErroPacote::ConversaoFalhou { de: versao, motivo })?;
        if let Some(m) = dados.manifesto.as_object_mut() {
            m.insert("versao_formato".into(), Value::from(versao + 1));
        }
    }
    Ok(())
}
