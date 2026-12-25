//! Perfil de máquina: o cadastro da mesa, das ferramentas e da troca automática de uma máquina
//! CNC (o campo [`Perfil::maquina`](crate::perfil::Perfil)).
//!
//! Quem lê estes dados: o arranjo livre do plano de corte (o diâmetro da fresa de contorno, ver
//! [`ConfigMaquina::fresa_de_contorno`]), a trajetória ([`crate::trajetoria`]: mesa, ferramentas e
//! [`ConfigCorte`]) e o G-code ([`crate::saida_gcode`]: também o [`ConfigGcode`]). O arquivo `.axmaq`
//! ([`crate::arquivo_de_maquina`]) leva este cadastro de um computador a outro.
//!
//! # Relação com a usinagem do perfil
//!
//! O perfil tem dois cadastros de usinagem, e nenhum substitui o outro por enquanto:
//!
//! - `usinagem.brocas`, `usinagem.profundidade_maxima` e `usinagem.alivio_de_canto` (em
//!   [`ConfigUsinagem`](crate::perfil::ConfigUsinagem)) continuam mandando no DXF por peça e nas
//!   travas `FB004` e `FB005`. Nada deste módulo muda essas saídas;
//! - `maquina` descreve a máquina (mesa, ferramentas, magazine). O DXF por peça e as travas dele não
//!   o consultam.
//!
//! Por isso um perfil pode ter uma broca em `usinagem.brocas` que não está em
//! `maquina.ferramentas`: a lista e o DXF saem, e a trajetória diz `FB020` se nenhuma ferramenta
//! serve ao furo.
//!
//! # Unidades e limites
//!
//! Medidas em [`Medida`] (micrômetros, gravadas em mm no JSON). Avanço em mm/min, rotação em rpm.
//! Os limites que a validação aceita estão nas constantes deste módulo; quem passa deles está
//! quase sempre com engano de unidade.

use modelo::Medida;
use serde::{Deserialize, Serialize};

use crate::perfil::{Canto, ErroPerfil};

/// Maior curso útil da mesa, em mm (no X ou no Y).
pub const MESA_MAXIMA_MM: f64 = 20_000.0;
/// Maior altura segura acima do topo da chapa, em mm.
pub const ALTURA_SEGURA_MAXIMA_MM: f64 = 500.0;
/// Menor altura segura, em milímetros, para o arquivo de fora. Quem escreve em metros (0,015) teria o
/// movimento rápido encostado na chapa. Só vale acima de zero: zero e negativo são de `validar`.
pub(crate) const ALTURA_SEGURA_MINIMA_MM: f64 = 2.0;
/// Maior entrada da ferramenta na mesa de sacrifício, em mm. Acima disso é engano de unidade.
pub const ENTRADA_MAXIMA_NA_MESA_MM: f64 = 5.0;
/// Maior diâmetro de ferramenta, em mm.
pub const DIAMETRO_MAXIMO_MM: f64 = 200.0;
/// Maior comprimento útil de ferramenta, em mm.
pub const COMPRIMENTO_UTIL_MAXIMO_MM: f64 = 500.0;
/// Maior avanço, em mm/min.
pub const AVANCO_MAXIMO: u32 = 100_000;
/// Maior rotação, em rotações por minuto.
pub const ROTACAO_MAXIMA: u32 = 60_000;
/// Maior nome de ferramenta, em caracteres.
pub const NOME_MAXIMO_FERRAMENTA: usize = 40;

/// Cadastro da máquina CNC: a mesa, o magazine e as ferramentas.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConfigMaquina {
    pub mesa: Mesa,
    /// Troca automática de ferramenta (magazine). Falso = o operador troca à mão.
    pub troca_automatica: bool,
    /// Em ordem de preferência: a primeira que serve é a usada.
    pub ferramentas: Vec<Ferramenta>,
    /// Como a fresa corta a chapa (ver [`crate::trajetoria`]). Ausente = sem trajetória: o programa
    /// não inventa valores para isso.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub corte: Option<ConfigCorte>,
    /// Dialeto do G-code desta máquina (ver [`crate::gcode`]). Ausente = a máquina não gera G-code.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gcode: Option<ConfigGcode>,
    /// Máquina de exemplo: as velocidades e alturas são inventadas, e o G-code nunca sai (`PF005`, em
    /// [`crate::saida_gcode`]). Vai junto na cópia do perfil, na troca de máquina e no `.axmaq`; só
    /// sai editando o arquivo. Não é escrito quando falso.
    #[serde(default, skip_serializing_if = "nao")]
    pub de_exemplo: bool,
}

/// Maior distância horizontal da rampa de entrada, em mm.
pub const COMPRIMENTO_DA_RAMPA_MAXIMO_MM: f64 = 500.0;
/// Menor passo lateral da varredura, em % do diâmetro da fresa.
pub const PASSO_LATERAL_MINIMO: u8 = 5;
/// Maior passo lateral da varredura, em % do diâmetro da fresa: acima disso sobra miolo.
pub const PASSO_LATERAL_MAXIMO: u8 = 50;
/// Maior pele, em mm.
pub const PELE_MAXIMA_MM: f64 = 5.0;
/// Menor passada por passada da ferramenta, em mm: abaixo disso a varredura faz milhões de movimentos.
pub const PROFUNDIDADE_POR_PASSADA_MINIMA_MM: f64 = 0.1;

/// Como a fresa corta: a parte do cadastro que a trajetória lê (ver [`crate::trajetoria`]).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConfigCorte {
    /// Quanto o corte passante desce além do fundo da chapa. De 0 até `mesa.entrada_maxima_na_mesa`.
    pub passar_da_chapa: Medida,
    /// Distância horizontal em que a fresa desce uma passada inteira, andando sobre o próprio
    /// caminho. Mais que zero, até 500 mm.
    pub comprimento_da_rampa: Medida,
    /// Passo entre voltas da varredura, em % do diâmetro: de 5 a 50 (acima de 50 pode sobrar
    /// miolo sem cortar).
    pub passo_lateral: u8,
    pub sentido: SentidoDoCorte,
    /// Peça (ou miolo de recorte) com área menor que esta é pequena: o vácuo segura pouco. Em
    /// cm²; zero = nenhuma peça é pequena.
    pub area_da_peca_pequena: u32,
    /// Fundo que fica na primeira passagem do contorno da peça pequena e sai numa volta final
    /// leve. Zero = sem pele; até 5 mm.
    pub pele: Medida,
}

/// Sentido de corte, visto de cima com a fresa girando no sentido horário (M3). Concordante: o
/// contorno externo anda no sentido horário e o corte interno no anti-horário; discordante, o
/// contrário.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SentidoDoCorte {
    Concordante,
    Discordante,
}

/// A mesa da máquina e onde ficam o zero e o comprimento da chapa.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mesa {
    /// Curso útil ao longo do X da máquina.
    pub tamanho_x: Medida,
    /// Curso útil ao longo do Y da máquina.
    pub tamanho_y: Medida,
    /// Canto da mesa onde fica o zero. A mesa é vista de cima, com o X da máquina para a direita
    /// e o Y para o fundo (para cima no desenho); isso nunca muda, então o programa nunca espelha
    /// a chapa. Com zero no canto inferior esquerdo toda coordenada é positiva; no inferior
    /// direito o X fica negativo; no superior esquerdo o Y fica negativo; no superior direito,
    /// os dois. Não é a `usinagem.origem` do DXF por peça, que mede a partir do canto da peça e
    /// pode espelhar o desenho.
    pub origem: Canto,
    /// Eixo da mesa ao longo do qual corre o comprimento da chapa. `y` gira a chapa 90 graus no
    /// sentido anti-horário sobre a mesa (vista de cima): é um giro da chapa, os eixos da máquina
    /// não trocam de lugar. Ausente no JSON vale `x`.
    #[serde(default)]
    pub comprimento_da_chapa_em: EixoDaMesa,
    /// Altura do zero do Z: topo da chapa ou face da mesa de sacrifício.
    pub zero_z: ZeroZ,
    /// Altura, acima do topo da chapa, em que a ferramenta anda rápido sem tocar em nada.
    pub altura_segura: Medida,
    /// Quanto a ferramenta pode entrar na mesa de sacrifício ao cortar passante. Zero = nada.
    pub entrada_maxima_na_mesa: Medida,
}

/// Eixo da mesa: X ou Y.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EixoDaMesa {
    #[default]
    X,
    Y,
}

/// Altura do zero do Z.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ZeroZ {
    /// Zero no topo da chapa.
    TopoDaChapa,
    /// Zero na face da mesa de sacrifício.
    MesaDeSacrificio,
}

/// Uma ferramenta cadastrada: broca ou fresa, com as velocidades que a máquina usa.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ferramenta {
    /// Posição no magazine (T1 = 1), ou número que o operador reconhece sem troca automática.
    pub posicao: u32,
    pub nome: String,
    pub tipo: TipoFerramenta,
    pub diametro: Medida,
    /// Comprimento que corta: a maior profundidade que a ferramenta alcança.
    pub comprimento_util: Medida,
    pub profundidade_por_passada: Medida,
    /// mm/min (inteiro). Velocidade ao entrar no material. Na broca é com este avanço que ela
    /// desce (furação).
    pub avanco_de_entrada: u32,
    /// mm/min (inteiro). Velocidade de corte. A broca não usa este campo: ela desce com
    /// `avanco_de_entrada`.
    pub avanco_de_corte: u32,
    /// Rotações por minuto.
    pub rotacao: u32,
    /// Para que a fresa serve; vazio = tudo. Broca só faz furo e não usa este campo.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub usos: Vec<UsoDaFresa>,
}

/// Tipo de ferramenta.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TipoFerramenta {
    Broca,
    Fresa,
}

/// Para que uma fresa serve.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UsoDaFresa {
    Contorno,
    Rasgo,
    Rebaixo,
    Furo,
}

impl ConfigMaquina {
    /// A broca de diâmetro exatamente igual, a primeira da lista. `None` se não há.
    pub fn broca_para(&self, diametro: Medida) -> Option<&Ferramenta> {
        self.ferramentas
            .iter()
            .find(|f| f.tipo == TipoFerramenta::Broca && f.diametro == diametro)
    }

    /// As fresas que servem ao `uso`, na ordem da lista. Fresa sem `usos` serve a tudo.
    /// Brocas nunca aparecem aqui.
    pub fn fresas_para(&self, uso: UsoDaFresa) -> impl Iterator<Item = &Ferramenta> {
        self.ferramentas.iter().filter(move |f| {
            f.tipo == TipoFerramenta::Fresa && (f.usos.is_empty() || f.usos.contains(&uso))
        })
    }

    /// A fresa de contorno: a primeira de [`fresas_para`](Self::fresas_para) com
    /// [`UsoDaFresa::Contorno`]. `None` se a máquina não tem nenhuma (uma furadeira só tem brocas).
    pub fn fresa_de_contorno(&self) -> Option<&Ferramenta> {
        self.fresas_para(UsoDaFresa::Contorno).next()
    }

