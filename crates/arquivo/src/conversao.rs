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
///   ([`de_3_para_4`]);
/// - 4 → 5: a conversão do sem fundo, do pistão e da folga de encaixe: tudo é aditivo, só sobe a
///   versão ([`de_4_para_5`]);
/// - 5 → 6: a receita do móvel passa a ter uma lista de trechos, e a caixa, o interior e as
///   frentes vão para o primeiro ([`de_5_para_6`]);
/// - 6 → 7: o gaveteiro ganha as medidas de construção próprias (`construcao`): aditivo, só sobe a
///   versão ([`de_6_para_7`]);
/// - 7 → 8: a porta de correr com trilho (a frente `correr`, a regra `trilho`, o padrão de
///   correr, o papel `porta_correr`): aditivo, só sobe a versão ([`de_7_para_8`]);
/// - 8 → 9: os cantos entre trechos (L e U) e a folga de canto: aditivo, com o canto padrão
///   nas receitas de vários trechos ([`de_8_para_9`]);
/// - 9 → 10: a régua de canto do padrão (`regua_de_canto`) e o papel `regua`: aditivo, só sobe a
///   versão ([`de_9_para_10`]);
/// - 10 → 11: o reforço de canto do padrão (`reforco_de_canto`) e o papel `reforco_de_canto`, e o
///   tipo de canto `aberto`: aditivo, só sobe a versão ([`de_10_para_11`]);
/// - 11 → 12: a porta de canto (`porta_de_canto`), a dobradiça de ligação (`ligacao` na frente), a
///   ferragem de canto no vão (`ferragem_de_canto`) e as regras e tipos de ferragem novos:
///   aditivo, só sobe a versão ([`de_11_para_12`]);
/// - 12 → 13: o cabideiro no vão (`Item::Cabideiro`), as regras de tubo e de suporte e os itens
///   padrão `tubo_cabideiro` e `suporte_cabideiro`: aditivo, só sobe a versão
///   ([`de_12_para_13`]);
/// - 13 → 14: o tamponamento por trecho (`Trecho::acabamentos`): aditivo, só sobe a versão
///   ([`de_13_para_14`]);
/// - 14 → 15: o canto diagonal (`TipoDeCanto::Diagonal`) e a fita do recorte (`fita` em
///   `Usinagem::Recorte`): aditivo, só sobe a versão ([`de_14_para_15`]);
/// - 15 → 16: o arremate contra parede e teto (`Acabamentos::arremate`): aditivo, só sobe a
///   versão ([`de_15_para_16`]).
/// - 22 → 23: o modelo livre (etapa 1B): a tabela `modelos_livres` é nova e ausente nos arquivos
///   antigos; só sobe a versão ([`de_22_para_23`]).
/// - 23 → 24: o crédito do objeto do acervo (`ObjetoMalha::credito`, CC-BY 4.0): campo opcional,
///   ausente nos arquivos antigos; só sobe a versão ([`de_23_para_24`]).
/// - 24 → 25: as medidas travadas do cômodo (`Comodo::medidas_travadas`): campo opcional, ausente
///   nos arquivos antigos; só sobe a versão ([`de_24_para_25`]).
/// - 25 → 26: a vista de detalhamento de marcenaria (`TipoDaVista::DetalheDeMarcenaria`) e a
///   referência de cota a chapa (`ReferenciaObjeto::Chapa`): nenhum arquivo antigo as tem; só sobe a
///   versão ([`de_25_para_26`]).
/// - 26 → 27: a impressão digital do arquivo recebido (`ObjetoMalha::arquivo_original`): campo opcional,
///   ausente nos arquivos antigos; só sobe a versão ([`de_26_para_27`]).
/// - 27 → 28: a pintura do modelo livre (a face cita o material `mat-projeto:<id>`): nenhum arquivo da
///   versão 27 a tem; só sobe a versão ([`de_27_para_28`]).
/// - 28 → 29: o caminho da tubulação do ponto (`Ponto::cano`) e os tipos `RegistroDeAgua` e
///   `RegistroDeGas`: nenhum arquivo da versão 28 os tem; só sobe a versão ([`de_28_para_29`]).
/// - 29 → 30: o quadro de distribuição (`TipoDePonto::Quadro`), a potência e as letras de comando do
///   ponto (`Ponto::potencia_w` e `Ponto::comandos`), os eletrodutos (tabela `eletrodutos`), os quatro conteúdos de planta (`luz`, `forca`, `dados_e_tv` e `hidraulica`) e a opção
///   `Meta::dados_e_tv_em_folha_propria`: nenhum arquivo da versão 29 os tem; só sobe a versão
///   ([`de_29_para_30`]).
/// - 30 → 31: a ponte com o arquiteto (as tabelas `remessas`, `itens_da_ponte`,
///   `justificativas_da_ponte` e `aprovacoes_da_ponte`): nenhum arquivo da versão 30 as tem; só sobe a
///   versão ([`de_30_para_31`]).
///
/// Um arquivo da versão 1 passa por todas, em cadeia.
///
/// O diário de recuperação tem a sua própria lista, [`CONVERSOES_DE_DIARIO`]: um diário escrito
/// por uma versão anterior do programa (a queda costuma ser o motivo da atualização) é
/// convertido na memória e oferecido como qualquer outro, guardando o original ao lado. A
/// conversão é em cadeia, até a versão atual (um diário v3 passa pela 3 → 4, pela 4 → 5, pela 5 → 6, pela 6 → 7 , pela 7 → 8, pela 8 → 9 e pela 9 → 10). Só há
/// conversão de diário a partir da versão 3; diários mais antigos continuam sendo guardados de
/// lado, intactos, sem aplicar (`SituacaoRecuperacao::DeOutraVersaoDoFormato`).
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
    Conversao {
        de: 4,
        converter: de_4_para_5,
    },
    Conversao {
        de: 5,
        converter: de_5_para_6,
    },
    Conversao {
        de: 6,
        converter: de_6_para_7,
    },
    Conversao {
        de: 7,
        converter: de_7_para_8,
    },
    Conversao {
        de: 8,
        converter: de_8_para_9,
    },
    Conversao {
        de: 9,
        converter: de_9_para_10,
    },
    Conversao {
        de: 10,
        converter: de_10_para_11,
    },
    Conversao {
        de: 11,
        converter: de_11_para_12,
    },
    Conversao {
        de: 12,
        converter: de_12_para_13,
    },
    Conversao {
        de: 13,
        converter: de_13_para_14,
    },
    Conversao {
        de: 14,
        converter: de_14_para_15,
    },
    Conversao {
        de: 15,
        converter: de_15_para_16,
    },
    Conversao {
        de: 16,
        converter: de_16_para_17,
    },
    Conversao {
        de: 17,
        converter: de_17_para_18,
    },
    Conversao {
        de: 18,
        converter: de_18_para_19,
    },
    Conversao {
        de: 19,
        converter: de_19_para_20,
    },
    Conversao {
        de: 20,
        converter: de_20_para_21,
    },
    Conversao {
        de: 21,
        converter: de_21_para_22,
    },
    Conversao {
        de: 22,
        converter: de_22_para_23,
    },
    Conversao {
        de: 23,
        converter: de_23_para_24,
    },
    Conversao {
        de: 24,
        converter: de_24_para_25,
    },
    Conversao {
        de: 25,
        converter: de_25_para_26,
    },
    Conversao {
        de: 26,
        converter: de_26_para_27,
    },
    Conversao {
        de: 27,
        converter: de_27_para_28,
    },
    Conversao {
        de: 28,
        converter: de_28_para_29,
    },
    Conversao {
        de: 29,
        converter: de_29_para_30,
    },
    Conversao {
        de: 30,
        converter: de_30_para_31,
    },
];

/// Uma conversão do diário de recuperação da versão `de` para `de + 1`. O diário guarda registros
/// de alteração (`Registro`) e, para projeto ainda sem arquivo, o projeto de partida; as duas
/// funções levam cada um para a versão seguinte, sobre o JSON.
#[derive(Clone, Copy, Debug)]
pub struct ConversaoDeDiario {
    pub de: u32,
    /// Converte o JSON de um registro (`{"nome": ..., "alteracoes": [...]}`).
    pub registro: fn(&mut Value) -> Result<(), String>,
    /// Converte o JSON do projeto de partida do cabeçalho (um projeto inteiro).
    pub base: fn(&mut Value) -> Result<(), String>,
}

