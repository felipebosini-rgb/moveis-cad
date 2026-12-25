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
    Bloco, Camada, Carimbo, Comodo, Documento2D, Entidade2D, Forma2D, FormatoDaPrancha, Id,
    Insercao, MargensDaPrancha, ModeloDoCarimbo, Nivel, Polilinha, PontoPlanta, Prancha, Projeto,
    Propriedades, Uuid,
};

use crate::prancha::PacoteDoCarimbo;
use crate::prancha::carimbo::{
    CAMADA_CARIMBO, CAMADA_CARIMBO_TEXTO, LARGURA_DO_CARIMBO_ARQUITETURA,
    NOME_DO_BLOCO_ARQUITETURA, altura_do_carimbo, altura_do_carimbo_arquitetura,
    bloco_do_carimbo_arquitetura,
};
use crate::vistas::{
    CAMADA_REF_TERRENO, FalhaDaProjecao, LimitesDaVista, area_da_projecao_das_paredes,
    nivel_mais_baixo,
};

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
/// Se dois nomes são a mesma pessoa, para o carimbo: sem diferença de caixa nem de espaços.
fn mesmo_nome(a: &str, b: &str) -> bool {
    let normal = |s: &str| {
        s.split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase()
    };
    let (a, b) = (normal(a), normal(b));
    !a.is_empty() && a == b
}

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
/// (R1 da revisão do PR 144): o de arquitetura (90 mm), o padrão antigo (52 mm) ou o da empresa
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
/// lote, em qualquer desenho do projeto). `None` se o projeto não tem contorno fechado. Fechada é a
/// polilinha marcada como fechada ou que repete o primeiro ponto no fim (R6 da revisão do PR 144).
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
            let Some(pontos) = contorno_fechado_da_polilinha(pl) else {
                continue;
            };
            if pontos.len() < 3 {
                continue;
            }
            let area = modelo::area_com_sinal(&pontos).abs();
            if maior.is_none_or(|m| area > m) {
                maior = Some(area);
            }
        }
    }
    maior.map(|mm2| mm2 / 1_000_000.0)
}

/// Os pontos do contorno de uma polilinha, com os arcos (bojo) aproximados por segmentos. `None` se a
/// polilinha não fecha: nem marcada como fechada, nem repetindo o primeiro ponto no fim.
fn contorno_fechado_da_polilinha(pl: &Polilinha) -> Option<Vec<PontoPlanta>> {
    let v = &pl.vertices;
    // Dois vértices bastam quando um arco fecha a figura (um meio disco).
    if v.len() < 2 {
        return None;
    }
    let (primeiro, ultimo) = (v[0], v[v.len() - 1]);
    let repete =
        (primeiro.x - ultimo.x).hypot(primeiro.y - ultimo.y) <= modelo::TOLERANCIA_POLIGONO;
    let n = if pl.fechada {
        v.len()
    } else if repete {
        v.len() - 1
    } else {
        return None;
    };
    let mut pontos = Vec::new();
    for i in 0..n {
        let a = PontoPlanta::novo(v[i].x, v[i].y);
        let w = v[(i + 1) % v.len()];
        let b = PontoPlanta::novo(w.x, w.y);
        pontos.extend(pontos_do_segmento(a, b, v[i].bojo));
    }
    Some(pontos)
}

