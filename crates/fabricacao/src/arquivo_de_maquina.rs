//! O arquivo de máquina (`.axmaq`): o cadastro de uma CNC, com o dialeto do G-code, para instalar em
//! outro computador.
//!
//! São só dados em JSON: medidas, ferramentas e modelos de linha. Nada do arquivo é executado.
//!
//! Ao ler, o cadastro passa pela mesma validação do perfil e por um **autoteste**: o programa monta uma
//! peça de prova, escreve o G-code dela com os modelos do arquivo e o relê com o conferidor
//! independente. Se o arquivo traz `exemplo_de_saida`, o texto gerado tem de ser igual a ele, linha a
//! linha, fora os comentários e as linhas vazias (o cabeçalho pode mudar de um programa para outro sem
//! mudar o que a máquina faz): assim o arquivo prova, na hora de instalar, que este programa ainda gera para a máquina o que
//! gerava quando alguém a testou.
//!
//! Uma máquina de exemplo (`maquina.de_exemplo`) é lida como as outras, e a marca vem junto: o G-code
//! dela não sai (`PF005`).
//!
//! O autoteste prova que o texto diz o que se pediu, não que a máquina o entende: isso só a máquina diz.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::conferidor::sem_comentarios;
use crate::gcode::Programa;
use crate::maquina::{
    ConfigCorte, ConfigGcode, ConfigMaquina, EixoDaMesa, Ferramenta, TipoFerramenta,
    altura_segura_baixa, validar,
};
use crate::saida_gcode::{Falha, escrever_e_conferir};
use crate::trajetoria::{Movimento, Operacao, TipoDeOperacao};

/// O valor do campo `tipo`: diz que o JSON é um arquivo de máquina, e não um perfil.
pub const TIPO_DO_ARQUIVO: &str = "axiordos_maquina";
/// A versão que este programa escreve, e a maior que ele lê.
pub const VERSAO_DO_ARQUIVO: u64 = 1;
/// Maior arquivo aceito, em bytes (1 MB).
pub const TAMANHO_MAXIMO: usize = 1024 * 1024;
/// Maior nome, fabricante, modelo e comando, em caracteres.
pub const TEXTO_MAXIMO: usize = 80;
/// Maior texto de observações, em caracteres.
pub const OBSERVACOES_MAXIMO: usize = 1000;
/// Quantos problemas uma leitura mostra. Os outros viram um "e mais N".
pub const PROBLEMAS_MAXIMO: usize = 20;
/// Maior motivo de um JSON ruim, em caracteres: ele cita textos do arquivo, de qualquer tamanho.
pub const MOTIVO_DO_JSON_MAXIMO: usize = 300;

/// Chapa da peça de prova, em micrômetros: 400 x 300 x 18 mm.
const PROVA_COMPRIMENTO: i64 = 400_000;
const PROVA_LARGURA: i64 = 300_000;
const PROVA_ESPESSURA: i64 = 18_000;
/// Maior profundidade dos cortes da peça de prova, em micrômetros: 5 mm.
const PROVA_PROFUNDIDADE: i64 = 5_000;

/// Um arquivo de máquina.
#[derive(Clone, Debug, PartialEq)]
pub struct ArquivoDeMaquina {
    pub nome: String,
    pub fabricante: Option<String>,
    pub modelo: Option<String>,
    /// O comando numérico (o controlador) da máquina.
    pub comando: Option<String>,
    pub observacoes: Option<String>,
    pub maquina: ConfigMaquina,
    /// O G-code da peça de prova, linha a linha, como saía quando a máquina foi testada (ver
    /// [`ArquivoDeMaquina::gerar_exemplo`]). Na comparação não contam comentário nem linha vazia.
    pub exemplo_de_saida: Option<Vec<String>>,
    /// O que o conferidor não soube julgar no G-code da peça de prova (um M que ele não conhece, por
    /// exemplo), para mostrar a quem importa. A leitura preenche; não vai para o JSON.
    pub avisos: Vec<String>,
}