/// As conversões de diário, em cadeia como [`CONVERSOES`]:
///
/// - 3 → 4: só as alterações dos dados gerais (`meta`) mudam de forma, porque levam dentro a
///   versão do formato ([`de_3_para_4_registro`]); o projeto de partida ganha as tabelas novas
///   ([`de_3_para_4_base`]);
/// - 4 → 5: igual, só a versão dentro do `meta` muda ([`de_4_para_5_registro`]); o projeto de
///   partida passa pela [`de_4_para_5`] ([`de_4_para_5_base`]);
/// - 5 → 6: as receitas dos móveis (e a versão do `meta`) dentro das alterações
///   ([`de_5_para_6_registro`]), e as do projeto de partida ([`de_5_para_6_base`]);
/// - 6 → 7: igual à 4 → 5, só a versão dentro do `meta` muda ([`de_6_para_7_registro`]); o
///   projeto de partida passa pela [`de_6_para_7`] ([`de_6_para_7_base`]);
/// - 7 → 8: igual, só a versão dentro do `meta` muda ([`de_7_para_8_registro`]); o projeto de
///   partida passa pela [`de_7_para_8`] ([`de_7_para_8_base`]);
/// - 8 → 9: acrescenta o canto padrão às receitas de mais de um trecho, dentro das alterações
///   ([`de_8_para_9_registro`]) e no projeto de partida ([`de_8_para_9_base`]);
/// - 9 → 10: igual à 7 → 8, só a versão dentro do `meta` muda ([`de_9_para_10_registro`]); o
///   projeto de partida passa pela [`de_9_para_10`] ([`de_9_para_10_base`]);
/// - 10 → 11: igual, só a versão dentro do `meta` muda ([`de_10_para_11_registro`]); o projeto de
///   partida passa pela [`de_10_para_11`] ([`de_10_para_11_base`]);
/// - 11 → 12: igual, só a versão dentro do `meta` muda ([`de_11_para_12_registro`]); o projeto de
///   partida passa pela [`de_11_para_12`] ([`de_11_para_12_base`]);
/// - 12 → 13: igual, só a versão dentro do `meta` muda ([`de_12_para_13_registro`]); o projeto de
///   partida passa pela [`de_12_para_13`] ([`de_12_para_13_base`]);
/// - 13 → 14: igual, só a versão dentro do `meta` muda ([`de_13_para_14_registro`]); o projeto de
///   partida passa pela [`de_13_para_14`] ([`de_13_para_14_base`]);
/// - 14 → 15: igual, só a versão dentro do `meta` muda ([`de_14_para_15_registro`]); o projeto de
///   partida passa pela [`de_14_para_15`] ([`de_14_para_15_base`]);
/// - 15 → 16: igual, só a versão dentro do `meta` muda ([`de_15_para_16_registro`]); o projeto de
///   partida passa pela [`de_15_para_16`] ([`de_15_para_16_base`]).
///
/// Não há de 1 ou 2 para a frente: os registros dessas versões carregam desenhos no formato
/// antigo (`conteudo` em vez de `documento`) e objetos sem os campos novos da versão 2, e o
/// diário delas continua indo para o lado, intacto, sem aplicar.
pub const CONVERSOES_DE_DIARIO: &[ConversaoDeDiario] = &[
    ConversaoDeDiario {
        de: 3,
        registro: de_3_para_4_registro,
        base: de_3_para_4_base,
    },
    ConversaoDeDiario {
        de: 4,
        registro: de_4_para_5_registro,
        base: de_4_para_5_base,
    },
    ConversaoDeDiario {
        de: 5,
        registro: de_5_para_6_registro,
        base: de_5_para_6_base,
    },
    ConversaoDeDiario {
        de: 6,
        registro: de_6_para_7_registro,
        base: de_6_para_7_base,
    },
    ConversaoDeDiario {
        de: 7,
        registro: de_7_para_8_registro,
        base: de_7_para_8_base,
    },
    ConversaoDeDiario {
        de: 8,
        registro: de_8_para_9_registro,
        base: de_8_para_9_base,
    },
    ConversaoDeDiario {
        de: 9,
        registro: de_9_para_10_registro,
        base: de_9_para_10_base,
    },
    ConversaoDeDiario {
        de: 10,
        registro: de_10_para_11_registro,
        base: de_10_para_11_base,
    },
    ConversaoDeDiario {
        de: 11,
        registro: de_11_para_12_registro,
        base: de_11_para_12_base,
    },
    ConversaoDeDiario {
        de: 12,
        registro: de_12_para_13_registro,
        base: de_12_para_13_base,
    },
    ConversaoDeDiario {
        de: 13,
        registro: de_13_para_14_registro,
        base: de_13_para_14_base,
    },
    ConversaoDeDiario {
        de: 14,
        registro: de_14_para_15_registro,
        base: de_14_para_15_base,
    },
    ConversaoDeDiario {
        de: 15,
        registro: de_15_para_16_registro,
        base: de_15_para_16_base,
    },
    ConversaoDeDiario {
        de: 16,
        registro: de_16_para_17_registro,
        base: de_16_para_17_base,
    },
    ConversaoDeDiario {
        de: 17,
        registro: de_17_para_18_registro,
        base: de_17_para_18_base,
    },
    ConversaoDeDiario {
        de: 18,
        registro: de_18_para_19_registro,
        base: de_18_para_19_base,
    },
    ConversaoDeDiario {
        de: 19,
        registro: de_19_para_20_registro,
        base: de_19_para_20_base,
    },
    ConversaoDeDiario {
        de: 20,
        registro: de_20_para_21_registro,
        base: de_20_para_21_base,
    },
    ConversaoDeDiario {
        de: 21,
        registro: de_21_para_22_registro,
        base: de_21_para_22_base,
    },
    ConversaoDeDiario {
        de: 22,
        registro: de_22_para_23_registro,
        base: de_22_para_23_base,
    },
    ConversaoDeDiario {
        de: 23,
        registro: de_23_para_24_registro,
        base: de_23_para_24_base,
    },
    ConversaoDeDiario {
        de: 24,
        registro: de_24_para_25_registro,
        base: de_24_para_25_base,
    },
    ConversaoDeDiario {
        de: 25,
        registro: de_25_para_26_registro,
        base: de_25_para_26_base,
    },
    ConversaoDeDiario {
        de: 26,
        registro: de_26_para_27_registro,
        base: de_26_para_27_base,
    },
    ConversaoDeDiario {
        de: 27,
        registro: de_27_para_28_registro,
        base: de_27_para_28_base,
    },
    ConversaoDeDiario {
        de: 28,
        registro: de_28_para_29_registro,
        base: de_28_para_29_base,
    },
    ConversaoDeDiario {
        de: 29,
        registro: de_29_para_30_registro,
        base: de_29_para_30_base,
    },
    ConversaoDeDiario {
        de: 30,
        registro: de_30_para_31_registro,
        base: de_30_para_31_base,
    },
];

/// As conversões de diário de `de` até `ate`, na ordem. `None` se `de >= ate` ou se falta
/// alguma no meio do caminho.
pub fn cadeia_de_diario(de: u32, ate: u32) -> Option<Vec<ConversaoDeDiario>> {
    if de >= ate {
        return None;
    }
    (de..ate)
        .map(|v| CONVERSOES_DE_DIARIO.iter().find(|c| c.de == v).copied())
        .collect()
}

/// 3 → 4 sobre um registro do diário: as alterações da tabela `meta` levam o `versao_formato`
/// dentro (em `antes` e em `depois`), e ele passa de 3 para 4. As demais alterações não mudam
/// (os campos novos da versão 4 são opcionais e ausentes quando vazios). Falha sem mexer em
/// nada se o registro não tem a forma esperada ou se um `meta` não está na versão 3.
pub fn de_3_para_4_registro(registro: &mut Value) -> Result<(), String> {
    subir_versao_do_meta_no_registro(registro, 3)
}

/// 4 → 5 sobre um registro do diário: como a [`de_3_para_4_registro`], o `versao_formato` das
/// alterações de `meta` passa de 4 para 5. Os campos novos da versão 5 (`fundo` sem fundo, o
/// `pistao` da frente, a `folga_de_encaixe` do padrão) são aditivos e opcionais: as demais
/// alterações não mudam. Falha sem mexer em nada se um `meta` não está na versão 4.
pub fn de_4_para_5_registro(registro: &mut Value) -> Result<(), String> {
    subir_versao_do_meta_no_registro(registro, 4)
}

/// O que as conversões de registro de diário têm em comum: confere que toda alteração de `meta`
/// está na versão `de` (em `antes` e em `depois`) e passa todas para `de + 1`, sem mexer em nada
/// se alguma não confere ou se o registro não tem a forma esperada.
fn subir_versao_do_meta_no_registro(registro: &mut Value, de: u64) -> Result<(), String> {
    let alteracoes = registro
        .get("alteracoes")
        .and_then(Value::as_array)
        .ok_or("o registro não tem a lista \"alteracoes\"")?;
    for a in alteracoes {
        if a.get("tabela").and_then(Value::as_str) != Some("meta") {
            continue;
        }
        for lado in ["antes", "depois"] {
            match a
                .get(lado)
                .and_then(|m| m.get("versao_formato"))
                .and_then(Value::as_u64)
            {
                Some(v) if v == de => {}
                outro => {
                    return Err(format!(
                        "alteração de meta com versao_formato {outro:?} em \"{lado}\" (esperava {de})"
                    ));
                }
            }
        }
    }
    if let Some(alteracoes) = registro.get_mut("alteracoes").and_then(Value::as_array_mut) {
        for a in alteracoes {
            if a.get("tabela").and_then(Value::as_str) != Some("meta") {
                continue;
            }
            for lado in ["antes", "depois"] {
                a[lado]["versao_formato"] = Value::from(de + 1);
            }
        }
    }
    Ok(())
}

/// 3 → 4 sobre o projeto de partida do cabeçalho do diário: a mesma conversão do `projeto.json`
/// ([`de_3_para_4`]). O projeto do cabeçalho leva os desenhos dentro, que a 3 → 4 não muda.
pub fn de_3_para_4_base(projeto: &mut Value) -> Result<(), String> {
    let mut dados = DadosJson {
        manifesto: Value::Null,
        projeto: std::mem::take(projeto),
        desenhos: Map::new(),
    };
    let resultado = de_3_para_4(&mut dados);
    *projeto = dados.projeto;
    resultado
}

/// 4 → 5 sobre o projeto de partida do cabeçalho do diário: a mesma conversão do `projeto.json`
/// ([`de_4_para_5`]).
pub fn de_4_para_5_base(projeto: &mut Value) -> Result<(), String> {
    let mut dados = DadosJson {
        manifesto: Value::Null,
        projeto: std::mem::take(projeto),
        desenhos: Map::new(),
    };
    let resultado = de_4_para_5(&mut dados);
    *projeto = dados.projeto;
    resultado
}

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

/// 4 → 5: a conversão do sem fundo, do pistão e da folga de encaixe (decisões F4, do pistão da
/// frente basculante, e F9).
///
/// Tudo o que a versão 5 acrescenta é **aditivo**: a variante `Fundo::SemFundo` (JSON
/// `{"tipo": "sem_fundo"}`), o campo `pistao` da frente basculante (ausente quando vazio), o
/// `TipoFerragem::Pistao` e a `RegraFuracao::Pistao` do catálogo, e a `folga_de_encaixe` do
/// padrão construtivo (com valor padrão ao ler). Todo JSON da versão 4 continua válido e igual
/// na 5, então a conversão só passa `meta.versao_formato` do projeto para 5 (o do manifesto é
/// atualizado pela cadeia). A versão sobe mesmo assim para que um programa antigo, que não
/// conhece esses campos, recuse o arquivo novo com o aviso claro de versão mais nova em vez de
/// falhar no meio da leitura ou de descartar o pistão calado.
///
/// Exige `meta.versao_formato == 4` no projeto: se faltar ou divergir do manifesto, falha sem
/// mexer em nada. Os desenhos não mudam.
pub fn de_4_para_5(dados: &mut DadosJson) -> Result<(), String> {
    let meta = dados
        .projeto
        .get_mut("meta")
        .and_then(Value::as_object_mut)
        .ok_or("projeto.json: o campo \"meta\" não existe ou não é um objeto JSON")?;
    match meta.get("versao_formato").and_then(Value::as_u64) {
        Some(4) => {}
        Some(outra) => {
            return Err(format!(
                "manifesto e projeto discordam: o manifesto diz versão 4, mas projeto.json diz versão {outra} em meta.versao_formato"
            ));
        }
        None => {
            return Err(
                "manifesto e projeto discordam: o manifesto diz versão 4, mas projeto.json não tem meta.versao_formato (ou não é um número inteiro)"
                    .into(),
            );
        }
    }
    meta.insert("versao_formato".into(), Value::from(5));
    Ok(())
}

