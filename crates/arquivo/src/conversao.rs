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

/// As conversões reais, uma por versão antiga.
///
/// - 1 → 2: o desenho 2D troca o texto opaco `conteudo` pelo `documento` do CAD 2D
///   ([`de_1_para_2`]).
pub const CONVERSOES: &[Conversao] = &[Conversao {
    de: 1,
    converter: de_1_para_2,
}];

/// 1 → 2: em cada desenho 2D, `conteudo` (texto opaco reservado) vira `documento`.
///
/// - `conteudo` vazio: `documento` é um documento vazio (`{}`: todo campo do documento tem
///   valor padrão ao ler).
/// - `conteudo` com texto (o exemplo da versão 1 tem `{"reservado":true}`): `documento` é um
///   documento vazio com o texto antigo guardado em `legado_v1`, sem perder dado.
///
/// Também põe a versão 2 em `meta.versao_formato` do projeto (o manifesto é atualizado pela
/// cadeia).
pub fn de_1_para_2(dados: &mut DadosJson) -> Result<(), String> {
    let meta = dados
        .projeto
        .get_mut("meta")
        .and_then(Value::as_object_mut)
        .ok_or("o projeto não tem meta")?;
    meta.insert("versao_formato".into(), Value::from(2));
    for (id, desenho) in &mut dados.desenhos {
        let objeto = desenho
            .as_object_mut()
            .ok_or_else(|| format!("o desenho {id} não é um objeto"))?;
        let conteudo = match objeto.remove("conteudo") {
            Some(Value::String(texto)) => texto,
            Some(_) => return Err(format!("o conteudo do desenho {id} não é texto")),
            None => return Err(format!("o desenho {id} não tem conteudo")),
        };
        let mut documento = Map::new();
        if !conteudo.is_empty() {
            documento.insert("legado_v1".into(), Value::String(conteudo));
        }
        objeto.insert("documento".into(), Value::Object(documento));
    }
    Ok(())
}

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
