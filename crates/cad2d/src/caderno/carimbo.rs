//! O carimbo que o caderno põe em cada prancha que gera (PR 9b, item 4).
//!
//! Cada prancha do caderno sai com o bloco de arquitetura ([`NOME_DO_BLOCO_ARQUITETURA`], embutido no
//! programa) na tabela de blocos do desenho dela, ou com o **carimbo da empresa**, se ela tem um
//! configurado. Os dados do escritório (que moram na configuração do usuário, fora do projeto) são
//! **copiados** para `Carimbo::campos` da prancha: o arquivo levado a outro computador mantém o carimbo
//! de quem gerou. Os campos automáticos (projeto, cliente, endereço, título, data, escala, folha,
//! revisão) continuam saindo do projeto na hora.
//!
//! Regeneração: o caderno grava, em cada prancha, o registro dos campos que ele mesmo escreveu
//! ([`CAMPO_DO_CADERNO`], um JSON campo -> valor). Na regeneração, um campo cujo valor ainda é o
//! registrado recebe o valor novo; um campo que a pessoa mudou à mão fica como está.
//!
//! Dados faltando: campo vazio do escritório não é pendência (sai em branco). Cliente e endereço vazios
//! são aviso. Áreas que o modelo não tem (sem contorno do terreno, sem cômodo) saem `A DEFINIR`.

use std::collections::{BTreeMap, BTreeSet};

use modelo::{
    Bloco, Camada, Carimbo, Documento2D, Entidade2D, Forma2D, FormatoDaPrancha, Id, Insercao,
    MargensDaPrancha, ModeloDoCarimbo, PontoPlanta, Prancha, Projeto, Propriedades, Uuid,
};

use crate::prancha::PacoteDoCarimbo;
use crate::prancha::carimbo::{
    CAMADA_CARIMBO, CAMADA_CARIMBO_TEXTO, LARGURA_DO_CARIMBO_ARQUITETURA,
    NOME_DO_BLOCO_ARQUITETURA, altura_do_carimbo, altura_do_carimbo_arquitetura,
    bloco_do_carimbo_arquitetura,
};
use crate::vistas::CAMADA_REF_TERRENO;

/// A chave do `Carimbo::campos` com o registro (JSON) dos campos que o caderno escreveu na prancha.
pub const CAMPO_DO_CADERNO: &str = "CAMPOS_DO_CADERNO";

/// O texto dos valores que o modelo não tem.
pub const VALOR_A_DEFINIR: &str = "A DEFINIR";

/// Teto de cada valor que o caderno copia para o carimbo (nome, arquiteto, registro, cada parte do
/// contato, a fase). O validador do projeto recusa valor de campo acima de 2000 caracteres: com este
/// teto, o registro (JSON de todos os campos, mesmo com aspas escapadas) não passa dele, e o projeto
/// continua gravando.
pub const MAX_CARACTERES_DO_VALOR_DO_CARIMBO: usize = 100;

/// Tira os caracteres de controle (viram espaço), os espaços das pontas e corta no teto.
fn limpar(texto: &str) -> String {
    texto
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .trim()
        .chars()
        .take(MAX_CARACTERES_DO_VALOR_DO_CARIMBO)
        .collect::<String>()
        .trim_end()
        .to_owned()
}

/// Os dados do escritório (da configuração do usuário) e o carimbo da empresa, se há. São o que o
/// caderno põe no carimbo de cada prancha que gera.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DadosDoCarimboDoCaderno {
    /// Nome do escritório (`ESCRITORIO`).
    pub escritorio: String,
    /// Arquiteto responsável do escritório. Vale quando o projeto não tem responsável técnico.
    pub arquiteto: String,
    /// Registro profissional (CAU ou CREA), em texto livre (`REGISTRO`).
    pub registro: String,
    pub telefone: String,
    pub email: String,
    pub site: String,
    /// O carimbo da empresa, se configurado: as pranchas do caderno usam o dele (e a ele não se põe o
    /// bloco de arquitetura).
    pub carimbo_da_empresa: Option<PacoteDoCarimbo>,
}

/// O que o caderno põe nas pranchas que gera: o pacote do bloco e os valores dos campos (iguais em
/// todas as pranchas do plano; a escala e a folha de cada uma saem do projeto).
#[derive(Clone, Debug, PartialEq)]
pub struct CarimboPlanejado {
    /// O bloco a incorporar no desenho de cada prancha que usa bloco.
    pub pacote: PacoteDoCarimbo,
    /// Os valores dos campos que o caderno escreve (`Carimbo::campos`), sem o registro.
    pub campos: BTreeMap<String, String>,
    /// Se o pacote é o de arquitetura (e não o carimbo da empresa): só nesse caso a folha pequena cai
    /// no padrão antigo com aviso.
    pub de_arquitetura: bool,
}

