//! A linha de comando como dados: as mensagens (uma lista de linhas), o histórico dos comandos
//! digitados, a leitura de números e a escolha de uma opção entre colchetes.
//!
//! Nada aqui sabe de tela: a tela mostra [`LinhaDeComando::linhas`] e o
//! [`LinhaDeComando::prompt`] e devolve o texto digitado a
//! [`Planta::linha_enter`](super::Planta::linha_enter).

use std::collections::VecDeque;

use cad2d::comandos::Opcao;

use super::verbos::normalizar;

/// Quantas linhas de mensagem a linha de comando guarda.
pub const LIMITE_DE_LINHAS: usize = 500;
/// Quantos comandos digitados o histórico guarda.
pub const LIMITE_DO_HISTORICO: usize = 100;
/// O maior valor (em módulo) aceito num número digitado: 1e9, o mesmo teto das coordenadas.
pub const LIMITE_DE_NUMERO: f64 = 1e9;

/// De que tipo é uma linha de mensagem.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TipoDeLinha {
    /// O que o usuário digitou (ou o botão que ele apertou).
    Eco,
    /// O pedido do comando (`Próximo ponto ou [Desfazer]:`).
    Pedido,
    /// Informação do programa.
    Info,
    /// Aviso (o comando fez, mas há o que ler).
    Aviso,
    /// Recusa ou entrada que não vale.
    Erro,
}

/// Uma linha da lista de mensagens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Linha {
    pub tipo: TipoDeLinha,
    pub texto: String,
}

/// As mensagens, o pedido de agora e o histórico dos comandos digitados.
#[derive(Clone, Debug)]
pub struct LinhaDeComando {
    linhas: VecDeque<Linha>,
    historico: Vec<String>,
    posicao_no_historico: Option<usize>,
    prompt: String,
}

impl Default for LinhaDeComando {
    fn default() -> Self {
        LinhaDeComando {
            linhas: VecDeque::new(),
            historico: Vec::new(),
            posicao_no_historico: None,
            prompt: "Comando:".to_owned(),
        }
    }
}

impl LinhaDeComando {
    /// Todas as linhas de mensagem, da mais antiga à mais nova.
    pub fn linhas(&self) -> &VecDeque<Linha> {
        &self.linhas
    }

    /// Os textos das últimas `n` linhas (para os testes e para a tela mostrar poucas).
    pub fn ultimas(&self, n: usize) -> Vec<&str> {
        let ini = self.linhas.len().saturating_sub(n);
        self.linhas
            .iter()
            .skip(ini)
            .map(|l| l.texto.as_str())
            .collect()
    }

    /// O pedido de agora: "Comando:" sem comando ativo, ou o pedido do comando.
    pub fn prompt(&self) -> &str {
        &self.prompt
    }

    fn empurrar(&mut self, tipo: TipoDeLinha, texto: impl Into<String>) {
        if self.linhas.len() == LIMITE_DE_LINHAS {
            self.linhas.pop_front();
        }
        self.linhas.push_back(Linha {
            tipo,
            texto: texto.into(),
        });
    }

    /// Esvazia as mensagens (o histórico dos comandos digitados fica).
    pub(super) fn limpar_mensagens(&mut self) {
        self.linhas.clear();
    }

    pub(super) fn ecoar(&mut self, texto: impl Into<String>) {
        self.empurrar(TipoDeLinha::Eco, texto);
    }

    pub(super) fn pedir(&mut self, texto: impl Into<String>) {
        let t = texto.into();
        self.prompt.clone_from(&t);
        self.empurrar(TipoDeLinha::Pedido, t);
    }

    pub(super) fn info(&mut self, texto: impl Into<String>) {
        self.empurrar(TipoDeLinha::Info, texto);
    }

    pub(super) fn aviso(&mut self, texto: impl Into<String>) {
        self.empurrar(TipoDeLinha::Aviso, texto);
    }

    pub(super) fn erro(&mut self, texto: impl Into<String>) {
        self.empurrar(TipoDeLinha::Erro, texto);
    }

    /// Guarda um texto digitado no histórico (não guarda vazio, nem o mesmo duas vezes seguidas).
    pub(super) fn guardar_digitado(&mut self, texto: &str) {
        self.posicao_no_historico = None;
        let t = texto.trim();
        if t.is_empty() || self.historico.last().is_some_and(|u| u == t) {
            return;
        }
        if self.historico.len() == LIMITE_DO_HISTORICO {
            self.historico.remove(0);
        }
        self.historico.push(t.to_owned());
    }

    /// Os comandos digitados, do mais antigo ao mais novo.
    pub fn historico(&self) -> &[String] {
        &self.historico
    }

    /// Seta para cima: o texto digitado antes do que se vê agora (`None` se não há).
    pub fn anterior(&mut self) -> Option<&str> {
        if self.historico.is_empty() {
            return None;
        }
        let i = match self.posicao_no_historico {
            None => self.historico.len() - 1,
            Some(0) => 0,
            Some(i) => i - 1,
        };
        self.posicao_no_historico = Some(i);
        self.historico.get(i).map(String::as_str)
    }

