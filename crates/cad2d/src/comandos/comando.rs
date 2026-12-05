//! A API uniforme dos comandos para a linha de comando (etapa 5C): o enum [`Comando`] (o nome e os
//! parâmetros **já resolvidos**), [`aplicar`], [`executar`] (uma transação e um passo de desfazer),
//! os [`Pedido`]s que cada comando faz ao usuário e a [`MemoriaDosComandos`].
//!
//! # Pedidos
//!
//! [`NomeDoComando::pedidos`] devolve, na ordem, o que o comando pergunta: o texto do pedido, as
//! opções e o valor atual lembrado. [`Pedido::formatar`] monta a linha como a especificação (seção
//! 10) manda: **opções entre colchetes, valor atual entre `< >`**, e o atalho de cada opção é a
//! **letra maiúscula** do rótulo (`Passando`, `aPagar`). Não há leitura do teclado aqui.
//!
//! # Memória
//!
//! Os valores que o AutoCAD lembra na sessão (raio de concordância, distância de deslocamento,
//! modo de aparar, MIRRTEXT...) ficam em [`MemoriaDosComandos`] (serializável). [`aplicar`] a
//! atualiza quando o comando funciona.

use modelo::{Desenho2D, Documento2D, Entidade2D, Erro, Historico, Id, Ponto2D, Projeto};
use serde::{Deserialize, Serialize};

use crate::edicao::{ResultadoEdicao, editar_desenho};

use super::apagar::apagar;
use super::base::Contexto;
use super::concordar;
use super::cortar::{self, Arestas};
use super::desenho::{self, PadraoDeHachura, PontoDaCota};
use super::deslocar::{self, Distancia, OpcoesDeDeslocar};
use super::esticar;
use super::explodir;
use super::movimento;
use super::ordem::{self, Ordem};
use super::propriedades::{self, CorDeEntidade, QuaisPropriedades};
use super::quebrar::{self, ModoDeAlongar};
use super::unir;

// ---------------------------------------------------------------------------------------
// Memória
// ---------------------------------------------------------------------------------------

/// Os valores que os comandos lembram durante a sessão.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MemoriaDosComandos {
    /// Raio de concordância (`FILLETRAD`); 0 faz canto vivo.
    pub raio_concordancia: f64,
    /// A concordância apara os objetos (`TRIMMODE` 1).
    pub aparar_na_concordancia: bool,
    /// Última distância de deslocamento (Enter repete).
    pub distancia_deslocamento: Option<f64>,
    /// O deslocamento apaga a origem.
    pub apagar_origem_deslocamento: bool,
    /// O deslocamento põe a cópia na camada da origem (senão, na atual).
    pub camada_da_origem_no_deslocamento: bool,
    /// Modo do aparar e do estender (vale até o fim da sessão).
    pub modo_aparar: ModoDeAparar,
    /// Distâncias do chanfro.
    pub chanfro_distancia1: f64,
    pub chanfro_distancia2: f64,
    /// `MIRRTEXT` 0: o espelho não reflete o texto (o padrão).
    pub texto_legivel_no_espelho: bool,
    /// O espelho apaga os objetos de origem.
    pub apagar_origem_no_espelho: bool,
    /// Altura do último texto.
    pub altura_do_texto: f64,
    /// Raio do último círculo.
    pub raio_do_circulo: f64,
    /// Itens do último arranjo polar.
    pub itens_do_arranjo_polar: u32,
    /// Linhas e colunas do último arranjo retangular.
    pub linhas_do_arranjo: u32,
    pub colunas_do_arranjo: u32,
}

impl Default for MemoriaDosComandos {
    fn default() -> Self {
        MemoriaDosComandos {
            raio_concordancia: 0.0,
            aparar_na_concordancia: true,
            distancia_deslocamento: None,
            apagar_origem_deslocamento: false,
            camada_da_origem_no_deslocamento: true,
            modo_aparar: ModoDeAparar::Rapido,
            chanfro_distancia1: 0.0,
            chanfro_distancia2: 0.0,
            texto_legivel_no_espelho: true,
            apagar_origem_no_espelho: false,
            altura_do_texto: 2.5,
            raio_do_circulo: 10.0,
            itens_do_arranjo_polar: 6,
            linhas_do_arranjo: 3,
            colunas_do_arranjo: 4,
        }
    }
}

/// O modo do aparar e do estender.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModoDeAparar {
    /// Todo objeto visível corta (o padrão do AutoCAD).
    #[default]
    Rapido,
    /// Pede primeiro as arestas de corte.
    Padrao,
}

// ---------------------------------------------------------------------------------------
// Nomes e pedidos
// ---------------------------------------------------------------------------------------

/// Os comandos, com o nome em português e o apelido do AutoCAD (para a linha de comando).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NomeDoComando {
    Linha,
    Polilinha,
    Circulo,
    Arco,
    Retangulo,
    Texto,
    TextoMultilinha,
    Ponto,
    CotaLinear,
    CotaAlinhada,
    Hachura,
    Mover,
    Copiar,
    Girar,
    Escalar,
    Espelhar,
    ArranjoRetangular,
    ArranjoPolar,
    Apagar,
    Aparar,
    Estender,
    Deslocar,
    Concordar,
    Chanfrar,
    Esticar,
    Quebrar,
    Alongar,
    Unir,
    Explodir,
    OrdemDeDesenho,
    IgualarPropriedades,
    MudarCamada,
    MudarCor,
    MudarTipoDeLinha,
}