    /// A máquina do perfil de fábrica "CNC de exemplo". **Os números são inventados**: são plausíveis
    /// para MDF, para o caminho da fresa parecer o de uma router comum, mas não vêm de fabricante, de
    /// tabela nem de teste. Por isso ela leva a marca `de_exemplo`, e o G-code não sai.
    pub(crate) fn exemplo() -> ConfigMaquina {
        let mm = |v: i32| Medida::de_um(v * 1_000);
        let ferramenta =
            |posicao, nome: &str, tipo, diametro, passada, entrada, corte, rotacao| Ferramenta {
                posicao,
                nome: nome.to_owned(),
                tipo,
                diametro: mm(diametro),
                comprimento_util: mm(30),
                profundidade_por_passada: mm(passada),
                avanco_de_entrada: entrada,
                avanco_de_corte: corte,
                rotacao,
                usos: Vec::new(),
            };
        let fresa = |posicao, nome: &str, diametro, usos: &[UsoDaFresa]| Ferramenta {
            usos: usos.to_vec(),
            ..ferramenta(
                posicao,
                nome,
                TipoFerramenta::Fresa,
                diametro,
                6,
                2_000,
                6_000,
                18_000,
            )
        };
        let broca = |posicao, nome: &str, diametro, entrada, rotacao| {
            ferramenta(
                posicao,
                nome,
                TipoFerramenta::Broca,
                diametro,
                30,
                entrada,
                entrada,
                rotacao,
            )
        };
        ConfigMaquina {
            mesa: Mesa {
                tamanho_x: mm(2_850),
                tamanho_y: mm(1_950),
                origem: Canto::InferiorEsquerdo,
                comprimento_da_chapa_em: EixoDaMesa::X,
                zero_z: ZeroZ::TopoDaChapa,
                altura_segura: mm(15),
                entrada_maxima_na_mesa: Medida::de_um(500),
            },
            troca_automatica: true,
            ferramentas: vec![
                fresa(1, "Fresa 6 de contorno", 6, &[UsoDaFresa::Contorno]),
                fresa(
                    2,
                    "Fresa 5 de rasgo e furo",
                    5,
                    &[UsoDaFresa::Rasgo, UsoDaFresa::Rebaixo, UsoDaFresa::Furo],
                ),
                broca(3, "Broca 3", 3, 1_500, 4_500),
                broca(4, "Broca 5", 5, 1_500, 4_500),
                broca(5, "Broca 8", 8, 1_500, 4_500),
                broca(6, "Broca 15", 15, 1_000, 4_000),
                broca(7, "Broca 35 de dobradiça", 35, 600, 3_000),
            ],
            corte: Some(ConfigCorte {
                passar_da_chapa: Medida::de_um(300),
                comprimento_da_rampa: mm(40),
                passo_lateral: 40,
                sentido: SentidoDoCorte::Concordante,
                area_da_peca_pequena: 600,
                pele: mm(1),
            }),
            gcode: Some(ConfigGcode::generico()),
            de_exemplo: true,
        }
    }
}

/// Maior linha de um modelo de G-code, em caracteres.
pub const LINHA_GCODE_MAXIMA: usize = 120;
/// Mais linhas que uma lista de modelo (`inicio`, `troca`, `fim_da_ferramenta` ou `fim`) pode ter.
pub const LINHAS_POR_LISTA_MAXIMO: usize = 100;
/// Maior extensão do arquivo de G-code, em caracteres.
pub const EXTENSAO_GCODE_MAXIMA: usize = 8;

/// Dialeto do G-code da máquina: cada linha é um modelo com variáveis entre chaves, e o gerador
/// (ver [`crate::gcode`]) só troca as variáveis pelos números. Nenhum texto do projeto entra num
/// modelo.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConfigGcode {
    /// Extensão do arquivo, sem ponto: de 1 a 8 caracteres `a-z 0-9`.
    pub extensao: String,
    pub fim_de_linha: FimDeLinha,
    /// Casas depois do ponto nos números: 2 ou 3.
    pub casas_decimais: u8,
    pub arcos: ModoDosArcos,
    pub comentarios: EstiloDeComentario,
    /// Altura das viagens longas, acima do topo da chapa como a `altura_segura` da mesa, e nunca menor
    /// que ela: até o primeiro corte depois de cada troca, e do último corte até a troca seguinte ou o
    /// fim. Nessas viagens a ferramenta passa por cima de batente, pinça e magazine, que a altura segura
    /// (medida só sobre a chapa) não conhece.
    pub altura_de_troca: Medida,
    /// A palavra T sozinha já troca a ferramenta, sem M6. Não é escrito quando falso.
    #[serde(default, skip_serializing_if = "nao")]
    pub troca_so_com_t: bool,
    /// Linhas antes do programa. Se a primeira é `%`, ela sai antes dos comentários; em qualquer outro
    /// lugar a linha `%` é recusada (menos no fim do `fim`), porque há comandos que param de ler o
    /// arquivo nela.
    pub inicio: Vec<String>,
    /// Troca de ferramenta: precisa de `{t}` e `{rpm}` em alguma linha.
    pub troca: Vec<String>,
    pub fim_da_ferramenta: Vec<String>,
    /// Linhas do fim do programa: precisa de pelo menos uma. A última pode ser `%`, depois do M30 (ou
    /// M2): alguns comandos a pedem para fechar o arquivo.
    pub fim: Vec<String>,
    pub rapido_z: String,
    pub rapido_xy: String,
    pub corte: String,
    pub arco_horario: String,
    pub arco_anti_horario: String,
}

/// Fim de linha do arquivo de G-code.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FimDeLinha {
    /// Retorno de carro e avanço de linha.
    Crlf,
    /// Só avanço de linha.
    Lf,
}

/// Como os arcos vão para o programa.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModoDosArcos {
    /// Arco de verdade (G2/G3) com o centro em I e J, a partir do ponto inicial.
    CentroRelativo,
    /// O arco vira uma sequência de retas, sem G2/G3.
    SoRetas,
}

/// Como os comentários saem no programa.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EstiloDeComentario {
    /// `(texto)`.
    Parenteses,
    /// `; texto`.
    PontoEVirgula,
    /// Nenhum comentário.
    Nenhum,
}

fn nao(valor: &bool) -> bool {
    !*valor
}

impl ConfigGcode {
    /// Ponto de partida genérico, marcado "não validado": não é o dialeto de nenhum fabricante, e
    /// só vira programa de máquina depois de testado no ar e em material de sacrifício.
    ///
    /// O `inicio` diz tudo o que o programa anterior pode ter deixado ligado, até o fuso (`M5`). A
    /// origem (`G54` a `G59`) não entra: vale a que estiver ativa na máquina.
    ///
    /// O `G43` (compensação do comprimento da ferramenta) fica porque, quando a máquina precisa dele e
    /// ele falta, a ponta vai à altura errada. Onde ele não é conhecido, a máquina costuma parar com
    /// alarme, mas isso depende do comando. Ele também exige a tabela H preenchida: com o H vazio ou
    /// velho, a ponta vai à altura errada, para baixo ou para cima. Sem troca automática, com o Z zerado
    /// na própria ferramenta, a linha do `G43` deve sair do modelo.
    ///
    /// A altura de troca (50 mm) é um palpite: o programa não conhece o curso do Z da máquina.
    ///
    /// A espera do fuso até pegar rotação (`G4`) não entra aqui: a unidade do `P` muda de comando
    /// para comando, então ela tem de ser posta no modelo da máquina.
    pub fn generico() -> ConfigGcode {
        fn linhas(itens: &[&str]) -> Vec<String> {
            itens.iter().map(|item| (*item).to_owned()).collect()
        }
        ConfigGcode {
            extensao: "nc".to_owned(),
            fim_de_linha: FimDeLinha::Crlf,
            casas_decimais: 3,
            arcos: ModoDosArcos::CentroRelativo,
            comentarios: EstiloDeComentario::Parenteses,
            altura_de_troca: Medida::de_um(50_000),
            troca_so_com_t: false,
            inicio: linhas(&["G21", "G17", "G90", "G94", "G40", "G49", "G80", "M5"]),
            troca: linhas(&["M6 T{t}", "G43 H{t}", "S{rpm} M3"]),
            fim_da_ferramenta: linhas(&["M5"]),
            fim: linhas(&["G0 X0 Y0", "M30"]),
            rapido_z: "G0 Z{z}".to_owned(),
            rapido_xy: "G0 X{x} Y{y}".to_owned(),
            corte: "G1 X{x} Y{y} Z{z} F{f}".to_owned(),
            arco_horario: "G2 X{x} Y{y} Z{z} I{i} J{j} F{f}".to_owned(),
            arco_anti_horario: "G3 X{x} Y{y} Z{z} I{i} J{j} F{f}".to_owned(),
        }
    }
}

/// Variáveis aceitas nas linhas de início, fim e fim da ferramenta.
const VARS_SEQUENCIA: &[&str] = &["z_seguro", "z_de_troca", "espessura"];
/// Variáveis aceitas na troca: as de sequência, mais a ferramenta e a rotação.
const VARS_TROCA: &[&str] = &["z_seguro", "z_de_troca", "espessura", "t", "rpm"];

/// Uma variável `{nome}` de um modelo, e o caractere que vem logo antes dela.
#[derive(Clone, Debug, PartialEq, Eq)]
struct VariavelDoModelo {
    nome: String,
    antes: Option<char>,
}

/// As letras de endereço em que a variável pode entrar. Vazio = em qualquer lugar.
fn letras_da_variavel(nome: &str) -> &'static [char] {
    match nome {
        "x" => &['X'],
        "y" => &['Y'],
        "z" | "z_seguro" | "z_de_troca" => &['Z'],
        "i" => &['I'],
        "j" => &['J'],
        "f" => &['F'],
        "t" => &['T', 'H'],
        "rpm" => &['S'],
        _ => &[],
    }
}

/// As variáveis `{nome}` de um modelo, na ordem. Erro se alguma chave está mal fechada.
fn variaveis_do_modelo(modelo: &str) -> Result<Vec<VariavelDoModelo>, String> {
    let mut nomes = Vec::new();
    let mut atual: Option<VariavelDoModelo> = None;
    let mut antes = None;
    for c in modelo.chars() {
        if let Some(variavel) = atual.as_mut() {
            match c {
                '}' => {
                    nomes.push(variavel.clone());
                    atual = None;
                }
                '{' => return Err("chave `{` dentro de outra chave".to_owned()),
                _ => variavel.nome.push(c),
            }
        } else {
            match c {
                '{' => {
                    atual = Some(VariavelDoModelo {
                        nome: String::new(),
                        antes,
                    });
                }
                '}' => return Err("chave `}` sem `{` antes".to_owned()),
                _ => {}
            }
        }
        antes = Some(c);
    }
    if atual.is_some() {
        return Err("chave `{` sem `}`".to_owned());
    }
    Ok(nomes)
}