    /// Seta para baixo: o texto digitado depois; `None` (campo vazio) ao passar do último.
    pub fn seguinte(&mut self) -> Option<&str> {
        match self.posicao_no_historico {
            None => None,
            Some(i) if i + 1 < self.historico.len() => {
                self.posicao_no_historico = Some(i + 1);
                self.historico.get(i + 1).map(String::as_str)
            }
            Some(_) => {
                self.posicao_no_historico = None;
                None
            }
        }
    }
}

/// Lê um número digitado: dígitos, sinal e **um** separador decimal (ponto ou vírgula). Recusa
/// notação científica, `NaN`, infinito, espaço no meio e valores de mais de 1e9 em módulo.
pub fn numero_de_texto(texto: &str) -> Result<f64, String> {
    let t = texto.trim();
    if t.is_empty() {
        return Err("Digite um número.".to_owned());
    }
    if t.chars().count() > 40 {
        return Err("Número longo demais.".to_owned());
    }
    let t = t.replace(',', ".");
    if !t
        .chars()
        .all(|c| c.is_ascii_digit() || matches!(c, '.' | '-' | '+'))
        || t.matches('.').count() > 1
    {
        return Err(format!(
            "Número inválido: «{}».",
            texto.trim().chars().take(20).collect::<String>()
        ));
    }
    let v: f64 = t.parse().map_err(|_| {
        format!(
            "Número inválido: «{}».",
            texto.trim().chars().take(20).collect::<String>()
        )
    })?;
    if !v.is_finite() || v.abs() > LIMITE_DE_NUMERO {
        return Err("Número grande demais.".to_owned());
    }
    Ok(v)
}

/// Os sinônimos do AutoCAD em inglês, para as opções em português: `(texto, rótulo normalizado)`.
/// Valem só se o pedido tem aquela opção.
const SINONIMOS: &[(&str, &str)] = &[
    ("U", "DESFAZER"),
    ("UNDO", "DESFAZER"),
    ("C", "FECHAR"),
    ("CLOSE", "FECHAR"),
    ("E", "EXTENSAO"),
    ("EXTENTS", "EXTENSAO"),
    ("EXTENSION", "EXTENSAO"),
    ("W", "JANELA"),
    ("WINDOW", "JANELA"),
    ("P", "ANTERIOR"),
    ("PREVIOUS", "ANTERIOR"),
    ("A", "TUDO"),
    ("ALL", "TUDO"),
    ("O", "OBJETO"),
    ("OBJECT", "OBJETO"),
    ("Y", "SIM"),
    ("YES", "SIM"),
    ("N", "NAO"),
    ("NO", "NAO"),
    ("EXIT", "SAIR"),
    ("MULTIPLE", "MULTIPLO"),
    ("THROUGH", "PASSANDO"),
    ("ERASE", "APAGAR"),
    ("LAYER", "CAMADA"),
    ("RADIUS", "RAIO"),
    ("TRIM", "APARAR"),
    ("POLYLINE", "POLILINHA"),
    ("DELTA", "DELTA"),
    ("PERCENT", "PORCENTAGEM"),
    ("TOTAL", "TOTAL"),
    ("ARC", "ARCO"),
    ("LINE", "LINHA"),
    ("FRONT", "FRENTE"),
    ("BACK", "TRAS"),
    ("RECTANGULAR", "RETANGULAR"),
    ("MODE", "MODO"),
    ("COPY", "COPIA"),
    ("REFERENCE", "REFERENCIA"),
    ("DIAMETER", "DIAMETRO"),
    ("DISPLACEMENT", "DESLOCAMENTO"),
    // No `CHAMFER` e no `FILLET` do AutoCAD, `D` é Distance e `T` é Trim.
    ("D", "DISTANCIA"),
    ("DISTANCE", "DISTANCIA"),
    ("T", "APARAR"),
    ("CENTER", "CENTRO"),
    ("END", "FIM"),
    ("PATTERN", "PADRAO"),
    ("ANGLE", "ANGULO"),
    ("SCALE", "ESCALA"),
    ("HORIZONTAL", "HORIZONTAL"),
    ("VERTICAL", "VERTICAL"),
    ("ROTATED", "ROTACIONADA"),
    ("TEXT", "TEXTO"),
    ("DIMENSIONS", "DIMENSOES"),
    ("FIRST", "PRIMEIRO"),
];

