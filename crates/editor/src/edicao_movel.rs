//! A **edição do móvel**: a elevação frontal 2D do móvel selecionado, em que o clique escolhe
//! uma chapa. Só seleção e realce: nada aqui muda o projeto, o motor, o `.axarq` ou o
//! desfazer. A seleção é a **mesma** do 3D ([`Selecao`], com o contexto do móvel): escolher na
//! elevação realça no 3D e escolher no 3D realça na elevação ([`EdicaoDaElevacao::chapas_realcadas`]).
//!
//! # Escolher no desenho
//!
//! A tabela de peças da frontal ([`FrontalDeEdicao`]) diz o retângulo de cada chapa (em mm, no
//! sistema do desenho) e a profundidade dela. O clique pega a chapa **mais à frente** sob o
//! ponto; clicando de novo no mesmo ponto (dentro da tolerância) com as mesmas candidatas, passa
//! para a de trás, e no fim volta ao início (o **ciclo**), como se faz no CAD para peças
//! sobrepostas. Ctrl soma, Shift alterna e Ctrl+Shift tira (sem ciclo).
//!
//! Sem GPU e sem janela: o pacote `app` só traduz o clique em pixels para o ponto `(h, v)` do
//! desenho e a tolerância em mm.
//!
//! Atenção ao nome: [`crate::movel::EdicaoDoMovel`] é outra coisa (a edição das medidas pelos
//! painéis); esta é a da elevação, por isso se chama [`EdicaoDaElevacao`].
//!
//! - [`visao`]: o enquadramento (pan e zoom) da elevação na tela, em pixels e mm.
//! - [`desenho`]: a conversão da frontal e do realce para o renderizador 2D.

pub mod desenho;
pub mod visao;

use cad2d::vistas::{FrontalDeEdicao, ParametrosVista, gerar_frontal_de_edicao_do_trecho};
use modelo::{Chapa, Id, Movel, Projeto};

use crate::selecao::{Contexto, Item, ModoSelecao, Selecao};

/// O último clique (para o ciclo): onde foi, quem estava sob ele e qual foi a escolhida.
#[derive(Clone, Debug, PartialEq)]
struct Ciclo {
    ponto: (f64, f64),
    candidatas: Vec<Id<Chapa>>,
    indice: usize,
}

/// A edição do móvel aberta: qual móvel, qual trecho, se as frentes estão ocultas e o ciclo
/// do último clique.
#[derive(Clone, Debug, PartialEq)]
pub struct EdicaoDaElevacao {
    movel: Id<Movel>,
    trecho: usize,
    ocultar_frentes: bool,
    ciclo: Option<Ciclo>,
}

impl EdicaoDaElevacao {
    /// Abre a edição do móvel, no primeiro trecho e com as frentes à mostra.
    pub fn nova(movel: Id<Movel>) -> Self {
        EdicaoDaElevacao {
            movel,
            trecho: 0,
            ocultar_frentes: false,
            ciclo: None,
        }
    }

    pub fn movel(&self) -> Id<Movel> {
        self.movel
    }

    /// Os nomes dos trechos da receita do móvel (as abas da elevação): "A", "B", "C". Móvel sem
    /// receita (livre) ou que não existe mais tem um trecho só: `["A"]`.
    pub fn trechos(&self, projeto: &Projeto) -> Vec<String> {
        let n = projeto
            .obter(self.movel)
            .and_then(|m| m.receita.as_ref())
            .map_or(1, |r| r.trechos.len().max(1));
        (0..n).map(modelo::nome_do_trecho).collect()
    }

    /// O índice do trecho mostrado.
    pub fn trecho(&self) -> usize {
        self.trecho
    }

    /// Escolhe o trecho `i`. Só aceita índice válido, conferido contra o número real de trechos
    /// do móvel no `projeto` (devolve se aceitou).
    pub fn escolher_trecho(&mut self, projeto: &Projeto, i: usize) -> bool {
        if i < self.trechos(projeto).len() {
            self.trecho = i;
            self.ciclo = None;
            true
        } else {
            false
        }
    }

    /// As frentes (portas, frentes de gaveta e fixas) estão ocultas?
    pub fn ocultar_frentes(&self) -> bool {
        self.ocultar_frentes
    }