/// Por que o arquivo não é aceito.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ErroDoArquivo {
    /// Maior que [`TAMANHO_MAXIMO`].
    MuitoGrande,
    /// Não é JSON, ou tem campo a mais, a menos ou do tipo errado.
    Json(String),
    /// O `tipo` não é o de um arquivo de máquina.
    OutroTipo,
    /// A `versao` é maior que a deste programa.
    VersaoMaisNova(u64),
    /// A `versao` falta ou não é um número a partir de 1.
    VersaoInvalida,
    /// Os problemas dos textos e do cadastro, juntos: os [`PROBLEMAS_MAXIMO`] primeiros e, se há outros,
    /// um último item "e mais N".
    Problemas(Vec<String>),
    /// A chapa da peça de prova não cabe na mesa.
    MesaPequena,
    /// Nenhuma broca nem fresa de contorno: não há com que fazer a peça de prova.
    SemFerramentaDeProva,
    /// O gerador não escreveu a peça de prova.
    NaoGera(String),
    /// O conferidor recusou a peça de prova. `linha` é a do programa (0 = o programa todo) e `texto` o
    /// que está escrito nela.
    NaoConfere {
        linha: usize,
        texto: String,
        motivo: String,
    },
    /// O que o programa gera não é o `exemplo_de_saida`. `None` = um dos dois acabou antes.
    ExemploDiferente {
        linha: usize,
        esperada: Option<String>,
        gerada: Option<String>,
    },
}

impl fmt::Display for ErroDoArquivo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroDoArquivo::MuitoGrande => {
                write!(f, "o arquivo tem mais de 1 MB: não é um arquivo de máquina")
            }
            ErroDoArquivo::Json(motivo) => {
                write!(
                    f,
                    "o arquivo de máquina está estragado ou incompleto: {motivo}"
                )
            }
            ErroDoArquivo::OutroTipo => write!(
                f,
                "não é um arquivo de máquina: falta `\"tipo\": \"{TIPO_DO_ARQUIVO}\"`"
            ),
            ErroDoArquivo::VersaoMaisNova(versao) => write!(
                f,
                "o arquivo de máquina (versão {versao}) foi feito por um programa mais novo: atualize o programa"
            ),
            ErroDoArquivo::VersaoInvalida => {
                write!(
                    f,
                    "a `versao` do arquivo de máquina não é um número a partir de 1"
                )
            }
            ErroDoArquivo::Problemas(problemas) => {
                write!(
                    f,
                    "o arquivo de máquina tem problemas: {}",
                    problemas.join("; ")
                )
            }
            ErroDoArquivo::MesaPequena => write!(
                f,
                "a mesa é menor que a chapa da peça de prova (400 x 300 mm, com o comprimento no eixo do cadastro): não dá para testar o arquivo"
            ),
            ErroDoArquivo::SemFerramentaDeProva => write!(
                f,
                "a máquina não tem broca nem fresa de contorno: não dá para testar o arquivo"
            ),
            ErroDoArquivo::NaoGera(motivo) => {
                write!(f, "a peça de prova não sai com este cadastro: {motivo}")
            }
            ErroDoArquivo::NaoConfere {
                linha: 0, motivo, ..
            } => write!(f, "o G-code da peça de prova está errado: {motivo}"),
            ErroDoArquivo::NaoConfere { texto, motivo, .. } => write!(
                f,
                "o G-code da peça de prova está errado: {motivo} (a linha é `{texto}`)"
            ),
            ErroDoArquivo::ExemploDiferente {
                linha,
                esperada,
                gerada,
            } => write!(
                f,
                "este programa não gera mais o que gerava quando a máquina foi testada: a linha {linha} do exemplo é {}, e agora sai {}",
                linha_citada(esperada.as_deref()),
                linha_citada(gerada.as_deref())
            ),
        }
    }
}

impl std::error::Error for ErroDoArquivo {}