/// O modelo do carimbo de uma prancha do plano: o bloco (o da empresa, ou o de arquitetura se a folha
/// comporta). Folha pequena demais para o bloco de arquitetura sai com o padrão antigo (`AxiordosPadrao`).
pub fn modelo_do_carimbo(
    planejado: &CarimboPlanejado,
    formato: &FormatoDaPrancha,
    margens: &MargensDaPrancha,
) -> ModeloDoCarimbo {
    if !planejado.de_arquitetura || cabe_o_bloco_de_arquitetura(formato, margens) {
        ModeloDoCarimbo::Bloco {
            nome: planejado.pacote.nome().to_owned(),
        }
    } else {
        ModeloDoCarimbo::AxiordosPadrao
    }
}

/// O pacote do bloco de arquitetura, pronto para entrar num desenho.
pub fn pacote_de_arquitetura() -> PacoteDoCarimbo {
    let camada = |nome: &str, cor: i32, espessura: i32| {
        let mut c = Camada::nova(nome);
        c.cor = cor;
        c.espessura = espessura;
        c
    };
    PacoteDoCarimbo {
        bloco: bloco_do_carimbo_arquitetura(),
        dependencias: Vec::new(),
        camadas: vec![
            camada(CAMADA_CARIMBO, 7, 25),
            camada(CAMADA_CARIMBO_TEXTO, 7, 18),
        ],
        tipos_linha: Vec::new(),
        estilos_texto: Vec::new(),
    }
}

/// Se o bloco de arquitetura cabe na área útil da folha com as margens dela (largura e altura).
/// Folha menor (só com formato personalizado ou escritório com folha pequena) fica com o padrão
/// antigo, que encolhe o carimbo.
pub fn cabe_o_bloco_de_arquitetura(formato: &FormatoDaPrancha, margens: &MargensDaPrancha) -> bool {
    let (largura, altura) = formato.dimensoes();
    let lu = largura - margens.esquerda - margens.direita;
    let au = altura - margens.superior - margens.inferior;
    lu + 1e-9 >= LARGURA_DO_CARIMBO_ARQUITETURA && au + 1e-9 >= altura_do_carimbo_arquitetura()
}

/// Qual carimbo leva embaixo a prancha do caderno, para reservar a altura certa na grade das vistas
/// (R1 da revisão do PR 144): o de arquitetura (80 mm), o padrão antigo (52 mm) ou o da empresa
/// (a altura da caixa do bloco dele).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum AlturaDoCarimbo {
    /// O bloco de arquitetura, ou o padrão antigo se a folha é pequena demais para ele.
    Arquitetura,
    /// O carimbo padrão antigo, sem bloco (prancha que já saiu assim).
    Padrao,
    /// O carimbo da empresa, com a altura dada (mm).
    Empresa(f64),
}

impl AlturaDoCarimbo {
    /// A reserva do plano: o carimbo da empresa, se há, ou o de arquitetura.
    pub(crate) fn do_plano(empresa: Option<&PacoteDoCarimbo>) -> Self {
        match empresa {
            Some(pacote) => Self::Empresa(altura_do_pacote(pacote).unwrap_or(altura_do_carimbo())),
            None => Self::Arquitetura,
        }
    }

    /// A reserva de uma prancha que já existe no projeto: o modelo do carimbo dela e, se for bloco da
    /// empresa, a altura da caixa desse bloco no desenho da prancha.
    pub(crate) fn da_prancha(projeto: &Projeto, id: Id<Prancha>, prancha: &Prancha) -> Self {
        match &prancha.carimbo.modelo {
            ModeloDoCarimbo::AxiordosPadrao => Self::Padrao,
            ModeloDoCarimbo::Bloco { nome } if nome == NOME_DO_BLOCO_ARQUITETURA => {
                Self::Arquitetura
            }
            ModeloDoCarimbo::Bloco { nome } => {
                let altura = projeto
                    .vista()
                    .desenho_da_prancha(id)
                    .and_then(|(_, d)| altura_do_bloco_nomeado(&d.documento.blocos, nome));
                Self::Empresa(altura.unwrap_or(altura_do_carimbo()))
            }
        }
    }