    /// Alterna a visibilidade das frentes e zera o ciclo (as candidatas mudam).
    pub fn alternar_frentes(&mut self) {
        self.ocultar_frentes = !self.ocultar_frentes;
        self.ciclo = None;
    }

    /// O móvel ainda existe no projeto?
    pub fn valida(&self, projeto: &Projeto) -> bool {
        projeto.obter(self.movel).is_some()
    }

    /// A frontal do trecho escolhido (desenho e tabela de peças), do cad2d: só as peças do
    /// trecho (pela chave; as manuais aparecem no A).
    pub fn frontal(&self, projeto: &Projeto, parametros: &ParametrosVista) -> FrontalDeEdicao {
        gerar_frontal_de_edicao_do_trecho(
            projeto,
            self.movel,
            parametros,
            self.ocultar_frentes,
            self.trecho,
        )
    }

    /// As chapas cujo retângulo, ampliado pela `tolerancia` (mm), contém o `ponto` `(h, v)`, da
    /// mais à frente para a de trás (empate por `Id`). Ponto que não é finito dá lista vazia;
    /// tolerância negativa ou que não é finita vale 0.
    pub fn pecas_sob(
        frontal: &FrontalDeEdicao,
        ponto: (f64, f64),
        tolerancia: f64,
    ) -> Vec<Id<Chapa>> {
        if !(ponto.0.is_finite() && ponto.1.is_finite()) {
            return Vec::new();
        }
        let tol = if tolerancia.is_finite() && tolerancia > 0.0 {
            tolerancia
        } else {
            0.0
        };
        let mut sob: Vec<(f64, Id<Chapa>)> = frontal
            .pecas
            .iter()
            .filter(|p| {
                ponto.0 >= p.min.0 - tol
                    && ponto.0 <= p.max.0 + tol
                    && ponto.1 >= p.min.1 - tol
                    && ponto.1 <= p.max.1 + tol
            })
            .map(|p| (p.profundidade, p.chapa))
            .collect();
        sob.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        sob.into_iter().map(|(_, c)| c).collect()
    }

    /// Um clique na elevação em `ponto` `(h, v)`.
    ///
    /// - `Substituir`: escolhe a chapa mais à frente sob o ponto; clique repetido no mesmo
    ///   ponto (dentro da `tolerancia`) com as mesmas candidatas passa para a próxima de trás,
    ///   voltando ao início no fim. No vazio, limpa a seleção e **mantém** o contexto do móvel.
    /// - `Somar`, `Alternar` e `Tirar`: agem na chapa mais à frente (sem ciclo); no vazio, nada.
    ///
    /// Sempre deixa a seleção no contexto do móvel.
    pub fn clicar(
        &mut self,
        frontal: &FrontalDeEdicao,
        ponto: (f64, f64),
        tolerancia: f64,
        modo: ModoSelecao,
        selecao: &mut Selecao,
    ) {
        let candidatas = Self::pecas_sob(frontal, ponto, tolerancia);
        // O ciclo só continua se a seleção ainda é exatamente a chapa que ele escolheu (Esc, outra
        // chapa no 3D, Ctrl/Shift: tudo isso recomeça pela da frente). Confere antes de entrar no
        // contexto, que tira os itens de fora dele.
        let ainda_a_do_ciclo = self.ciclo.as_ref().is_some_and(|c| {
            selecao.contexto() == Contexto::Movel(self.movel)
                && selecao.len() == 1
                && selecao.contem(Item::Chapa(c.candidatas[c.indice]))
        });
        selecao.entrar_no_movel(self.movel);
        if candidatas.is_empty() {
            self.ciclo = None;
            if modo == ModoSelecao::Substituir {
                selecao.limpar();
            }
            return;
        }
        if modo != ModoSelecao::Substituir {
            self.ciclo = None;
            selecao.combinar([Item::Chapa(candidatas[0])], modo);
            return;
        }
        let tol = if tolerancia.is_finite() && tolerancia > 0.0 {
            tolerancia
        } else {
            0.0
        };
        let indice = match &self.ciclo {
            Some(c)
                if ainda_a_do_ciclo
                    && c.candidatas == candidatas
                    && (c.ponto.0 - ponto.0).hypot(c.ponto.1 - ponto.1) <= tol =>
            {
                (c.indice + 1) % candidatas.len()
            }
            _ => 0,
        };
        selecao.selecionar_chapa(self.movel, candidatas[indice]);
        self.ciclo = Some(Ciclo {
            ponto,
            candidatas,
            indice,
        });
    }