/// Confere uma linha de modelo: caracteres, tamanho, variáveis aceitas e a letra de cada uma. Devolve
/// os nomes das variáveis achadas, ou `None` quando a linha é comprida demais (aí não se confere mais
/// nada nela) ou a chave está mal fechada.
fn conferir_linha(
    campo: &str,
    modelo: &str,
    aceitas: &[&str],
    erros: &mut Vec<ErroPerfil>,
) -> Option<Vec<String>> {
    let tamanho = modelo.chars().count();
    if tamanho > LINHA_GCODE_MAXIMA {
        erros.push(erro(
            campo,
            format!("a linha tem {tamanho} caracteres: use até {LINHA_GCODE_MAXIMA}"),
        ));
        return None;
    }
    if !modelo.bytes().all(|b| (0x20..=0x7E).contains(&b)) {
        erros.push(erro(
            campo,
            "use só caracteres ASCII imprimíveis: sem acento, tabulação ou quebra de linha",
        ));
    }
    let variaveis = match variaveis_do_modelo(modelo) {
        Ok(variaveis) => variaveis,
        Err(motivo) => {
            erros.push(erro(campo, motivo));
            return None;
        }
    };
    let permitidas: Vec<String> = aceitas.iter().map(|v| format!("{{{v}}}")).collect();
    for VariavelDoModelo { nome, antes } in &variaveis {
        if !aceitas.contains(&nome.as_str()) {
            erros.push(erro(
                campo,
                format!(
                    "variável `{{{nome}}}` desconhecida neste campo: use {}",
                    permitidas.join(" ")
                ),
            ));
            continue;
        }
        // Sem a letra colada, o número sairia grudado em outro (`X{x}{y}`) ou solto na linha, e a
        // máquina leria outra medida.
        let letras = letras_da_variavel(nome);
        let na_letra = antes.is_some_and(|c| letras.contains(&c.to_ascii_uppercase()));
        if !letras.is_empty() && !na_letra {
            let letras: Vec<String> = letras.iter().map(char::to_string).collect();
            erros.push(erro(
                campo,
                format!(
                    "a variável `{{{nome}}}` tem de vir logo depois da letra {}, sem espaço",
                    letras.join(" ou ")
                ),
            ));
        }
    }
    Some(variaveis.into_iter().map(|v| v.nome).collect())
}

/// Confere um modelo de um movimento: cada variável dele aparece exatamente uma vez.
fn conferir_movimento(campo: &str, modelo: &str, exigidas: &[&str], erros: &mut Vec<ErroPerfil>) {
    let Some(nomes) = conferir_linha(campo, modelo, exigidas, erros) else {
        return;
    };
    for exigida in exigidas {
        let vezes = nomes.iter().filter(|n| n.as_str() == *exigida).count();
        if vezes != 1 {
            erros.push(erro(
                campo,
                format!("o modelo precisa de `{{{exigida}}}` exatamente uma vez (tem {vezes})"),
            ));
        }
    }
}

/// Confere as linhas de uma lista (`Vec`): cada uma pelo mesmo critério, e linha vazia é permitida.
/// Devolve as variáveis de todas as linhas, ou `None` quando a lista ou uma linha não foi lida inteira:
/// dali não se conclui que falta uma variável.
fn conferir_lista(
    campo: &str,
    linhas: &[String],
    aceitas: &[&str],
    erros: &mut Vec<ErroPerfil>,
) -> Option<Vec<String>> {
    if linhas.len() > LINHAS_POR_LISTA_MAXIMO {
        erros.push(erro(
            campo,
            format!(
                "a lista tem {} linhas: use até {LINHAS_POR_LISTA_MAXIMO}",
                linhas.len()
            ),
        ));
        return None;
    }
    let mut achadas = Some(Vec::new());
    for (i, linha) in linhas.iter().enumerate() {
        match conferir_linha(&format!("{campo}[{i}]"), linha, aceitas, erros) {
            Some(nomes) => {
                if let Some(achadas) = achadas.as_mut() {
                    achadas.extend(nomes);
                }
            }
            None => achadas = None,
        }
    }
    achadas
}

/// A linha tem M2 ou M30 fora de comentário: é onde o programa acaba.
fn acaba_o_programa(linha: &str) -> bool {
    let mut dentro = false;
    let mut comando = String::new();
    for c in linha.chars() {
        match c {
            '(' => dentro = true,
            ')' => dentro = false,
            ';' if !dentro => break,
            _ if dentro || c.is_whitespace() => {}
            _ => comando.push(c.to_ascii_uppercase()),
        }
    }
    comando.split('M').skip(1).any(|resto| {
        let numero: String = resto.chars().take_while(char::is_ascii_digit).collect();
        matches!(numero.trim_start_matches('0'), "2" | "30")
    })
}

/// Confere o dialeto do G-code (`maquina.gcode`): faixas, variáveis por campo, caracteres e tamanho
/// das linhas. A `mesa` dá a altura segura, abaixo da qual a de troca não pode ficar. Chamada por
/// [`validar`] e pelo gerador (ver [`crate::gcode`]).
pub(crate) fn validar_gcode(g: &ConfigGcode, mesa: &Mesa, erros: &mut Vec<ErroPerfil>) {
    let campo = |nome: &str| format!("maquina.gcode.{nome}");
    let extensao_ok = (1..=EXTENSAO_GCODE_MAXIMA).contains(&g.extensao.len())
        && g.extensao
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit());
    if !extensao_ok {
        erros.push(erro(
            &campo("extensao"),
            format!("use de 1 a {EXTENSAO_GCODE_MAXIMA} letras minúsculas ou dígitos, sem ponto"),
        ));
    }
    if !(2..=3).contains(&g.casas_decimais) {
        erros.push(erro(&campo("casas_decimais"), "use 2 ou 3 casas decimais"));
    }
    if g.altura_de_troca < mesa.altura_segura || g.altura_de_troca.mm() > ALTURA_SEGURA_MAXIMA_MM {
        erros.push(erro(
            &campo("altura_de_troca"),
            format!(
                "use da altura segura da mesa ({} mm) até {ALTURA_SEGURA_MAXIMA_MM} mm, acima do topo da chapa",
                mesa.altura_segura.mm()
            ),
        ));
    }
    conferir_lista(&campo("inicio"), &g.inicio, VARS_SEQUENCIA, erros);
    let troca = conferir_lista(&campo("troca"), &g.troca, VARS_TROCA, erros);
    if troca.is_some_and(|v| !["t", "rpm"].iter().all(|n| v.iter().any(|v| v == n))) {
        erros.push(erro(
            &campo("troca"),
            "a troca precisa de `{t}` e de `{rpm}` em alguma linha",
        ));
    }
    conferir_lista(
        &campo("fim_da_ferramenta"),
        &g.fim_da_ferramenta,
        VARS_SEQUENCIA,
        erros,
    );
    conferir_lista(&campo("fim"), &g.fim, VARS_SEQUENCIA, erros);
    if g.fim.iter().all(|linha| linha.trim().is_empty()) {
        erros.push(erro(&campo("fim"), "o fim precisa de pelo menos uma linha"));
    }
    for (nome, linhas) in [
        ("inicio", &g.inicio),
        ("troca", &g.troca),
        ("fim_da_ferramenta", &g.fim_da_ferramenta),
        ("fim", &g.fim),
    ] {
        // Lista comprida demais já é erro, e nada dela se confere.
        if linhas.len() > LINHAS_POR_LISTA_MAXIMO {
            continue;
        }
        for (i, linha) in linhas.iter().enumerate() {
            let na_abertura = nome == "inicio" && i == 0;
            let no_fecho = nome == "fim"
                && i + 1 == linhas.len()
                && linhas.iter().take(i).any(|antes| acaba_o_programa(antes));
            if linha.trim() == "%" && !(linha == "%" && (na_abertura || no_fecho)) {
                erros.push(erro(
                    &campo(&format!("{nome}[{i}]")),
                    "a linha `%` só pode ser a primeira do início ou a última do fim, depois do M30, e sem espaços",
                ));
            }
        }
    }
    conferir_movimento(&campo("rapido_z"), &g.rapido_z, &["z"], erros);
    conferir_movimento(&campo("rapido_xy"), &g.rapido_xy, &["x", "y"], erros);
    conferir_movimento(&campo("corte"), &g.corte, &["x", "y", "z", "f"], erros);
    conferir_movimento(
        &campo("arco_horario"),
        &g.arco_horario,
        &["x", "y", "z", "i", "j", "f"],
        erros,
    );
    conferir_movimento(
        &campo("arco_anti_horario"),
        &g.arco_anti_horario,
        &["x", "y", "z", "i", "j", "f"],
        erros,
    );
}

fn erro(campo: &str, mensagem: impl Into<String>) -> ErroPerfil {
    ErroPerfil {
        campo: campo.to_owned(),
        mensagem: mensagem.into(),
    }
}

/// Confere o cadastro da máquina e junta os problemas em `erros` (ver [`Perfil::validar`]).
/// Lista vazia = cadastro bom. Os campos vêm com o caminho completo (`maquina.mesa.tamanho_x`,
/// `maquina.ferramentas[2].diametro`).
pub(crate) fn validar(cfg: &ConfigMaquina, erros: &mut Vec<ErroPerfil>) {
    validar_mesa(&cfg.mesa, erros);
    if let Some(corte) = &cfg.corte {
        validar_corte(corte, &cfg.mesa, erros);
    }
    if let Some(gcode) = &cfg.gcode {
        validar_gcode(gcode, &cfg.mesa, erros);
    }
    if cfg.ferramentas.is_empty() {
        erros.push(erro(
            "maquina.ferramentas",
            "a máquina precisa de pelo menos uma ferramenta cadastrada",
        ));
    }
    let mut posicoes: Vec<u32> = Vec::new();
    for (i, f) in cfg.ferramentas.iter().enumerate() {
        validar_ferramenta(i, f, erros);
        if f.posicao >= 1 && posicoes.contains(&f.posicao) {
            erros.push(erro(
                &format!("maquina.ferramentas[{i}].posicao"),
                format!(
                    "a posição {} já é de outra ferramenta: cada posição serve a uma só",
                    f.posicao
                ),
            ));
        }
        posicoes.push(f.posicao);
    }
}

/// A altura segura baixa demais para o arquivo de fora: `Some` quando ela é maior que zero e menor que
/// [`ALTURA_SEGURA_MINIMA_MM`]. Zero e negativo ficam com `validar`, para não dar dois recados.
pub(crate) fn altura_segura_baixa(mesa: &Mesa) -> Option<ErroPerfil> {
    let altura = mesa.altura_segura.mm();
    (altura > 0.0 && altura < ALTURA_SEGURA_MINIMA_MM).then(|| {
        erro(
            "maquina.mesa.altura_segura",
            format!("tem {altura} mm, e o mínimo é {ALTURA_SEGURA_MINIMA_MM} mm"),
        )
    })
}

fn validar_mesa(m: &Mesa, erros: &mut Vec<ErroPerfil>) {
    for (campo, valor) in [("tamanho_x", m.tamanho_x), ("tamanho_y", m.tamanho_y)] {
        if !(valor.mm() > 0.0 && valor.mm() <= MESA_MAXIMA_MM) {
            erros.push(erro(
                &format!("maquina.mesa.{campo}"),
                format!("use mais que 0 e até {MESA_MAXIMA_MM} mm (curso útil da mesa)"),
            ));
        }
    }
    if !(m.altura_segura.mm() > 0.0 && m.altura_segura.mm() <= ALTURA_SEGURA_MAXIMA_MM) {
        erros.push(erro(
            "maquina.mesa.altura_segura",
            format!("use mais que 0 e até {ALTURA_SEGURA_MAXIMA_MM} mm, acima do topo da chapa"),
        ));
    }
    if !(0.0..=ENTRADA_MAXIMA_NA_MESA_MM).contains(&m.entrada_maxima_na_mesa.mm()) {
        erros.push(erro(
            "maquina.mesa.entrada_maxima_na_mesa",
            format!(
                "use de 0 a {ENTRADA_MAXIMA_NA_MESA_MM} mm (zero = a ferramenta não entra na mesa; \
                 mais que isso é engano de unidade)"
            ),
        ));
    }
}

