//! Impressão digital dos achados: FNV-1a de 64 bits escrito à mão.
//!
//! Não usa `DefaultHasher`, que não é estável entre versões do Rust. A impressão é gravada
//! nos avisos aceitos do projeto, então o algoritmo e a ordem dos bytes **não podem mudar**
//! sem invalidar os "cientes" já dados.

use modelo::{Ajuste, Caixa, Frente, PadraoConstrutivo, Projeto, Receita, RefObjeto, Vao};
use serde::Serialize;

use super::achado::Codigo;

/// Valor inicial do FNV-1a de 64 bits.
const BASE: u64 = 0xcbf2_9ce4_8422_2325;
/// Primo do FNV-1a de 64 bits.
const PRIMO: u64 = 0x0000_0100_0000_01b3;

/// FNV-1a de 64 bits sobre uma sequência de bytes.
pub fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut h = Fnv::novo();
    h.bytes(bytes);
    h.fim()
}

/// Acumulador do FNV-1a.
pub(super) struct Fnv(u64);

impl Fnv {
    pub(super) const fn novo() -> Self {
        Fnv(BASE)
    }

    pub(super) fn byte(&mut self, b: u8) {
        self.0 ^= u64::from(b);
        self.0 = self.0.wrapping_mul(PRIMO);
    }

    pub(super) fn bytes(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.byte(b);
        }
    }

    pub(super) const fn fim(&self) -> u64 {
        self.0
    }
}

/// A receita como a versão 4 do arquivo a gravava (`caixa`, `interior` e `frentes` direto, sem
/// lista de trechos). Com 1 trecho a impressão usa esta forma, para que os avisos aceitos antes
/// da conversão 4 → 5 continuem aceitos. A ordem dos campos **não pode mudar**.
#[derive(Serialize)]
struct ReceitaDaVersao4<'a> {
    motor: u32,
    caixa: &'a Caixa,
    interior: &'a Vao,
    frentes: &'a [Frente],
    padrao: &'a PadraoConstrutivo,
    proximo_no: u32,
}

/// O JSON do móvel (receita e ajustes) que entra na impressão: a forma da versão 4 com 1 trecho,
/// a da receita (com `trechos`) com 2 ou mais.
fn json_do_movel(
    receita: &Option<Receita>,
    ajustes: &[Ajuste],
) -> Result<String, serde_json::Error> {
    match receita {
        Some(r) if r.trechos.len() == 1 => {
            let t = &r.trechos[0];
            let antiga = ReceitaDaVersao4 {
                motor: r.motor,
                caixa: &t.caixa,
                interior: &t.interior,
                frentes: &t.frentes,
                padrao: &r.padrao,
                proximo_no: r.proximo_no,
            };
            serde_json::to_string(&(Some(antiga), ajustes))
        }
        outra => serde_json::to_string(&(outra, ajustes)),
    }
}

/// O conteúdo de uma peça, serializado em JSON, na forma que entra na impressão.
///
/// - Chapa e ferragem: o objeto inteiro.
/// - Móvel: só a receita (com 1 trecho, na forma da versão 4) e os ajustes. A posição do móvel no ambiente, o nome e as etiquetas
///   ficam de fora, para que arrastar o armário pela planta não traga de volta os avisos já
///   aceitos.
///
/// Objeto que não existe (não acontece num projeto válido) conta como texto vazio.
pub(super) fn conteudo(projeto: &Projeto, objeto: RefObjeto) -> String {
    let texto = match objeto {
        RefObjeto::Chapa(id) => projeto
            .chapas()
            .obter(id)
            .map(|c| ("chapa", serde_json::to_string(c))),
        RefObjeto::Ferragem(id) => projeto
            .ferragens()
            .obter(id)
            .map(|f| ("ferragem", serde_json::to_string(f))),
        RefObjeto::Movel(id) => projeto
            .moveis()
            .obter(id)
            .map(|m| ("movel", json_do_movel(&m.receita, &m.ajustes))),
    };
    match texto {
        Some((tipo, Ok(json))) => format!("{tipo}:{json}"),
        Some((tipo, Err(_))) => format!("{tipo}:erro"),
        None => String::new(),
    }
}

/// A impressão de um achado: o código e o conteúdo de cada peça, na ordem dada (que já vem
/// ordenada e sem repetição).
pub(super) fn calcular<'a>(codigo: Codigo, conteudos: impl IntoIterator<Item = &'a str>) -> u64 {
    let mut h = Fnv::novo();
    h.bytes(codigo.as_str().as_bytes());
    h.byte(0);
    for c in conteudos {
        h.bytes(c.as_bytes());
        h.byte(0x1f);
    }
    h.fim()
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn vetores_conhecidos_do_fnv1a_64() {
        assert_eq!(fnv1a_64(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(fnv1a_64(b"a"), 0xaf63_dc4c_8601_ec8c);
        assert_eq!(fnv1a_64(b"foobar"), 0x8594_4171_f739_67e8);
    }

    #[test]
    fn impressao_depende_do_codigo_e_do_conteudo() {
        let a = calcular(Codigo::FuroPertoDaBorda, ["x"]);
        assert_eq!(a, calcular(Codigo::FuroPertoDaBorda, ["x"]));
        assert_ne!(a, calcular(Codigo::FuroPertoDaBorda, ["y"]));
        assert_ne!(a, calcular(Codigo::PortaLarga, ["x"]));
        // A separação entre peças conta: ["ab", ""] e ["a", "b"] não colidem.
        assert_ne!(
            calcular(Codigo::PortaLarga, ["ab", ""]),
            calcular(Codigo::PortaLarga, ["a", "b"])
        );
    }

    /// Valor gravado: se este teste quebrar, os avisos já aceitos nos projetos existentes
    /// deixam de bater e voltam todos. Não mude o algoritmo sem decidir isso.
    #[test]
    fn impressao_gravada_nao_muda() {
        assert_eq!(
            calcular(Codigo::PortaLarga, ["chapa:{}"]),
            fnv1a_64(b"CH013\0chapa:{}\x1f")
        );
    }
}