    /// As chapas selecionadas deste móvel (o que a elevação realça), em ordem de `Id`. Vazio se a
    /// seleção não está no contexto do móvel.
    pub fn chapas_realcadas(&self, selecao: &Selecao) -> Vec<Id<Chapa>> {
        if selecao.contexto() != Contexto::Movel(self.movel) {
            return Vec::new();
        }
        selecao
            .itens()
            .filter_map(|i| match i {
                Item::Chapa(c) => Some(c),
                _ => None,
            })
            .collect()
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use cad2d::vistas::PecaNaFrontal;

    /// Uma frontal sintética só com a tabela (o desenho é o de um móvel inexistente).
    fn frontal_com(pecas: Vec<PecaNaFrontal>) -> FrontalDeEdicao {
        let mut f = cad2d::vistas::gerar_frontal_de_edicao(
            &Projeto::novo("t"),
            Id::novo(),
            &ParametrosVista::default(),
            false,
        );
        f.pecas = pecas;
        f
    }

    fn peca(min: (f64, f64), max: (f64, f64), profundidade: f64, frente: bool) -> PecaNaFrontal {
        PecaNaFrontal {
            chapa: Id::novo(),
            entidade: Id::novo(),
            min,
            max,
            profundidade,
            frente,
        }
    }

    /// Três peças sobrepostas em (500, 400): porta à frente, fundo atrás, uma no meio; e uma
    /// lateral que não cobre o ponto.
    fn cenario() -> (FrontalDeEdicao, [Id<Chapa>; 4]) {
        let porta = peca((0.0, 0.0), (1000.0, 800.0), -18.0, true);
        let meio = peca((100.0, 100.0), (900.0, 700.0), 100.0, false);
        let fundo = peca((0.0, 0.0), (1000.0, 800.0), 500.0, false);
        let lateral = peca((0.0, 0.0), (18.0, 800.0), 0.0, false);
        let ids = [porta.chapa, meio.chapa, fundo.chapa, lateral.chapa];
        // Fora de ordem de propósito: o picking ordena.
        (
            frontal_com(vec![fundo, lateral, meio, porta]),
            [ids[0], ids[1], ids[2], ids[3]],
        )
    }

    #[test]
    fn pecas_sob_dentro_fora_tolerancia_e_nao_finito() {
        let (f, [porta, meio, fundo, lateral]) = cenario();
        assert_eq!(
            EdicaoDaElevacao::pecas_sob(&f, (500.0, 400.0), 0.0),
            vec![porta, meio, fundo]
        );
        // Perto da borda esquerda: a lateral entra.
        assert_eq!(
            EdicaoDaElevacao::pecas_sob(&f, (10.0, 400.0), 0.0),
            vec![porta, lateral, fundo]
        );
        // Fora de tudo.
        assert!(EdicaoDaElevacao::pecas_sob(&f, (1100.0, 400.0), 0.0).is_empty());
        // A tolerância amplia o retângulo.
        assert!(EdicaoDaElevacao::pecas_sob(&f, (1005.0, 400.0), 0.0).is_empty());
        assert_eq!(
            EdicaoDaElevacao::pecas_sob(&f, (1005.0, 400.0), 10.0),
            vec![porta, fundo]
        );
        // Na borda conta como dentro.
        assert_eq!(
            EdicaoDaElevacao::pecas_sob(&f, (1000.0, 800.0), 0.0),
            vec![porta, fundo]
        );
        // Não finito (ponto) e tolerância hostil.
        for p in [
            (f64::NAN, 1.0),
            (1.0, f64::INFINITY),
            (f64::NEG_INFINITY, f64::NAN),
        ] {
            assert!(EdicaoDaElevacao::pecas_sob(&f, p, 5.0).is_empty());
        }
        assert_eq!(
            EdicaoDaElevacao::pecas_sob(&f, (500.0, 400.0), f64::NAN).len(),
            3
        );
        assert!(EdicaoDaElevacao::pecas_sob(&f, (1005.0, 400.0), -50.0).is_empty());
    }

    #[test]
    fn clique_pega_a_da_frente_e_repetir_cicla_e_volta_ao_inicio() {
        let (f, [porta, meio, fundo, _]) = cenario();
        let m = Id::novo();
        let mut e = EdicaoDaElevacao::nova(m);
        let mut sel = Selecao::default();
        let pt = (500.0, 400.0);
        let mut escolhidas = Vec::new();
        for _ in 0..4 {
            e.clicar(&f, pt, 2.0, ModoSelecao::Substituir, &mut sel);
            assert_eq!(sel.contexto(), Contexto::Movel(m));
            assert_eq!(sel.len(), 1);
            escolhidas.push(e.chapas_realcadas(&sel)[0]);
        }
        assert_eq!(escolhidas, vec![porta, meio, fundo, porta]);
        // O mesmo ponto continua o ciclo.
        e.clicar(&f, pt, 2.0, ModoSelecao::Substituir, &mut sel);
        assert_eq!(e.chapas_realcadas(&sel), vec![meio]);
        // Um clique mais longe que a tolerância recomeça pela da frente.
        e.clicar(&f, (600.0, 400.0), 2.0, ModoSelecao::Substituir, &mut sel);
        assert_eq!(e.chapas_realcadas(&sel), vec![porta]);
        // Candidatas diferentes (ponto perto, mas outra lista) também recomeçam.
        e.clicar(&f, (601.0, 400.0), 2.0, ModoSelecao::Substituir, &mut sel);
        assert_eq!(e.chapas_realcadas(&sel), vec![meio]);
        e.clicar(&f, (601.0, 50.0), 2.0, ModoSelecao::Substituir, &mut sel);
        assert_eq!(e.chapas_realcadas(&sel), vec![porta]);
    }

    #[test]
    fn o_ciclo_so_avanca_se_a_selecao_ainda_e_a_que_ele_escolheu() {
        let (f, [porta, meio, ..]) = cenario();
        let m = Id::novo();
        let mut e = EdicaoDaElevacao::nova(m);
        let mut sel = Selecao::default();
        let pt = (500.0, 400.0);
        e.clicar(&f, pt, 2.0, ModoSelecao::Substituir, &mut sel);
        assert_eq!(e.chapas_realcadas(&sel), vec![porta]);
        // O primeiro tempo do Esc limpa; o mesmo lugar dá a porta de novo, e não a de trás.
        sel.limpar();
        e.clicar(&f, pt, 2.0, ModoSelecao::Substituir, &mut sel);
        assert_eq!(e.chapas_realcadas(&sel), vec![porta]);
        // Outra chapa escolhida por fora (o 3D) também recomeça.
        sel.selecionar_chapa(m, meio);
        e.clicar(&f, pt, 2.0, ModoSelecao::Substituir, &mut sel);
        assert_eq!(e.chapas_realcadas(&sel), vec![porta]);
        // Uma chapa a mais na seleção (Ctrl no 3D) também.
        sel.combinar([Item::Chapa(meio)], ModoSelecao::Somar);
        e.clicar(&f, pt, 2.0, ModoSelecao::Substituir, &mut sel);
        assert_eq!(e.chapas_realcadas(&sel), vec![porta]);
        // Intacta, a seleção deixa o ciclo seguir.
        e.clicar(&f, pt, 2.0, ModoSelecao::Substituir, &mut sel);
        assert_eq!(e.chapas_realcadas(&sel), vec![meio]);
    }

    #[test]
    fn ocultar_frentes_zera_o_ciclo() {
        let (f, [porta, ..]) = cenario();
        let mut e = EdicaoDaElevacao::nova(Id::novo());
        let mut sel = Selecao::default();
        e.clicar(&f, (500.0, 400.0), 1.0, ModoSelecao::Substituir, &mut sel);
        assert_eq!(e.chapas_realcadas(&sel), vec![porta]);
        assert!(!e.ocultar_frentes());
        e.alternar_frentes();
        assert!(e.ocultar_frentes());
        // Mesma tabela de antes, só para ver que o ciclo recomeçou em vez de seguir.
        e.clicar(&f, (500.0, 400.0), 1.0, ModoSelecao::Substituir, &mut sel);
        assert_eq!(e.chapas_realcadas(&sel), vec![porta]);
        e.alternar_frentes();
        assert!(!e.ocultar_frentes());
    }

    #[test]
    fn modificadores_somam_alternam_e_tiram_sem_ciclo() {
        let (f, [porta, _, _, lateral]) = cenario();
        let m = Id::novo();
        let mut e = EdicaoDaElevacao::nova(m);
        let mut sel = Selecao::default();
        e.clicar(&f, (500.0, 400.0), 1.0, ModoSelecao::Substituir, &mut sel);
        // Ctrl soma a da frente de outro ponto.
        e.clicar(&f, (10.0, 400.0), 1.0, ModoSelecao::Somar, &mut sel);
        let mut esperado = vec![porta];
        // No ponto (10, 400) a da frente é a porta (já selecionada): soma não muda nada.
        assert_eq!(e.chapas_realcadas(&sel), esperado);
        // Tirar a porta e, em seguida, alternar volta a pô-la.
        e.clicar(&f, (500.0, 400.0), 1.0, ModoSelecao::Tirar, &mut sel);
        assert!(e.chapas_realcadas(&sel).is_empty());
        assert_eq!(sel.contexto(), Contexto::Movel(m));
        e.clicar(&f, (500.0, 400.0), 1.0, ModoSelecao::Alternar, &mut sel);
        assert_eq!(e.chapas_realcadas(&sel), esperado);
        e.clicar(&f, (500.0, 400.0), 1.0, ModoSelecao::Alternar, &mut sel);
        assert!(e.chapas_realcadas(&sel).is_empty());
        // Somar duas diferentes: a lateral só aparece sem a porta na frente (ponto fora dela).
        let sem_porta = frontal_com(
            f.pecas
                .iter()
                .filter(|p| p.chapa != porta)
                .cloned()
                .collect(),
        );
        e.clicar(&sem_porta, (10.0, 400.0), 1.0, ModoSelecao::Somar, &mut sel);
        e.clicar(
            &sem_porta,
            (500.0, 400.0),
            1.0,
            ModoSelecao::Somar,
            &mut sel,
        );
        esperado = e.chapas_realcadas(&sel);
        assert_eq!(esperado.len(), 2);
        assert!(esperado.contains(&lateral));
        // Clique no vazio com modificador não limpa.
        e.clicar(&f, (5000.0, 5000.0), 1.0, ModoSelecao::Somar, &mut sel);
        assert_eq!(e.chapas_realcadas(&sel).len(), 2);
    }

    #[test]
    fn clicar_no_vazio_limpa_mas_mantem_o_contexto() {
        let (f, _) = cenario();
        let m = Id::novo();
        let mut e = EdicaoDaElevacao::nova(m);
        let mut sel = Selecao::default();
        e.clicar(&f, (500.0, 400.0), 1.0, ModoSelecao::Substituir, &mut sel);
        assert_eq!(sel.len(), 1);
        e.clicar(&f, (5000.0, 5000.0), 1.0, ModoSelecao::Substituir, &mut sel);
        assert!(sel.e_vazia());
        assert_eq!(sel.contexto(), Contexto::Movel(m));
    }

    #[test]
    fn realce_so_vale_no_contexto_do_movel() {
        let (_, [porta, ..]) = cenario();
        let m = Id::novo();
        let e = EdicaoDaElevacao::nova(m);
        let mut sel = Selecao::default();
        assert!(e.chapas_realcadas(&sel).is_empty());
        sel.selecionar_chapa(m, porta);
        assert_eq!(e.chapas_realcadas(&sel), vec![porta]);
        sel.selecionar_chapa(Id::novo(), porta);
        assert!(e.chapas_realcadas(&sel).is_empty());
    }

    #[test]
    fn movel_sem_receita_tem_so_o_trecho_a_e_so_aceita_indice_valido() {
        let mut e = EdicaoDaElevacao::nova(Id::novo());
        let p = Projeto::novo("t");
        assert_eq!(e.trechos(&p), vec!["A".to_owned()]);
        assert_eq!(e.trecho(), 0);
        assert!(e.escolher_trecho(&p, 0));
        assert!(!e.escolher_trecho(&p, 1));
        assert_eq!(e.trecho(), 0);
    }

    #[test]
    fn valida_diz_se_o_movel_existe() {
        let e = EdicaoDaElevacao::nova(Id::novo());
        assert!(!e.valida(&Projeto::novo("t")));
    }
}