/// O tipo de resposta que um pedido espera (para a máquina de estados da 5C).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TipoDePedido {
    Ponto,
    Distancia,
    Numero,
    Angulo,
    Selecao,
    Texto,
    /// Só as opções (sim ou não, letra).
    Opcao,
}

/// Uma opção de um pedido. O rótulo tem **uma letra maiúscula**: o atalho (`Passando`, `aPagar`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Opcao {
    pub rotulo: &'static str,
}

impl Opcao {
    pub const fn nova(rotulo: &'static str) -> Self {
        Opcao { rotulo }
    }

    /// A letra do atalho, em maiúscula (a única maiúscula do rótulo).
    pub fn atalho(&self) -> char {
        self.rotulo
            .chars()
            .find(|c| c.is_uppercase())
            .unwrap_or_else(|| self.rotulo.chars().next().unwrap_or(' '))
            .to_uppercase()
            .next()
            .unwrap_or(' ')
    }
}

/// Um pedido ao usuário ("Primeiro ponto", "Selecione objetos", "Distância <18>").
#[derive(Clone, Debug, PartialEq)]
pub struct Pedido {
    pub tipo: TipoDePedido,
    pub texto: &'static str,
    pub opcoes: Vec<Opcao>,
    /// O valor lembrado, já em texto (vai entre `< >`).
    pub valor_atual: Option<String>,
}

impl Pedido {
    pub fn novo(tipo: TipoDePedido, texto: &'static str) -> Self {
        Pedido {
            tipo,
            texto,
            opcoes: Vec::new(),
            valor_atual: None,
        }
    }

    pub fn com_opcoes(mut self, rotulos: &[&'static str]) -> Self {
        self.opcoes = rotulos.iter().map(|r| Opcao::nova(r)).collect();
        self
    }

    pub fn com_valor(mut self, valor: impl Into<String>) -> Self {
        self.valor_atual = Some(valor.into());
        self
    }

    /// A linha como o usuário a vê: `Texto ou [Op1/Op2] <valor>:`. Pedido que termina em `?`
    /// leva as opções sem o "ou".
    pub fn formatar(&self) -> String {
        let mut s = self.texto.to_owned();
        if !self.opcoes.is_empty() {
            let lista: Vec<&str> = self.opcoes.iter().map(|o| o.rotulo).collect();
            let liga = if s.ends_with('?') { " " } else { " ou " };
            s.push_str(liga);
            s.push('[');
            s.push_str(&lista.join("/"));
            s.push(']');
        }
        if let Some(v) = &self.valor_atual {
            s.push_str(" <");
            s.push_str(v);
            s.push('>');
        }
        s.push(':');
        s
    }
}

/// Um número em texto como o pedido o mostra (sem zeros à direita, vírgula decimal).
pub fn numero_em_texto(v: f64) -> String {
    if v == v.trunc() && v.abs() < 1e15 {
        format!("{v:.0}")
    } else {
        let s = format!("{v:.4}");
        s.trim_end_matches('0')
            .trim_end_matches('.')
            .replace('.', ",")
    }
}

impl NomeDoComando {
    /// Todos os comandos feitos.
    pub const TODOS: &'static [NomeDoComando] = &[
        NomeDoComando::Linha,
        NomeDoComando::Polilinha,
        NomeDoComando::Circulo,
        NomeDoComando::Arco,
        NomeDoComando::Retangulo,
        NomeDoComando::Texto,
        NomeDoComando::TextoMultilinha,
        NomeDoComando::Ponto,
        NomeDoComando::CotaLinear,
        NomeDoComando::CotaAlinhada,
        NomeDoComando::Hachura,
        NomeDoComando::Mover,
        NomeDoComando::Copiar,
        NomeDoComando::Girar,
        NomeDoComando::Escalar,
        NomeDoComando::Espelhar,
        NomeDoComando::ArranjoRetangular,
        NomeDoComando::ArranjoPolar,
        NomeDoComando::Apagar,
        NomeDoComando::Aparar,
        NomeDoComando::Estender,
        NomeDoComando::Deslocar,
        NomeDoComando::Concordar,
        NomeDoComando::Chanfrar,
        NomeDoComando::Esticar,
        NomeDoComando::Quebrar,
        NomeDoComando::Alongar,
        NomeDoComando::Unir,
        NomeDoComando::Explodir,
        NomeDoComando::OrdemDeDesenho,
        NomeDoComando::IgualarPropriedades,
        NomeDoComando::MudarCamada,
        NomeDoComando::MudarCor,
        NomeDoComando::MudarTipoDeLinha,
    ];