/// Uma linha do exemplo para a mensagem: ela vem do arquivo, então sai cortada e sem controle.
fn linha_citada(linha: Option<&str>) -> String {
    match linha {
        None => "(nenhuma)".to_owned(),
        Some(l) => {
            let curta: String = l
                .chars()
                .take(120)
                .map(|c| if c.is_control() { ' ' } else { c })
                .collect();
            format!("`{curta}`")
        }
    }
}

/// O motivo de um JSON ruim em até [`MOTIVO_DO_JSON_MAXIMO`] caracteres.
pub(crate) fn cortar(motivo: &str) -> String {
    if motivo.chars().count() <= MOTIVO_DO_JSON_MAXIMO {
        return motivo.to_owned();
    }
    let curto = motivo.chars().take(MOTIVO_DO_JSON_MAXIMO - 1);
    curto.chain(['…']).collect()
}

/// Só o começo do arquivo: um de versão mais nova pode ter campos que este programa não conhece, e a
/// resposta certa é "atualize", não "campo desconhecido".
#[derive(Deserialize)]
struct Cabecalho {
    #[serde(default)]
    tipo: serde_json::Value,
    #[serde(default)]
    versao: serde_json::Value,
}

/// O arquivo como está no JSON, na ordem em que é escrito.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct NoJson {
    tipo: String,
    versao: u64,
    nome: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    fabricante: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    modelo: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    comando: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    observacoes: Option<String>,
    maquina: ConfigMaquina,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    exemplo_de_saida: Option<Vec<String>>,
}

/// Lê, valida e testa um arquivo de máquina. Só devolve um arquivo que passou em tudo (ver o módulo).
pub fn ler_arquivo_de_maquina(bytes: &[u8]) -> Result<ArquivoDeMaquina, ErroDoArquivo> {
    if bytes.len() > TAMANHO_MAXIMO {
        return Err(ErroDoArquivo::MuitoGrande);
    }
    // Alguns editores do Windows põem a marca de ordem de bytes no começo.
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let json = |e: serde_json::Error| ErroDoArquivo::Json(cortar(&e.to_string()));
    let cabecalho: Cabecalho = serde_json::from_slice(bytes).map_err(json)?;
    if cabecalho.tipo.as_str() != Some(TIPO_DO_ARQUIVO) {
        return Err(ErroDoArquivo::OutroTipo);
    }
    match cabecalho.versao.as_u64() {
        None | Some(0) => return Err(ErroDoArquivo::VersaoInvalida),
        Some(versao) if versao > VERSAO_DO_ARQUIVO => {
            return Err(ErroDoArquivo::VersaoMaisNova(versao));
        }
        Some(_) => {}
    }
    let lido: NoJson = serde_json::from_slice(bytes).map_err(json)?;
    let mut arquivo = ArquivoDeMaquina {
        nome: lido.nome,
        fabricante: lido.fabricante,
        modelo: lido.modelo,
        comando: lido.comando,
        observacoes: lido.observacoes,
        maquina: lido.maquina,
        exemplo_de_saida: lido.exemplo_de_saida,
        avisos: Vec::new(),
    };
    let (gerado, avisos) = arquivo.provar()?;
    if let Some(esperado) = &arquivo.exemplo_de_saida {
        comparar_exemplo(esperado, &gerado)?;
    }
    arquivo.avisos = avisos;
    Ok(arquivo)
}

impl ArquivoDeMaquina {
    /// O arquivo em JSON (UTF-8), com o `exemplo_de_saida` que estiver nele: para gravar o de agora,
    /// ponha antes o resultado de [`gerar_exemplo`](Self::gerar_exemplo).
    pub fn para_json(&self) -> String {
        let no_json = NoJson {
            tipo: TIPO_DO_ARQUIVO.to_owned(),
            versao: VERSAO_DO_ARQUIVO,
            nome: self.nome.clone(),
            fabricante: self.fabricante.clone(),
            modelo: self.modelo.clone(),
            comando: self.comando.clone(),
            observacoes: self.observacoes.clone(),
            maquina: self.maquina.clone(),
            exemplo_de_saida: self.exemplo_de_saida.clone(),
        };
        // Só há textos, números e listas: a gravação em memória não tem como falhar. Se falhasse, o
        // texto vazio seria recusado na leitura.
        serde_json::to_string_pretty(&no_json).unwrap_or_default()
    }

