//! Conversão de arquivos de versões antigas do formato, em cadeia (N → N+1), sobre o JSON
//! das entradas, antes de o modelo ler.
//!
//! Para subir a versão do formato: aumentar [`modelo::VERSAO_FORMATO`], escrever a função
//! que converte o JSON da versão anterior para a nova, pôr em [`CONVERSOES`] e guardar o
//! exemplo da versão nova em `tests/dados/` (os exemplos antigos continuam lá, provando que
//! ainda abrem). Quem grava um arquivo de teste de uma versão nunca o regrava depois.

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

/// As conversões reais, uma por versão antiga:
///
/// - 1 → 2: objetos de construção do Modo Arquitetura ([`de_1_para_2`]);
/// - 2 → 3: o desenho 2D troca o texto opaco `conteudo` pelo `documento` do CAD 2D
///   ([`de_2_para_3`]);
/// - 3 → 4: vistas nomeadas e pranchas do CAD 2D (etapa 6A): duas tabelas novas, vazias
///   ([`de_3_para_4`]).
///
/// Um arquivo da versão 1 passa pelas três, em cadeia.
///
/// O diário de recuperação não é convertido: ele guarda registros da versão em que foi
/// escrito, e um diário de outra versão do formato é guardado ao lado, intacto, e nunca
/// aplicado (`SituacaoRecuperacao::DeOutraVersaoDoFormato`). Isso vale também para o diário da
/// versão 3: os registros de alteração dos dados gerais (`meta`) levam dentro a versão do
/// formato, então um registro da versão 3 não confere com o projeto já convertido para a 4.
pub const CONVERSOES: &[Conversao] = &[
    Conversao {
        de: 1,
        converter: de_1_para_2,
    },
    Conversao {
        de: 2,
        converter: de_2_para_3,
    },
    Conversao {
        de: 3,
        converter: de_3_para_4,
    },
];

/// Tabelas que a versão 2 acrescenta ao projeto (objetos de construção), vazias na conversão.
const TABELAS_NOVAS_V2: [&str; 4] = ["niveis", "comodos", "pisos", "forros"];

/// 1 → 2 (Modo Arquitetura, etapa 1), sobre o `projeto.json`:
///
/// - acrescenta as tabelas vazias `niveis`, `comodos`, `pisos` e `forros`;
/// - em cada parede e cada abertura acrescenta `"fase": "existente"`;
/// - em cada ambiente acrescenta `"nivel": null` (o nível de elevação zero implícito);
/// - passa `meta.versao_formato` do projeto para 2 (o do manifesto é atualizado pela cadeia).
///
/// Exige `meta.versao_formato == 1` no projeto (o manifesto, por conversão em cadeia, já disse
/// que é 1): se divergir ou faltar, manifesto e projeto discordam e a conversão falha.
///
/// Os desenhos não mudam (o conteúdo deles é texto opaco para o modelo). Falha, com um texto
/// que diz o que faltou, se o JSON não tiver a forma de um projeto da versão 1.
pub fn de_1_para_2(dados: &mut DadosJson) -> Result<(), String> {
    let projeto = dados
        .projeto
        .as_object_mut()
        .ok_or("projeto.json: o projeto não é um objeto JSON")?;
    // Confere tudo antes de mexer, para não deixar o JSON pela metade.
    if !projeto.get("meta").is_some_and(Value::is_object) {
        return Err("projeto.json: o campo \"meta\" não existe ou não é um objeto JSON".into());
    }
    // O manifesto diz que o arquivo é da versão 1; o projeto precisa concordar.
    match projeto["meta"]
        .get("versao_formato")
        .and_then(Value::as_u64)
    {
        Some(1) => {}
        Some(outra) => {
            return Err(format!(
                "manifesto e projeto discordam: o manifesto diz versão 1, mas projeto.json diz versão {outra} em meta.versao_formato"
            ));
        }
        None => {
            return Err(
                "manifesto e projeto discordam: o manifesto diz versão 1, mas projeto.json não tem meta.versao_formato (ou não é um número inteiro)"
                    .into(),
            );
        }
    }
    for tabela in TABELAS_NOVAS_V2 {
        if projeto.contains_key(tabela) {
            return Err(format!(
                "projeto.json: a tabela \"{tabela}\" já existe, mas não deveria na versão 1"
            ));
        }
    }
    for tabela in ["ambientes", "paredes", "aberturas"] {
        let objetos = projeto
            .get(tabela)
            .and_then(Value::as_object)
            .ok_or_else(|| {
                format!("projeto.json: a tabela \"{tabela}\" não existe ou não é um objeto JSON")
            })?;
        if let Some((id, _)) = objetos.iter().find(|(_, o)| !o.is_object()) {
            return Err(format!(
                "projeto.json: o objeto {id} da tabela \"{tabela}\" não é um objeto JSON"
            ));
        }
    }
    for (tabela, campo, valor) in [
        ("paredes", "fase", Value::from("existente")),
        ("aberturas", "fase", Value::from("existente")),
        ("ambientes", "nivel", Value::Null),
    ] {
        if let Some(objetos) = projeto.get_mut(tabela).and_then(Value::as_object_mut) {
            for objeto in objetos.values_mut().filter_map(Value::as_object_mut) {
                objeto.insert(campo.into(), valor.clone());
            }
        }
    }
    for tabela in TABELAS_NOVAS_V2 {
        projeto.insert(tabela.into(), Value::Object(Map::new()));
    }
    if let Some(meta) = projeto.get_mut("meta").and_then(Value::as_object_mut) {
        meta.insert("versao_formato".into(), Value::from(2));
    }
    Ok(())
}