    /// A altura (mm) reservada embaixo da folha `formato`, com as margens dela.
    pub(crate) fn para_folha(self, formato: &FormatoDaPrancha) -> f64 {
        match self {
            Self::Empresa(altura) => altura,
            Self::Padrao => altura_do_carimbo(),
            Self::Arquitetura => {
                let margens = MargensDaPrancha::nbr_10068(formato);
                if cabe_o_bloco_de_arquitetura(formato, &margens) {
                    altura_do_carimbo_arquitetura()
                } else {
                    altura_do_carimbo()
                }
            }
        }
    }
}

/// A altura da caixa do bloco `nome` (inserido na origem) entre os blocos `blocos`. `None` se o bloco
/// não existe ou está vazio.
fn altura_do_bloco_nomeado(blocos: &[Bloco], nome: &str) -> Option<f64> {
    let mut medida = Documento2D::novo();
    medida.blocos = blocos.to_vec();
    medida.modelo.push(Entidade2D {
        id: Id::de_uuid(Uuid::from_u128(1)),
        comuns: Propriedades::default(),
        forma: Forma2D::Insercao(Insercao {
            nome_bloco: nome.to_owned(),
            ..Insercao::default()
        }),
    });
    let caixa = crate::documento::limites(&medida)?;
    Some(caixa.max.y - caixa.min.y)
}

/// A altura da caixa do bloco do pacote da empresa (com os blocos que ele insere).
fn altura_do_pacote(pacote: &PacoteDoCarimbo) -> Option<f64> {
    let mut blocos = pacote.dependencias.clone();
    blocos.push(pacote.bloco.clone());
    altura_do_bloco_nomeado(&blocos, pacote.bloco.nome.as_str())
}

/// A área do terreno em m²: o maior polígono fechado da camada `AX-REF-TERRENO` (o contorno do
/// lote, em qualquer desenho do projeto). `None` se o projeto não tem contorno fechado.
pub fn area_do_terreno_m2(projeto: &Projeto) -> Option<f64> {
    let mut maior: Option<f64> = None;
    for (_, des) in projeto.desenhos().iter() {
        for ent in &des.documento.modelo {
            if !ent.comuns.camada.eq_ignore_ascii_case(CAMADA_REF_TERRENO) {
                continue;
            }
            let Forma2D::Polilinha(pl) = &ent.forma else {
                continue;
            };
            if !pl.fechada || pl.vertices.len() < 3 {
                continue;
            }
            let pontos: Vec<PontoPlanta> = pl
                .vertices
                .iter()
                .map(|v| PontoPlanta::novo(v.x, v.y))
                .collect();
            let area = modelo::area_com_sinal(&pontos).abs();
            if maior.is_none_or(|m| area > m) {
                maior = Some(area);
            }
        }
    }
    maior.map(|mm2| mm2 / 1_000_000.0)
}

/// A área construída em m²: a soma das áreas dos cômodos (todos os pavimentos). `None` sem cômodo.
pub fn area_construida_m2(projeto: &Projeto) -> Option<f64> {
    let mut total = 0.0;
    let mut tem = false;
    for (_, c) in projeto.comodos().iter() {
        total += c.area_m2();
        tem = true;
    }
    tem.then_some(total)
}

/// O valor de uma área no carimbo: `200,00 m²`, ou `A DEFINIR` se o modelo não tem o dado.
fn texto_da_area(area: Option<f64>) -> String {
    match area {
        Some(m2) => format!("{m2:.2} m²").replace('.', ","),
        None => VALOR_A_DEFINIR.to_owned(),
    }
}