    /// O nome em português (o que o histórico mostra).
    pub fn nome(self) -> &'static str {
        use NomeDoComando::*;
        match self {
            Linha => "Linha",
            Polilinha => "Polilinha",
            Circulo => "Círculo",
            Arco => "Arco",
            Retangulo => "Retângulo",
            Texto => "Texto",
            TextoMultilinha => "Texto de vários parágrafos",
            Ponto => "Ponto",
            CotaLinear => "Cota linear",
            CotaAlinhada => "Cota alinhada",
            Hachura => "Hachura",
            Mover => "Mover",
            Copiar => "Copiar",
            Girar => "Girar",
            Escalar => "Escalar",
            Espelhar => "Espelhar",
            ArranjoRetangular => "Arranjo retangular",
            ArranjoPolar => "Arranjo polar",
            Apagar => "Apagar",
            Aparar => "Aparar",
            Estender => "Estender",
            Deslocar => "Deslocar",
            Concordar => "Concordar",
            Chanfrar => "Chanfrar",
            Esticar => "Esticar",
            Quebrar => "Quebrar",
            Alongar => "Alongar",
            Unir => "Unir",
            Explodir => "Explodir",
            OrdemDeDesenho => "Ordem de desenho",
            IgualarPropriedades => "Igualar propriedades",
            MudarCamada => "Mudar camada",
            MudarCor => "Mudar cor",
            MudarTipoDeLinha => "Mudar tipo de linha",
        }
    }

    /// O apelido do AutoCAD (vazio se o AutoCAD não tem um curto).
    pub fn apelido(self) -> &'static str {
        use NomeDoComando::*;
        match self {
            Linha => "L",
            Polilinha => "PL",
            Circulo => "C",
            Arco => "A",
            Retangulo => "REC",
            Texto => "DT",
            TextoMultilinha => "MT",
            Ponto => "PO",
            CotaLinear => "DLI",
            CotaAlinhada => "DAL",
            Hachura => "H",
            Mover => "M",
            Copiar => "CO",
            Girar => "RO",
            Escalar => "SC",
            Espelhar => "MI",
            ArranjoRetangular => "ARRAYRECT",
            ArranjoPolar => "ARRAYPOLAR",
            Apagar => "E",
            Aparar => "TR",
            Estender => "EX",
            Deslocar => "O",
            Concordar => "F",
            Chanfrar => "CHA",
            Esticar => "S",
            Quebrar => "BR",
            Alongar => "LEN",
            Unir => "J",
            Explodir => "X",
            OrdemDeDesenho => "DR",
            IgualarPropriedades => "MA",
            MudarCamada => "CAMADA",
            MudarCor => "COR",
            MudarTipoDeLinha => "TIPOLINHA",
        }
    }

    /// O comando pelo apelido ou pelo nome (sem diferença de maiúsculas).
    pub fn por_apelido(texto: &str) -> Option<NomeDoComando> {
        let t = texto.trim();
        Self::TODOS
            .iter()
            .copied()
            .find(|n| n.apelido().eq_ignore_ascii_case(t) || n.nome().eq_ignore_ascii_case(t))
    }

    /// Os pedidos do comando, na ordem, com os valores lembrados.
    pub fn pedidos(self, m: &MemoriaDosComandos) -> Vec<Pedido> {
        use TipoDePedido as T;
        let sel = || Pedido::novo(T::Selecao, "Selecione objetos");
        match self {
            Self::Linha => vec![
                Pedido::novo(T::Ponto, "Primeiro ponto"),
                Pedido::novo(T::Ponto, "Próximo ponto").com_opcoes(&["Desfazer"]),
            ],
            Self::Polilinha => vec![
                Pedido::novo(T::Ponto, "Ponto inicial"),
                Pedido::novo(T::Ponto, "Próximo ponto").com_opcoes(&["Arco", "Fechar", "Desfazer"]),
            ],
            Self::Circulo => vec![
                Pedido::novo(T::Ponto, "Centro do círculo").com_opcoes(&["3P", "2P"]),
                Pedido::novo(T::Distancia, "Raio do círculo")
                    .com_opcoes(&["Diâmetro"])
                    .com_valor(numero_em_texto(m.raio_do_circulo)),
            ],
            Self::Arco => vec![
                Pedido::novo(T::Ponto, "Primeiro ponto do arco").com_opcoes(&["Centro"]),
                Pedido::novo(T::Ponto, "Segundo ponto do arco").com_opcoes(&["Centro", "Fim"]),
                Pedido::novo(T::Ponto, "Ponto final do arco"),
            ],
            Self::Retangulo => vec![
                Pedido::novo(T::Ponto, "Primeiro canto").com_opcoes(&["Concordância"]),
                Pedido::novo(T::Ponto, "Outro canto").com_opcoes(&["Dimensões"]),
            ],
            Self::Texto => vec![
                Pedido::novo(T::Ponto, "Ponto inicial do texto"),
                Pedido::novo(T::Distancia, "Altura").com_valor(numero_em_texto(m.altura_do_texto)),
                Pedido::novo(T::Angulo, "Ângulo de rotação").com_valor("0"),
                Pedido::novo(T::Texto, "Texto"),
            ],
            Self::TextoMultilinha => vec![
                Pedido::novo(T::Ponto, "Primeiro canto"),
                Pedido::novo(T::Ponto, "Canto oposto").com_opcoes(&["Altura", "Largura"]),
                Pedido::novo(T::Texto, "Texto"),
            ],
            Self::Ponto => vec![Pedido::novo(T::Ponto, "Ponto")],
            Self::CotaLinear => vec![
                Pedido::novo(
                    T::Ponto,
                    "Origem da primeira linha de extensão ou <selecionar objeto>",
                ),
                Pedido::novo(T::Ponto, "Origem da segunda linha de extensão"),
                Pedido::novo(T::Ponto, "Posição da linha de cota").com_opcoes(&[
                    "Texto",
                    "Ângulo",
                    "Horizontal",
                    "Vertical",
                    "Rotacionada",
                ]),
            ],
            Self::CotaAlinhada => vec![
                Pedido::novo(
                    T::Ponto,
                    "Origem da primeira linha de extensão ou <selecionar objeto>",
                ),
                Pedido::novo(T::Ponto, "Origem da segunda linha de extensão"),
                Pedido::novo(T::Ponto, "Posição da linha de cota").com_opcoes(&["Texto", "Ângulo"]),
            ],
            Self::Hachura => vec![
                Pedido::novo(T::Selecao, "Selecione os contornos fechados")
                    .com_opcoes(&["Padrão", "Ângulo", "Escala"]),
            ],
            Self::Mover => vec![
                sel(),
                Pedido::novo(T::Ponto, "Ponto base").com_opcoes(&["Deslocamento"]),
                Pedido::novo(T::Ponto, "Segundo ponto")
                    .com_valor("usar o primeiro ponto como deslocamento"),
            ],
            Self::Copiar => vec![
                sel(),
                Pedido::novo(T::Ponto, "Ponto base").com_opcoes(&["Deslocamento", "mOdo"]),
                Pedido::novo(T::Ponto, "Segundo ponto")
                    .com_opcoes(&["Arranjo", "Sair"])
                    .com_valor("Sair"),
            ],
            Self::Girar => vec![
                sel(),
                Pedido::novo(T::Ponto, "Ponto base"),
                Pedido::novo(T::Angulo, "Ângulo de rotação")
                    .com_opcoes(&["Cópia", "Referência"])
                    .com_valor("0"),
            ],
            Self::Escalar => vec![
                sel(),
                Pedido::novo(T::Ponto, "Ponto base"),
                Pedido::novo(T::Numero, "Fator de escala")
                    .com_opcoes(&["Cópia", "Referência"])
                    .com_valor("1"),
            ],
            Self::Espelhar => vec![
                sel(),
                Pedido::novo(T::Ponto, "Primeiro ponto da linha de espelho"),
                Pedido::novo(T::Ponto, "Segundo ponto da linha de espelho"),
                Pedido::novo(T::Opcao, "Apagar os objetos de origem?")
                    .com_opcoes(&["Sim", "Não"])
                    .com_valor(if m.apagar_origem_no_espelho { "S" } else { "N" }),
            ],
            Self::ArranjoRetangular => vec![
                sel(),
                Pedido::novo(T::Numero, "Número de linhas")
                    .com_valor(m.linhas_do_arranjo.to_string()),
                Pedido::novo(T::Numero, "Número de colunas")
                    .com_valor(m.colunas_do_arranjo.to_string()),
                Pedido::novo(T::Distancia, "Espaçamento entre linhas"),
                Pedido::novo(T::Distancia, "Espaçamento entre colunas"),
            ],
            Self::ArranjoPolar => vec![
                sel(),
                Pedido::novo(T::Ponto, "Ponto central do arranjo"),
                Pedido::novo(T::Numero, "Número de itens")
                    .com_valor(m.itens_do_arranjo_polar.to_string()),
                Pedido::novo(T::Angulo, "Ângulo a preencher").com_valor("360"),
                Pedido::novo(T::Opcao, "Girar os itens?")
                    .com_opcoes(&["Sim", "Não"])
                    .com_valor("S"),
            ],
            Self::Apagar => vec![sel()],
            Self::Aparar => vec![
                Pedido::novo(T::Selecao, "Selecione as arestas de corte")
                    .com_valor("selecionar tudo"),
                Pedido::novo(T::Selecao, "Selecione o objeto a aparar (Shift estende)")
                    .com_opcoes(&[
                        "Cerca",
                        "cRuzamento",
                        "Projeção",
                        "Aresta",
                        "apaGar",
                        "Desfazer",
                    ])
                    .com_valor(match m.modo_aparar {
                        ModoDeAparar::Rapido => "rápido",
                        ModoDeAparar::Padrao => "padrão",
                    }),
            ],
            Self::Deslocar => vec![
                Pedido::novo(T::Distancia, "Distância de deslocamento")
                    .com_opcoes(&["Passando", "Apagar", "Camada"])
                    .com_valor(match m.distancia_deslocamento {
                        Some(d) => numero_em_texto(d),
                        None => "Passando".to_owned(),
                    }),
                Pedido::novo(T::Selecao, "Selecione o objeto a deslocar")
                    .com_opcoes(&["Sair", "Desfazer"])
                    .com_valor("Sair"),
                Pedido::novo(T::Ponto, "Ponto do lado a deslocar")
                    .com_opcoes(&["Sair", "Múltiplo", "Desfazer"])
                    .com_valor("próximo objeto"),
            ],
            Self::Concordar => vec![
                Pedido::novo(T::Selecao, "Selecione o primeiro objeto")
                    .com_opcoes(&["Desfazer", "Polilinha", "Raio", "Aparar", "Múltiplo"])
                    .com_valor(format!(
                        "raio {}, {}",
                        numero_em_texto(m.raio_concordancia),
                        if m.aparar_na_concordancia {
                            "aparar"
                        } else {
                            "não aparar"
                        }
                    )),
                Pedido::novo(T::Selecao, "Selecione o segundo objeto"),
            ],
            Self::Chanfrar => vec![
                Pedido::novo(T::Selecao, "Selecione a primeira linha")
                    .com_opcoes(&[
                        "Desfazer",
                        "Polilinha",
                        "disTância",
                        "Ângulo",
                        "apaRar",
                        "mEtodo",
                        "Múltiplo",
                    ])
                    .com_valor(format!(
                        "distâncias {} e {}",
                        numero_em_texto(m.chanfro_distancia1),
                        numero_em_texto(m.chanfro_distancia2)
                    )),
                Pedido::novo(T::Selecao, "Selecione a segunda linha"),
            ],
            Self::Esticar => vec![
                Pedido::novo(
                    T::Selecao,
                    "Selecione os objetos com uma janela de cruzamento",
                ),
                Pedido::novo(T::Ponto, "Ponto base").com_opcoes(&["Deslocamento"]),
                Pedido::novo(T::Ponto, "Segundo ponto")
                    .com_valor("usar o primeiro ponto como deslocamento"),
            ],
            Self::Quebrar => vec![
                Pedido::novo(T::Selecao, "Selecione o objeto"),
                Pedido::novo(T::Ponto, "Segundo ponto de quebra")
                    .com_opcoes(&["Primeiro ponto"])
                    .com_valor("@ quebra no próprio ponto"),
            ],
            Self::Alongar => vec![
                Pedido::novo(T::Selecao, "Selecione o objeto").com_opcoes(&[
                    "Delta",
                    "Porcentagem",
                    "Total",
                ]),
                Pedido::novo(T::Distancia, "Valor do alongamento"),
                Pedido::novo(T::Ponto, "Ponta do objeto a alongar"),
            ],
            Self::Unir => vec![Pedido::novo(T::Selecao, "Selecione os objetos a unir")],
            Self::Explodir => vec![Pedido::novo(T::Selecao, "Selecione os objetos a explodir")],
            Self::OrdemDeDesenho => vec![
                sel(),
                Pedido::novo(T::Opcao, "Ordem de desenho")
                    .com_opcoes(&["Frente", "Trás", "tExto", "Hachura"])
                    .com_valor("Frente"),
            ],
            Self::IgualarPropriedades => vec![
                Pedido::novo(T::Selecao, "Selecione o objeto de origem"),
                Pedido::novo(T::Selecao, "Selecione os objetos de destino")
                    .com_opcoes(&["Configurações"]),
            ],
            Self::MudarCamada => vec![sel(), Pedido::novo(T::Texto, "Nome da camada")],
            Self::MudarCor => vec![
                sel(),
                Pedido::novo(T::Texto, "Cor")
                    .com_opcoes(&["porCamada", "porBloco"])
                    .com_valor("porCamada"),
            ],
            Self::MudarTipoDeLinha => vec![
                sel(),
                Pedido::novo(T::Texto, "Tipo de linha")
                    .com_opcoes(&["porCamada", "porBloco"])
                    .com_valor("porCamada"),
            ],
            Self::Estender => vec![
                Pedido::novo(T::Selecao, "Selecione as arestas limite")
                    .com_valor("selecionar tudo"),
                Pedido::novo(T::Selecao, "Selecione o objeto a estender (Shift apara)")
                    .com_opcoes(&["Cerca", "cRuzamento", "Projeção", "Aresta", "Desfazer"]),
            ],
        }
    }
}

