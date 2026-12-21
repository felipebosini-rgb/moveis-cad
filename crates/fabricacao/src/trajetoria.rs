//! Trajetória neutra: por onde o centro da ferramenta passa em cada chapa, em memória.
//!
//! Este módulo **não escreve G-code nem arquivo nenhum**: devolve os movimentos, iguais para
//! qualquer máquina. O pós-processador (outro PR) é quem converte a origem, gira a mesa e
//! escreve a linguagem da máquina.
//!
//! Unidades: micrômetros inteiros (`i64`) na chapa inteira, como no DXF por chapa (X ao longo do
//! comprimento, vista de cima). Z = 0 no topo da chapa, negativo para dentro.

/// Chapa de um plano com a sua trajetória. `chapa` é o índice em [`Plano::chapas`](crate::plano_corte::Plano).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrajetoriaDaChapa {
    pub chapa: usize,
    pub operacoes: Vec<Operacao>,
}

/// O que a operação faz no material.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TipoDeOperacao {
    Furo,
    Rasgo,
    Rebaixo,
    Recorte,
    Contorno,
    /// Volta leve que solta a pele de uma peça pequena.
    SoltarPele,
}

/// Uma operação: uma ferramenta, uma peça, uma sequência de movimentos que começa e termina na
/// altura segura.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Operacao {
    pub tipo: TipoDeOperacao,
    /// Posição da ferramenta no cadastro da máquina.
    pub ferramenta: u32,
    /// Número da peça (`A-03-12`), ou vazio quando a operação não é de uma peça só.
    pub peca: String,
    pub movimentos: Vec<Movimento>,
}

/// Um movimento do centro da ferramenta, em micrômetros. `avanco` é em mm/min.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Movimento {
    /// Deslocamento rápido, sem tocar em nada.
    Rapido { x: i64, y: i64, z: i64 },
    /// Corte em linha reta. Com `z` diferente do inicial, é uma rampa (ou mergulho).
    Corte { x: i64, y: i64, z: i64, avanco: u32 },
    /// Arco de círculo com centro em `(cx, cy)`. `horario` é o sentido visto de cima. Com `z`
    /// diferente do inicial, é uma hélice.
    Arco {
        x: i64,
        y: i64,
        z: i64,
        cx: i64,
        cy: i64,
        horario: bool,
        avanco: u32,
    },
}