/// Qual das `opcoes` o `texto` escolhe. A ordem das regras:
///
/// 1. um sinônimo em inglês (`U`, `C`, `E`, `W`, `P`...) quando o pedido tem a opção em português
///    correspondente;
/// 2. o rótulo inteiro (sem diferença de maiúsculas e de acentos);
/// 3. a **letra maiúscula** do rótulo, sozinha;
/// 4. um começo de rótulo de ao menos duas letras que só uma opção tem.
pub fn escolher_opcao(texto: &str, opcoes: &[Opcao]) -> Option<usize> {
    let t = normalizar(texto);
    if t.is_empty() || opcoes.is_empty() {
        return None;
    }
    let rotulos: Vec<String> = opcoes.iter().map(|o| normalizar(o.rotulo)).collect();
    for (en, pt) in SINONIMOS {
        if t == *en
            && let Some(i) = rotulos.iter().position(|r| r == pt)
        {
            return Some(i);
        }
    }
    if let Some(i) = rotulos.iter().position(|r| *r == t) {
        return Some(i);
    }
    if t.chars().count() == 1 {
        let c = t.chars().next()?;
        return opcoes
            .iter()
            .position(|o| normalizar(&o.atalho().to_string()).starts_with(c));
    }
    let mut candidatas = rotulos
        .iter()
        .enumerate()
        .filter(|(_, r)| r.starts_with(&t));
    match (candidatas.next(), candidatas.next()) {
        (Some((i, _)), None) => Some(i),
        _ => None,
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn ops(r: &[&'static str]) -> Vec<Opcao> {
        r.iter().map(|x| Opcao::nova(x)).collect()
    }

    #[test]
    fn numeros_digitados() {
        assert_eq!(numero_de_texto("18"), Ok(18.0));
        assert_eq!(numero_de_texto(" 2,5 "), Ok(2.5));
        assert_eq!(numero_de_texto("-0.75"), Ok(-0.75));
        for ruim in [
            "", "abc", "1e3", "NaN", "inf", "1 2", "1.2.3", "--1", "1e400", "١٢",
        ] {
            assert!(numero_de_texto(ruim).is_err(), "{ruim:?}");
        }
        assert!(numero_de_texto("99999999999999999999999").is_err());
        assert!(numero_de_texto(&"9".repeat(100)).is_err());
        assert!(numero_de_texto("1000000001").is_err());
        assert_eq!(numero_de_texto("1000000000"), Ok(1e9));
    }

    #[test]
    fn opcao_por_rotulo_letra_e_sinonimo() {
        let o = ops(&["Arco", "Fechar", "Desfazer"]);
        assert_eq!(escolher_opcao("a", &o), Some(0));
        assert_eq!(escolher_opcao("FECHAR", &o), Some(1));
        assert_eq!(escolher_opcao("c", &o), Some(1), "C do AutoCAD é Close");
        assert_eq!(escolher_opcao("u", &o), Some(2), "U do AutoCAD é Undo");
        assert_eq!(escolher_opcao("desf", &o), Some(2));
        assert_eq!(escolher_opcao("x", &o), None);
        assert_eq!(escolher_opcao("", &o), None);
        // O atalho é a única maiúscula do rótulo.
        let o = ops(&[
            "Cerca",
            "cRuzamento",
            "Projeção",
            "Aresta",
            "apaGar",
            "Desfazer",
        ]);
        assert_eq!(escolher_opcao("r", &o), Some(1));
        assert_eq!(escolher_opcao("g", &o), Some(4));
        assert_eq!(escolher_opcao("PROJECAO", &o), Some(2));
        let z = ops(&["Tudo", "Extensão", "Janela", "Anterior", "Objeto"]);
        assert_eq!(escolher_opcao("e", &z), Some(1));
        assert_eq!(escolher_opcao("W", &z), Some(2));
        assert_eq!(escolher_opcao("p", &z), Some(3));
        assert_eq!(escolher_opcao("a", &z), Some(0), "A do AutoCAD é All");
    }

    #[test]
    fn historico_sem_repetir_e_com_setas() {
        let mut l = LinhaDeComando::default();
        for t in ["L", "L", "C", "  ", "TR"] {
            l.guardar_digitado(t);
        }
        assert_eq!(l.historico(), &["L", "C", "TR"]);
        assert_eq!(l.anterior(), Some("TR"));
        assert_eq!(l.anterior(), Some("C"));
        assert_eq!(l.anterior(), Some("L"));
        assert_eq!(l.anterior(), Some("L"));
        assert_eq!(l.seguinte(), Some("C"));
        assert_eq!(l.seguinte(), Some("TR"));
        assert_eq!(l.seguinte(), None);
    }

    #[test]
    fn lista_de_linhas_tem_teto() {
        let mut l = LinhaDeComando::default();
        for i in 0..(LIMITE_DE_LINHAS + 50) {
            l.info(format!("linha {i}"));
        }
        assert_eq!(l.linhas().len(), LIMITE_DE_LINHAS);
        assert_eq!(
            l.ultimas(1),
            vec![format!("linha {}", LIMITE_DE_LINHAS + 49)]
        );
        assert_eq!(
            l.linhas().front().map(|x| x.texto.as_str()),
            Some("linha 50")
        );
    }
}
