//! O item da biblioteca da empresa (o `item.json` de uma pasta) e as regras de cada campo. As mesmas
//! regras valem para gravar (o que a pessoa digitou) e para ler (o que veio do disco).

use acervo::{Apoio, Subcategoria};
use serde::{Deserialize, Serialize};

use crate::erro::ErroBiblioteca;

/// Versão do formato do `item.json` de item **sem** crédito. Fica 1 para o programa que não conhece o crédito
/// continuar lendo e inserindo esses itens.
pub const FORMATO: u32 = 1;
/// Versão do formato do `item.json` de item **com** crédito (o campo `credito`). Só item com crédito grava esta
/// versão. Programa de teto 1 (anterior ao crédito) recusa o item com a mensagem de programa mais novo, em vez
/// de inseri-lo sem crédito e sem aviso. Item de versão maior que a lida é recusado.
pub const FORMATO_COM_CREDITO: u32 = 2;
/// Quantos caracteres o nome pode ter.
pub const NOME_MAXIMO_CARACTERES: usize = 120;
/// Quantos caracteres têm a fonte e a licença. É o mesmo teto do acervo (o manifesto e o crédito), para o
/// que entra pelo Guardar não ser recusado no fim quando o acervo aceitaria.
pub const TEXTO_MAXIMO_CARACTERES: usize = 300;
/// Maior medida aceita por eixo, em milímetros (100 m: passa disso, o número está errado).
pub const MEDIDA_MAXIMA_MM: f64 = 100_000.0;
/// Quanto a receita (o JSON do eletrodoméstico ou da louça) pode ocupar, em bytes.
pub const RECEITA_MAXIMA_BYTES: usize = 64 * 1024;
/// Quantos caracteres um id pode ter (o id gerado tem 32).
pub const ID_MAXIMO_CARACTERES: usize = 64;
/// Quanto o crédito do objeto pode ocupar no `item.json`, em bytes. Crédito acima disso não é gravado: o item
/// ficaria acima do limite de leitura e não abriria.
pub const CREDITO_MAXIMO_BYTES: usize = 8 * 1024;

/// A versão que um item grava: 2 quando tem crédito, 1 quando não tem (ver [`FORMATO_COM_CREDITO`]).
pub fn formato_para(credito: Option<&serde_json::Value>) -> u32 {
    if credito.is_some() {
        FORMATO_COM_CREDITO
    } else {
        FORMATO
    }
}

/// Medida do objeto em milímetros, já na caixa do modelo.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Medida {
    pub largura: f64,
    pub profundidade: f64,
    pub altura: f64,
}

/// Um item guardado: o que está em `item.json`. Campo desconhecido é ignorado na leitura (ver
/// [`crate::ler`]); quem regrava um item mantém os campos que não conhece.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ItemDaBiblioteca {
    /// Versão do formato com que o item foi gravado.
    pub formato: u32,
    /// Id próprio (ASCII). É também o nome da pasta do item.
    pub id: String,
    /// Nome que a pessoa deu, em português (pode ter acento, barra, o que for; nunca vira caminho).
    pub nome: String,
    pub subcategoria: Subcategoria,
    pub apoio: Apoio,
    pub medida_mm: Medida,
    /// sha256 (hexadecimal minúsculo) do `objeto.glb`, para conferir o arquivo ao ler.
    pub glb_sha256: String,
    /// Tamanho exato do `objeto.glb`, em bytes.
    pub glb_bytes: u64,
    /// De onde veio o modelo (texto livre, opcional).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fonte: Option<String>,
    /// Licença ou permissão de uso, em texto livre (opcional).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub licenca: Option<String>,
    /// A receita de eletrodoméstico ou louça, como JSON; ao inserir, volta editável.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub receita: Option<serde_json::Value>,
    /// Crédito do objeto do acervo (CC-BY 4.0), como o projeto o grava: título, autor, url, licença, o que foi
    /// alterado, fonte e aviso do licenciador. Opcional: item sem crédito não grava a chave, e item antigo não a tem.
    /// Fica como JSON; quem o usa lê com `modelo::credito_de_valor`, que aplica os filtros do projeto.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub credito: Option<serde_json::Value>,
}

/// O que a pessoa informa para guardar um objeto (antes de medir e conferir o arquivo).
#[derive(Debug, Clone, PartialEq)]
pub struct NovoItem {
    pub nome: String,
    pub subcategoria: Subcategoria,
    pub apoio: Apoio,
    pub medida_mm: Medida,
    pub fonte: Option<String>,
    pub licenca: Option<String>,
    pub receita: Option<serde_json::Value>,
    /// Crédito do objeto como JSON (ver [`ItemDaBiblioteca::credito`]). `None` quando o objeto não tem crédito.
    pub credito: Option<serde_json::Value>,
}