    /// O G-code da peça de prova com este cadastro, linha a linha, já aceito pelo conferidor. Sai sem
    /// comentário e sem linha vazia, para servir de `exemplo_de_saida`.
    ///
    /// A peça é sempre a mesma: um furo com a primeira broca e um contorno com a primeira fresa de
    /// contorno (o que houver), numa chapa de 400 x 300 x 18 mm.
    pub fn gerar_exemplo(&self) -> Result<Vec<String>, ErroDoArquivo> {
        self.provar().map(|(linhas, _)| linhas)
    }

    /// O autoteste: as linhas do exemplo e os avisos do conferidor.
    fn provar(&self) -> Result<(Vec<String>, Vec<String>), ErroDoArquivo> {
        let problemas = self.problemas();
        // `problemas` já diz quando falta o `corte` ou o `gcode`: aqui eles existem.
        let (Some(corte), Some(config), true) = (
            self.maquina.corte.as_ref(),
            self.maquina.gcode.as_ref(),
            problemas.is_empty(),
        ) else {
            return Err(ErroDoArquivo::Problemas(problemas));
        };
        if !self.prova_cabe_na_mesa() {
            return Err(ErroDoArquivo::MesaPequena);
        }
        let operacoes = operacoes_da_prova(&self.maquina, corte);
        if operacoes.is_empty() {
            return Err(ErroDoArquivo::SemFerramentaDeProva);
        }
        self.texto_da_prova(&operacoes, config)
    }

    fn texto_da_prova(
        &self,
        operacoes: &[Operacao],
        config: &ConfigGcode,
    ) -> Result<(Vec<String>, Vec<String>), ErroDoArquivo> {
        let programa = Programa {
            operacoes,
            maquina: &self.maquina,
            config,
            comprimento: PROVA_COMPRIMENTO,
            largura: PROVA_LARGURA,
            espessura: PROVA_ESPESSURA,
            obra: "Peca de prova",
            material: "Chapa de prova",
            numero: 1,
            total: 1,
        };
        match escrever_e_conferir(&programa) {
            Ok((texto, conferido)) => Ok((
                texto.lines().filter_map(so_o_comando).collect(),
                conferido.avisos.into_iter().map(|a| a.mensagem).collect(),
            )),
            Err(Falha::Gerador(erro)) => Err(ErroDoArquivo::NaoGera(erro.to_string())),
            Err(Falha::Conferidor {
                texto,
                divergencias,
            }) => {
                let (linha, motivo) = divergencias
                    .into_iter()
                    .next()
                    .map_or((0, String::new()), |d| (d.linha, d.mensagem));
                let texto = linha
                    .checked_sub(1)
                    .and_then(|i| texto.lines().nth(i))
                    .unwrap_or("")
                    .to_owned();
                Err(ErroDoArquivo::NaoConfere {
                    linha,
                    texto,
                    motivo,
                })
            }
        }
    }