/// Os valores dos campos do caderno (sem o registro) e os avisos (cliente e endereço vazios).
/// `fase` é a fase escolhida no caderno (`FASE`).
pub fn campos_do_caderno(
    projeto: &Projeto,
    fase: &str,
    dados: &DadosDoCarimboDoCaderno,
) -> (BTreeMap<String, String>, Vec<String>) {
    let meta = projeto.meta();
    let mut avisos = Vec::new();
    let texto = |v: Option<&str>| v.map(limpar).unwrap_or_default();
    let responsavel = texto(meta.responsavel.as_deref());
    let arquiteto = if responsavel.is_empty() {
        limpar(&dados.arquiteto)
    } else {
        responsavel
    };
    let contato: Vec<String> = [&dados.telefone, &dados.email, &dados.site]
        .iter()
        .map(|s| limpar(s))
        .filter(|s| !s.is_empty())
        .collect();
    let mut campos = BTreeMap::new();
    campos.insert("ESCRITORIO".to_owned(), limpar(&dados.escritorio));
    campos.insert("ARQUITETO".to_owned(), arquiteto);
    campos.insert("REGISTRO".to_owned(), limpar(&dados.registro));
    campos.insert("CONTATO".to_owned(), contato.join(" · "));
    campos.insert("FASE".to_owned(), limpar(fase));
    campos.insert(
        "AREA_TERRENO".to_owned(),
        texto_da_area(area_do_terreno_m2(projeto)),
    );
    campos.insert(
        "AREA_CONSTRUIDA".to_owned(),
        texto_da_area(area_construida_m2(projeto)),
    );
    if limpar(meta.cliente.as_deref().unwrap_or("")).is_empty() {
        avisos.push(
            "O projeto não tem cliente: o carimbo das pranchas do caderno sai com CLIENTE em branco."
                .to_owned(),
        );
    }
    if limpar(meta.endereco.as_deref().unwrap_or("")).is_empty() {
        avisos.push(
            "O projeto não tem endereço da obra: o carimbo das pranchas do caderno sai com ENDERECO em branco."
                .to_owned(),
        );
    }
    (campos, avisos)
}

/// O registro (JSON) dos campos do caderno, para gravar em `CAMPO_DO_CADERNO`.
pub fn registro_dos_campos(campos: &BTreeMap<String, String>) -> String {
    serde_json::to_string(campos).unwrap_or_else(|_| "{}".to_owned())
}

/// Os campos que o caderno escreveu numa prancha, pelo registro dela. `None` se a prancha não tem
/// registro (criada à mão, ou por versão anterior do caderno).
pub fn registro_do_caderno(carimbo: &Carimbo) -> Option<BTreeMap<String, String>> {
    let texto = carimbo.campos.get(CAMPO_DO_CADERNO)?;
    serde_json::from_str(texto).ok()
}

/// Atualiza os campos do caderno de uma prancha: um campo cujo valor ainda é o registrado recebe o
/// valor novo (ou sai, se o novo não o tem); um campo que a pessoa mudou à mão fica. Grava o registro
/// novo. `false` se a prancha não tem registro (não mexe em nada).
pub fn atualizar_campos_do_caderno(
    carimbo: &mut Carimbo,
    novos: &BTreeMap<String, String>,
) -> bool {
    let Some(gravados) = registro_do_caderno(carimbo) else {
        return false;
    };
    let chaves: BTreeSet<&String> = gravados.keys().chain(novos.keys()).collect();
    for chave in chaves {
        if carimbo.campos.get(chave) != gravados.get(chave) {
            continue;
        }
        match novos.get(chave) {
            Some(valor) => {
                carimbo.campos.insert(chave.clone(), valor.clone());
            }
            None => {
                carimbo.campos.remove(chave);
            }
        }
    }
    carimbo
        .campos
        .insert(CAMPO_DO_CADERNO.to_owned(), registro_dos_campos(novos));
    true
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn registro_so_muda_o_que_a_pessoa_nao_editou() {
        let mut antigos = BTreeMap::new();
        antigos.insert("ARQUITETO".to_owned(), "Ana".to_owned());
        antigos.insert("REGISTRO".to_owned(), "CAU 1".to_owned());
        let mut carimbo = Carimbo {
            campos: antigos.clone(),
            ..Carimbo::default()
        };
        carimbo
            .campos
            .insert(CAMPO_DO_CADERNO.to_owned(), registro_dos_campos(&antigos));
        // A pessoa trocou o registro à mão.
        carimbo
            .campos
            .insert("REGISTRO".to_owned(), "CAU 999".to_owned());
        let mut novos = BTreeMap::new();
        novos.insert("ARQUITETO".to_owned(), "Bia".to_owned());
        novos.insert("REGISTRO".to_owned(), "CAU 2".to_owned());
        assert!(atualizar_campos_do_caderno(&mut carimbo, &novos));
        assert_eq!(
            carimbo.campos.get("ARQUITETO").map(String::as_str),
            Some("Bia")
        );
        assert_eq!(
            carimbo.campos.get("REGISTRO").map(String::as_str),
            Some("CAU 999"),
            "o campo editado à mão não é apagado"
        );
        assert_eq!(registro_do_caderno(&carimbo), Some(novos));
    }

    #[test]
    fn area_a_definir_sem_dado() {
        assert_eq!(texto_da_area(None), "A DEFINIR");
        assert_eq!(texto_da_area(Some(168.0)), "168,00 m²");
    }
}
