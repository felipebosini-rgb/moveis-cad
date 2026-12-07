//! As camadas do desenho como **grupos de conteúdo opcional** do PDF (OCG): o leitor liga e
//! desliga cada uma (painel "Camadas" do Acrobat, do navegador e do Foxit).
//!
//! - O OCG ganha o nome da camada **como texto do PDF** (UTF-16 se tiver acento; o `pdf-writer`
//!   escapa parênteses e barras), então o nome da camada nunca vira sintaxe. No conteúdo da
//!   página o OCG é chamado por um nome interno (`/OC0`, `/OC1`, ...), que não depende do nome
//!   da camada.
//! - O nome que o leitor mostra é limpo: caractere de controle vira espaço, as pontas são
//!   aparadas, o máximo é [`MAXIMO_DO_NOME`] caracteres, e **nome vazio** vira `(sem nome)`.
//! - Camadas distintas que dariam o mesmo nome mostrado (por exemplo `""` e `(sem nome)`, ou duas
//!   de 200 letras iguais no começo) ganham um sufixo ` (2)`, ` (3)`, ... para o painel não
//!   mostrar duas iguais. **A mesma camada** (o mesmo nome exato) em várias pranchas do mesmo PDF é
//!   **um** OCG só; a ordem é a da primeira vez que a camada aparece (estável).
//! - Maiúsculas e minúsculas distintas são camadas distintas (o nome na primitiva já chega
//!   resolvido pela exibição).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// O máximo de caracteres do nome mostrado no painel.
pub(super) const MAXIMO_DO_NOME: usize = 120;

/// O nome mostrado para uma camada de nome vazio.
pub(super) const NOME_SEM_NOME: &str = "(sem nome)";

#[derive(Default)]
pub(super) struct Camadas {
    indices: HashMap<Arc<str>, usize>,
    exibidos: Vec<String>,
    usados: HashSet<String>,
}

impl Camadas {
    /// O índice do OCG da camada (cria o OCG na primeira vez).
    pub(super) fn indice(&mut self, nome: &Arc<str>) -> usize {
        if let Some(&i) = self.indices.get(nome) {
            return i;
        }
        let base = nome_para_exibir(nome);
        let mut candidato = base.clone();
        let mut n = 2;
        while !self.usados.insert(candidato.clone()) {
            candidato = format!("{base} ({n})");
            n += 1;
        }
        let i = self.exibidos.len();
        self.exibidos.push(candidato);
        self.indices.insert(Arc::clone(nome), i);
        i
    }

    /// O nome mostrado do OCG `i`.
    pub(super) fn nome(&self, i: usize) -> &str {
        &self.exibidos[i]
    }

    pub(super) fn quantas(&self) -> usize {
        self.exibidos.len()
    }
}

/// O nome limpo para o painel de camadas.
pub(super) fn nome_para_exibir(nome: &str) -> String {
    let limpo: String = nome
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(MAXIMO_DO_NOME)
        .collect();
    let limpo = limpo.trim();
    if limpo.is_empty() {
        NOME_SEM_NOME.to_owned()
    } else {
        limpo.to_owned()
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn arc(s: &str) -> Arc<str> {
        Arc::from(s)
    }

    #[test]
    fn mesma_camada_e_um_ocg_so_e_a_ordem_e_a_da_primeira_vez() {
        let mut c = Camadas::default();
        assert_eq!(c.indice(&arc("AX-PAREDE")), 0);
        assert_eq!(c.indice(&arc("AX-COTA")), 1);
        assert_eq!(c.indice(&arc("AX-PAREDE")), 0);
        assert_eq!(c.quantas(), 2);
        assert_eq!(c.nome(1), "AX-COTA");
    }

    #[test]
    fn nome_vazio_de_controle_e_comprido_sao_seguros() {
        assert_eq!(nome_para_exibir(""), "(sem nome)");
        assert_eq!(nome_para_exibir("   "), "(sem nome)");
        assert_eq!(nome_para_exibir("a\nb\0c"), "a b c");
        assert_eq!(nome_para_exibir(&"x".repeat(1000)).chars().count(), 120);
        assert_eq!(nome_para_exibir("(a)\\b"), "(a)\\b");
        assert_eq!(nome_para_exibir("Parede çã"), "Parede çã");
    }

    #[test]
    fn nomes_que_colidem_ganham_sufixo() {
        let mut c = Camadas::default();
        let a = c.indice(&arc(""));
        let b = c.indice(&arc("(sem nome)"));
        let d = c.indice(&arc("  "));
        assert_eq!(
            (c.nome(a), c.nome(b), c.nome(d)),
            ("(sem nome)", "(sem nome) (2)", "(sem nome) (3)")
        );
        let longa1 = format!("{}1", "x".repeat(200));
        let longa2 = format!("{}2", "x".repeat(200));
        let (i, j) = (c.indice(&arc(&longa1)), c.indice(&arc(&longa2)));
        assert_ne!(c.nome(i), c.nome(j));
    }
}