    /// Os problemas dos textos e do cadastro, até [`PROBLEMAS_MAXIMO`] e o "e mais N".
    fn problemas(&self) -> Vec<String> {
        let mut problemas = Vec::new();
        if self.nome.trim().is_empty() {
            problemas.push("nome: não pode ficar vazio".to_owned());
        }
        for (campo, texto, maximo, com_quebra) in [
            ("nome", Some(&self.nome), TEXTO_MAXIMO, false),
            ("fabricante", self.fabricante.as_ref(), TEXTO_MAXIMO, false),
            ("modelo", self.modelo.as_ref(), TEXTO_MAXIMO, false),
            ("comando", self.comando.as_ref(), TEXTO_MAXIMO, false),
            (
                "observacoes",
                self.observacoes.as_ref(),
                OBSERVACOES_MAXIMO,
                true,
            ),
        ] {
            let Some(texto) = texto else { continue };
            let tamanho = texto.chars().count();
            if tamanho > maximo {
                problemas.push(format!(
                    "{campo}: tem {tamanho} caracteres, e o limite é {maximo}"
                ));
            }
            let controle = |c: char| {
                (c.is_control() && !(com_quebra && c == '\n')) || c == '\u{2028}' || c == '\u{2029}'
            };
            if texto.chars().any(controle) {
                problemas.push(format!("{campo}: tem caractere de controle"));
            }
        }
        if self.maquina.corte.is_none() {
            problemas.push("maquina.corte: falta no cadastro".to_owned());
        }
        if self.maquina.gcode.is_none() {
            problemas.push("maquina.gcode: falta no cadastro".to_owned());
        }
        let mut erros = Vec::new();
        validar(&self.maquina, &mut erros);
        problemas.extend(erros.iter().map(ToString::to_string));
        // Piso da altura segura: o arquivo de fora não entra com altura entre zero e 2 mm.
        problemas.extend(altura_segura_baixa(&self.maquina.mesa).map(|e| e.to_string()));
        let a_mais = problemas.len().saturating_sub(PROBLEMAS_MAXIMO);
        if a_mais > 0 {
            problemas.truncate(PROBLEMAS_MAXIMO);
            problemas.push(format!("e mais {a_mais}"));
        }
        problemas
    }

    fn prova_cabe_na_mesa(&self) -> bool {
        let mesa = &self.maquina.mesa;
        let (no_x, no_y) = match mesa.comprimento_da_chapa_em {
            EixoDaMesa::X => (PROVA_COMPRIMENTO, PROVA_LARGURA),
            EixoDaMesa::Y => (PROVA_LARGURA, PROVA_COMPRIMENTO),
        };
        i64::from(mesa.tamanho_x.um()) >= no_x && i64::from(mesa.tamanho_y.um()) >= no_y
    }
}

/// A linha sem comentário e sem espaço nas pontas. `None` se não sobra nada. A linha que não se lê (um
/// parêntese que não fecha) fica como está.
fn so_o_comando(linha: &str) -> Option<String> {
    let comando = sem_comentarios(linha).unwrap_or_else(|_| linha.to_owned());
    let comando = comando.trim();
    (!comando.is_empty()).then(|| comando.to_owned())
}

/// Compara comando a comando; a primeira diferença recusa. A linha do erro é a do exemplo do arquivo.
fn comparar_exemplo(esperado: &[String], gerado: &[String]) -> Result<(), ErroDoArquivo> {
    let mut esperado_sem = esperado
        .iter()
        .enumerate()
        .filter_map(|(i, linha)| Some((i + 1, so_o_comando(linha)?)));
    let mut gerado = gerado.iter();
    loop {
        let (e, g) = (esperado_sem.next(), gerado.next());
        if e.is_none() && g.is_none() {
            return Ok(());
        }
        let linha = e.as_ref().map_or(esperado.len() + 1, |(linha, _)| *linha);
        let esperada = e.map(|(_, texto)| texto);
        if esperada.as_ref() != g {
            return Err(ErroDoArquivo::ExemploDiferente {
                linha,
                esperada,
                gerada: g.cloned(),
            });
        }
    }
}

/// A peça de prova: um furo com a primeira broca e um contorno com a primeira fresa de contorno.
fn operacoes_da_prova(maquina: &ConfigMaquina, corte: &ConfigCorte) -> Vec<Operacao> {
    let topo = i64::from(maquina.mesa.altura_segura.um());
    let broca = maquina
        .ferramentas
        .iter()
        .find(|f| f.tipo == TipoFerramenta::Broca);
    let furo = broca.map(|f| furo_de_prova(f, topo));
    let contorno = maquina
        .fresa_de_contorno()
        .map(|f| contorno_de_prova(f, corte, topo));
    furo.into_iter().chain(contorno).collect()
}