// ---------------------------------------------------------------------------------------
// O comando com os parâmetros
// ---------------------------------------------------------------------------------------

/// Um comando com os parâmetros já resolvidos. [`aplicar`] o roda sobre o documento.
#[derive(Clone, Debug)]
pub enum Comando {
    Linha {
        a: Ponto2D,
        b: Ponto2D,
    },
    Polilinha {
        vertices: Vec<(Ponto2D, f64)>,
        fechada: bool,
    },
    CirculoCentroRaio {
        centro: Ponto2D,
        raio: f64,
    },
    Circulo2P {
        a: Ponto2D,
        b: Ponto2D,
    },
    Circulo3P {
        a: Ponto2D,
        b: Ponto2D,
        c: Ponto2D,
    },
    Arco3P {
        a: Ponto2D,
        m: Ponto2D,
        b: Ponto2D,
    },
    ArcoCentroInicioFim {
        centro: Ponto2D,
        inicio: Ponto2D,
        fim: Ponto2D,
    },
    Retangulo {
        c1: Ponto2D,
        c2: Ponto2D,
        raio_concordancia: f64,
    },
    Texto {
        posicao: Ponto2D,
        altura: f64,
        rotacao: f64,
        valor: String,
    },
    TextoMultilinha {
        posicao: Ponto2D,
        altura: f64,
        largura_caixa: f64,
        valor: String,
    },
    Ponto {
        ponto: Ponto2D,
    },
    CotaLinear {
        a: PontoDaCota,
        b: PontoDaCota,
        linha: Ponto2D,
        rotacao: f64,
        estilo: String,
    },
    CotaAlinhada {
        a: PontoDaCota,
        b: PontoDaCota,
        linha: Ponto2D,
        estilo: String,
    },
    Hachura {
        contornos: Vec<Id<Entidade2D>>,
        padrao: PadraoDeHachura,
    },
    Mover {
        ids: Vec<Id<Entidade2D>>,
        de: Ponto2D,
        para: Ponto2D,
    },
    Copiar {
        ids: Vec<Id<Entidade2D>>,
        base: Ponto2D,
        destinos: Vec<Ponto2D>,
    },
    Girar {
        ids: Vec<Id<Entidade2D>>,
        centro: Ponto2D,
        graus: f64,
        com_copia: bool,
    },
    GirarPorReferencia {
        ids: Vec<Id<Entidade2D>>,
        centro: Ponto2D,
        angulo_referencia: f64,
        novo_angulo: f64,
        com_copia: bool,
    },
    Escalar {
        ids: Vec<Id<Entidade2D>>,
        base: Ponto2D,
        fator: f64,
        com_copia: bool,
    },
    EscalarPorReferencia {
        ids: Vec<Id<Entidade2D>>,
        base: Ponto2D,
        comprimento_referencia: f64,
        novo_comprimento: f64,
        com_copia: bool,
    },
    Espelhar {
        ids: Vec<Id<Entidade2D>>,
        p1: Ponto2D,
        p2: Ponto2D,
        apagar_origem: bool,
        texto_legivel: bool,
    },
    ArranjoRetangular {
        ids: Vec<Id<Entidade2D>>,
        linhas: u32,
        colunas: u32,
        espacamento_linhas: f64,
        espacamento_colunas: f64,
    },
    ArranjoPolar {
        ids: Vec<Id<Entidade2D>>,
        centro: Ponto2D,
        itens: u32,
        angulo_total: f64,
        girar_itens: bool,
    },
    Apagar {
        ids: Vec<Id<Entidade2D>>,
    },
    /// `arestas` vazio = modo rápido (todo objeto visível corta).
    Aparar {
        arestas: Vec<Id<Entidade2D>>,
        alvos: Vec<(Id<Entidade2D>, Ponto2D)>,
        shift: bool,
        arestas_estendidas: bool,
    },
    Deslocar {
        origem: Id<Entidade2D>,
        distancia: Distancia,
        /// Um ponto por cópia (o modo múltiplo tem vários); ignorado ao passar por um ponto.
        lados: Vec<Ponto2D>,
        opcoes: OpcoesDeDeslocar,
    },
    Concordar {
        a: (Id<Entidade2D>, Ponto2D),
        b: (Id<Entidade2D>, Ponto2D),
        raio: f64,
        aparar: bool,
    },
    Chanfrar {
        a: (Id<Entidade2D>, Ponto2D),
        b: (Id<Entidade2D>, Ponto2D),
        distancia1: f64,
        distancia2: f64,
        aparar: bool,
    },
    Esticar {
        ids: Vec<Id<Entidade2D>>,
        janela: (Ponto2D, Ponto2D),
        base: Ponto2D,
        destino: Ponto2D,
    },
    /// Sem `segundo`, quebra no ponto (`@`): divide em dois sem tirar nada.
    Quebrar {
        id: Id<Entidade2D>,
        primeiro: Ponto2D,
        segundo: Option<Ponto2D>,
    },
    Alongar {
        alvos: Vec<(Id<Entidade2D>, Ponto2D)>,
        modo: ModoDeAlongar,
    },
    Unir {
        ids: Vec<Id<Entidade2D>>,
    },
    Explodir {
        ids: Vec<Id<Entidade2D>>,
    },
    OrdemDeDesenho {
        ids: Vec<Id<Entidade2D>>,
        ordem: Ordem,
    },
    IgualarPropriedades {
        origem: Id<Entidade2D>,
        destinos: Vec<Id<Entidade2D>>,
        quais: QuaisPropriedades,
    },
    MudarCamada {
        ids: Vec<Id<Entidade2D>>,
        nome: String,
    },
    MudarCor {
        ids: Vec<Id<Entidade2D>>,
        cor: CorDeEntidade,
    },
    MudarTipoDeLinha {
        ids: Vec<Id<Entidade2D>>,
        nome: String,
    },
    /// `limites` vazio = todo objeto visível limita.
    Estender {
        limites: Vec<Id<Entidade2D>>,
        alvos: Vec<(Id<Entidade2D>, Ponto2D)>,
        shift: bool,
        limites_estendidos: bool,
    },
}