fn validar_corte(c: &ConfigCorte, mesa: &Mesa, erros: &mut Vec<ErroPerfil>) {
    if c.passar_da_chapa.e_negativa() || c.passar_da_chapa > mesa.entrada_maxima_na_mesa {
        erros.push(erro(
            "maquina.corte.passar_da_chapa",
            format!(
                "use de 0 até a entrada máxima na mesa ({} mm): passar além disso bate na mesa",
                mesa.entrada_maxima_na_mesa.mm()
            ),
        ));
    }
    if !(c.comprimento_da_rampa.mm() > 0.0
        && c.comprimento_da_rampa.mm() <= COMPRIMENTO_DA_RAMPA_MAXIMO_MM)
    {
        erros.push(erro(
            "maquina.corte.comprimento_da_rampa",
            format!("use mais que 0 e até {COMPRIMENTO_DA_RAMPA_MAXIMO_MM} mm"),
        ));
    }
    if !(PASSO_LATERAL_MINIMO..=PASSO_LATERAL_MAXIMO).contains(&c.passo_lateral) {
        erros.push(erro(
            "maquina.corte.passo_lateral",
            format!(
                "use de {PASSO_LATERAL_MINIMO} a {PASSO_LATERAL_MAXIMO} (% do diâmetro da fresa)"
            ),
        ));
    }
    if !(0.0..=PELE_MAXIMA_MM).contains(&c.pele.mm()) {
        erros.push(erro(
            "maquina.corte.pele",
            format!("use de 0 (sem pele) a {PELE_MAXIMA_MM} mm"),
        ));
    }
}

fn validar_ferramenta(i: usize, f: &Ferramenta, erros: &mut Vec<ErroPerfil>) {
    let campo = |nome: &str| format!("maquina.ferramentas[{i}].{nome}");
    if f.posicao < 1 {
        erros.push(erro(&campo("posicao"), "a posição começa em 1 (T1 = 1)"));
    }
    validar_nome(&f.nome, &campo("nome"), erros);
    let faixa_mm = |valor: Medida, maximo: f64| valor.mm() > 0.0 && valor.mm() <= maximo;
    if !faixa_mm(f.diametro, DIAMETRO_MAXIMO_MM) {
        erros.push(erro(
            &campo("diametro"),
            format!("use mais que 0 e até {DIAMETRO_MAXIMO_MM} mm"),
        ));
    }
    if !faixa_mm(f.comprimento_util, COMPRIMENTO_UTIL_MAXIMO_MM) {
        erros.push(erro(
            &campo("comprimento_util"),
            format!("use mais que 0 e até {COMPRIMENTO_UTIL_MAXIMO_MM} mm"),
        ));
    }
    // A passada só se compara com o comprimento útil quando ele mesmo está na faixa.
    let comprimento_valido = faixa_mm(f.comprimento_util, COMPRIMENTO_UTIL_MAXIMO_MM);
    let passada_valida = f.profundidade_por_passada.mm() >= PROFUNDIDADE_POR_PASSADA_MINIMA_MM
        && (!comprimento_valido || f.profundidade_por_passada <= f.comprimento_util);
    if !passada_valida {
        erros.push(erro(
            &campo("profundidade_por_passada"),
            format!(
                "use de {PROFUNDIDADE_POR_PASSADA_MINIMA_MM} mm até o comprimento útil ({} mm): passada menor que isso faz a trajetória demorar e gerar milhões de movimentos",
                f.comprimento_util.mm()
            ),
        ));
    }
    for (nome, avanco) in [
        ("avanco_de_entrada", f.avanco_de_entrada),
        ("avanco_de_corte", f.avanco_de_corte),
    ] {
        if avanco == 0 || avanco > AVANCO_MAXIMO {
            erros.push(erro(
                &campo(nome),
                format!("use de 1 a {AVANCO_MAXIMO} mm/min"),
            ));
        }
    }
    // O avanço de entrada só se compara com o de corte quando os dois estão na faixa.
    let na_faixa = |a: u32| (1..=AVANCO_MAXIMO).contains(&a);
    if f.tipo == TipoFerramenta::Fresa
        && na_faixa(f.avanco_de_entrada)
        && na_faixa(f.avanco_de_corte)
        && f.avanco_de_entrada > f.avanco_de_corte
    {
        erros.push(erro(
            &campo("avanco_de_entrada"),
            format!(
                "o avanço de entrada ({} mm/min) passa do de corte ({} mm/min): a fresa entra \
                 mais devagar do que corta",
                f.avanco_de_entrada, f.avanco_de_corte
            ),
        ));
    }
    if f.rotacao == 0 || f.rotacao > ROTACAO_MAXIMA {
        erros.push(erro(
            &campo("rotacao"),
            format!("use de 1 a {ROTACAO_MAXIMA} rotações por minuto"),
        ));
    }
    if f.tipo == TipoFerramenta::Broca && !f.usos.is_empty() {
        erros.push(erro(
            &campo("usos"),
            "broca só faz furo e não tem usos: apague o campo usos",
        ));
    }
}

