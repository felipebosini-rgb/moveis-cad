//! O apoio dos testes da planta: um projeto, um histórico e uma `Planta`, com atalhos para digitar,
//! clicar e olhar o desenho livre.
#![allow(dead_code)]

use editor::mouse::Modificadores;
use editor::planta::{Mundo, Planta, TeclaDeComando};
use modelo::{Entidade2D, Forma2D, Historico, Id, Ponto2D, Projeto};

pub struct Banca {
    pub projeto: Projeto,
    pub historico: Historico,
    pub planta: Planta,
}

pub fn p(x: f64, y: f64) -> Ponto2D {
    Ponto2D::novo(x, y)
}

impl Banca {
    pub fn nova() -> Self {
        let mut b = Banca {
            projeto: Projeto::novo("Teste"),
            historico: Historico::default(),
            planta: Planta::nova(),
        };
        b.planta.definir_tamanho(1000.0, 700.0);
        b
    }

    pub fn com<R>(&mut self, f: impl FnOnce(&mut Planta, &mut Mundo<'_>) -> R) -> R {
        let mut mundo = Mundo::novo(&mut self.projeto, &mut self.historico);
        f(&mut self.planta, &mut mundo)
    }

    /// Digita uma linha e dá Enter.
    pub fn digitar(&mut self, texto: &str) {
        self.com(|pl, m| pl.linha_enter(m, texto));
    }

    /// Digita várias linhas, uma por Enter.
    pub fn digitar_tudo(&mut self, linhas: &[&str]) {
        for l in linhas {
            self.digitar(l);
        }
    }

    pub fn tecla(&mut self, t: TeclaDeComando) -> Option<String> {
        self.com(|pl, m| pl.tecla(m, t))
    }

    pub fn clicar(&mut self, ponto: Ponto2D) {
        self.com(|pl, m| pl.clicar_em(m, ponto, Modificadores::NENHUM));
    }

    pub fn clicar_com_shift(&mut self, ponto: Ponto2D) {
        self.com(|pl, m| pl.clicar_em(m, ponto, Modificadores::SHIFT));
    }

    pub fn arrastar(&mut self, a: Ponto2D, b: Ponto2D) {
        self.com(|pl, m| pl.arrastar_de_a(m, a, b, Modificadores::NENHUM));
    }

    /// As entidades do desenho livre (vazio se não há desenho).
    pub fn entidades(&self) -> Vec<Entidade2D> {
        self.projeto
            .desenhos()
            .iter()
            .next()
            .map(|(_, d)| d.documento.modelo.clone())
            .unwrap_or_default()
    }

    pub fn quantas(&self) -> usize {
        self.entidades().len()
    }

    /// As linhas (início e fim) do desenho livre.
    pub fn linhas(&self) -> Vec<(Ponto2D, Ponto2D)> {
        self.entidades()
            .iter()
            .filter_map(|e| match &e.forma {
                Forma2D::Linha(l) => Some((p(l.inicio.x, l.inicio.y), p(l.fim.x, l.fim.y))),
                _ => None,
            })
            .collect()
    }

    pub fn ids(&self) -> Vec<Id<Entidade2D>> {
        self.entidades().iter().map(|e| e.id).collect()
    }

    pub fn passos_de_desfazer(&self) -> usize {
        let mut h = self.historico.clone();
        let mut pr = self.projeto.clone();
        let mut n = 0;
        while let Ok(Some(_)) = h.desfazer(&mut pr) {
            n += 1;
        }
        n
    }

    /// O texto de todas as mensagens (para procurar uma frase).
    pub fn mensagens(&self) -> String {
        self.planta
            .linha_de_comando()
            .linhas()
            .iter()
            .map(|l| l.texto.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub fn prompt(&self) -> String {
        self.planta.prompt().to_owned()
    }
}

pub fn perto(a: Ponto2D, b: Ponto2D) -> bool {
    (a.x - b.x).abs() < 1e-6 && (a.y - b.y).abs() < 1e-6
}