impl Comando {
    /// O nome do comando (e dos pedidos).
    pub fn nome(&self) -> NomeDoComando {
        use Comando::*;
        match self {
            Linha { .. } => NomeDoComando::Linha,
            Polilinha { .. } => NomeDoComando::Polilinha,
            CirculoCentroRaio { .. } | Circulo2P { .. } | Circulo3P { .. } => {
                NomeDoComando::Circulo
            }
            Arco3P { .. } | ArcoCentroInicioFim { .. } => NomeDoComando::Arco,
            Retangulo { .. } => NomeDoComando::Retangulo,
            Texto { .. } => NomeDoComando::Texto,
            TextoMultilinha { .. } => NomeDoComando::TextoMultilinha,
            Ponto { .. } => NomeDoComando::Ponto,
            CotaLinear { .. } => NomeDoComando::CotaLinear,
            CotaAlinhada { .. } => NomeDoComando::CotaAlinhada,
            Hachura { .. } => NomeDoComando::Hachura,
            Mover { .. } => NomeDoComando::Mover,
            Copiar { .. } => NomeDoComando::Copiar,
            Girar { .. } | GirarPorReferencia { .. } => NomeDoComando::Girar,
            Escalar { .. } | EscalarPorReferencia { .. } => NomeDoComando::Escalar,
            Espelhar { .. } => NomeDoComando::Espelhar,
            ArranjoRetangular { .. } => NomeDoComando::ArranjoRetangular,
            ArranjoPolar { .. } => NomeDoComando::ArranjoPolar,
            Apagar { .. } => NomeDoComando::Apagar,
            Aparar { .. } => NomeDoComando::Aparar,
            Estender { .. } => NomeDoComando::Estender,
            Deslocar { .. } => NomeDoComando::Deslocar,
            Concordar { .. } => NomeDoComando::Concordar,
            Chanfrar { .. } => NomeDoComando::Chanfrar,
            Esticar { .. } => NomeDoComando::Esticar,
            Quebrar { .. } => NomeDoComando::Quebrar,
            Alongar { .. } => NomeDoComando::Alongar,
            Unir { .. } => NomeDoComando::Unir,
            Explodir { .. } => NomeDoComando::Explodir,
            OrdemDeDesenho { .. } => NomeDoComando::OrdemDeDesenho,
            IgualarPropriedades { .. } => NomeDoComando::IgualarPropriedades,
            MudarCamada { .. } => NomeDoComando::MudarCamada,
            MudarCor { .. } => NomeDoComando::MudarCor,
            MudarTipoDeLinha { .. } => NomeDoComando::MudarTipoDeLinha,
        }
    }
}