/// Move `caixa`, `interior` e `frentes` de uma receita da versão 5 para `trechos`, com um
/// trecho só. Confere a forma antes de mexer (ver [`conferir_receita_v5`]).
fn receita_de_5_para_6(receita: &mut Value) -> Result<(), String> {
    conferir_receita_v5(receita)?;
    let Some(objeto) = receita.as_object_mut() else {
        return Ok(());
    };
    let mut trecho = Map::new();
    for campo in ["caixa", "interior", "frentes"] {
        if let Some(valor) = objeto.remove(campo) {
            trecho.insert(campo.into(), valor);
        }
    }
    // A ordem das chaves no JSON não importa a quem lê; o modelo regrava na ordem dele.
    objeto.insert("trechos".into(), Value::Array(vec![Value::Object(trecho)]));
    Ok(())
}

/// Confere que a receita tem a forma da versão 5: objeto com `caixa` e `interior` (objetos),
/// `frentes` (lista) e sem `trechos`.
fn conferir_receita_v5(receita: &Value) -> Result<(), String> {
    let objeto = receita
        .as_object()
        .ok_or("a receita não é um objeto JSON")?;
    if objeto.contains_key("trechos") {
        return Err("a receita já tem \"trechos\", mas não deveria na versão 5".into());
    }
    for campo in ["caixa", "interior"] {
        if !objeto.get(campo).is_some_and(Value::is_object) {
            return Err(format!(
                "a receita não tem \"{campo}\" ou ele não é um objeto JSON"
            ));
        }
    }
    if !objeto.get("frentes").is_some_and(Value::is_array) {
        return Err("a receita não tem \"frentes\" ou não é uma lista".into());
    }
    Ok(())
}

/// Receita de um móvel (JSON de `moveis[id]` ou de um lado de alteração), se tem uma não nula.
fn receita_do_movel(movel: &mut Value) -> Option<&mut Value> {
    movel.get_mut("receita").filter(|r| !r.is_null())
}

/// 5 → 6 (receita com trechos), sobre o `projeto.json`:
///
/// - em todo móvel com `receita` não nula, `caixa`, `interior` e `frentes` vão para
///   `trechos: [{caixa, interior, frentes}]`;
/// - passa `meta.versao_formato` do projeto para 6 (o do manifesto é atualizado pela cadeia).
///
/// As chaves das chapas e das ferragens não mudam: o trecho 0 (o "A") não aparece no JSON da
/// chave. Exige `meta.versao_formato == 5` e a tabela `moveis`; se uma receita não tem a forma
/// esperada, a conversão falha, com texto que diz qual móvel, sem mexer em nada.
pub fn de_5_para_6(dados: &mut DadosJson) -> Result<(), String> {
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
        Some(5) => {}
        Some(outra) => {
            return Err(format!(
                "manifesto e projeto discordam: o manifesto diz versão 5, mas projeto.json diz versão {outra} em meta.versao_formato"
            ));
        }
        None => {
            return Err(
                "manifesto e projeto discordam: o manifesto diz versão 5, mas projeto.json não tem meta.versao_formato (ou não é um número inteiro)"
                    .into(),
            );
        }
    }
    let moveis = projeto
        .get("moveis")
        .and_then(Value::as_object)
        .ok_or("projeto.json: a tabela \"moveis\" não existe ou não é um objeto JSON")?;
    for (id, movel) in moveis {
        if !movel.is_object() {
            return Err(format!("projeto.json: o móvel {id} não é um objeto JSON"));
        }
        if let Some(receita) = movel.get("receita").filter(|r| !r.is_null()) {
            conferir_receita_v5(receita)
                .map_err(|motivo| format!("projeto.json: móvel {id}: {motivo}"))?;
        }
    }
    let projeto = dados
        .projeto
        .as_object_mut()
        .ok_or("projeto.json: o projeto não é um objeto JSON")?;
    if let Some(moveis) = projeto.get_mut("moveis").and_then(Value::as_object_mut) {
        for movel in moveis.values_mut() {
            if let Some(receita) = receita_do_movel(movel) {
                receita_de_5_para_6(receita)?;
            }
        }
    }
    if let Some(meta) = projeto.get_mut("meta").and_then(Value::as_object_mut) {
        meta.insert("versao_formato".into(), Value::from(6));
    }
    Ok(())
}

/// 5 → 6 sobre um registro do diário: nas alterações da tabela `meta`, `versao_formato` passa de
/// 5 para 6 (em `antes` e em `depois`); nas da tabela `moveis`, a receita de cada lado (`antes` e
/// `depois`, quando o lado existe e a receita não é nula) ganha `trechos`, como em [`de_5_para_6`].
/// As demais alterações não mudam. Falha sem mexer em nada se o registro não tem a forma
/// esperada, se um `meta` não está na versão 5 ou se uma receita não tem a forma da versão 5.
pub fn de_5_para_6_registro(registro: &mut Value) -> Result<(), String> {
    let alteracoes = registro
        .get("alteracoes")
        .and_then(Value::as_array)
        .ok_or("o registro não tem a lista \"alteracoes\"")?;
    for a in alteracoes {
        match a.get("tabela").and_then(Value::as_str) {
            Some("meta") => {
                for lado in ["antes", "depois"] {
                    match a
                        .get(lado)
                        .and_then(|m| m.get("versao_formato"))
                        .and_then(Value::as_u64)
                    {
                        Some(5) => {}
                        outro => {
                            return Err(format!(
                                "alteração de meta com versao_formato {outro:?} em \"{lado}\" (esperava 5)"
                            ));
                        }
                    }
                }
            }
            Some("moveis") => {
                for lado in ["antes", "depois"] {
                    if let Some(receita) = a
                        .get(lado)
                        .and_then(|m| m.get("receita"))
                        .filter(|r| !r.is_null())
                    {
                        conferir_receita_v5(receita).map_err(|motivo| {
                            format!("alteração de móvel, \"{lado}\": {motivo}")
                        })?;
                    }
                }
            }
            _ => {}
        }
    }
    if let Some(alteracoes) = registro.get_mut("alteracoes").and_then(Value::as_array_mut) {
        for a in alteracoes {
            match a.get("tabela").and_then(Value::as_str) {
                Some("meta") => {
                    for lado in ["antes", "depois"] {
                        a[lado]["versao_formato"] = Value::from(6);
                    }
                }
                Some("moveis") => {
                    for lado in ["antes", "depois"] {
                        if let Some(receita) = a.get_mut(lado).and_then(receita_do_movel) {
                            receita_de_5_para_6(receita)?;
                        }
                    }
                }
                _ => {}
            }
        }
    }
    Ok(())
}