/// Os pontos de um trecho de `a` até `b` (sem `b`, que é o início do trecho seguinte). Um trecho com
/// bojo `k` é um arco de ângulo incluído `4 * atan(k)`, com o centro do lado esquerdo do trecho se
/// `k > 0`; o arco vira segmentos de no máximo `360 / 96` graus.
fn pontos_do_segmento(a: PontoPlanta, b: PontoPlanta, bojo: f64) -> Vec<PontoPlanta> {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let corda = dx.hypot(dy);
    if bojo.abs() < 1e-12 || corda <= modelo::TOLERANCIA_POLIGONO {
        return vec![a];
    }
    let theta = 4.0 * bojo.atan();
    let d = (corda / 2.0) * (1.0 - bojo * bojo) / (2.0 * bojo);
    let (mx, my) = ((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
    let (cx, cy) = (mx - dy / corda * d, my + dx / corda * d);
    let r = (a.x - cx).hypot(a.y - cy);
    let inicio = (a.y - cy).atan2(a.x - cx);
    let passos = ((theta.abs() / std::f64::consts::TAU) * 96.0)
        .ceil()
        .max(2.0) as usize;
    (0..passos)
        .map(|k| {
            let t = inicio + theta * k as f64 / passos as f64;
            PontoPlanta::novo(cx + r * t.cos(), cy + r * t.sin())
        })
        .collect()
}

/// A área construída em m² (R6 da revisão do PR 144): por nível, a área do contorno externo das paredes no
/// piso (a projeção, com a espessura, sem os vãos). Um nível sem parede soma a área dos cômodos dele, com aviso;
/// o mesmo vale quando a projeção não serviria (contorno aberto, corte de paredes, orçamento estourado: S5 da
/// 2ª revisão). Se o nível não tem como ser medido nem pelos cômodos, a área é `None` (A DEFINIR). `None`
/// também se o projeto não tem nem parede nem cômodo. Devolve também os avisos.
pub fn area_construida_m2(projeto: &Projeto) -> (Option<f64>, Vec<String>) {
    area_construida_com_limites(projeto, &LimitesDaVista::default())
}

fn area_construida_com_limites(
    projeto: &Projeto,
    limites: &LimitesDaVista,
) -> (Option<f64>, Vec<String>) {
    let mut total_mm2 = 0.0;
    let mut tem = false;
    let mut avisos = Vec::new();
    // S3 (2ª revisão): com níveis, o "sem nível" não entra à parte. A parede de ambiente sem nível já conta no
    // nível mais baixo (`nivel_de_planta_da_parede`); contá-la de novo duplicava a projeção dela.
    let niveis: Vec<Option<Id<Nivel>>> = if projeto.niveis().is_empty() {
        vec![None]
    } else {
        projeto.niveis().iter().map(|(id, _)| Some(id)).collect()
    };
    for nivel in niveis {
        let quem = match nivel.and_then(|id| projeto.obter(id)) {
            Some(n) => format!("O nível {}", n.nome),
            None => "Os cômodos sem nível".to_owned(),
        };
        let areas: Vec<f64> = projeto
            .comodos()
            .iter()
            .filter(|(_, c)| nivel_do_comodo(projeto, c) == nivel)
            .map(|(_, c)| c.area_m2())
            .collect();
        let comodos_mm2 = areas.iter().sum::<f64>() * 1_000_000.0;
        let falha = match area_da_projecao_das_paredes(projeto, nivel, limites) {
            // Os cômodos cabem dentro do contorno: uma projeção menor que eles está errada (S5).
            Ok(Some(mm2)) if mm2 + 1.0 >= comodos_mm2 => {
                total_mm2 += mm2;
                tem = true;
                continue;
            }
            Ok(Some(_)) => Some(FalhaDaProjecao::MenorQueOsComodos),
            Ok(None) => None,
            Err(falha) => Some(falha),
        };
        let Some(falha) = falha else {
            // Sem parede no nível: a área é a dos cômodos, como antes (com aviso, se há cômodo).
            if areas.is_empty() {
                continue;
            }
            total_mm2 += comodos_mm2;
            tem = true;
            avisos.push(format!(
                "{quem} não tem parede: a área construída dele soma os cômodos, sem a espessura das paredes."
            ));
            continue;
        };
        // S5: a projeção não serve. Sem cômodo para somar, não há número certo para o nível: A DEFINIR.
        let motivo = motivo_da_falha(falha);
        if areas.is_empty() {
            avisos.push(format!(
                "{quem}: {motivo}, e não há cômodos para somar: a área construída fica A DEFINIR."
            ));
            return (None, avisos);
        }
        total_mm2 += comodos_mm2;
        tem = true;
        avisos.push(format!(
            "{quem}: {motivo}. A área dele soma os cômodos, sem a espessura das paredes."
        ));
    }
    (tem.then(|| total_mm2 / 1_000_000.0), avisos)
}

/// O motivo, no aviso da área construída, de a projeção das paredes de um nível não servir.
fn motivo_da_falha(falha: FalhaDaProjecao) -> &'static str {
    match falha {
        FalhaDaProjecao::ContornoAberto | FalhaDaProjecao::MenorQueOsComodos => {
            "o contorno das paredes não fecha (há uma folga entre elas)"
        }
        FalhaDaProjecao::Corte => "o nível tem paredes demais para a conta da área",
        FalhaDaProjecao::LimiteDeTrabalho => "o contorno das paredes passou do limite de cálculo",
    }
}

/// O nível de um cômodo para a área: o do ambiente, e o mais baixo se o ambiente não tem nível (a mesma
/// regra da planta para as paredes).
fn nivel_do_comodo(projeto: &Projeto, comodo: &Comodo) -> Option<Id<Nivel>> {
    comodo
        .ambiente
        .and_then(|a| projeto.obter(a))
        .and_then(|a| a.nivel)
        .or_else(|| nivel_mais_baixo(projeto))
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
    let (mut campos, avisos_do_basico) = campos_do_caderno_sem_areas(projeto, fase, dados);
    campos.insert(
        "AREA_TERRENO".to_owned(),
        texto_da_area(area_do_terreno_m2(projeto)),
    );
    let (area_construida, mut avisos) = area_construida_m2(projeto);
    campos.insert("AREA_CONSTRUIDA".to_owned(), texto_da_area(area_construida));
    avisos.extend(avisos_do_basico);
    (campos, avisos)
}

/// Os campos do carimbo sem as áreas (terreno e construída): o escritório, o arquiteto, o registro, o
/// contato e a FASE. Com os avisos de cliente e endereço vazios. É o carimbo do caderno dos móveis
/// (D8, M5b), que não tem área. `campos_do_caderno` é esta mais as áreas.
pub fn campos_do_caderno_sem_areas(
    projeto: &Projeto,
    fase: &str,
    dados: &DadosDoCarimboDoCaderno,
) -> (BTreeMap<String, String>, Vec<String>) {
    let meta = projeto.meta();
    let mut avisos = Vec::new();
    let texto = |v: Option<&str>| v.map(limpar).unwrap_or_default();
    let responsavel = texto(meta.responsavel.as_deref());
    // R5 (revisão do PR 144): o registro (CAU ou CREA) é do escritório só quando o arquiteto da prancha é
    // o dele. Um responsável técnico de outra pessoa sai sem registro, em branco, sem pendência.
    let registro_do_escritorio =
        responsavel.is_empty() || mesmo_nome(&responsavel, &dados.arquiteto);
    let arquiteto = if responsavel.is_empty() {
        limpar(&dados.arquiteto)
    } else {
        responsavel
    };
    let registro = if registro_do_escritorio {
        limpar(&dados.registro)
    } else {
        String::new()
    };
    let contato: Vec<String> = [&dados.telefone, &dados.email, &dados.site]
        .iter()
        .map(|s| limpar(s))
        .filter(|s| !s.is_empty())
        .collect();
    let mut campos = BTreeMap::new();
    campos.insert("ESCRITORIO".to_owned(), limpar(&dados.escritorio));
    campos.insert("ARQUITETO".to_owned(), arquiteto);
    campos.insert("REGISTRO".to_owned(), registro);
    campos.insert("CONTATO".to_owned(), contato.join(" · "));
    campos.insert("FASE".to_owned(), limpar(fase));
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

/// A FASE do caderno do projeto (R12 da revisão do PR 144): a que está no carimbo das pranchas que o
/// caderno da arquitetura gerou, na ordem das pranchas (a primeira que tem). `None` se o projeto não tem
/// prancha do caderno; a tela usa então a do caderno.json. Só da arquitetura.
pub fn fase_das_pranchas_do_caderno(projeto: &Projeto) -> Option<String> {
    projeto
        .vista()
        .pranchas_em_ordem()
        .into_iter()
        .find_map(|(_, p)| {
            let registro = registro_do_caderno(&p.carimbo)?;
            registro
                .get(crate::caderno::CAMPO_FASE_CADERNO)
                .filter(|f| !f.trim().is_empty())
                .cloned()
        })
}

/// Os campos que o caderno da arquitetura escreveu numa prancha, pelo registro dela. `None` se a prancha
/// não tem registro (criada à mão, ou por versão anterior do caderno).
pub fn registro_do_caderno(carimbo: &Carimbo) -> Option<BTreeMap<String, String>> {
    registro_do_caderno_de(carimbo, CAMPO_DO_CADERNO)
}

/// Como [`registro_do_caderno`], com a chave do registro do caderno que se quer ler (o do M5a: a arquitetura
/// usa `CAMPOS_DO_CADERNO`, a marcenaria a chave com `_MOVEIS`).
pub fn registro_do_caderno_de(carimbo: &Carimbo, chave: &str) -> Option<BTreeMap<String, String>> {
    let texto = carimbo.campos.get(chave)?;
    serde_json::from_str(texto).ok()
}

/// Atualiza os campos do caderno da arquitetura de uma prancha (ver [`atualizar_campos_do_caderno_de`]).
/// Só os testes deste módulo usam esta forma; o núcleo chama a `_de`.
#[cfg(test)]
pub fn atualizar_campos_do_caderno(
    carimbo: &mut Carimbo,
    novos: &BTreeMap<String, String>,
) -> bool {
    atualizar_campos_do_caderno_de(carimbo, novos, CAMPO_DO_CADERNO)
}

/// Atualiza os campos de um caderno numa prancha: um campo cujo valor ainda é o registrado (na chave
/// `chave`) recebe o valor novo (ou sai, se o novo não o tem); um campo que a pessoa mudou à mão fica.
/// Grava o registro novo na mesma chave. `false` se a prancha não tem registro (não mexe em nada).
pub fn atualizar_campos_do_caderno_de(
    carimbo: &mut Carimbo,
    novos: &BTreeMap<String, String>,
    chave: &str,
) -> bool {
    let Some(gravados) = registro_do_caderno_de(carimbo, chave) else {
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
        .insert(chave.to_owned(), registro_dos_campos(novos));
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

    fn vertice(x: f64, y: f64, bojo: f64) -> modelo::VerticePoli {
        modelo::VerticePoli::novo(x, y, bojo)
    }

    fn polilinha(vertices: Vec<modelo::VerticePoli>, fechada: bool) -> Polilinha {
        Polilinha {
            vertices,
            fechada,
            largura_constante: 0.0,
            elevacao: 0.0,
        }
    }

    /// A área (mm²) do contorno de uma polilinha, ou `None` se ela não fecha.
    fn area_da_polilinha(pl: &Polilinha) -> Option<f64> {
        contorno_fechado_da_polilinha(pl).map(|p| modelo::area_com_sinal(&p).abs())
    }

    /// R6: uma polilinha que repete o primeiro ponto no fim (sem a marca de fechada) é um contorno fechado.
    #[test]
    fn terreno_fechado_por_repeticao_do_primeiro_ponto() {
        let pl = polilinha(
            vec![
                vertice(0.0, 0.0, 0.0),
                vertice(4000.0, 0.0, 0.0),
                vertice(4000.0, 3000.0, 0.0),
                vertice(0.0, 3000.0, 0.0),
                vertice(0.0, 0.0, 0.0),
            ],
            false,
        );
        assert_eq!(area_da_polilinha(&pl), Some(12_000_000.0));
    }

    /// R6: uma polilinha aberta (sem marca e sem repetição) não é contorno do terreno.
    #[test]
    fn terreno_aberto_nao_e_contorno() {
        let pl = polilinha(
            vec![
                vertice(0.0, 0.0, 0.0),
                vertice(4000.0, 0.0, 0.0),
                vertice(4000.0, 3000.0, 0.0),
            ],
            false,
        );
        assert_eq!(area_da_polilinha(&pl), None);
    }

    /// R6: um arco (bojo 1) é um semicírculo: um meio disco de raio 1000 mm tem π/2 m² (1,57). Os 96
    /// segmentos por volta dão um erro de menos de 0,1 %.
    #[test]
    fn terreno_com_arco_e_aproximado_por_segmentos() {
        let pl = polilinha(
            vec![vertice(-1000.0, 0.0, 1.0), vertice(1000.0, 0.0, 0.0)],
            true,
        );
        let esperado = std::f64::consts::PI * 1000.0 * 1000.0 / 2.0;
        let obtido = area_da_polilinha(&pl).expect("fechada");
        assert!(
            (obtido - esperado).abs() / esperado < 1e-3,
            "obtido {obtido}, esperado {esperado}"
        );
        assert_eq!(texto_da_area(Some(obtido / 1_000_000.0)), "1,57 m²");
    }

    /// Um trecho de parede: (início, fim), em mm.
    type Trecho = ((f64, f64), (f64, f64));

    /// Um projeto com um nível, um ambiente nele e as paredes dadas (início, fim), todas do ambiente.
    fn projeto_com_paredes(paredes: &[Trecho]) -> Projeto {
        use modelo::{Ambiente, Fase, LadoReferencia, Parede, PontoPlanta};
        let mut projeto = Projeto::novo("S5");
        projeto
            .transacao("paredes", |tx| {
                let nivel = tx.inserir(Nivel {
                    nome: "Térreo".into(),
                    elevacao: 0.0,
                    pe_direito: 2800.0,
                    ordem: 0,
                    etiquetas: vec![],
                });
                let amb = tx.inserir(Ambiente {
                    nome: "Sala".into(),
                    pe_direito: 2800.0,
                    ordem: 0,
                    nivel: Some(nivel),
                    etiquetas: vec![],
                    codigo: 1,
                });
                for (a, b) in paredes {
                    tx.inserir(Parede {
                        ambiente: amb,
                        nivel: None,
                        inicio: PontoPlanta::novo(a.0, a.1),
                        fim: PontoPlanta::novo(b.0, b.1),
                        espessura: 150.0,
                        altura: 2800.0,
                        lado_referencia: LadoReferencia::Centro,
                        material_face_esquerda: None,
                        material_face_direita: None,
                        fase: Fase::Existente,
                        etiquetas: vec![],
                    });
                }
                Ok(())
            })
            .unwrap();
        projeto
    }

    /// Um retângulo de 4 000 x 3 000 mm de paredes (eixo), fechado.
    fn retangulo_de_paredes() -> Vec<Trecho> {
        vec![
            ((0.0, 0.0), (4000.0, 0.0)),
            ((4000.0, 0.0), (4000.0, 3000.0)),
            ((4000.0, 3000.0), (0.0, 3000.0)),
            ((0.0, 3000.0), (0.0, 0.0)),
        ]
    }

    /// S5 (2ª revisão): mais paredes que o teto da vista não saem da conta em silêncio. Sem cômodo para somar, a
    /// área do nível fica A DEFINIR, com aviso que diz o corte.
    #[test]
    fn s5_corte_de_paredes_nao_sai_em_silencio() {
        let projeto = projeto_com_paredes(&retangulo_de_paredes());
        let limites = LimitesDaVista {
            max_paredes: 3,
            ..LimitesDaVista::default()
        };
        let (area, avisos) = area_construida_com_limites(&projeto, &limites);
        assert_eq!(area, None, "o corte saiu com uma área");
        assert!(
            avisos.iter().any(|a| a.contains("paredes demais")),
            "o corte saiu sem aviso: {avisos:?}"
        );
    }

    /// S5 (2ª revisão): o limite de trabalho da união tem aviso próprio, que não diz "não tem parede". Sem cômodo, a
    /// área fica A DEFINIR.
    #[test]
    fn s5_limite_de_trabalho_tem_aviso_proprio() {
        let projeto = projeto_com_paredes(&retangulo_de_paredes());
        let limites = LimitesDaVista {
            max_trabalho: 1,
            ..LimitesDaVista::default()
        };
        let (area, avisos) = area_construida_com_limites(&projeto, &limites);
        assert_eq!(area, None);
        assert!(
            avisos.iter().any(|a| a.contains("limite de cálculo")),
            "sem aviso do limite: {avisos:?}"
        );
        assert!(
            !avisos.iter().any(|a| a.contains("não tem parede")),
            "o aviso do limite diz «não tem parede»: {avisos:?}"
        );
    }
}