/// Roda o comando sobre o documento e atualiza a memória (só se funcionou). **Não** registra no
/// desfazer: quem chama usa [`executar`] (ou [`editar_desenho`]).
pub fn aplicar(
    comando: &Comando,
    documento: &mut Documento2D,
    ctx: &Contexto<'_>,
    memoria: &mut MemoriaDosComandos,
) -> ResultadoEdicao {
    use Comando::*;
    let r = match comando {
        Linha { a, b } => desenho::linha(documento, *a, *b, ctx),
        Polilinha { vertices, fechada } => desenho::polilinha(documento, vertices, *fechada, ctx),
        CirculoCentroRaio { centro, raio } => {
            desenho::circulo_centro_raio(documento, *centro, *raio, ctx)
        }
        Circulo2P { a, b } => desenho::circulo_2p(documento, *a, *b, ctx),
        Circulo3P { a, b, c } => desenho::circulo_3p(documento, *a, *b, *c, ctx),
        Arco3P { a, m, b } => desenho::arco_3p(documento, *a, *m, *b, ctx),
        ArcoCentroInicioFim {
            centro,
            inicio,
            fim,
        } => desenho::arco_centro_inicio_fim(documento, *centro, *inicio, *fim, ctx),
        Retangulo {
            c1,
            c2,
            raio_concordancia,
        } => desenho::retangulo(documento, *c1, *c2, *raio_concordancia, ctx),
        Texto {
            posicao,
            altura,
            rotacao,
            valor,
        } => desenho::texto(documento, *posicao, *altura, *rotacao, valor, ctx),
        TextoMultilinha {
            posicao,
            altura,
            largura_caixa,
            valor,
        } => desenho::texto_multilinha(documento, *posicao, *altura, *largura_caixa, valor, ctx),
        Ponto { ponto } => desenho::ponto(documento, *ponto, ctx),
        CotaLinear {
            a,
            b,
            linha,
            rotacao,
            estilo,
        } => desenho::cota_linear(documento, *a, *b, *linha, *rotacao, estilo, ctx),
        CotaAlinhada {
            a,
            b,
            linha,
            estilo,
        } => desenho::cota_alinhada(documento, *a, *b, *linha, estilo, ctx),
        Hachura { contornos, padrao } => desenho::hachura(documento, contornos, *padrao, ctx),
        Mover { ids, de, para } => movimento::mover(documento, ids, *de, *para, ctx),
        Copiar {
            ids,
            base,
            destinos,
        } => movimento::copiar(documento, ids, *base, destinos, ctx),
        Girar {
            ids,
            centro,
            graus,
            com_copia,
        } => movimento::girar(documento, ids, *centro, *graus, *com_copia, ctx),
        GirarPorReferencia {
            ids,
            centro,
            angulo_referencia,
            novo_angulo,
            com_copia,
        } => movimento::girar_por_referencia(
            documento,
            ids,
            *centro,
            *angulo_referencia,
            *novo_angulo,
            *com_copia,
            ctx,
        ),
        Escalar {
            ids,
            base,
            fator,
            com_copia,
        } => movimento::escalar(documento, ids, *base, *fator, *com_copia, ctx),
        EscalarPorReferencia {
            ids,
            base,
            comprimento_referencia,
            novo_comprimento,
            com_copia,
        } => movimento::escalar_por_referencia(
            documento,
            ids,
            *base,
            *comprimento_referencia,
            *novo_comprimento,
            *com_copia,
            ctx,
        ),
        Espelhar {
            ids,
            p1,
            p2,
            apagar_origem,
            texto_legivel,
        } => movimento::espelhar(
            documento,
            ids,
            *p1,
            *p2,
            *apagar_origem,
            *texto_legivel,
            ctx,
        ),
        ArranjoRetangular {
            ids,
            linhas,
            colunas,
            espacamento_linhas,
            espacamento_colunas,
        } => movimento::arranjo_retangular(
            documento,
            ids,
            *linhas,
            *colunas,
            *espacamento_linhas,
            *espacamento_colunas,
            ctx,
        ),
        ArranjoPolar {
            ids,
            centro,
            itens,
            angulo_total,
            girar_itens,
        } => movimento::arranjo_polar(
            documento,
            ids,
            *centro,
            *itens,
            *angulo_total,
            *girar_itens,
            ctx,
        ),
        Apagar { ids } => apagar(documento, ids),
        Aparar {
            arestas,
            alvos,
            shift,
            arestas_estendidas,
        } => cortar::aparar(
            documento,
            lista_de_arestas(arestas),
            alvos,
            *shift,
            *arestas_estendidas,
            ctx,
        ),
        Quebrar {
            id,
            primeiro,
            segundo,
        } => match segundo {
            Some(q) => quebrar::quebrar(documento, *id, *primeiro, *q, ctx),
            None => quebrar::quebrar_em_ponto(documento, *id, *primeiro, ctx),
        },
        Alongar { alvos, modo } => quebrar::alongar(documento, alvos, *modo, ctx),
        Unir { ids } => unir::unir(documento, ids, ctx),
        Explodir { ids } => explodir::explodir(documento, ids, ctx),
        OrdemDeDesenho { ids, ordem } => ordem::ordem_de_desenho(documento, ids, *ordem, ctx),
        IgualarPropriedades {
            origem,
            destinos,
            quais,
        } => propriedades::igualar_propriedades(documento, *origem, destinos, *quais, ctx),
        MudarCamada { ids, nome } => propriedades::mudar_camada(documento, ids, nome, ctx),
        MudarCor { ids, cor } => propriedades::mudar_cor(documento, ids, *cor, ctx),
        MudarTipoDeLinha { ids, nome } => {
            propriedades::mudar_tipo_de_linha(documento, ids, nome, ctx)
        }
        Esticar {
            ids,
            janela,
            base,
            destino,
        } => esticar::esticar(documento, ids, *janela, *base, *destino, ctx),
        Concordar { a, b, raio, aparar } => {
            concordar::concordar(documento, *a, *b, *raio, *aparar, ctx)
        }
        Chanfrar {
            a,
            b,
            distancia1,
            distancia2,
            aparar,
        } => concordar::chanfrar(documento, *a, *b, *distancia1, *distancia2, *aparar, ctx),
        Deslocar {
            origem,
            distancia,
            lados,
            opcoes,
        } => deslocar::deslocar(documento, *origem, *distancia, lados, *opcoes, ctx),
        Estender {
            limites,
            alvos,
            shift,
            limites_estendidos,
        } => cortar::estender(
            documento,
            lista_de_arestas(limites),
            alvos,
            *shift,
            *limites_estendidos,
            ctx,
        ),
    };
    if r.mudou {
        lembrar(comando, memoria);
    }
    r
}