/// 5 → 6 sobre o projeto de partida do cabeçalho do diário: a mesma conversão do `projeto.json`
/// ([`de_5_para_6`]).
pub fn de_5_para_6_base(projeto: &mut Value) -> Result<(), String> {
    let mut dados = DadosJson {
        manifesto: Value::Null,
        projeto: std::mem::take(projeto),
        desenhos: Map::new(),
    };
    let resultado = de_5_para_6(&mut dados);
    *projeto = dados.projeto;
    resultado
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

/// 6 → 7: as medidas de construção do gaveteiro (`construcao`: materiais da caixa e do fundo da
/// gaveta, recuos, folgas, altura mínima e recuo frontal).
///
/// Tudo o que a versão 7 acrescenta é **aditivo**: o campo `construcao` do item `gaveteiro`
/// (ausente quando vazio, e então o gaveteiro grava igual ao da versão 6). Todo JSON da versão 6
/// continua válido e igual na 7, então a conversão só passa `meta.versao_formato` do projeto para
/// 7 (o do manifesto é atualizado pela cadeia). A versão sobe mesmo assim para que um programa
/// antigo, que ignora campo desconhecido e perderia as sobrescritas ao regravar, recuse o
/// arquivo novo com o aviso claro de versão mais nova.
///
/// Exige `meta.versao_formato == 6` no projeto: se faltar ou divergir do manifesto, falha sem
/// mexer em nada. Os desenhos não mudam.
pub fn de_6_para_7(dados: &mut DadosJson) -> Result<(), String> {
    let meta = dados
        .projeto
        .get_mut("meta")
        .and_then(Value::as_object_mut)
        .ok_or("projeto.json: o campo \"meta\" não existe ou não é um objeto JSON")?;
    match meta.get("versao_formato").and_then(Value::as_u64) {
        Some(6) => {}
        Some(outra) => {
            return Err(format!(
                "manifesto e projeto discordam: o manifesto diz versão 6, mas projeto.json diz versão {outra} em meta.versao_formato"
            ));
        }
        None => {
            return Err(
                "manifesto e projeto discordam: o manifesto diz versão 6, mas projeto.json não tem meta.versao_formato (ou não é um número inteiro)"
                    .into(),
            );
        }
    }
    meta.insert("versao_formato".into(), Value::from(7));
    Ok(())
}

/// 6 → 7 sobre um registro do diário: como a [`de_4_para_5_registro`], o `versao_formato` das
/// alterações de `meta` passa de 6 para 7. O campo novo da versão 7 (`construcao` do gaveteiro) é
/// aditivo e opcional: as demais alterações não mudam. Falha sem mexer em nada se um `meta` não
/// está na versão 6.
pub fn de_6_para_7_registro(registro: &mut Value) -> Result<(), String> {
    subir_versao_do_meta_no_registro(registro, 6)
}

/// 6 → 7 sobre o projeto de partida do cabeçalho do diário: a mesma conversão do `projeto.json`
/// ([`de_6_para_7`]).
pub fn de_6_para_7_base(projeto: &mut Value) -> Result<(), String> {
    let mut dados = DadosJson {
        manifesto: Value::Null,
        projeto: std::mem::take(projeto),
        desenhos: Map::new(),
    };
    let resultado = de_6_para_7(&mut dados);
    *projeto = dados.projeto;
    resultado
}

/// 7 → 8: a porta de correr com trilho (a frente `correr` com as folhas, o trilho e as
/// roldanas; a regra de furação `trilho` e a `sem_usinagem`; o padrão de correr; o papel
/// `porta_correr` e os tipos de ferragem `trilho` e `roldana`).
///
/// Tudo o que a versão 8 acrescenta é **aditivo**: o campo `correr` da frente e o `correr` do
/// padrão construtivo só aparecem quando há porta de correr (ou o padrão foi mudado), e os
/// valores novos dos enums só aparecem em móvel que os usa. Todo JSON da versão 7 continua
/// válido e igual na 8, então a conversão só passa `meta.versao_formato` do projeto para 8 (o do
/// manifesto é atualizado pela cadeia). A versão sobe mesmo assim para que um programa antigo,
/// que não conhece a frente de correr e a recusaria no meio do arquivo, ou que ignoraria campo
/// desconhecido e perderia as folhas ao regravar, recuse o arquivo novo com o aviso claro de
/// versão mais nova.
///
/// Exige `meta.versao_formato == 7` no projeto: se faltar ou divergir do manifesto, falha sem
/// mexer em nada. Os desenhos não mudam.
pub fn de_7_para_8(dados: &mut DadosJson) -> Result<(), String> {
    let meta = dados
        .projeto
        .get_mut("meta")
        .and_then(Value::as_object_mut)
        .ok_or("projeto.json: o campo \"meta\" não existe ou não é um objeto JSON")?;
    match meta.get("versao_formato").and_then(Value::as_u64) {
        Some(7) => {}
        Some(outra) => {
            return Err(format!(
                "manifesto e projeto discordam: o manifesto diz versão 7, mas projeto.json diz versão {outra} em meta.versao_formato"
            ));
        }
        None => {
            return Err(
                "manifesto e projeto discordam: o manifesto diz versão 7, mas projeto.json não tem meta.versao_formato (ou não é um número inteiro)"
                    .into(),
            );
        }
    }
    meta.insert("versao_formato".into(), Value::from(8));
    Ok(())
}

/// 7 → 8 sobre um registro do diário: como a [`de_4_para_5_registro`], o `versao_formato` das
/// alterações de `meta` passa de 7 para 8. Os campos novos da versão 8 são aditivos e
/// opcionais: as demais alterações não mudam. Falha sem mexer em nada se um `meta` não está na
/// versão 7.
pub fn de_7_para_8_registro(registro: &mut Value) -> Result<(), String> {
    subir_versao_do_meta_no_registro(registro, 7)
}

/// 7 → 8 sobre o projeto de partida do cabeçalho do diário: a mesma conversão do `projeto.json`
/// ([`de_7_para_8`]).
pub fn de_7_para_8_base(projeto: &mut Value) -> Result<(), String> {
    let mut dados = DadosJson {
        manifesto: Value::Null,
        projeto: std::mem::take(projeto),
        desenhos: Map::new(),
    };
    let resultado = de_7_para_8(&mut dados);
    *projeto = dados.projeto;
    resultado
}

/// Os cantos que uma receita de vários trechos da versão 8 ganha ao subir para a 9: em F1 os
/// trechos ficavam lado a lado (sem canto, e nenhum arquivo real tem isso fora dos testes), e a
/// versão 9 só monta L (2 trechos) e U (3 trechos). Um L ganha o canto à direita com o trecho A
/// passando; um U ganha o do meio passando nos dois, com lados opostos. Régua zero, tipo cego.
/// `None` se a receita tem outro número de trechos (a validação do modelo recusaria mesmo).
pub fn cantos_padrao_v9(trechos: usize) -> Option<Value> {
    let canto = |virada: &str, passa: &str| serde_json::json!({"virada": virada, "passa": passa, "tipo": "cego", "regua": 0.0});
    match trechos {
        2 => Some(Value::Array(vec![canto("direita", "primeiro")])),
        3 => Some(Value::Array(vec![
            canto("esquerda", "segundo"),
            canto("direita", "primeiro"),
        ])),
        _ => None,
    }
}

/// 8 → 9 (cantos entre trechos, F2a), sobre o `projeto.json`: passa `meta.versao_formato` de 8
/// para 9. O campo `cantos` é novo e opcional; uma receita de 2 ou 3 trechos que não tem `cantos`
/// ganha o canto padrão de [`cantos_padrao_v9`] (um L ou um U). Exige `meta.versao_formato == 8`;
/// falha sem mexer em nada se uma receita tem mais de 3 trechos ou não tem a forma esperada.
pub fn de_8_para_9(dados: &mut DadosJson) -> Result<(), String> {
    let projeto = dados
        .projeto
        .as_object()
        .ok_or("projeto.json: o projeto não é um objeto JSON")?;
    let meta = projeto
        .get("meta")
        .and_then(Value::as_object)
        .ok_or("projeto.json: o campo \"meta\" não existe ou não é um objeto JSON")?;
    match meta.get("versao_formato").and_then(Value::as_u64) {
        Some(8) => {}
        Some(outra) => {
            return Err(format!(
                "manifesto e projeto discordam: o manifesto diz versão 8, mas projeto.json diz versão {outra} em meta.versao_formato"
            ));
        }
        None => {
            return Err(
                "manifesto e projeto discordam: o manifesto diz versão 8, mas projeto.json não tem meta.versao_formato (ou não é um número inteiro)"
                    .into(),
            );
        }
    }
    // Confere tudo antes de mexer.
    if let Some(moveis) = projeto.get("moveis").and_then(Value::as_object) {
        for (id, movel) in moveis {
            let Some(receita) = movel.get("receita").filter(|r| !r.is_null()) else {
                continue;
            };
            let trechos = receita
                .get("trechos")
                .and_then(Value::as_array)
                .map_or(0, Vec::len);
            if trechos > 1 && receita.get("cantos").is_none() && cantos_padrao_v9(trechos).is_none()
            {
                return Err(format!(
                    "projeto.json: móvel {id}: receita com {trechos} trechos; a versão 9 só monta L e U"
                ));
            }
        }
    }
    let projeto = dados
        .projeto
        .as_object_mut()
        .ok_or("projeto.json: o projeto não é um objeto JSON")?;
    if let Some(moveis) = projeto.get_mut("moveis").and_then(Value::as_object_mut) {
        for movel in moveis.values_mut() {
            let Some(receita) = movel.get_mut("receita").filter(|r| !r.is_null()) else {
                continue;
            };
            acrescentar_cantos_padrao(receita);
        }
    }
    if let Some(meta) = projeto.get_mut("meta").and_then(Value::as_object_mut) {
        meta.insert("versao_formato".into(), Value::from(9));
    }
    Ok(())
}

/// 8 → 9 sobre um registro do diário: como a [`de_7_para_8_registro`], o `versao_formato` das
/// alterações de `meta` passa de 8 para 9. As receitas dos registros ganham os cantos só por
/// serem aditivos; as demais alterações não mudam.
pub fn de_8_para_9_registro(registro: &mut Value) -> Result<(), String> {
    subir_versao_do_meta_no_registro(registro, 8)?;
    if let Some(alteracoes) = registro.get_mut("alteracoes").and_then(Value::as_array_mut) {
        for alteracao in alteracoes {
            if alteracao.get("tabela").and_then(Value::as_str) != Some("moveis") {
                continue;
            }
            for lado in ["antes", "depois"] {
                if let Some(receita) = alteracao
                    .get_mut(lado)
                    .and_then(|m| m.get_mut("receita"))
                    .filter(|r| !r.is_null())
                {
                    acrescentar_cantos_padrao(receita);
                }
            }
        }
    }
    Ok(())
}

/// Põe o canto padrão ([`cantos_padrao_v9`]) numa receita de vários trechos que não tem `cantos`.
fn acrescentar_cantos_padrao(receita: &mut Value) {
    let trechos = receita
        .get("trechos")
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    if trechos > 1
        && receita.get("cantos").is_none()
        && let (Some(r), Some(cantos)) = (receita.as_object_mut(), cantos_padrao_v9(trechos))
    {
        r.insert("cantos".into(), cantos);
    }
}

/// 8 → 9 sobre o projeto de partida do cabeçalho do diário: a mesma conversão do
/// `projeto.json` ([`de_8_para_9`]).
pub fn de_8_para_9_base(projeto: &mut Value) -> Result<(), String> {
    let mut dados = DadosJson {
        manifesto: Value::Null,
        projeto: std::mem::take(projeto),
        desenhos: Map::new(),
    };
    let resultado = de_8_para_9(&mut dados);
    *projeto = dados.projeto;
    resultado
}

/// 9 → 10 (régua de canto do padrão e papel `regua`, F2b), sobre o `projeto.json`: passa
/// `meta.versao_formato` de 9 para 10. O campo `padrao.regua_de_canto` é novo e opcional (um
/// arquivo sem ele abre com 50 mm) e o papel `regua` não aparece em arquivo antigo; nada mais
/// muda. Exige `meta.versao_formato == 9`; falha sem mexer em nada se não confere.
pub fn de_9_para_10(dados: &mut DadosJson) -> Result<(), String> {
    let meta = dados
        .projeto
        .get_mut("meta")
        .and_then(Value::as_object_mut)
        .ok_or("projeto.json: o campo \"meta\" não existe ou não é um objeto JSON")?;
    match meta.get("versao_formato").and_then(Value::as_u64) {
        Some(9) => {}
        Some(outra) => {
            return Err(format!(
                "manifesto e projeto discordam: o manifesto diz versão 9, mas projeto.json diz versão {outra} em meta.versao_formato"
            ));
        }
        None => {
            return Err(
                "manifesto e projeto discordam: o manifesto diz versão 9, mas projeto.json não tem meta.versao_formato (ou não é um número inteiro)"
                    .into(),
            );
        }
    }
    meta.insert("versao_formato".into(), Value::from(10));
    Ok(())
}

/// 9 → 10 sobre um registro do diário: como a [`de_7_para_8_registro`], o `versao_formato` das
/// alterações de `meta` passa de 9 para 10. As demais alterações não mudam.
pub fn de_9_para_10_registro(registro: &mut Value) -> Result<(), String> {
    subir_versao_do_meta_no_registro(registro, 9)
}

/// 9 → 10 sobre o projeto de partida do cabeçalho do diário: a mesma conversão do
/// `projeto.json` ([`de_9_para_10`]).
pub fn de_9_para_10_base(projeto: &mut Value) -> Result<(), String> {
    let mut dados = DadosJson {
        manifesto: Value::Null,
        projeto: std::mem::take(projeto),
        desenhos: Map::new(),
    };
    let resultado = de_9_para_10(&mut dados);
    *projeto = dados.projeto;
    resultado
}

/// 10 → 11 (reforço de canto do padrão, `reforco_de_canto`, e tipo de canto `aberto`), sobre o
/// `projeto.json`: passa `meta.versao_formato` de 10 para 11. Os campos novos são opcionais (um
/// arquivo sem `reforco_de_canto` abre com 100 mm) e nenhum dado existente muda; nada mais muda.
/// Exige `meta.versao_formato == 10`; falha sem mexer em nada se não confere.
pub fn de_10_para_11(dados: &mut DadosJson) -> Result<(), String> {
    let meta = dados
        .projeto
        .get_mut("meta")
        .and_then(Value::as_object_mut)
        .ok_or("projeto.json: o campo \"meta\" não existe ou não é um objeto JSON")?;
    match meta.get("versao_formato").and_then(Value::as_u64) {
        Some(10) => {}
        Some(outra) => {
            return Err(format!(
                "manifesto e projeto discordam: o manifesto diz versão 10, mas projeto.json diz versão {outra} em meta.versao_formato"
            ));
        }
        None => {
            return Err(
                "manifesto e projeto discordam: o manifesto diz versão 10, mas projeto.json não tem meta.versao_formato (ou não é um número inteiro)"
                    .into(),
            );
        }
    }
    meta.insert("versao_formato".into(), Value::from(11));
    Ok(())
}

/// 10 → 11 sobre um registro do diário: como a [`de_9_para_10_registro`], o `versao_formato` das
/// alterações de `meta` passa de 10 para 11. As demais alterações não mudam.
pub fn de_10_para_11_registro(registro: &mut Value) -> Result<(), String> {
    subir_versao_do_meta_no_registro(registro, 10)
}

/// 10 → 11 sobre o projeto de partida do cabeçalho do diário: a mesma conversão do
/// `projeto.json` ([`de_10_para_11`]).
pub fn de_10_para_11_base(projeto: &mut Value) -> Result<(), String> {
    let mut dados = DadosJson {
        manifesto: Value::Null,
        projeto: std::mem::take(projeto),
        desenhos: Map::new(),
    };
    let resultado = de_10_para_11(&mut dados);
    *projeto = dados.projeto;
    resultado
}

/// 11 → 12 (porta de canto, dobradiça de ligação, ferragem de canto e as regras e os tipos de
/// ferragem novos), sobre o `projeto.json`: passa `meta.versao_formato` de 11 para 12. Os campos
/// novos são opcionais (a `ligacao` da frente some quando vazia) e nenhum dado existente muda;
/// nada mais muda. Exige `meta.versao_formato == 11`; falha sem mexer em nada se não confere.
pub fn de_11_para_12(dados: &mut DadosJson) -> Result<(), String> {
    let meta = dados
        .projeto
        .get_mut("meta")
        .and_then(Value::as_object_mut)
        .ok_or("projeto.json: o campo \"meta\" não existe ou não é um objeto JSON")?;
    match meta.get("versao_formato").and_then(Value::as_u64) {
        Some(11) => {}
        Some(outra) => {
            return Err(format!(
                "manifesto e projeto discordam: o manifesto diz versão 11, mas projeto.json diz versão {outra} em meta.versao_formato"
            ));
        }
        None => {
            return Err(
                "manifesto e projeto discordam: o manifesto diz versão 11, mas projeto.json não tem meta.versao_formato (ou não é um número inteiro)"
                    .into(),
            );
        }
    }
    meta.insert("versao_formato".into(), Value::from(12));
    Ok(())
}

/// 11 → 12 sobre um registro do diário: como a [`de_10_para_11_registro`], o `versao_formato` das
/// alterações de `meta` passa de 11 para 12. As demais alterações não mudam.
pub fn de_11_para_12_registro(registro: &mut Value) -> Result<(), String> {
    subir_versao_do_meta_no_registro(registro, 11)
}

/// 11 → 12 sobre o projeto de partida do cabeçalho do diário: a mesma conversão do
/// `projeto.json` ([`de_11_para_12`]).
pub fn de_11_para_12_base(projeto: &mut Value) -> Result<(), String> {
    let mut dados = DadosJson {
        manifesto: Value::Null,
        projeto: std::mem::take(projeto),
        desenhos: Map::new(),
    };
    let resultado = de_11_para_12(&mut dados);
    *projeto = dados.projeto;
    resultado
}

/// 12 → 13 (cabideiro no vão, `Item::Cabideiro`; regras de tubo e de suporte; itens padrão
/// `tubo_cabideiro` e `suporte_cabideiro`), sobre o `projeto.json`: passa `meta.versao_formato` de
/// 12 para 13. Os campos novos são opcionais (um arquivo sem cabideiro abre igual) e nenhum dado
/// existente muda; nada mais muda. Exige `meta.versao_formato == 12`; falha sem mexer em nada se
/// não confere.
pub fn de_12_para_13(dados: &mut DadosJson) -> Result<(), String> {
    let meta = dados
        .projeto
        .get_mut("meta")
        .and_then(Value::as_object_mut)
        .ok_or("projeto.json: o campo \"meta\" não existe ou não é um objeto JSON")?;
    match meta.get("versao_formato").and_then(Value::as_u64) {
        Some(12) => {}
        Some(outra) => {
            return Err(format!(
                "manifesto e projeto discordam: o manifesto diz versão 12, mas projeto.json diz versão {outra} em meta.versao_formato"
            ));
        }
        None => {
            return Err(
                "manifesto e projeto discordam: o manifesto diz versão 12, mas projeto.json não tem meta.versao_formato (ou não é um número inteiro)"
                    .into(),
            );
        }
    }
    meta.insert("versao_formato".into(), Value::from(13));
    Ok(())
}

/// 12 → 13 sobre um registro do diário: como a [`de_10_para_11_registro`], o `versao_formato` das
/// alterações de `meta` passa de 12 para 13. As demais alterações não mudam.
pub fn de_12_para_13_registro(registro: &mut Value) -> Result<(), String> {
    subir_versao_do_meta_no_registro(registro, 12)
}

/// 12 → 13 sobre o projeto de partida do cabeçalho do diário: a mesma conversão do
/// `projeto.json` ([`de_12_para_13`]).
pub fn de_12_para_13_base(projeto: &mut Value) -> Result<(), String> {
    let mut dados = DadosJson {
        manifesto: Value::Null,
        projeto: std::mem::take(projeto),
        desenhos: Map::new(),
    };
    let resultado = de_12_para_13(&mut dados);
    *projeto = dados.projeto;
    resultado
}

/// 13 para 14. O tamponamento (`Trecho::acabamentos`) é campo novo e opcional: um trecho sem
/// tamponamento não grava a chave, e nenhum dado existente muda; só a versão sobe. Exige
/// `meta.versao_formato == 13`; falha sem mexer em nada se não confere.
pub fn de_13_para_14(dados: &mut DadosJson) -> Result<(), String> {
    let meta = dados
        .projeto
        .get_mut("meta")
        .and_then(Value::as_object_mut)
        .ok_or("projeto.json: o campo \"meta\" não existe ou não é um objeto JSON")?;
    match meta.get("versao_formato").and_then(Value::as_u64) {
        Some(13) => {}
        Some(outra) => {
            return Err(format!(
                "manifesto e projeto discordam: o manifesto diz versão 13, mas projeto.json diz versão {outra} em meta.versao_formato"
            ));
        }
        None => {
            return Err(
                "manifesto e projeto discordam: o manifesto diz versão 13, mas projeto.json não tem meta.versao_formato (ou não é um número inteiro)"
                    .into(),
            );
        }
    }
    meta.insert("versao_formato".into(), Value::from(14));
    Ok(())
}

/// 13 → 14 sobre um registro do diário: o `versao_formato` das alterações de `meta` passa de 13
/// para 14. As demais alterações não mudam.
pub fn de_13_para_14_registro(registro: &mut Value) -> Result<(), String> {
    subir_versao_do_meta_no_registro(registro, 13)
}

/// 13 → 14 sobre o projeto de partida do cabeçalho do diário: a mesma conversão do
/// `projeto.json` ([`de_13_para_14`]).
pub fn de_13_para_14_base(projeto: &mut Value) -> Result<(), String> {
    let mut dados = DadosJson {
        manifesto: Value::Null,
        projeto: std::mem::take(projeto),
        desenhos: Map::new(),
    };
    let resultado = de_13_para_14(&mut dados);
    *projeto = dados.projeto;
    resultado
}

/// 14 → 15 (canto diagonal, `TipoDeCanto::Diagonal`, e a fita do recorte, `fita` em
/// `Usinagem::Recorte`), sobre o `projeto.json`: passa `meta.versao_formato` de 14 para 15. Os
/// campos novos são opcionais (um arquivo sem canto diagonal nem fita de recorte abre igual) e
/// nenhum dado existente muda; nada mais muda. Exige `meta.versao_formato == 14`; falha sem mexer
/// em nada se não confere.
pub fn de_14_para_15(dados: &mut DadosJson) -> Result<(), String> {
    let meta = dados
        .projeto
        .get_mut("meta")
        .and_then(Value::as_object_mut)
        .ok_or("projeto.json: o campo \"meta\" não existe ou não é um objeto JSON")?;
    match meta.get("versao_formato").and_then(Value::as_u64) {
        Some(14) => {}
        Some(outra) => {
            return Err(format!(
                "manifesto e projeto discordam: o manifesto diz versão 14, mas projeto.json diz versão {outra} em meta.versao_formato"
            ));
        }
        None => {
            return Err(
                "manifesto e projeto discordam: o manifesto diz versão 14, mas projeto.json não tem meta.versao_formato (ou não é um número inteiro)"
                    .into(),
            );
        }
    }
    meta.insert("versao_formato".into(), Value::from(15));
    Ok(())
}

/// 14 → 15 sobre um registro do diário: como a [`de_13_para_14_registro`], o `versao_formato` das
/// alterações de `meta` passa de 14 para 15. As demais alterações não mudam.
pub fn de_14_para_15_registro(registro: &mut Value) -> Result<(), String> {
    subir_versao_do_meta_no_registro(registro, 14)
}

/// 14 → 15 sobre o projeto de partida do cabeçalho do diário: a mesma conversão do
/// `projeto.json` ([`de_14_para_15`]).
pub fn de_14_para_15_base(projeto: &mut Value) -> Result<(), String> {
    let mut dados = DadosJson {
        manifesto: Value::Null,
        projeto: std::mem::take(projeto),
        desenhos: Map::new(),
    };
    let resultado = de_14_para_15(&mut dados);
    *projeto = dados.projeto;
    resultado
}

/// 15 para 16. O arremate (`Acabamentos::arremate`) é campo novo e opcional, e o array do
/// tamponamento não muda: um trecho sem arremate não grava a chave, e nenhum dado existente
/// muda; só a versão sobe. Exige `meta.versao_formato == 15`; falha sem mexer em nada se não
/// confere.
pub fn de_15_para_16(dados: &mut DadosJson) -> Result<(), String> {
    let meta = dados
        .projeto
        .get_mut("meta")
        .and_then(Value::as_object_mut)
        .ok_or("projeto.json: o campo \"meta\" não existe ou não é um objeto JSON")?;
    match meta.get("versao_formato").and_then(Value::as_u64) {
        Some(15) => {}
        Some(outra) => {
            return Err(format!(
                "manifesto e projeto discordam: o manifesto diz versão 15, mas projeto.json diz versão {outra} em meta.versao_formato"
            ));
        }
        None => {
            return Err(
                "manifesto e projeto discordam: o manifesto diz versão 15, mas projeto.json não tem meta.versao_formato (ou não é um número inteiro)"
                    .into(),
            );
        }
    }
    meta.insert("versao_formato".into(), Value::from(16));
    Ok(())
}

/// 15 → 16 sobre um registro do diário: o `versao_formato` das alterações de `meta` passa de 15
/// para 16. As demais alterações não mudam.
pub fn de_15_para_16_registro(registro: &mut Value) -> Result<(), String> {
    subir_versao_do_meta_no_registro(registro, 15)
}

/// 15 → 16 sobre o projeto de partida do cabeçalho do diário: a mesma conversão do
/// `projeto.json` ([`de_15_para_16`]).
pub fn de_15_para_16_base(projeto: &mut Value) -> Result<(), String> {
    let mut dados = DadosJson {
        manifesto: Value::Null,
        projeto: std::mem::take(projeto),
        desenhos: Map::new(),
    };
    let resultado = de_15_para_16(&mut dados);
    *projeto = dados.projeto;
    resultado
}

/// Tabelas novas criadas na versão 17 (objetos de obra A: coberturas e escadas/rampas;
/// `lajes` usa `skip_serializing_if = "Tabela::is_empty"` e é omitida quando vazia).
const TABELAS_NOVAS_V17: &[&str] = &["coberturas", "escadas"];

/// 16 → 17: acrescenta as tabelas vazias `lajes`, `coberturas` e `escadas` e sobe
/// `meta.versao_formato` para 17. Exige `meta.versao_formato == 16`; falha sem mexer em nada.
pub fn de_16_para_17(dados: &mut DadosJson) -> Result<(), String> {
    let projeto = dados
        .projeto
        .as_object()
        .ok_or("projeto.json: o projeto não é um objeto JSON")?;
    let meta = projeto
        .get("meta")
        .and_then(Value::as_object)
        .ok_or("projeto.json: o campo \"meta\" não existe ou não é um objeto JSON")?;
    match meta.get("versao_formato").and_then(Value::as_u64) {
        Some(16) => {}
        Some(outra) => {
            return Err(format!(
                "manifesto e projeto discordam: o manifesto diz versão 16, mas projeto.json diz versão {outra} em meta.versao_formato"
            ));
        }
        None => {
            return Err(
                "manifesto e projeto discordam: o manifesto diz versão 16, mas projeto.json não tem meta.versao_formato (ou não é um número inteiro)"
                    .into(),
            );
        }
    }
    for tabela in TABELAS_NOVAS_V17 {
        if projeto.contains_key(*tabela) {
            return Err(format!(
                "projeto.json: a tabela \"{tabela}\" já existe, mas não deveria na versão 16"
            ));
        }
    }
    let projeto = dados
        .projeto
        .as_object_mut()
        .ok_or("projeto.json: o projeto não é um objeto JSON")?;
    for tabela in TABELAS_NOVAS_V17 {
        projeto.insert((*tabela).into(), Value::Object(Map::new()));
    }
    if let Some(meta) = projeto.get_mut("meta").and_then(Value::as_object_mut) {
        meta.insert("versao_formato".into(), Value::from(17));
    }
    Ok(())
}

/// 16 → 17 sobre um registro do diário: o `versao_formato` das alterações de `meta` passa de 16
/// para 17. As demais alterações não mudam.
pub fn de_16_para_17_registro(registro: &mut Value) -> Result<(), String> {
    subir_versao_do_meta_no_registro(registro, 16)
}

/// 16 → 17 sobre o projeto de partida do cabeçalho do diário: a mesma conversão do
/// `projeto.json` ([`de_16_para_17`]).
pub fn de_16_para_17_base(projeto: &mut Value) -> Result<(), String> {
    let mut dados = DadosJson {
        manifesto: Value::Null,
        projeto: std::mem::take(projeto),
        desenhos: Map::new(),
    };
    let resultado = de_16_para_17(&mut dados);
    *projeto = dados.projeto;
    resultado
}

/// Tabelas novas criadas na versão 18 (objetos de obra B: pontos elétricos/hidráulicos/etc.).
const TABELAS_NOVAS_V18: &[&str] = &["pontos"];

/// 17 → 18: acrescenta a tabela vazia `pontos` e sobe `meta.versao_formato` para 18.
/// Exige `meta.versao_formato == 17`; falha sem mexer em nada.
pub fn de_17_para_18(dados: &mut DadosJson) -> Result<(), String> {
    let projeto = dados
        .projeto
        .as_object()
        .ok_or("projeto.json: o projeto não é um objeto JSON")?;
    let meta = projeto
        .get("meta")
        .and_then(Value::as_object)
        .ok_or("projeto.json: o campo \"meta\" não existe ou não é um objeto JSON")?;
    match meta.get("versao_formato").and_then(Value::as_u64) {
        Some(17) => {}
        Some(outra) => {
            return Err(format!(
                "manifesto e projeto discordam: o manifesto diz versão 17, mas projeto.json diz versão {outra} em meta.versao_formato"
            ));
        }
        None => {
            return Err(
                "manifesto e projeto discordam: o manifesto diz versão 17, mas projeto.json não tem meta.versao_formato (ou não é um número inteiro)"
                    .into(),
            );
        }
    }
    for tabela in TABELAS_NOVAS_V18 {
        if projeto.contains_key(*tabela) {
            return Err(format!(
                "projeto.json: a tabela \"{tabela}\" já existe, mas não deveria na versão 17"
            ));
        }
    }
    let projeto = dados
        .projeto
        .as_object_mut()
        .ok_or("projeto.json: o projeto não é um objeto JSON")?;
    for tabela in TABELAS_NOVAS_V18 {
        projeto.insert((*tabela).into(), Value::Object(Map::new()));
    }
    if let Some(meta) = projeto.get_mut("meta").and_then(Value::as_object_mut) {
        meta.insert("versao_formato".into(), Value::from(18));
    }
    Ok(())
}

/// 17 → 18 sobre um registro do diário: o `versao_formato` das alterações de `meta` passa de 17
/// para 18. As demais alterações não mudam.
pub fn de_17_para_18_registro(registro: &mut Value) -> Result<(), String> {
    subir_versao_do_meta_no_registro(registro, 17)
}

/// 17 → 18 sobre o projeto de partida do cabeçalho do diário: a mesma conversão do
/// `projeto.json` ([`de_17_para_18`]).
pub fn de_17_para_18_base(projeto: &mut Value) -> Result<(), String> {
    let mut dados = DadosJson {
        manifesto: Value::Null,
        projeto: std::mem::take(projeto),
        desenhos: Map::new(),
    };
    let resultado = de_17_para_18(&mut dados);
    *projeto = dados.projeto;
    resultado
}

/// 18 → 19 (D7): acrescenta `Fachada`, `Cobertura` e `Situacao` em `TipoDaVista` — projetos v18
/// só sobem `meta.versao_formato` para 19.
pub fn de_18_para_19(dados: &mut DadosJson) -> Result<(), String> {
    let projeto = dados
        .projeto
        .as_object()
        .ok_or_else(|| "o projeto não é um objeto JSON".to_owned())?;
    let versao = projeto
        .get("meta")
        .and_then(|m| m.get("versao_formato"))
        .and_then(|v| v.as_u64());
    if versao != Some(18) {
        return Err(format!(
            "esperava projeto na versão 18 para converter para 19, mas veio {versao:?}"
        ));
    }
    let meta = dados
        .projeto
        .as_object_mut()
        .and_then(|p| p.get_mut("meta"))
        .and_then(|m| m.as_object_mut())
        .ok_or_else(|| "campo meta ausente no projeto".to_owned())?;
    meta.insert("versao_formato".to_owned(), Value::from(19u64));
    Ok(())
}

/// 18 → 19 sobre um registro do diário.
pub fn de_18_para_19_registro(registro: &mut Value) -> Result<(), String> {
    subir_versao_do_meta_no_registro(registro, 18)
}

/// 18 → 19 sobre o projeto de partida do cabeçalho do diário.
pub fn de_18_para_19_base(projeto: &mut Value) -> Result<(), String> {
    let mut dados = DadosJson {
        manifesto: Value::Null,
        projeto: std::mem::take(projeto),
        desenhos: Map::new(),
    };
    let resultado = de_18_para_19(&mut dados);
    *projeto = dados.projeto;
    resultado
}

/// 19 → 20 (Q4): quarentena, partes em quarentena, liberação pela pessoa, recurso original e chave
/// de laudo em `ObjetoMalha` são campos novos e opcionais (e a pasta `laudos/` no pacote é
/// opcional): nenhum dado existente muda; só a versão sobe. Exige `meta.versao_formato == 19`;
/// falha sem mexer em nada se não confere.
pub fn de_19_para_20(dados: &mut DadosJson) -> Result<(), String> {
    let meta = dados
        .projeto
        .get_mut("meta")
        .and_then(Value::as_object_mut)
        .ok_or("projeto.json: o campo \"meta\" não existe ou não é um objeto JSON")?;
    match meta.get("versao_formato").and_then(Value::as_u64) {
        Some(19) => {}
        Some(outra) => {
            return Err(format!(
                "manifesto e projeto discordam: o manifesto diz versão 19, mas projeto.json diz versão {outra} em meta.versao_formato"
            ));
        }
        None => {
            return Err(
                "manifesto e projeto discordam: o manifesto diz versão 19, mas projeto.json não tem meta.versao_formato (ou não é um número inteiro)"
                    .into(),
            );
        }
    }
    meta.insert("versao_formato".into(), Value::from(20));
    Ok(())
}

/// 19 → 20 sobre um registro do diário.
pub fn de_19_para_20_registro(registro: &mut Value) -> Result<(), String> {
    subir_versao_do_meta_no_registro(registro, 19)
}

/// 19 → 20 sobre o projeto de partida do cabeçalho do diário.
pub fn de_19_para_20_base(projeto: &mut Value) -> Result<(), String> {
    let mut dados = DadosJson {
        manifesto: Value::Null,
        projeto: std::mem::take(projeto),
        desenhos: Map::new(),
    };
    let resultado = de_19_para_20(&mut dados);
    *projeto = dados.projeto;
    resultado
}

/// 20 → 21 (B5 do Modo Arquitetura): `TipoDaVista` ganha `PlantaDeForro` e `PaginacaoDePiso`
/// como variantes acrescentadas; nenhum dado existente muda (um projeto v20 não tem vista assim),
/// só a versão sobe. Exige `meta.versao_formato == 20`; falha sem mexer em nada se não confere.
pub fn de_20_para_21(dados: &mut DadosJson) -> Result<(), String> {
    let meta = dados
        .projeto
        .get_mut("meta")
        .and_then(Value::as_object_mut)
        .ok_or("projeto.json: o campo \"meta\" não existe ou não é um objeto JSON")?;
    match meta.get("versao_formato").and_then(Value::as_u64) {
        Some(20) => {}
        Some(outra) => {
            return Err(format!(
                "manifesto e projeto discordam: o manifesto diz versão 20, mas projeto.json diz versão {outra} em meta.versao_formato"
            ));
        }
        None => {
            return Err(
                "manifesto e projeto discordam: o manifesto diz versão 20, mas projeto.json não tem meta.versao_formato (ou não é um número inteiro)"
                    .into(),
            );
        }
    }
    meta.insert("versao_formato".into(), Value::from(21));
    Ok(())
}

/// 20 → 21 sobre um registro do diário.
pub fn de_20_para_21_registro(registro: &mut Value) -> Result<(), String> {
    subir_versao_do_meta_no_registro(registro, 20)
}

/// 20 → 21 sobre o projeto de partida do cabeçalho do diário.
pub fn de_20_para_21_base(projeto: &mut Value) -> Result<(), String> {
    let mut dados = DadosJson {
        manifesto: Value::Null,
        projeto: std::mem::take(projeto),
        desenhos: Map::new(),
    };
    let resultado = de_20_para_21(&mut dados);
    *projeto = dados.projeto;
    resultado
}

/// 21 → 22 (corte do prédio inteiro, D7): `EscopoDaVista` ganha `Predio` como variante
/// acrescentada; nenhum dado existente muda (um projeto v21 não tem vista com esse escopo), só a
/// versão sobe. Exige `meta.versao_formato == 21`; falha sem mexer em nada se não confere.
pub fn de_21_para_22(dados: &mut DadosJson) -> Result<(), String> {
    let meta = dados
        .projeto
        .get_mut("meta")
        .and_then(Value::as_object_mut)
        .ok_or("projeto.json: o campo \"meta\" não existe ou não é um objeto JSON")?;
    match meta.get("versao_formato").and_then(Value::as_u64) {
        Some(21) => {}
        Some(outra) => {
            return Err(format!(
                "manifesto e projeto discordam: o manifesto diz versão 21, mas projeto.json diz versão {outra} em meta.versao_formato"
            ));
        }
        None => {
            return Err(
                "manifesto e projeto discordam: o manifesto diz versão 21, mas projeto.json não tem meta.versao_formato (ou não é um número inteiro)"
                    .into(),
            );
        }
    }
    meta.insert("versao_formato".into(), Value::from(22));
    Ok(())
}

/// 21 → 22 sobre um registro do diário.
pub fn de_21_para_22_registro(registro: &mut Value) -> Result<(), String> {
    subir_versao_do_meta_no_registro(registro, 21)
}

/// 21 → 22 sobre o projeto de partida do cabeçalho do diário.
pub fn de_21_para_22_base(projeto: &mut Value) -> Result<(), String> {
    let mut dados = DadosJson {
        manifesto: Value::Null,
        projeto: std::mem::take(projeto),
        desenhos: Map::new(),
    };
    let resultado = de_21_para_22(&mut dados);
    *projeto = dados.projeto;
    resultado
}

/// 22 → 23 (modelo livre, etapa 1B): a tabela `modelos_livres` é nova e não existe nos arquivos
/// antigos (ela não é gravada quando vazia); nenhum dado existente muda, só a versão sobe. Exige
/// `meta.versao_formato == 22`; falha sem mexer em nada se não confere.
pub fn de_22_para_23(dados: &mut DadosJson) -> Result<(), String> {
    let meta = dados
        .projeto
        .get_mut("meta")
        .and_then(Value::as_object_mut)
        .ok_or("projeto.json: o campo \"meta\" não existe ou não é um objeto JSON")?;
    match meta.get("versao_formato").and_then(Value::as_u64) {
        Some(22) => {}
        Some(outra) => {
            return Err(format!(
                "manifesto e projeto discordam: o manifesto diz versão 22, mas projeto.json diz versão {outra} em meta.versao_formato"
            ));
        }
        None => {
            return Err(
                "manifesto e projeto discordam: o manifesto diz versão 22, mas projeto.json não tem meta.versao_formato (ou não é um número inteiro)"
                    .into(),
            );
        }
    }
    meta.insert("versao_formato".into(), Value::from(23));
    Ok(())
}

/// 22 → 23 sobre um registro do diário.
pub fn de_22_para_23_registro(registro: &mut Value) -> Result<(), String> {
    subir_versao_do_meta_no_registro(registro, 22)
}

/// 22 → 23 sobre o projeto de partida do cabeçalho do diário.
pub fn de_22_para_23_base(projeto: &mut Value) -> Result<(), String> {
    let mut dados = DadosJson {
        manifesto: Value::Null,
        projeto: std::mem::take(projeto),
        desenhos: Map::new(),
    };
    let resultado = de_22_para_23(&mut dados);
    *projeto = dados.projeto;
    resultado
}

/// 23 → 24 (crédito do objeto do acervo, CC-BY 4.0): o campo `credito` do objeto é opcional e
/// ausente nos arquivos antigos (nenhum objeto tinha crédito); nenhum dado existente muda, só a
/// versão sobe. Exige `meta.versao_formato == 23`; falha sem mexer em nada se não confere.
pub fn de_23_para_24(dados: &mut DadosJson) -> Result<(), String> {
    let meta = dados
        .projeto
        .get_mut("meta")
        .and_then(Value::as_object_mut)
        .ok_or("projeto.json: o campo \"meta\" não existe ou não é um objeto JSON")?;
    match meta.get("versao_formato").and_then(Value::as_u64) {
        Some(23) => {}
        Some(outra) => {
            return Err(format!(
                "manifesto e projeto discordam: o manifesto diz versão 23, mas projeto.json diz versão {outra} em meta.versao_formato"
            ));
        }
        None => {
            return Err(
                "manifesto e projeto discordam: o manifesto diz versão 23, mas projeto.json não tem meta.versao_formato (ou não é um número inteiro)"
                    .into(),
            );
        }
    }
    meta.insert("versao_formato".into(), Value::from(24));
    Ok(())
}

/// 23 → 24 sobre um registro do diário.
pub fn de_23_para_24_registro(registro: &mut Value) -> Result<(), String> {
    subir_versao_do_meta_no_registro(registro, 23)
}

/// 23 → 24 sobre o projeto de partida do cabeçalho do diário.
pub fn de_23_para_24_base(projeto: &mut Value) -> Result<(), String> {
    let mut dados = DadosJson {
        manifesto: Value::Null,
        projeto: std::mem::take(projeto),
        desenhos: Map::new(),
    };
    let resultado = de_23_para_24(&mut dados);
    *projeto = dados.projeto;
    resultado
}

/// 24 → 25 (medidas travadas do cômodo, `Comodo::medidas_travadas`): o campo é opcional e ausente
/// nos arquivos antigos (nenhum cômodo tinha medida travada); nenhum dado existente muda, só a
/// versão sobe. Exige `meta.versao_formato == 24`; falha sem mexer em nada se não confere.
pub fn de_24_para_25(dados: &mut DadosJson) -> Result<(), String> {
    let meta = dados
        .projeto
        .get_mut("meta")
        .and_then(Value::as_object_mut)
        .ok_or("projeto.json: o campo \"meta\" não existe ou não é um objeto JSON")?;
    match meta.get("versao_formato").and_then(Value::as_u64) {
        Some(24) => {}
        Some(outra) => {
            return Err(format!(
                "manifesto e projeto discordam: o manifesto diz versão 24, mas projeto.json diz versão {outra} em meta.versao_formato"
            ));
        }
        None => {
            return Err(
                "manifesto e projeto discordam: o manifesto diz versão 24, mas projeto.json não tem meta.versao_formato (ou não é um número inteiro)"
                    .into(),
            );
        }
    }
    meta.insert("versao_formato".into(), Value::from(25));
    Ok(())
}

/// 24 → 25 sobre um registro do diário.
pub fn de_24_para_25_registro(registro: &mut Value) -> Result<(), String> {
    subir_versao_do_meta_no_registro(registro, 24)
}

/// 24 → 25 sobre o projeto de partida do cabeçalho do diário.
pub fn de_24_para_25_base(projeto: &mut Value) -> Result<(), String> {
    let mut dados = DadosJson {
        manifesto: Value::Null,
        projeto: std::mem::take(projeto),
        desenhos: Map::new(),
    };
    let resultado = de_24_para_25(&mut dados);
    *projeto = dados.projeto;
    resultado
}

/// 25 → 26 (vista de detalhamento de marcenaria, `TipoDaVista::DetalheDeMarcenaria`, e cota ligada a
/// chapa, `ReferenciaObjeto::Chapa`): nenhum arquivo da versão 25 as tem, então nenhum dado muda, só a
/// versão sobe. Exige `meta.versao_formato == 25`; falha sem mexer em nada se não confere.
pub fn de_25_para_26(dados: &mut DadosJson) -> Result<(), String> {
    let meta = dados
        .projeto
        .get_mut("meta")
        .and_then(Value::as_object_mut)
        .ok_or("projeto.json: o campo \"meta\" não existe ou não é um objeto JSON")?;
    match meta.get("versao_formato").and_then(Value::as_u64) {
        Some(25) => {}
        Some(outra) => {
            return Err(format!(
                "manifesto e projeto discordam: o manifesto diz versão 25, mas projeto.json diz versão {outra} em meta.versao_formato"
            ));
        }
        None => {
            return Err(
                "manifesto e projeto discordam: o manifesto diz versão 25, mas projeto.json não tem meta.versao_formato (ou não é um número inteiro)"
                    .into(),
            );
        }
    }
    meta.insert("versao_formato".into(), Value::from(26));
    Ok(())
}

/// 25 → 26 sobre um registro do diário.
pub fn de_25_para_26_registro(registro: &mut Value) -> Result<(), String> {
    subir_versao_do_meta_no_registro(registro, 25)
}

/// 25 → 26 sobre o projeto de partida do cabeçalho do diário.
pub fn de_25_para_26_base(projeto: &mut Value) -> Result<(), String> {
    let mut dados = DadosJson {
        manifesto: Value::Null,
        projeto: std::mem::take(projeto),
        desenhos: Map::new(),
    };
    let resultado = de_25_para_26(&mut dados);
    *projeto = dados.projeto;
    resultado
}

/// 26 → 27 (impressão digital do arquivo recebido, `ObjetoMalha::arquivo_original`): nenhum arquivo da
/// versão 26 a tem, então nenhum dado muda, só a versão sobe. Exige `meta.versao_formato == 26`; falha sem
/// mexer em nada se não confere.
pub fn de_26_para_27(dados: &mut DadosJson) -> Result<(), String> {
    let meta = dados
        .projeto
        .get_mut("meta")
        .and_then(Value::as_object_mut)
        .ok_or("projeto.json: o campo \"meta\" não existe ou não é um objeto JSON")?;
    match meta.get("versao_formato").and_then(Value::as_u64) {
        Some(26) => {}
        Some(outra) => {
            return Err(format!(
                "manifesto e projeto discordam: o manifesto diz versão 26, mas projeto.json diz versão {outra} em meta.versao_formato"
            ));
        }
        None => {
            return Err(
                "manifesto e projeto discordam: o manifesto diz versão 26, mas projeto.json não tem meta.versao_formato (ou não é um número inteiro)"
                    .into(),
            );
        }
    }
    meta.insert("versao_formato".into(), Value::from(27));
    Ok(())
}

/// 26 → 27 sobre um registro do diário.
pub fn de_26_para_27_registro(registro: &mut Value) -> Result<(), String> {
    subir_versao_do_meta_no_registro(registro, 26)
}

/// 26 → 27 sobre o projeto de partida do cabeçalho do diário.
pub fn de_26_para_27_base(projeto: &mut Value) -> Result<(), String> {
    let mut dados = DadosJson {
        manifesto: Value::Null,
        projeto: std::mem::take(projeto),
        desenhos: Map::new(),
    };
    let resultado = de_26_para_27(&mut dados);
    *projeto = dados.projeto;
    resultado
}

/// 27 → 28 (pintura do modelo livre: a face cita o material do projeto pelo nome `mat-projeto:<id>`):
/// nenhum arquivo da versão 27 cita, então nenhum dado muda, só a versão sobe. Exige
/// `meta.versao_formato == 27`; falha sem mexer em nada se não confere.
pub fn de_27_para_28(dados: &mut DadosJson) -> Result<(), String> {
    let meta = dados
        .projeto
        .get_mut("meta")
        .and_then(Value::as_object_mut)
        .ok_or("projeto.json: o campo \"meta\" não existe ou não é um objeto JSON")?;
    match meta.get("versao_formato").and_then(Value::as_u64) {
        Some(27) => {}
        Some(outra) => {
            return Err(format!(
                "manifesto e projeto discordam: o manifesto diz versão 27, mas projeto.json diz versão {outra} em meta.versao_formato"
            ));
        }
        None => {
            return Err(
                "manifesto e projeto discordam: o manifesto diz versão 27, mas projeto.json não tem meta.versao_formato (ou não é um número inteiro)"
                    .into(),
            );
        }
    }
    meta.insert("versao_formato".into(), Value::from(28));
    Ok(())
}

/// 27 → 28 sobre um registro do diário.
pub fn de_27_para_28_registro(registro: &mut Value) -> Result<(), String> {
    subir_versao_do_meta_no_registro(registro, 27)
}

/// 27 → 28 sobre o projeto de partida do cabeçalho do diário.
pub fn de_27_para_28_base(projeto: &mut Value) -> Result<(), String> {
    let mut dados = DadosJson {
        manifesto: Value::Null,
        projeto: std::mem::take(projeto),
        desenhos: Map::new(),
    };
    let resultado = de_27_para_28(&mut dados);
    *projeto = dados.projeto;
    resultado
}

/// 28 → 29 (caminho da tubulação do ponto e os tipos `RegistroDeAgua` e `RegistroDeGas`): nenhum arquivo da
/// versão 28 tem o campo nem os tipos, então nenhum dado muda, só a versão sobe. Exige `meta.versao_formato
/// == 28`; falha sem mexer em nada se não confere.
pub fn de_28_para_29(dados: &mut DadosJson) -> Result<(), String> {
    let meta = dados
        .projeto
        .get_mut("meta")
        .and_then(Value::as_object_mut)
        .ok_or("projeto.json: o campo \"meta\" não existe ou não é um objeto JSON")?;
    match meta.get("versao_formato").and_then(Value::as_u64) {
        Some(28) => {}
        Some(outra) => {
            return Err(format!(
                "manifesto e projeto discordam: o manifesto diz versão 28, mas projeto.json diz versão {outra} em meta.versao_formato"
            ));
        }
        None => {
            return Err(
                "manifesto e projeto discordam: o manifesto diz versão 28, mas projeto.json não tem meta.versao_formato (ou não é um número inteiro)"
                    .into(),
            );
        }
    }
    meta.insert("versao_formato".into(), Value::from(29));
    Ok(())
}

/// 28 → 29 sobre um registro do diário.
pub fn de_28_para_29_registro(registro: &mut Value) -> Result<(), String> {
    subir_versao_do_meta_no_registro(registro, 28)
}

/// 28 → 29 sobre o projeto de partida do cabeçalho do diário.
pub fn de_28_para_29_base(projeto: &mut Value) -> Result<(), String> {
    let mut dados = DadosJson {
        manifesto: Value::Null,
        projeto: std::mem::take(projeto),
        desenhos: Map::new(),
    };
    let resultado = de_28_para_29(&mut dados);
    *projeto = dados.projeto;
    resultado
}

/// 29 → 30 (quadro de distribuição, potência e letras de comando do ponto, eletrodutos e a opção de dados e TV
/// em folha própria): nenhum arquivo da versão 29 tem esses campos nem os tipos, então nenhum dado muda, só a
/// versão sobe. Exige `meta.versao_formato == 29`; falha sem mexer em nada se não confere.
pub fn de_29_para_30(dados: &mut DadosJson) -> Result<(), String> {
    let meta = dados
        .projeto
        .get_mut("meta")
        .and_then(Value::as_object_mut)
        .ok_or("projeto.json: o campo \"meta\" não existe ou não é um objeto JSON")?;
    match meta.get("versao_formato").and_then(Value::as_u64) {
        Some(29) => {}
        Some(outra) => {
            return Err(format!(
                "manifesto e projeto discordam: o manifesto diz versão 29, mas projeto.json diz versão {outra} em meta.versao_formato"
            ));
        }
        None => {
            return Err(
                "manifesto e projeto discordam: o manifesto diz versão 29, mas projeto.json não tem meta.versao_formato (ou não é um número inteiro)"
                    .into(),
            );
        }
    }
    meta.insert("versao_formato".into(), Value::from(30));
    Ok(())
}

/// 29 → 30 sobre um registro do diário.
pub fn de_29_para_30_registro(registro: &mut Value) -> Result<(), String> {
    subir_versao_do_meta_no_registro(registro, 29)
}

/// 29 → 30 sobre o projeto de partida do cabeçalho do diário.
pub fn de_29_para_30_base(projeto: &mut Value) -> Result<(), String> {
    let mut dados = DadosJson {
        manifesto: Value::Null,
        projeto: std::mem::take(projeto),
        desenhos: Map::new(),
    };
    let resultado = de_29_para_30(&mut dados);
    *projeto = dados.projeto;
    resultado
}

/// 30 → 31 (a ponte com o arquiteto: as tabelas `remessas`, `itens_da_ponte`, `justificativas_da_ponte` e
/// `aprovacoes_da_ponte`): nenhum arquivo da versão 30 tem essas tabelas, então nenhum dado muda, só a
/// versão sobe. Exige `meta.versao_formato == 30`; falha sem mexer em nada se não confere.
pub fn de_30_para_31(dados: &mut DadosJson) -> Result<(), String> {
    let meta = dados
        .projeto
        .get_mut("meta")
        .and_then(Value::as_object_mut)
        .ok_or("projeto.json: o campo \"meta\" não existe ou não é um objeto JSON")?;
    match meta.get("versao_formato").and_then(Value::as_u64) {
        Some(30) => {}
        Some(outra) => {
            return Err(format!(
                "manifesto e projeto discordam: o manifesto diz versão 30, mas projeto.json diz versão {outra} em meta.versao_formato"
            ));
        }
        None => {
            return Err(
                "manifesto e projeto discordam: o manifesto diz versão 30, mas projeto.json não tem meta.versao_formato (ou não é um número inteiro)"
                    .into(),
            );
        }
    }
    meta.insert("versao_formato".into(), Value::from(31));
    Ok(())
}

/// 30 → 31 sobre um registro do diário.
pub fn de_30_para_31_registro(registro: &mut Value) -> Result<(), String> {
    subir_versao_do_meta_no_registro(registro, 30)
}

/// 30 → 31 sobre o projeto de partida do cabeçalho do diário.
pub fn de_30_para_31_base(projeto: &mut Value) -> Result<(), String> {
    let mut dados = DadosJson {
        manifesto: Value::Null,
        projeto: std::mem::take(projeto),
        desenhos: Map::new(),
    };
    let resultado = de_30_para_31(&mut dados);
    *projeto = dados.projeto;
    resultado
}
