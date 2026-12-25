//! Caixa de medidas (etapa 2A): o texto digitado na fita e o ponto que ele define. Estado puro: texto, digitar,
//! apagar, confirmar. Quem usa é a fita no modo de edição (e o 2B, que desenha com a mesma caixa). Nada de janela.
//!
//! Confirmar com um valor válido põe o ponto a essa distância do ponto inicial, na direção dada (o eixo travado, ou
//! a do cursor), e limpa o texto. Com erro, nada muda: o texto fica para a pessoa corrigir.

use vista3d::matematica::{V3, escalar, normalizar, somar};

use crate::medida::{ErroMedida, ler_medida, ler_posicao};

/// Por que a caixa não confirmou.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ErroCaixa {
    /// Ainda não há ponto inicial: clique primeiro.
    SemPontoInicial,
    /// Não há direção (o cursor está em cima do ponto inicial, ou o eixo é nulo).
    SemDirecao,
    /// O valor digitado não se lê como medida.
    Medida(ErroMedida),
}

impl std::fmt::Display for ErroCaixa {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ErroCaixa::SemPontoInicial => {
                write!(f, "Clique no ponto inicial antes de digitar a medida.")
            }
            ErroCaixa::SemDirecao => write!(f, "Mova o cursor para indicar a direção da medida."),
            ErroCaixa::Medida(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for ErroCaixa {}

/// O texto da caixa de medidas.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CaixaDeMedidas {
    texto: String,
}

impl CaixaDeMedidas {
    /// O texto como está na caixa.
    pub fn texto(&self) -> &str {
        &self.texto
    }

    /// `true` se não há nada digitado.
    pub fn vazia(&self) -> bool {
        self.texto.is_empty()
    }

    /// Acrescenta um caractere, se ele cabe numa medida (letras e dígitos, vírgula, ponto, espaço, sinal, ponto e vírgula). Devolve
    /// se entrou.
    pub fn digitar(&mut self, c: char) -> bool {
        // `;` separa as duas medidas do retângulo (600;400); `x` faz o mesmo (600x400).
        let cabe = c.is_ascii_alphanumeric() || matches!(c, ',' | '.' | ' ' | '-' | '+' | ';');
        if cabe {
            self.texto.push(c);
        }
        cabe
    }

    /// Apaga o último caractere (a tecla Delete, dentro da caixa, edita o número). Devolve se havia algo.
    pub fn apagar(&mut self) -> bool {
        self.texto.pop().is_some()
    }

    /// Esvazia a caixa.
    pub fn limpar(&mut self) {
        self.texto.clear();
    }

    /// Troca o texto todo (a caixa do rodapé também).
    pub fn definir(&mut self, texto: &str) {
        self.texto = texto.to_string();
    }

    /// O valor digitado, em mm (vírgula decimal, "m", "cm", "mm" como a fita de sempre).
    pub fn valor_mm(&self) -> Result<f64, ErroCaixa> {
        ler_medida(&self.texto).map_err(ErroCaixa::Medida)
    }

    /// O valor digitado com sinal, em mm: zero e negativo valem (o puxar leva a distância para dentro com o sinal). A
    /// mesma leitura de `valor_mm` nas unidades e no milhar.
    pub fn valor_com_sinal_mm(&self) -> Result<f64, ErroCaixa> {
        ler_posicao(&self.texto).map_err(ErroCaixa::Medida)
    }

    /// O número digitado, sem unidade (o ângulo do Girar, o fator da Escala). `None` se há letra, ou se o texto não se
    /// lê (vazio, dois sinais, o ponto de milhar "1.200").
    pub fn numero_puro(&self) -> Option<f64> {
        if self.texto.chars().any(char::is_alphabetic) {
            return None;
        }
        ler_posicao(&self.texto).ok()
    }