/// Até onde a ferramenta desce de uma vez na prova: 5 mm, ou menos se ela não alcança ou não aguenta.
fn profundidade_de_prova(f: &Ferramenta) -> i64 {
    [
        PROVA_ESPESSURA,
        i64::from(f.comprimento_util.um()),
        i64::from(f.profundidade_por_passada.um()),
    ]
    .into_iter()
    .fold(PROVA_PROFUNDIDADE, i64::min)
}

/// Um furo no ponto (100, 150) mm.
fn furo_de_prova(f: &Ferramenta, topo: i64) -> Operacao {
    let (x, y) = (100_000, 150_000);
    Operacao {
        tipo: TipoDeOperacao::Furo,
        ferramenta: f.posicao,
        peca: "PROVA".to_owned(),
        movimentos: vec![
            Movimento::Rapido { x, y, z: topo },
            Movimento::Corte {
                x,
                y,
                z: -profundidade_de_prova(f),
                avanco: f.avanco_de_entrada,
            },
            Movimento::Rapido { x, y, z: topo },
        ],
    }
}

/// Um retângulo de 150 x 100 mm, de (200, 100) a (350, 200), no sentido horário, com entrada em rampa.
/// Três cantos são redondos (arco horário) e um é côncavo (arco anti-horário): os dois modelos de arco
/// do cadastro são postos à prova.
fn contorno_de_prova(f: &Ferramenta, corte: &ConfigCorte, topo: i64) -> Operacao {
    let raio = 20_000;
    let (x0, y0, x1, y1) = (200_000, 100_000, 350_000, 200_000);
    // A rampa anda no lado de baixo, da direita para a esquerda. O lado tem 110 mm livres: se a rampa do
    // cadastro não cabe nele, a prova desce menos, para nunca descer mais inclinada que o cadastro.
    let (de, ate) = (x1 - raio, x0 + raio);
    let lado = de - ate;
    let passada = i64::from(f.profundidade_por_passada.um());
    let rampa = i64::from(corte.comprimento_da_rampa.um());
    let na_inclinacao = passada * lado / rampa.max(1);
    let fundo = -profundidade_de_prova(f).min(na_inclinacao.max(1));
    let reta = |x, y, avanco| Movimento::Corte {
        x,
        y,
        z: fundo,
        avanco,
    };
    let arco = |x, y, cx, cy, horario| Movimento::Arco {
        x,
        y,
        z: fundo,
        cx,
        cy,
        horario,
        avanco: f.avanco_de_corte,
    };
    let veloz = f.avanco_de_corte;
    Operacao {
        tipo: TipoDeOperacao::Contorno,
        ferramenta: f.posicao,
        peca: "PROVA".to_owned(),
        movimentos: vec![
            Movimento::Rapido {
                x: de,
                y: y0,
                z: topo,
            },
            Movimento::Corte {
                x: de,
                y: y0,
                z: 0,
                avanco: f.avanco_de_entrada,
            },
            reta(ate, y0, f.avanco_de_entrada),
            arco(x0, y0 + raio, x0 + raio, y0 + raio, true),
            reta(x0, y1 - raio, veloz),
            arco(x0 + raio, y1, x0 + raio, y1 - raio, true),
            reta(x1 - raio, y1, veloz),
            // O canto côncavo: o centro é o próprio canto do retângulo.
            arco(x1, y1 - raio, x1, y1, false),
            reta(x1, y0 + raio, veloz),
            arco(de, y0, x1 - raio, y0 + raio, true),
            // A rampa refeita no fundo, para não sobrar cunha.
            reta(ate, y0, veloz),
            Movimento::Rapido {
                x: ate,
                y: y0,
                z: topo,
            },
        ],
    }
}