/// 2 → 3 (CAD 2D, etapa 1): em cada desenho 2D, `conteudo` (texto opaco reservado nas
/// versões 1 e 2) vira `documento`.
///
/// - `conteudo` vazio: `documento` é um documento vazio (`{}`: todo campo do documento tem
///   valor padrão ao ler).
/// - `conteudo` com texto (o exemplo da versão 1 tem `{"reservado":true}`): `documento` é um
///   documento vazio com o texto antigo guardado em `legado_texto`, sem perder dado.
///
/// Também passa `meta.versao_formato` do projeto para 3 (o do manifesto é atualizado pela
/// cadeia). Exige `meta.versao_formato == 2` no projeto e `conteudo` (texto) em todo desenho:
/// se faltar ou divergir, a conversão falha sem mexer em nada.
pub fn de_2_para_3(dados: &mut DadosJson) -> Result<(), String> {
    // Confere tudo antes de mexer, para não deixar o JSON pela metade.
    let meta = dados
        .projeto
        .get("meta")
        .and_then(Value::as_object)
        .ok_or("projeto.json: o campo \"meta\" não existe ou não é um objeto JSON")?;
    match meta.get("versao_formato").and_then(Value::as_u64) {
        Some(2) => {}
        Some(outra) => {
            return Err(format!(
                "manifesto e projeto discordam: o manifesto diz versão 2, mas projeto.json diz versão {outra} em meta.versao_formato"
            ));
        }
        None => {
            return Err(
                "manifesto e projeto discordam: o manifesto diz versão 2, mas projeto.json não tem meta.versao_formato (ou não é um número inteiro)"
                    .into(),
            );
        }
    }
    for (id, desenho) in &dados.desenhos {
        let objeto = desenho
            .as_object()
            .ok_or_else(|| format!("o desenho {id} não é um objeto JSON"))?;
        match objeto.get("conteudo") {
            Some(Value::String(_)) => {}
            Some(_) => return Err(format!("o conteudo do desenho {id} não é texto")),
            None => return Err(format!("o desenho {id} não tem conteudo")),
        }
        if objeto.contains_key("documento") {
            return Err(format!(
                "o desenho {id} já tem documento, mas não deveria na versão 2"
            ));
        }
    }
    for desenho in dados.desenhos.values_mut() {
        let Some(objeto) = desenho.as_object_mut() else {
            continue;
        };
        let Some(Value::String(conteudo)) = objeto.remove("conteudo") else {
            continue;
        };
        let mut documento = Map::new();
        if !conteudo.is_empty() {
            documento.insert("legado_texto".into(), Value::String(conteudo));
        }
        objeto.insert("documento".into(), Value::Object(documento));
    }
    if let Some(meta) = dados.projeto.get_mut("meta").and_then(Value::as_object_mut) {
        meta.insert("versao_formato".into(), Value::from(3));
    }
    Ok(())
}

/// Tabelas que a versão 4 acrescenta ao projeto (vistas nomeadas e pranchas), vazias na
/// conversão.
const TABELAS_NOVAS_V4: [&str; 2] = ["vistas", "pranchas"];

/// 3 → 4 (CAD 2D, etapa 6A), sobre o `projeto.json`:
///
/// - acrescenta as tabelas vazias `vistas` e `pranchas`;
/// - passa `meta.versao_formato` do projeto para 4 (o do manifesto é atualizado pela cadeia).
///
/// Nada mais muda: os campos novos da versão 4 (`vista` e `travada` da janela, `endereco` e
/// `responsavel` dos dados gerais, os donos `vista` e `prancha` do desenho) são opcionais e
/// ausentes no JSON quando vazios, então os desenhos e o resto do projeto passam intactos. Exige
/// `meta.versao_formato == 3` e que as duas tabelas ainda não existam; se divergir, a conversão
/// falha sem mexer em nada.
pub fn de_3_para_4(dados: &mut DadosJson) -> Result<(), String> {
    // Confere tudo antes de mexer, para não deixar o JSON pela metade.
    let projeto = dados
        .projeto
        .as_object()
        .ok_or("projeto.json: o projeto não é um objeto JSON")?;
    let meta = projeto
        .get("meta")
        .and_then(Value::as_object)
        .ok_or("projeto.json: o campo \"meta\" não existe ou não é um objeto JSON")?;
    match meta.get("versao_formato").and_then(Value::as_u64) {
        Some(3) => {}
        Some(outra) => {
            return Err(format!(
                "manifesto e projeto discordam: o manifesto diz versão 3, mas projeto.json diz versão {outra} em meta.versao_formato"
            ));
        }
        None => {
            return Err(
                "manifesto e projeto discordam: o manifesto diz versão 3, mas projeto.json não tem meta.versao_formato (ou não é um número inteiro)"
                    .into(),
            );
        }
    }
    for tabela in TABELAS_NOVAS_V4 {
        if projeto.contains_key(tabela) {
            return Err(format!(
                "projeto.json: a tabela \"{tabela}\" já existe, mas não deveria na versão 3"
            ));
        }
    }
    let projeto = dados
        .projeto
        .as_object_mut()
        .ok_or("projeto.json: o projeto não é um objeto JSON")?;
    for tabela in TABELAS_NOVAS_V4 {
        projeto.insert(tabela.into(), Value::Object(Map::new()));
    }
    if let Some(meta) = projeto.get_mut("meta").and_then(Value::as_object_mut) {
        meta.insert("versao_formato".into(), Value::from(4));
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