/// Um id só ASCII, de 1 a 64 caracteres: letras, dígitos, `-` e `_`, sem ponto no começo (ponto no começo
/// é pasta temporária da gravação). Id que sai desse padrão não vira caminho.
pub fn validar_id(id: &str) -> Result<(), ErroBiblioteca> {
    let valido = !id.is_empty()
        && id.len() <= ID_MAXIMO_CARACTERES
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    if valido {
        Ok(())
    } else {
        Err(ErroBiblioteca::Invalido(
            "O código do item tem caracteres que a biblioteca não aceita.".into(),
        ))
    }
}

/// O nome sem espaço nas pontas. Vazio, com caractere de controle ou longo demais é recusado.
pub fn validar_nome(nome: &str) -> Result<String, ErroBiblioteca> {
    let limpo = nome.trim();
    if limpo.is_empty() {
        return Err(ErroBiblioteca::Invalido(
            "Digite um nome para o item.".into(),
        ));
    }
    if limpo.chars().any(char::is_control) {
        return Err(ErroBiblioteca::Invalido(
            "O nome tem um caractere que não cabe em nome de item.".into(),
        ));
    }
    if limpo.chars().count() > NOME_MAXIMO_CARACTERES {
        return Err(ErroBiblioteca::Invalido(format!(
            "O nome passa de {NOME_MAXIMO_CARACTERES} caracteres."
        )));
    }
    Ok(limpo.to_owned())
}

/// Fonte ou licença: vazio vale como ausente; caractere de controle ou texto longo demais é recusado.
pub fn validar_texto_opcional(
    texto: Option<&str>,
    campo: &str,
) -> Result<Option<String>, ErroBiblioteca> {
    let Some(limpo) = texto.map(str::trim).filter(|t| !t.is_empty()) else {
        return Ok(None);
    };
    if limpo.chars().any(char::is_control) {
        return Err(ErroBiblioteca::Invalido(format!(
            "O campo {campo} tem um caractere que não cabe nele."
        )));
    }
    if limpo.chars().count() > TEXTO_MAXIMO_CARACTERES {
        return Err(ErroBiblioteca::Invalido(format!(
            "O campo {campo} passa de {TEXTO_MAXIMO_CARACTERES} caracteres."
        )));
    }
    Ok(Some(limpo.to_owned()))
}

/// Cada eixo tem de ser um número finito, de zero até [`MEDIDA_MAXIMA_MM`]. Zero vale em **um** eixo (quadro,
/// tapete, figura plana); dois ou três eixos zerados não são um objeto.
pub fn validar_medida(medida: Medida) -> Result<Medida, ErroBiblioteca> {
    let eixos = [
        ("largura", medida.largura),
        ("profundidade", medida.profundidade),
        ("altura", medida.altura),
    ];
    for (nome, valor) in eixos {
        let boa = valor.is_finite() && (0.0..=MEDIDA_MAXIMA_MM).contains(&valor);
        if !boa {
            return Err(ErroBiblioteca::Invalido(format!(
                "A {nome} do objeto não é uma medida válida (use milímetros, de zero a 100 m)."
            )));
        }
    }
    if eixos.iter().filter(|(_, valor)| *valor == 0.0).count() > 1 {
        return Err(ErroBiblioteca::Invalido(
            "Só um eixo pode ser zero (objeto plano). Os outros precisam ter medida.".into(),
        ));
    }
    Ok(medida)
}

/// A receita tem de ser um objeto JSON (`{...}`) e caber no limite.
pub fn validar_receita(receita: &serde_json::Value) -> Result<(), ErroBiblioteca> {
    if !receita.is_object() {
        return Err(ErroBiblioteca::Invalido(
            "A receita do objeto não é válida.".into(),
        ));
    }
    let tamanho = serde_json::to_vec(receita)
        .map(|v| v.len())
        .unwrap_or(usize::MAX);
    if tamanho > RECEITA_MAXIMA_BYTES {
        return Err(ErroBiblioteca::Invalido(
            "A receita do objeto é grande demais.".into(),
        ));
    }
    Ok(())
}

/// O crédito tem de ser um objeto JSON (`{...}`) e caber em [`CREDITO_MAXIMO_BYTES`].
pub fn validar_credito(credito: &serde_json::Value) -> Result<(), ErroBiblioteca> {
    if !credito.is_object() {
        return Err(ErroBiblioteca::Invalido(
            "O crédito do objeto não é válido.".into(),
        ));
    }
    let tamanho = serde_json::to_vec(credito)
        .map(|v| v.len())
        .unwrap_or(usize::MAX);
    if tamanho > CREDITO_MAXIMO_BYTES {
        return Err(ErroBiblioteca::Invalido(
            "O crédito do objeto é grande demais.".into(),
        ));
    }
    Ok(())
}