fn validar_nome(nome: &str, campo: &str, erros: &mut Vec<ErroPerfil>) {
    if nome.trim().is_empty() {
        erros.push(erro(campo, "o nome da ferramenta não pode ficar vazio"));
    } else if nome
        .chars()
        .any(|c| c.is_control() || c == '\u{2028}' || c == '\u{2029}')
    {
        erros.push(erro(
            campo,
            "o nome da ferramenta não pode ter quebra de linha nem caractere de controle",
        ));
    } else if nome.chars().count() > NOME_MAXIMO_FERRAMENTA {
        erros.push(erro(
            campo,
            format!(
                "o nome tem {} caracteres: use até {NOME_MAXIMO_FERRAMENTA}",
                nome.chars().count()
            ),
        ));
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn mm(v: f64) -> Medida {
        Medida::de_mm(v).expect("medida finita")
    }

    fn ferramenta(
        posicao: u32,
        tipo: TipoFerramenta,
        diametro: f64,
        usos: &[UsoDaFresa],
    ) -> Ferramenta {
        Ferramenta {
            posicao,
            nome: format!("F{posicao}"),
            tipo,
            diametro: mm(diametro),
            comprimento_util: mm(30.0),
            profundidade_por_passada: mm(5.0),
            avanco_de_entrada: 3_000,
            avanco_de_corte: 6_000,
            rotacao: 18_000,
            usos: usos.to_vec(),
        }
    }

    fn posicoes<'a>(it: impl Iterator<Item = &'a Ferramenta>) -> Vec<u32> {
        it.map(|f| f.posicao).collect()
    }

    fn maquina(ferramentas: Vec<Ferramenta>) -> ConfigMaquina {
        ConfigMaquina {
            mesa: Mesa {
                tamanho_x: mm(2_440.0),
                tamanho_y: mm(1_220.0),
                origem: Canto::InferiorEsquerdo,
                comprimento_da_chapa_em: EixoDaMesa::X,
                zero_z: ZeroZ::TopoDaChapa,
                altura_segura: mm(10.0),
                entrada_maxima_na_mesa: mm(0.0),
            },
            troca_automatica: true,
            ferramentas,
            corte: None,
            gcode: None,
            de_exemplo: false,
        }
    }

    #[test]
    fn broca_para_acha_o_diametro_exato_na_ordem_da_lista() {
        let m = maquina(vec![
            ferramenta(1, TipoFerramenta::Broca, 8.0, &[]),
            ferramenta(2, TipoFerramenta::Fresa, 8.0, &[]),
            ferramenta(3, TipoFerramenta::Broca, 8.0, &[]),
            ferramenta(4, TipoFerramenta::Broca, 35.0, &[]),
        ]);
        // Diâmetro exato, a primeira da lista; a fresa de 8 mm não é broca.
        assert_eq!(m.broca_para(mm(8.0)).map(|f| f.posicao), Some(1));
        assert_eq!(m.broca_para(mm(35.0)).map(|f| f.posicao), Some(4));
        assert_eq!(m.broca_para(mm(8.5)), None);
        assert_eq!(m.broca_para(mm(7.999)), None);
    }

    #[test]
    fn broca_para_nunca_devolve_fresa_mesmo_com_diametro_igual_e_antes() {
        let m = maquina(vec![
            ferramenta(1, TipoFerramenta::Fresa, 8.0, &[]),
            ferramenta(2, TipoFerramenta::Broca, 8.0, &[]),
        ]);
        assert_eq!(m.broca_para(mm(8.0)).map(|f| f.posicao), Some(2));
        let so_fresa = maquina(vec![ferramenta(1, TipoFerramenta::Fresa, 8.0, &[])]);
        assert_eq!(so_fresa.broca_para(mm(8.0)).map(|f| f.posicao), None);
    }

    #[test]
    fn fresas_para_respeita_os_usos_e_a_ordem() {
        let m = maquina(vec![
            ferramenta(1, TipoFerramenta::Fresa, 6.0, &[UsoDaFresa::Contorno]),
            ferramenta(2, TipoFerramenta::Fresa, 3.0, &[]),
            ferramenta(3, TipoFerramenta::Fresa, 12.0, &[UsoDaFresa::Rasgo]),
            ferramenta(4, TipoFerramenta::Broca, 8.0, &[]),
        ]);
        assert_eq!(posicoes(m.fresas_para(UsoDaFresa::Contorno)), [1, 2]);
        assert_eq!(posicoes(m.fresas_para(UsoDaFresa::Rasgo)), [2, 3]);
        assert_eq!(posicoes(m.fresas_para(UsoDaFresa::Furo)), [2]);
        assert_eq!(posicoes(m.fresas_para(UsoDaFresa::Rebaixo)), [2]);
    }

    #[test]
    fn broca_com_usos_nunca_serve_de_fresa() {
        // Broca não tem o que fazer no contorno, mesmo sem `usos` (o campo só vale para fresa).
        let m = maquina(vec![ferramenta(1, TipoFerramenta::Broca, 8.0, &[])]);
        assert_eq!(posicoes(m.fresas_para(UsoDaFresa::Furo)), Vec::<u32>::new());
        assert!(m.fresa_de_contorno().is_none());
    }

    #[test]
    fn fresa_de_contorno_e_a_primeira_que_serve_ao_contorno() {
        let m = maquina(vec![
            ferramenta(1, TipoFerramenta::Fresa, 12.0, &[UsoDaFresa::Rasgo]),
            ferramenta(2, TipoFerramenta::Fresa, 6.0, &[]),
            ferramenta(3, TipoFerramenta::Fresa, 4.0, &[UsoDaFresa::Contorno]),
        ]);
        // A de 12 mm é só para rasgo: a de contorno é a de 6 mm, a primeira que serve.
        assert_eq!(m.fresa_de_contorno().map(|f| f.posicao), Some(2));
        let so_rasgo = maquina(vec![ferramenta(
            1,
            TipoFerramenta::Fresa,
            12.0,
            &[UsoDaFresa::Rasgo],
        )]);
        assert!(so_rasgo.fresa_de_contorno().is_none());
    }

    #[test]
    fn usos_vazio_nao_e_escrito_no_json() {
        let f = ferramenta(1, TipoFerramenta::Fresa, 6.0, &[]);
        let json = serde_json::to_value(&f).expect("serializar");
        assert!(json.get("usos").is_none(), "{json}");
        let com_usos = ferramenta(2, TipoFerramenta::Fresa, 6.0, &[UsoDaFresa::Furo]);
        let json = serde_json::to_value(&com_usos).expect("serializar");
        assert_eq!(json["usos"], serde_json::json!(["furo"]));
    }

    fn um(v: i32) -> Medida {
        Medida::de_um(v)
    }

    fn base() -> ConfigMaquina {
        maquina(vec![ferramenta(1, TipoFerramenta::Fresa, 6.0, &[])])
    }

    fn campos_de(cfg: &ConfigMaquina) -> Vec<String> {
        let mut erros = Vec::new();
        validar(cfg, &mut erros);
        erros.into_iter().map(|e| e.campo).collect()
    }

    fn aceita(cfg: &ConfigMaquina) -> bool {
        campos_de(cfg).is_empty()
    }

    fn tem_campo(cfg: &ConfigMaquina, campo: &str) -> bool {
        campos_de(cfg).iter().any(|c| c == campo)
    }

    #[test]
    fn mesa_de_mais_de_zero_ate_20_mil_mm() {
        let mut c = base();
        c.mesa.tamanho_x = um(20_000_000);
        assert!(aceita(&c), "20 000 mm é o limite");
        c.mesa.tamanho_x = um(20_000_001);
        assert_eq!(campos_de(&c), ["maquina.mesa.tamanho_x"]);
        c.mesa.tamanho_x = um(0);
        assert_eq!(campos_de(&c), ["maquina.mesa.tamanho_x"]);
        c.mesa.tamanho_x = um(1);
        assert!(aceita(&c), "0,001 mm ainda é mais que zero");
        c.mesa.tamanho_y = um(20_000_000);
        assert!(aceita(&c));
        c.mesa.tamanho_y = um(20_000_001);
        assert_eq!(campos_de(&c), ["maquina.mesa.tamanho_y"]);
        c.mesa.tamanho_y = um(-5);
        assert_eq!(campos_de(&c), ["maquina.mesa.tamanho_y"]);
    }

    #[test]
    fn altura_segura_de_mais_de_zero_ate_500_mm() {
        let mut c = base();
        c.mesa.altura_segura = um(500_000);
        assert!(aceita(&c), "500 mm é o limite");
        c.mesa.altura_segura = um(500_001);
        assert_eq!(campos_de(&c), ["maquina.mesa.altura_segura"]);
        c.mesa.altura_segura = um(0);
        assert_eq!(campos_de(&c), ["maquina.mesa.altura_segura"]);
    }

    #[test]
    fn entrada_na_mesa_de_zero_ate_5_mm() {
        let mut c = base();
        c.mesa.entrada_maxima_na_mesa = um(0);
        assert!(aceita(&c), "zero = nada entra na mesa");
        c.mesa.entrada_maxima_na_mesa = um(5_000);
        assert!(aceita(&c), "5 mm é o limite");
        c.mesa.entrada_maxima_na_mesa = um(5_001);
        assert_eq!(campos_de(&c), ["maquina.mesa.entrada_maxima_na_mesa"]);
        c.mesa.entrada_maxima_na_mesa = um(-1);
        assert_eq!(campos_de(&c), ["maquina.mesa.entrada_maxima_na_mesa"]);
    }

    #[test]
    fn mensagem_da_mesa_diz_a_faixa_em_mm() {
        let mut c = base();
        c.mesa.tamanho_x = um(20_000_001);
        let mut erros = Vec::new();
        validar(&c, &mut erros);
        assert_eq!(erros.len(), 1);
        assert!(
            erros[0].mensagem.contains("20000 mm"),
            "{}",
            erros[0].mensagem
        );
    }

    #[test]
    fn precisa_de_ferramenta_e_posicao_de_um_em_diante_sem_repetir() {
        let mut c = base();
        c.ferramentas.clear();
        assert_eq!(campos_de(&c), ["maquina.ferramentas"]);
        c.ferramentas = vec![ferramenta(0, TipoFerramenta::Fresa, 6.0, &[])];
        assert_eq!(campos_de(&c), ["maquina.ferramentas[0].posicao"]);
        c.ferramentas = vec![
            ferramenta(1, TipoFerramenta::Fresa, 6.0, &[]),
            ferramenta(1, TipoFerramenta::Broca, 8.0, &[]),
        ];
        assert_eq!(campos_de(&c), ["maquina.ferramentas[1].posicao"]);
        c.ferramentas = vec![
            ferramenta(1, TipoFerramenta::Fresa, 6.0, &[]),
            ferramenta(2, TipoFerramenta::Broca, 8.0, &[]),
        ];
        assert!(aceita(&c));
    }

    #[test]
    fn posicao_repetida_e_recusada_sem_troca_automatica() {
        // Sem magazine o número é o que o operador reconhece: repetir também confunde.
        let mut c = base();
        c.troca_automatica = false;
        c.ferramentas = vec![
            ferramenta(1, TipoFerramenta::Fresa, 6.0, &[]),
            ferramenta(1, TipoFerramenta::Broca, 8.0, &[]),
        ];
        assert_eq!(campos_de(&c), ["maquina.ferramentas[1].posicao"]);
    }

    #[test]
    fn nome_da_ferramenta_de_um_a_40_caracteres_sem_controle() {
        let mut c = base();
        c.ferramentas[0].nome = "a".repeat(40);
        assert!(aceita(&c), "40 caracteres é o limite");
        c.ferramentas[0].nome = "a".repeat(41);
        assert_eq!(campos_de(&c), ["maquina.ferramentas[0].nome"]);
        for ruim in [
            "",
            "   ",
            "Fresa\n6",
            "Fresa\r6",
            "Fresa\t6",
            "Fresa\u{2028}6",
            "Fresa\u{2029}6",
        ] {
            c.ferramentas[0].nome = ruim.to_owned();
            assert_eq!(campos_de(&c), ["maquina.ferramentas[0].nome"], "{ruim:?}");
        }
        c.ferramentas[0].nome = "Fresa 6 mm (contorno)".to_owned();
        assert!(aceita(&c));
    }

    #[test]
    fn nome_conta_caracteres_e_nao_bytes() {
        // "á" tem dois bytes em UTF-8: 40 letras acentuadas são 80 bytes e cabem em 40 caracteres.
        let mut c = base();
        c.ferramentas[0].nome = "á".repeat(40);
        assert!(aceita(&c), "40 caracteres acentuados é o limite");
        c.ferramentas[0].nome = "á".repeat(41);
        assert_eq!(campos_de(&c), ["maquina.ferramentas[0].nome"]);
    }

    #[test]
    fn diametro_de_mais_de_zero_ate_200_mm() {
        let mut c = maquina(vec![ferramenta(1, TipoFerramenta::Broca, 8.0, &[])]);
        c.ferramentas[0].diametro = um(200_000);
        assert!(aceita(&c), "200 mm é o limite");
        c.ferramentas[0].diametro = um(200_001);
        assert_eq!(campos_de(&c), ["maquina.ferramentas[0].diametro"]);
        c.ferramentas[0].diametro = um(0);
        assert_eq!(campos_de(&c), ["maquina.ferramentas[0].diametro"]);
    }

    #[test]
    fn comprimento_util_de_mais_de_zero_ate_500_mm() {
        let mut c = base();
        c.ferramentas[0].comprimento_util = um(500_000);
        c.ferramentas[0].profundidade_por_passada = um(5_000);
        assert!(aceita(&c), "500 mm é o limite");
        c.ferramentas[0].comprimento_util = um(500_001);
        assert_eq!(campos_de(&c), ["maquina.ferramentas[0].comprimento_util"]);
        c.ferramentas[0].comprimento_util = um(0);
        assert!(tem_campo(&c, "maquina.ferramentas[0].comprimento_util"));
    }

    #[test]
    fn profundidade_por_passada_de_mais_de_zero_ate_o_comprimento_util() {
        let mut c = base();
        c.ferramentas[0].comprimento_util = um(30_000);
        c.ferramentas[0].profundidade_por_passada = um(30_000);
        assert!(aceita(&c), "a passada pode ser o comprimento inteiro");
        c.ferramentas[0].profundidade_por_passada = um(30_001);
        assert_eq!(
            campos_de(&c),
            ["maquina.ferramentas[0].profundidade_por_passada"]
        );
        c.ferramentas[0].profundidade_por_passada = um(0);
        assert_eq!(
            campos_de(&c),
            ["maquina.ferramentas[0].profundidade_por_passada"]
        );
    }

    #[test]
    fn avancos_de_mais_de_zero_ate_100_mil() {
        let mut c = base();
        c.ferramentas[0].avanco_de_entrada = 1;
        c.ferramentas[0].avanco_de_corte = 100_000;
        assert!(aceita(&c), "100 000 mm/min é o limite");
        c.ferramentas[0].avanco_de_corte = 100_001;
        assert_eq!(campos_de(&c), ["maquina.ferramentas[0].avanco_de_corte"]);
        c.ferramentas[0].avanco_de_corte = 6_000;
        // Broca, para a regra de entrada não passar do corte valer junto com a de faixa.
        c.ferramentas[0].tipo = TipoFerramenta::Broca;
        c.ferramentas[0].avanco_de_entrada = 100_001;
        assert_eq!(campos_de(&c), ["maquina.ferramentas[0].avanco_de_entrada"]);
        c.ferramentas[0].avanco_de_entrada = 0;
        assert!(tem_campo(&c, "maquina.ferramentas[0].avanco_de_entrada"));
        c.ferramentas[0].avanco_de_entrada = 3_000;
        c.ferramentas[0].avanco_de_corte = 0;
        assert!(tem_campo(&c, "maquina.ferramentas[0].avanco_de_corte"));
    }

    #[test]
    fn passada_nao_e_comparada_com_comprimento_util_invalido() {
        // Comprimento útil zero: o erro é dele, não da passada, que está certa.
        let mut c = base();
        c.ferramentas[0].comprimento_util = um(0);
        c.ferramentas[0].profundidade_por_passada = um(5_000);
        assert_eq!(campos_de(&c), ["maquina.ferramentas[0].comprimento_util"]);
        // Passada zero ou negativa continua erro, com comprimento útil válido ou não.
        c.ferramentas[0].profundidade_por_passada = um(0);
        assert!(tem_campo(
            &c,
            "maquina.ferramentas[0].profundidade_por_passada"
        ));
        c.ferramentas[0].comprimento_util = um(22_000);
        c.ferramentas[0].profundidade_por_passada = um(-1);
        assert_eq!(
            campos_de(&c),
            ["maquina.ferramentas[0].profundidade_por_passada"]
        );
    }

    #[test]
    fn avanco_de_entrada_nao_e_comparado_com_corte_fora_da_faixa() {
        // Corte zero: o erro é do corte. Não se manda mexer na entrada, que está certa.
        let mut c = base();
        c.ferramentas[0].avanco_de_entrada = 3_000;
        c.ferramentas[0].avanco_de_corte = 0;
        assert_eq!(campos_de(&c), ["maquina.ferramentas[0].avanco_de_corte"]);
        // Entrada fora da faixa já tem o próprio aviso: não ganha um segundo por comparação.
        c.ferramentas[0].avanco_de_corte = 6_000;
        c.ferramentas[0].avanco_de_entrada = 100_001;
        assert_eq!(campos_de(&c), ["maquina.ferramentas[0].avanco_de_entrada"]);
    }

    #[test]
    fn avanco_de_entrada_nao_passa_do_de_corte_so_na_fresa() {
        let mut c = base();
        c.ferramentas[0].avanco_de_entrada = 6_000;
        c.ferramentas[0].avanco_de_corte = 6_000;
        assert!(aceita(&c), "igual vale");
        c.ferramentas[0].avanco_de_entrada = 6_001;
        assert_eq!(campos_de(&c), ["maquina.ferramentas[0].avanco_de_entrada"]);
        // Broca tem outro ciclo de furação: a regra é só para fresa.
        c.ferramentas[0].tipo = TipoFerramenta::Broca;
        assert!(aceita(&c));
    }

    #[test]
    fn rotacao_de_mais_de_zero_ate_60_mil() {
        let mut c = base();
        c.ferramentas[0].rotacao = 60_000;
        assert!(aceita(&c), "60 000 rpm é o limite");
        c.ferramentas[0].rotacao = 60_001;
        assert_eq!(campos_de(&c), ["maquina.ferramentas[0].rotacao"]);
        c.ferramentas[0].rotacao = 0;
        assert_eq!(campos_de(&c), ["maquina.ferramentas[0].rotacao"]);
    }

    #[test]
    fn broca_nao_tem_usos() {
        let mut c = maquina(vec![ferramenta(1, TipoFerramenta::Broca, 8.0, &[])]);
        assert!(aceita(&c), "broca sem usos é o normal");
        c.ferramentas[0].usos = vec![UsoDaFresa::Furo];
        assert_eq!(campos_de(&c), ["maquina.ferramentas[0].usos"]);
        // Fresa pode ter usos.
        let fresa = maquina(vec![ferramenta(
            1,
            TipoFerramenta::Fresa,
            6.0,
            &[UsoDaFresa::Rasgo],
        )]);
        assert!(aceita(&fresa));
    }

    #[test]
    fn nao_exige_fresa_de_contorno() {
        let so_brocas = maquina(vec![
            ferramenta(1, TipoFerramenta::Broca, 5.0, &[]),
            ferramenta(2, TipoFerramenta::Broca, 35.0, &[]),
        ]);
        assert!(aceita(&so_brocas), "furadeira CNC só tem brocas");
        assert!(so_brocas.fresa_de_contorno().is_none());
    }

    #[test]
    fn perfil_valida_o_cadastro_da_maquina() {
        let mut p = crate::perfil::perfis_de_fabrica().remove(2);
        p.maquina = Some(base());
        assert!(p.validar().is_empty());
        if let Some(m) = p.maquina.as_mut() {
            m.mesa.tamanho_x = um(0);
        }
        let campos: Vec<String> = p.validar().into_iter().map(|e| e.campo).collect();
        assert_eq!(campos, ["maquina.mesa.tamanho_x"]);
    }

    #[test]
    fn perfis_de_fabrica_continuam_sem_maquina() {
        // Os três de sempre e as duas centrais novas; o quarto é o de exemplo, que existe para mostrar
        // uma máquina. Só ele tem máquina.
        let perfis = crate::perfil::perfis_de_fabrica();
        assert_eq!(perfis.len(), 6);
        for p in perfis[..3].iter().chain(&perfis[4..]) {
            assert!(p.maquina.is_none(), "{}", p.identificacao.nome);
            // A chave `maquina` do JSON (não confundir com `"tipo": "maquina"`).
            let json: serde_json::Value = serde_json::from_str(&p.para_json()).expect("json");
            assert!(json.get("maquina").is_none(), "{}", p.identificacao.nome);
        }
    }

    #[test]
    fn json_antigo_sem_maquina_abre_sem_cadastro_e_regrava_igual() {
        for p in crate::perfil::perfis_de_fabrica().into_iter().take(3) {
            let json = p.para_json();
            let lido: crate::perfil::Perfil = serde_json::from_str(&json).expect("ler");
            assert!(lido.maquina.is_none(), "{}", p.identificacao.nome);
            assert_eq!(lido.para_json(), json, "{}", p.identificacao.nome);
        }
    }

    #[test]
    fn perfil_com_maquina_faz_ida_e_volta() {
        let mut p = crate::perfil::perfis_de_fabrica().remove(2);
        p.maquina = Some(crate::testes_comuns::cadastro_de_maquina());
        let json = p.para_json();
        let valor: serde_json::Value = serde_json::from_str(&json).expect("json");
        assert!(valor.get("maquina").is_some(), "o cadastro vai ao JSON");
        let lido: crate::perfil::Perfil = serde_json::from_str(&json).expect("ler");
        assert_eq!(lido, p);
        assert_eq!(lido.para_json(), json);
    }

    #[test]
    fn campos_com_padrao_quando_ausentes_no_json() {
        // Sem `comprimento_da_chapa_em` a mesa usa X; sem `usos` a fresa serve a tudo.
        let json = serde_json::json!({
            "mesa": {
                "tamanho_x": 2440.0,
                "tamanho_y": 1220.0,
                "origem": "inferior_esquerdo",
                "zero_z": "topo_da_chapa",
                "altura_segura": 10.0,
                "entrada_maxima_na_mesa": 0.0
            },
            "troca_automatica": false,
            "ferramentas": [{
                "posicao": 1,
                "nome": "Fresa 6",
                "tipo": "fresa",
                "diametro": 6.0,
                "comprimento_util": 22.0,
                "profundidade_por_passada": 5.0,
                "avanco_de_entrada": 3000,
                "avanco_de_corte": 6000,
                "rotacao": 18000
            }]
        });
        let cfg: ConfigMaquina = serde_json::from_value(json).expect("ler");
        assert_eq!(cfg.mesa.comprimento_da_chapa_em, EixoDaMesa::X);
        assert!(cfg.ferramentas[0].usos.is_empty());
        assert!(aceita(&cfg));
    }

    #[test]
    fn chave_desconhecida_no_cadastro_e_recusada_com_o_nome() {
        // Letra trocada no cadastro não pode sumir em silêncio: `uso` no lugar de `usos` vira
        // a fresa que serve a tudo. O erro tem de dizer qual chave é.
        let fresa = serde_json::json!({
            "posicao": 1,
            "nome": "Fresa 12 rasgo",
            "tipo": "fresa",
            "diametro": 12.0,
            "comprimento_util": 22.0,
            "profundidade_por_passada": 5.0,
            "avanco_de_entrada": 3000,
            "avanco_de_corte": 6000,
            "rotacao": 18000,
            "uso": ["rasgo"]
        });
        let erro = serde_json::from_value::<Ferramenta>(fresa).expect_err("`uso` não existe");
        assert!(erro.to_string().contains("`uso`"), "{erro}");

        // Chave da mesa escrita pela metade (falta `_em`): também recusada.
        let mesa = serde_json::json!({
            "tamanho_x": 2440.0,
            "tamanho_y": 1220.0,
            "origem": "inferior_esquerdo",
            "comprimento_da_chapa": "y",
            "zero_z": "topo_da_chapa",
            "altura_segura": 10.0,
            "entrada_maxima_na_mesa": 0.0
        });
        let erro = serde_json::from_value::<Mesa>(mesa).expect_err("chave errada da mesa");
        assert!(
            erro.to_string().contains("`comprimento_da_chapa`"),
            "{erro}"
        );

        // E no topo do cadastro.
        let mut json = serde_json::to_value(base()).expect("serializar");
        json["troca"] = serde_json::json!(true);
        let erro = serde_json::from_value::<ConfigMaquina>(json).expect_err("chave extra");
        assert!(erro.to_string().contains("`troca`"), "{erro}");
    }

    #[test]
    fn documento_do_perfil_de_maquina_tem_exemplo_valido() {
        const DOCUMENTO: &str = include_str!("../../../docs/perfil-de-maquina.md");
        assert!(
            DOCUMENTO.contains("ILUSTRATIVO"),
            "o exemplo precisa dizer que é ilustrativo"
        );
        let partes: Vec<&str> = DOCUMENTO.split("```json").collect();
        assert_eq!(partes.len(), 2, "um bloco ```json só");
        let bloco = partes[1].split("```").next().expect("fim do bloco");
        let cfg: ConfigMaquina = serde_json::from_str(bloco).expect("o exemplo é um ConfigMaquina");
        assert!(aceita(&cfg), "{:?}", campos_de(&cfg));
        // O documento cobre cada campo do cadastro.
        for campo in [
            "tamanho_x",
            "tamanho_y",
            "origem",
            "comprimento_da_chapa_em",
            "zero_z",
            "altura_segura",
            "entrada_maxima_na_mesa",
            "troca_automatica",
            "posicao",
            "nome",
            "tipo",
            "diametro",
            "comprimento_util",
            "profundidade_por_passada",
            "avanco_de_entrada",
            "avanco_de_corte",
            "rotacao",
            "usos",
            "corte",
            "passar_da_chapa",
            "comprimento_da_rampa",
            "passo_lateral",
            "sentido",
            "area_da_peca_pequena",
            "pele",
        ] {
            assert!(DOCUMENTO.contains(campo), "falta {campo} no documento");
        }
    }

    fn corte_base() -> ConfigCorte {
        ConfigCorte {
            passar_da_chapa: um(0),
            comprimento_da_rampa: mm(20.0),
            passo_lateral: 20,
            sentido: SentidoDoCorte::Concordante,
            area_da_peca_pequena: 0,
            pele: um(0),
        }
    }

    fn com_corte(c: ConfigCorte) -> ConfigMaquina {
        let mut m = base();
        m.corte = Some(c);
        m
    }

    #[test]
    fn corte_ausente_nao_vai_ao_json_e_json_antigo_abre() {
        let json = serde_json::to_value(base()).expect("serializar");
        assert!(json.get("corte").is_none(), "{json}");
        let antigo: ConfigMaquina = serde_json::from_value(json).expect("abrir");
        assert!(antigo.corte.is_none());
    }

    #[test]
    fn corte_faz_ida_e_volta_no_json() {
        let mut c = corte_base();
        c.sentido = SentidoDoCorte::Discordante;
        c.passar_da_chapa = um(1_000);
        c.pele = mm(1.5);
        c.area_da_peca_pequena = 400;
        let cfg = com_corte(c.clone());
        let json = serde_json::to_value(&cfg).expect("serializar");
        assert_eq!(json["corte"]["sentido"], serde_json::json!("discordante"));
        assert_eq!(json["corte"]["passo_lateral"], serde_json::json!(20));
        let volta: ConfigMaquina = serde_json::from_value(json).expect("abrir");
        assert_eq!(volta.corte, Some(c));
    }

    #[test]
    fn chave_desconhecida_no_corte_e_recusada() {
        let mut json = serde_json::to_value(com_corte(corte_base())).expect("serializar");
        json["corte"]["gira"] = serde_json::json!(true);
        let erro = serde_json::from_value::<ConfigMaquina>(json).expect_err("tem de recusar");
        assert!(erro.to_string().contains("gira"), "{erro}");
    }

    #[test]
    fn passar_da_chapa_de_zero_ate_a_entrada_na_mesa() {
        let mut m = com_corte(corte_base());
        m.mesa.entrada_maxima_na_mesa = um(5_000);
        assert!(aceita(&m));
        m.corte.as_mut().unwrap().passar_da_chapa = um(5_000);
        assert!(aceita(&m), "igual à entrada na mesa é o limite");
        m.corte.as_mut().unwrap().passar_da_chapa = um(5_001);
        assert_eq!(campos_de(&m), ["maquina.corte.passar_da_chapa"]);
        m.corte.as_mut().unwrap().passar_da_chapa = um(-1);
        assert_eq!(campos_de(&m), ["maquina.corte.passar_da_chapa"]);
    }

    #[test]
    fn comprimento_da_rampa_de_mais_de_zero_ate_500_mm() {
        let mut m = com_corte(corte_base());
        m.corte.as_mut().unwrap().comprimento_da_rampa = mm(500.0);
        assert!(aceita(&m));
        m.corte.as_mut().unwrap().comprimento_da_rampa = mm(500.001);
        assert_eq!(campos_de(&m), ["maquina.corte.comprimento_da_rampa"]);
        m.corte.as_mut().unwrap().comprimento_da_rampa = um(0);
        assert_eq!(campos_de(&m), ["maquina.corte.comprimento_da_rampa"]);
    }

    #[test]
    fn passo_lateral_de_5_a_50_por_cento() {
        let mut m = com_corte(corte_base());
        for ok in [5u8, 50] {
            m.corte.as_mut().unwrap().passo_lateral = ok;
            assert!(aceita(&m), "{ok} é o limite");
        }
        for ruim in [4u8, 51, 0, 255] {
            m.corte.as_mut().unwrap().passo_lateral = ruim;
            assert_eq!(campos_de(&m), ["maquina.corte.passo_lateral"], "{ruim}");
        }
    }

    #[test]
    fn pele_de_zero_ate_5_mm() {
        let mut m = com_corte(corte_base());
        m.corte.as_mut().unwrap().pele = mm(5.0);
        assert!(aceita(&m));
        m.corte.as_mut().unwrap().pele = mm(5.1);
        assert_eq!(campos_de(&m), ["maquina.corte.pele"]);
        m.corte.as_mut().unwrap().pele = mm(-0.1);
        assert_eq!(campos_de(&m), ["maquina.corte.pele"]);
    }

    fn com_gcode(g: ConfigGcode) -> ConfigMaquina {
        let mut m = base();
        m.gcode = Some(g);
        m
    }

    /// Só erros no campo `campo` (pode haver mais de um), e pelo menos um.
    fn so_em(cfg: &ConfigMaquina, campo: &str) -> bool {
        let campos = campos_de(cfg);
        !campos.is_empty() && campos.iter().all(|c| c == campo)
    }

    /// Modelo de `G1` com as variáveis do corte, completado com espaços até `tam` caracteres.
    fn linha_de(tam: usize) -> String {
        let mut linha = String::from("G1 X{x} Y{y} Z{z} F{f}");
        while linha.len() < tam {
            linha.push(' ');
        }
        linha
    }

    #[test]
    fn generico_tem_o_padrao_do_contrato_e_passa_na_validacao() {
        let g = ConfigGcode::generico();
        assert_eq!(g.extensao, "nc");
        assert_eq!(g.fim_de_linha, FimDeLinha::Crlf);
        assert_eq!(g.casas_decimais, 3);
        assert_eq!(g.arcos, ModoDosArcos::CentroRelativo);
        assert_eq!(g.comentarios, EstiloDeComentario::Parenteses);
        assert!(!g.troca_so_com_t);
        assert_eq!(
            g.inicio,
            ["G21", "G17", "G90", "G94", "G40", "G49", "G80", "M5"]
        );
        assert_eq!(g.altura_de_troca, um(50_000));
        assert_eq!(g.troca, ["M6 T{t}", "G43 H{t}", "S{rpm} M3"]);
        assert_eq!(g.fim_da_ferramenta, ["M5"]);
        assert_eq!(g.fim, ["G0 X0 Y0", "M30"]);
        assert_eq!(g.rapido_z, "G0 Z{z}");
        assert_eq!(g.rapido_xy, "G0 X{x} Y{y}");
        assert_eq!(g.corte, "G1 X{x} Y{y} Z{z} F{f}");
        assert_eq!(g.arco_horario, "G2 X{x} Y{y} Z{z} I{i} J{j} F{f}");
        assert_eq!(g.arco_anti_horario, "G3 X{x} Y{y} Z{z} I{i} J{j} F{f}");
        assert!(aceita(&com_gcode(g)));
        assert!(aceita(&base()));
    }

    #[test]
    fn extensao_de_1_a_8_letras_minusculas_e_digitos() {
        let mut g = ConfigGcode::generico();
        for ok in ["n", "nc", "tap01", "abcdefgh"] {
            g.extensao = ok.to_owned();
            assert!(aceita(&com_gcode(g.clone())), "{ok} é aceita");
        }
        for ruim in ["", "abcdefghi", "NC", "a.nc", "n c", "ñ"] {
            g.extensao = ruim.to_owned();
            assert!(
                so_em(&com_gcode(g.clone()), "maquina.gcode.extensao"),
                "{ruim}"
            );
        }
    }

    #[test]
    fn casas_decimais_so_2_ou_3() {
        let mut g = ConfigGcode::generico();
        for ok in [2u8, 3] {
            g.casas_decimais = ok;
            assert!(aceita(&com_gcode(g.clone())), "{ok} é aceita");
        }
        for ruim in [0u8, 1, 4, 9] {
            g.casas_decimais = ruim;
            assert!(
                so_em(&com_gcode(g.clone()), "maquina.gcode.casas_decimais"),
                "{ruim}"
            );
        }
    }

    #[test]
    fn altura_de_troca_da_altura_segura_ate_500_mm_e_obrigatoria() {
        // A altura segura do cadastro de teste é 10 mm.
        let com = |altura: i32| {
            let mut g = ConfigGcode::generico();
            g.altura_de_troca = um(altura);
            com_gcode(g)
        };
        for ok in [10_000, 50_000, 500_000] {
            assert!(aceita(&com(ok)), "{ok}");
        }
        for ruim in [0, 9_999, 500_001] {
            assert!(so_em(&com(ruim), "maquina.gcode.altura_de_troca"), "{ruim}");
        }
        let mut v = serde_json::to_value(ConfigGcode::generico()).expect("grava");
        assert_eq!(v["altura_de_troca"], serde_json::json!(50.0));
        v.as_object_mut().expect("objeto").remove("altura_de_troca");
        let erro = serde_json::from_value::<ConfigGcode>(v).expect_err("sem o campo não lê");
        assert!(erro.to_string().contains("altura_de_troca"), "{erro}");
    }

    #[test]
    fn z_de_troca_vale_nas_quatro_listas_e_so_depois_do_z() {
        let mut g = ConfigGcode::generico();
        for lista in [&mut g.inicio, &mut g.troca, &mut g.fim_da_ferramenta] {
            lista.push("G0 Z{z_de_troca}".to_owned());
        }
        g.fim.insert(0, "G0 Z{z_de_troca}".to_owned());
        assert!(aceita(&com_gcode(g.clone())));
        g.fim[0] = "G0 X{z_de_troca}".to_owned();
        assert!(so_em(&com_gcode(g.clone()), "maquina.gcode.fim[0]"));
        g.fim.remove(0);
        g.rapido_z = "G0 Z{z_de_troca}".to_owned();
        assert!(so_em(&com_gcode(g), "maquina.gcode.rapido_z"));
    }

    #[test]
    fn linha_de_ate_120_caracteres_so_ascii_imprimivel() {
        let mut g = ConfigGcode::generico();
        g.corte = linha_de(120);
        assert!(aceita(&com_gcode(g.clone())), "120 caracteres é o limite");
        g.corte = linha_de(121);
        assert!(
            so_em(&com_gcode(g.clone()), "maquina.gcode.corte"),
            "121 não passa"
        );
        // Espaço (0x20) e til (0x7E) são imprimíveis; DEL, controle, tabulação, quebra e acento não.
        g.corte = "G1 X{x} Y{y} Z{z} F{f} ~".to_owned();
        assert!(aceita(&com_gcode(g.clone())));
        for ruim in [
            "G1 X{x} Y{y} Z{z} F{f}\u{7f}",
            "G1 X{x} Y{y} Z{z} F{f}\u{1f}",
            "G1 X{x} Y{y} Z{z} F{f}\t",
            "G1 X{x} Y{y} Z{z} F{f}\n",
            "G1 X{x} Y{y} Z{z} F{f}ç",
        ] {
            g.corte = ruim.to_owned();
            assert!(
                so_em(&com_gcode(g.clone()), "maquina.gcode.corte"),
                "{ruim:?}"
            );
        }
    }

    #[test]
    fn linha_comprida_demais_so_diz_isso() {
        // O que mais houver de errado nela não se confere: um problema só, mesmo na troca.
        let mut g = ConfigGcode::generico();
        g.troca[0] = format!("M6 T{{t}} {}", "{a}ç".repeat(40));
        let mut erros = Vec::new();
        validar(&com_gcode(g), &mut erros);
        assert_eq!(erros.len(), 1, "{erros:?}");
        assert_eq!(erros[0].campo, "maquina.gcode.troca[0]");
        assert!(erros[0].mensagem.contains("use até 120"), "{erros:?}");
    }

    #[test]
    fn lista_de_modelo_de_ate_100_linhas() {
        type Lista = fn(&mut ConfigGcode) -> &mut Vec<String>;
        let listas: [(&str, Lista); 4] = [
            ("inicio", |g| &mut g.inicio),
            ("troca", |g| &mut g.troca),
            ("fim_da_ferramenta", |g| &mut g.fim_da_ferramenta),
            ("fim", |g| &mut g.fim),
        ];
        for (nome, lista) in listas {
            let mut g = ConfigGcode::generico();
            lista(&mut g).resize(100, String::new());
            assert!(aceita(&com_gcode(g.clone())), "{nome}: 100 é o limite");
            // A 101ª recusa a lista, e o que está nela não vira mais problemas.
            lista(&mut g).insert(0, "ç".to_owned());
            let cfg = com_gcode(g);
            assert!(so_em(&cfg, &format!("maquina.gcode.{nome}")), "{nome}");
            assert_eq!(campos_de(&cfg).len(), 1, "{nome}");
        }
    }

    #[test]
    fn variavel_desconhecida_ou_chave_mal_fechada_e_recusada() {
        let mut g = ConfigGcode::generico();
        for ruim in ["G0 Z{zz}", "G0 Z{z", "G0 Z{z}}", "G0 Z{}", "G0 Z}z{"] {
            g.rapido_z = ruim.to_owned();
            assert!(
                so_em(&com_gcode(g.clone()), "maquina.gcode.rapido_z"),
                "{ruim}"
            );
        }
        // Variável de outro campo não serve aqui: `{x}` no corte de Z não é aceito.
        g.rapido_z = "G0 Z{z}".to_owned();
        g.corte = "G1 X{x} Y{y} Z{z} F{f} {i}".to_owned();
        assert!(so_em(&com_gcode(g.clone()), "maquina.gcode.corte"));
        g.corte = "G1 X{x} Y{y} Z{z} F{f} {z_seguro}".to_owned();
        assert!(so_em(&com_gcode(g.clone()), "maquina.gcode.corte"));
    }

    #[test]
    fn movimento_exige_cada_variavel_exatamente_uma_vez() {
        let mut g = ConfigGcode::generico();
        g.rapido_z = "G0 Z".to_owned();
        assert!(
            so_em(&com_gcode(g.clone()), "maquina.gcode.rapido_z"),
            "falta {{z}}"
        );
        g.rapido_z = "G0 Z{z} Z{z}".to_owned();
        assert!(
            so_em(&com_gcode(g.clone()), "maquina.gcode.rapido_z"),
            "{{z}} duas vezes"
        );
        g.rapido_z = "G0 Z{z}".to_owned();
        assert!(aceita(&com_gcode(g.clone())));
        g.corte = "G1 X{x} Y{y} Z{z}".to_owned();
        assert!(
            so_em(&com_gcode(g.clone()), "maquina.gcode.corte"),
            "falta F"
        );
        g.corte = "G1 X{x} Y{y} Z{z} F{f}".to_owned();
        g.arco_horario = "G2 X{x} Y{y} Z{z} I{i} F{f}".to_owned();
        assert!(
            so_em(&com_gcode(g.clone()), "maquina.gcode.arco_horario"),
            "falta J"
        );
        g.arco_horario = "G2 X{x} Y{y} Z{z} I{i} J{j} F{f}".to_owned();
        g.rapido_xy = "G0 X{x} Y{y} Z{z}".to_owned();
        assert!(
            so_em(&com_gcode(g.clone()), "maquina.gcode.rapido_xy"),
            "Z não é do rápido XY"
        );
    }

    #[test]
    fn troca_precisa_de_t_e_rpm_em_alguma_linha() {
        let mut g = ConfigGcode::generico();
        g.troca = vec![
            "M6 T{t}".to_owned(),
            "G43 H{t}".to_owned(),
            "S3000 M3".to_owned(),
        ];
        assert!(
            so_em(&com_gcode(g.clone()), "maquina.gcode.troca"),
            "sem {{rpm}}"
        );
        g.troca = vec!["M6 T1".to_owned(), "S{rpm} M3".to_owned()];
        assert!(
            so_em(&com_gcode(g.clone()), "maquina.gcode.troca"),
            "sem {{t}}"
        );
        g.troca = vec!["M6 T{t}".to_owned(), "S{rpm} M3".to_owned()];
        assert!(
            aceita(&com_gcode(g.clone())),
            "t e rpm em linhas diferentes"
        );
    }

    #[test]
    fn variavel_da_troca_aponta_a_linha_com_o_indice() {
        let mut g = ConfigGcode::generico();
        g.troca = vec!["M6 T{t} S{rpm}".to_owned(), "G43 H{t} {x}".to_owned()];
        assert!(so_em(&com_gcode(g.clone()), "maquina.gcode.troca[1]"));
        g.troca = vec![
            "M6 T{t}".to_owned(),
            "G0 Z{z}".to_owned(),
            "S{rpm}".to_owned(),
        ];
        assert!(so_em(&com_gcode(g.clone()), "maquina.gcode.troca[1]"));
    }

    #[test]
    fn fim_precisa_de_pelo_menos_uma_linha_com_texto() {
        let mut g = ConfigGcode::generico();
        g.fim = Vec::new();
        assert!(so_em(&com_gcode(g.clone()), "maquina.gcode.fim"));
        g.fim = vec![String::new()];
        assert!(so_em(&com_gcode(g.clone()), "maquina.gcode.fim"));
        g.fim = vec![String::new(), "M30".to_owned()];
        assert!(aceita(&com_gcode(g.clone())));
        g.fim = vec!["M30 {t}".to_owned()];
        assert!(so_em(&com_gcode(g.clone()), "maquina.gcode.fim[0]"));
    }

    #[test]
    fn listas_aceitam_linha_vazia_e_percento_e_as_variaveis_de_sequencia() {
        let mut g = ConfigGcode::generico();
        g.inicio = vec![
            "%".to_owned(),
            String::new(),
            "G21 (sobe a Z{z_seguro}, chapa de {espessura})".to_owned(),
        ];
        assert!(aceita(&com_gcode(g.clone())));
        g.fim_da_ferramenta = vec!["M5".to_owned(), String::new()];
        assert!(aceita(&com_gcode(g.clone())));
        // `{t}` não é variável de início: a ferramenta ainda não foi trocada.
        g.inicio = vec!["G21 {t}".to_owned()];
        assert!(so_em(&com_gcode(g.clone()), "maquina.gcode.inicio[0]"));
        g.inicio = vec!["G21".to_owned()];
        g.fim_da_ferramenta = vec!["M5 S{rpm}".to_owned()];
        assert!(so_em(
            &com_gcode(g.clone()),
            "maquina.gcode.fim_da_ferramenta[0]"
        ));
    }

    #[test]
    fn percento_fecha_o_fim_so_depois_do_m30_e_como_ultima_linha() {
        let com_fim = |fim: &[&str]| {
            let mut g = ConfigGcode::generico();
            g.fim = fim.iter().map(|l| (*l).to_owned()).collect();
            campos_de(&com_gcode(g))
        };
        for bom in [
            &["M30", "%"][..],
            &["G0 X0 Y0", "M30", "%"],
            &["g0 x0 y0 m02", "", "%"],
            &["N90 M 30 (fim)", "%"],
        ] {
            assert!(com_fim(bom).is_empty(), "{bom:?}");
        }
        for (ruim, campo) in [
            (&["%"][..], "maquina.gcode.fim[0]"),
            (&["%", "M30"], "maquina.gcode.fim[0]"),
            (&["M5", "%"], "maquina.gcode.fim[1]"),
            (&["(M30)", "%"], "maquina.gcode.fim[1]"),
            (&["M300", "%"], "maquina.gcode.fim[1]"),
            (&["M30", "%", ""], "maquina.gcode.fim[1]"),
        ] {
            assert_eq!(com_fim(ruim), [campo], "{ruim:?}");
        }
    }

    #[test]
    fn variavel_tem_de_vir_colada_na_letra_dela() {
        let corte = |modelo: &str| {
            let mut g = ConfigGcode::generico();
            g.corte = modelo.to_owned();
            com_gcode(g)
        };
        for bom in [
            "G1 X{x} Y{y} Z{z} F{f}",
            "g1x{x}y{y}z{z}f{f}",
            "G01 F{f} Z{z} Y{y} X{x}",
        ] {
            assert!(aceita(&corte(bom)), "{bom}");
        }
        for ruim in [
            "G1 X{x}{y} Z{z} F{f}",
            "G1 X{y} Y{x} Z{z} F{f}",
            "G1 X {x} Y{y} Z{z} F{f}",
            "G1 X-{x} Y{y} Z{z} F{f}",
            "{x} Y{y} Z{z} F{f}",
            "G1 X{x} Y{y} Z{z} S{f}",
        ] {
            assert!(so_em(&corte(ruim), "maquina.gcode.corte"), "{ruim}");
        }
        let troca = |linha: &str| {
            let mut g = ConfigGcode::generico();
            g.troca.push(linha.to_owned());
            campos_de(&com_gcode(g))
        };
        assert!(troca("G43 h{t} Z{z_seguro}").is_empty());
        assert!(troca("(chapa {espessura})").is_empty());
        for ruim in ["D{t}", "S{t}", "M3 {rpm}", "F{rpm}", "G43 H1 {z_seguro}"] {
            assert_eq!(troca(ruim), ["maquina.gcode.troca[3]"], "{ruim}");
        }
        let mut g = ConfigGcode::generico();
        g.arco_horario = "G2 X{x} Y{y} Z{z} I{j} J{i} F{f}".to_owned();
        assert_eq!(
            campos_de(&com_gcode(g)),
            ["maquina.gcode.arco_horario", "maquina.gcode.arco_horario"]
        );
    }

    #[test]
    fn percento_no_meio_ou_com_espaco_e_recusado() {
        type Lista = fn(&mut ConfigGcode) -> &mut Vec<String>;
        let casos: [(Lista, usize, &str, &str); 6] = [
            (|g| &mut g.inicio, 1, "%", "maquina.gcode.inicio[1]"),
            (|g| &mut g.inicio, 0, " %", "maquina.gcode.inicio[0]"),
            (|g| &mut g.troca, 0, "%", "maquina.gcode.troca[0]"),
            (
                |g| &mut g.fim_da_ferramenta,
                0,
                "%",
                "maquina.gcode.fim_da_ferramenta[0]",
            ),
            (|g| &mut g.fim, 1, "%", "maquina.gcode.fim[1]"),
            (|g| &mut g.fim, 2, "% ", "maquina.gcode.fim[2]"),
        ];
        for (lista, posicao, linha, campo) in casos {
            let mut g = ConfigGcode::generico();
            lista(&mut g).insert(posicao, linha.to_owned());
            assert_eq!(campos_de(&com_gcode(g)), [campo]);
        }
    }

    #[test]
    fn variaveis_do_modelo_acha_os_nomes_e_recusa_chave_solta() {
        assert_eq!(
            variaveis_do_modelo("{f}X{x}Y {y}")
                .expect("modelo bom")
                .iter()
                .map(|v| (v.nome.as_str(), v.antes))
                .collect::<Vec<_>>(),
            [("f", None), ("x", Some('X')), ("y", Some(' '))]
        );
        assert!(variaveis_do_modelo("G1 X{x").is_err());
        assert!(variaveis_do_modelo("G1 X}x").is_err());
        assert!(variaveis_do_modelo("G1 {{x}}").is_err());
    }

    #[test]
    fn sem_gcode_o_json_nao_muda_e_o_antigo_regrava_igual() {
        let json = serde_json::to_value(base()).expect("serializar");
        assert!(json.get("gcode").is_none(), "{json}");
        let antigo: ConfigMaquina = serde_json::from_value(json.clone()).expect("abrir");
        assert!(antigo.gcode.is_none());
        assert_eq!(serde_json::to_value(&antigo).expect("serializar"), json);
    }

    #[test]
    fn gcode_vai_e_volta_no_json_com_nomes_em_snake_case() {
        let cfg = com_gcode(ConfigGcode::generico());
        let json = serde_json::to_value(&cfg).expect("serializar");
        assert_eq!(json["gcode"]["fim_de_linha"], serde_json::json!("crlf"));
        assert_eq!(json["gcode"]["arcos"], serde_json::json!("centro_relativo"));
        assert_eq!(
            json["gcode"]["comentarios"],
            serde_json::json!("parenteses")
        );
        assert!(
            json["gcode"].get("troca_so_com_t").is_none(),
            "falso não é escrito"
        );
        let volta: ConfigMaquina = serde_json::from_value(json).expect("abrir");
        assert_eq!(volta, cfg);
        assert_eq!(
            serde_json::to_value(EstiloDeComentario::PontoEVirgula).expect("serializar"),
            serde_json::json!("ponto_e_virgula")
        );
        assert_eq!(
            serde_json::to_value(ModoDosArcos::SoRetas).expect("serializar"),
            serde_json::json!("so_retas")
        );
    }

    #[test]
    fn troca_so_com_t_verdadeiro_vai_ao_json() {
        let mut g = ConfigGcode::generico();
        g.troca_so_com_t = true;
        g.arcos = ModoDosArcos::SoRetas;
        g.comentarios = EstiloDeComentario::Nenhum;
        let cfg = com_gcode(g);
        let json = serde_json::to_value(&cfg).expect("serializar");
        assert_eq!(json["gcode"]["troca_so_com_t"], serde_json::json!(true));
        assert_eq!(json["gcode"]["arcos"], serde_json::json!("so_retas"));
        let volta: ConfigMaquina = serde_json::from_value(json).expect("abrir");
        assert_eq!(volta, cfg);
    }

    #[test]
    fn chave_desconhecida_no_gcode_e_recusada_com_o_nome() {
        let mut json =
            serde_json::to_value(com_gcode(ConfigGcode::generico())).expect("serializar");
        json["gcode"]["gira"] = serde_json::json!(true);
        let erro = serde_json::from_value::<ConfigMaquina>(json).expect_err("tem de recusar");
        assert!(erro.to_string().contains("gira"), "{erro}");
    }
}