fn lista_de_arestas(ids: &[Id<Entidade2D>]) -> Arestas<'_> {
    if ids.is_empty() {
        Arestas::Todas
    } else {
        Arestas::Lista(ids)
    }
}

/// Os valores que o comando deixa na memória da sessão.
fn lembrar(comando: &Comando, m: &mut MemoriaDosComandos) {
    use Comando::*;
    match comando {
        CirculoCentroRaio { raio, .. } => m.raio_do_circulo = *raio,
        Texto { altura, .. } | TextoMultilinha { altura, .. } => m.altura_do_texto = *altura,
        Espelhar {
            apagar_origem,
            texto_legivel,
            ..
        } => {
            m.apagar_origem_no_espelho = *apagar_origem;
            m.texto_legivel_no_espelho = *texto_legivel;
        }
        ArranjoRetangular {
            linhas, colunas, ..
        } => {
            m.linhas_do_arranjo = *linhas;
            m.colunas_do_arranjo = *colunas;
        }
        ArranjoPolar { itens, .. } => m.itens_do_arranjo_polar = *itens,
        Concordar { raio, aparar, .. } => {
            m.raio_concordancia = *raio;
            m.aparar_na_concordancia = *aparar;
        }
        Chanfrar {
            distancia1,
            distancia2,
            aparar,
            ..
        } => {
            m.chanfro_distancia1 = *distancia1;
            m.chanfro_distancia2 = *distancia2;
            m.aparar_na_concordancia = *aparar;
        }
        Deslocar {
            distancia, opcoes, ..
        } => {
            if let Distancia::Fixa(d) = distancia {
                m.distancia_deslocamento = Some(*d);
            }
            m.apagar_origem_deslocamento = opcoes.apagar_origem;
            m.camada_da_origem_no_deslocamento = opcoes.camada_da_origem;
        }
        Aparar { arestas, .. }
        | Estender {
            limites: arestas, ..
        } => {
            m.modo_aparar = if arestas.is_empty() {
                ModoDeAparar::Rapido
            } else {
                ModoDeAparar::Padrao
            };
        }
        _ => {}
    }
}

/// Roda o comando numa transação do projeto: **um passo no histórico** (E13), com o nome do
/// comando. Recusa não registra nada.
pub fn executar(
    projeto: &mut Projeto,
    historico: &mut Historico,
    desenho: Id<Desenho2D>,
    comando: &Comando,
    ctx: &Contexto<'_>,
    memoria: &mut MemoriaDosComandos,
) -> Result<ResultadoEdicao, Erro> {
    editar_desenho(
        projeto,
        historico,
        desenho,
        comando.nome().nome(),
        |documento| aplicar(comando, documento, ctx, memoria),
    )
}