    /// O ponto a `valor` mm do `inicio`, na direção `dir` (qualquer comprimento; só importa o sentido). Com sucesso,
    /// esvazia a caixa e devolve o ponto. Com erro, não muda nada.
    pub fn confirmar(&mut self, inicio: V3, dir: V3) -> Result<V3, ErroCaixa> {
        let valor = self.valor_mm()?;
        let comprimento = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt();
        if !comprimento.is_finite() || comprimento < 1e-9 {
            return Err(ErroCaixa::SemDirecao);
        }
        let fim = somar(inicio, escalar(normalizar(dir), valor));
        self.texto.clear();
        Ok(fim)
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn caixa(texto: &str) -> CaixaDeMedidas {
        let mut c = CaixaDeMedidas::default();
        c.definir(texto);
        c
    }

    #[test]
    fn digitar_aceita_o_que_a_fita_aceita_e_recusa_o_resto() {
        let mut c = CaixaDeMedidas::default();
        assert!(
            c.digitar('1') && c.digitar(',') && c.digitar('5') && c.digitar('c') && c.digitar('m')
        );
        assert!(!c.digitar('#') && !c.digitar('\n'));
        assert_eq!(c.texto(), "1,5cm");
    }

    #[test]
    fn apagar_tira_um_caractere_e_vazio_diz_que_nao_havia_nada() {
        let mut c = caixa("12");
        assert!(c.apagar());
        assert_eq!(c.texto(), "1");
        assert!(c.apagar());
        assert!(!c.apagar());
        assert!(c.vazia());
    }

    #[test]
    fn valores_com_unidade_e_virgula() {
        assert_eq!(caixa("125").valor_mm(), Ok(125.0));
        assert_eq!(caixa("1,5 m").valor_mm(), Ok(1500.0));
        assert_eq!(caixa("15cm").valor_mm(), Ok(150.0));
        assert_eq!(caixa("12,5mm").valor_mm(), Ok(12.5));
        assert!(matches!(caixa("").valor_mm(), Err(ErroCaixa::Medida(_))));
        assert!(matches!(caixa("abc").valor_mm(), Err(ErroCaixa::Medida(_))));
        assert!(matches!(caixa("0").valor_mm(), Err(ErroCaixa::Medida(_))));
    }

    #[test]
    fn confirmar_poe_o_ponto_na_distancia_exata_na_direcao_dada() {
        let mut c = caixa("1250");
        // Direção não unitária: só o sentido importa.
        let fim = c
            .confirmar([10.0, 20.0, 30.0], [0.0, 7.0, 0.0])
            .expect("confirma");
        assert!(
            (fim[0] - 10.0).abs() < 1e-9
                && (fim[1] - 1270.0).abs() < 1e-9
                && (fim[2] - 30.0).abs() < 1e-9,
            "{fim:?}"
        );
        assert!(c.vazia(), "confirmar com sucesso esvazia a caixa");
    }

    #[test]
    fn confirmar_com_erro_nao_muda_o_texto() {
        let mut c = caixa("abc");
        assert!(matches!(
            c.confirmar([0.0; 3], [1.0, 0.0, 0.0]),
            Err(ErroCaixa::Medida(_))
        ));
        assert_eq!(c.texto(), "abc");
        let mut c = caixa("100");
        assert_eq!(c.confirmar([0.0; 3], [0.0; 3]), Err(ErroCaixa::SemDirecao));
        assert_eq!(c.texto(), "100");
        assert_eq!(
            c.confirmar([0.0; 3], [f64::NAN, 0.0, 0.0]),
            Err(ErroCaixa::SemDirecao)
        );
    }

    #[test]
    fn valor_negativo_nao_passa() {
        assert!(caixa("-100").valor_mm().is_err());
    }

    #[test]
    fn numero_puro_le_o_numero_sem_unidade() {
        assert_eq!(caixa("2").numero_puro(), Some(2.0));
        assert_eq!(caixa("0,5").numero_puro(), Some(0.5));
        assert_eq!(caixa("-1").numero_puro(), Some(-1.0));
        assert_eq!(caixa("22,5").numero_puro(), Some(22.5));
    }

    #[test]
    fn numero_puro_recusa_letra_e_o_que_nao_se_le() {
        assert_eq!(caixa("30mm").numero_puro(), None);
        assert_eq!(caixa("2x").numero_puro(), None);
        assert_eq!(caixa("").numero_puro(), None);
        assert_eq!(caixa("1.200").numero_puro(), None);
    }
}
