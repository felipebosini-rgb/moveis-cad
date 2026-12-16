//! A vista 2D do corte 3D (PR 2 das linhas ocultas): a cena que a vista 3D desenha e o plano de corte viram a
//! entrada do `vista_corte`. O [`PedidoDeVistaDeCorte`] não guarda nada da sessão, então o cálculo (pesado, de 1 a
//! 2 s em cena grande) roda numa thread da janela; o resultado vira desenho 2D próprio (ver
//! `Sessao::guardar_vista_de_corte`).

use vista_corte::{ErroCorte, MalhaCorte, OpcoesCorte, Plano, VistaDeCorte, gerar_vista_corte};
use vista3d::{CenaVista, PlanoDeCorte};

/// As malhas da cena, em mm, para o `vista_corte`: uma por objeto (chapa, ferragem, decoração...). A malha de cada
/// objeto já está no mundo, com a transformação das decorações instanciadas aplicada (ver
/// `CenaVista::adicionar_instancia_decoracao`), então elas entram como as outras. Os triângulos e as arestas
/// seguem os índices da própria malha.
pub fn malhas_da_cena(cena: &CenaVista) -> Vec<MalhaCorte> {
    cena.objetos
        .iter()
        .map(|o| MalhaCorte {
            posicoes: o.malha.posicoes.clone(),
            triangulos: o.malha.triangulos.clone(),
            arestas: o.malha.arestas.clone(),
        })
        .collect()
}

/// O plano horizontal do corte 3D, no formato do `vista_corte` (o mesmo critério: a normal aponta para o lado que
/// fica). `None` se a normal ou o ponto não são números válidos.
pub fn plano_do_corte(plano: &PlanoDeCorte) -> Option<Plano> {
    Plano::novo(plano.normal(), plano.ponto())
}

/// O pedido da vista 2D: a entrada completa do cálculo, sem nada da sessão. Pode ir para outra thread.
#[derive(Clone, Debug, PartialEq)]
pub struct PedidoDeVistaDeCorte {
    pub malhas: Vec<MalhaCorte>,
    pub plano: Plano,
    pub opcoes: OpcoesCorte,
}

impl PedidoDeVistaDeCorte {
    /// Calcula a vista. Cena vazia ou plano sem peças sai uma vista sem linhas (não é erro).
    pub fn calcular(&self) -> Result<VistaDeCorte, ErroCorte> {
        gerar_vista_corte(&self.malhas, &self.plano, &self.opcoes)
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use modelo::{Id, Transformacao};
    use vista3d::{MalhaMundo, ReferenciaObjeto};

    /// Um triângulo de chão em z = 0 (uma face só), com o contorno da face.
    fn triangulo(x0: f64) -> MalhaMundo {
        MalhaMundo {
            posicoes: vec![[x0, 0.0, 0.0], [x0 + 100.0, 0.0, 0.0], [x0, 100.0, 0.0]],
            triangulos: vec![[0, 1, 2]],
            cores: vec![[200, 200, 200, 255]],
            aparencias: Vec::new(),
            uvs: Vec::new(),
            arestas: vec![[0, 1], [1, 2], [2, 0]],
        }
    }

    #[test]
    fn malhas_da_cena_levam_as_chapas_como_estao() {
        let mut cena = CenaVista::vazia();
        cena.adicionar(
            ReferenciaObjeto::Bancada { movel: Id::novo() },
            "bancada".into(),
            triangulo(1000.0),
        );
        let malhas = malhas_da_cena(&cena);
        assert_eq!(malhas.len(), 1);
        assert_eq!(malhas[0].posicoes[0], [1000.0, 0.0, 0.0]);
        assert_eq!(malhas[0].triangulos, vec![[0, 1, 2]]);
        assert_eq!(malhas[0].arestas.len(), 3);
    }

    #[test]
    fn decoracao_instanciada_entra_com_a_transformacao_aplicada() {
        // A malha-base fica no espaço local; a instância a leva para (5000, 2000, 300) no mundo. A conversão
        // tem de usar a posição do mundo, não a da base.
        let mut cena = CenaVista::vazia();
        let base = cena.registrar_malha_base(triangulo(0.0));
        let transformacao = Transformacao {
            translacao: [5000.0, 2000.0, 300.0],
            ..Transformacao::default()
        };
        cena.adicionar_instancia_decoracao(
            ReferenciaObjeto::Decoracao { malha: Id::novo() },
            "vaso".into(),
            base,
            transformacao,
        );
        let malhas = malhas_da_cena(&cena);
        assert_eq!(malhas.len(), 1);
        assert_eq!(malhas[0].posicoes[0], [5000.0, 2000.0, 300.0]);
        assert_eq!(malhas[0].posicoes[1], [5100.0, 2000.0, 300.0]);
        assert_eq!(malhas[0].posicoes[2], [5000.0, 2100.0, 300.0]);
    }

    #[test]
    fn plano_horizontal_do_corte_3d_fica_com_o_mesmo_lado() {
        let corte = PlanoDeCorte::horizontal(1500.0);
        let plano = plano_do_corte(&corte).expect("plano válido");
        assert_eq!(plano.normal(), corte.normal());
        assert!(plano.fica([0.0, 0.0, 1000.0]));
        assert!(!plano.fica([0.0, 0.0, 2000.0]));
        // Invertido, o lado que fica troca.
        let invertido = plano_do_corte(&corte.invertido()).expect("plano válido");
        assert!(invertido.fica([0.0, 0.0, 2000.0]));
        assert!(!invertido.fica([0.0, 0.0, 1000.0]));
    }

    #[test]
    fn pedido_com_cena_vazia_sai_sem_linhas() {
        let pedido = PedidoDeVistaDeCorte {
            malhas: malhas_da_cena(&CenaVista::vazia()),
            plano: plano_do_corte(&PlanoDeCorte::horizontal(1500.0)).unwrap(),
            opcoes: OpcoesCorte::default(),
        };
        let vista = pedido.calcular().expect("cena vazia não é erro");
        assert!(vista.vista.documento.modelo.is_empty());
        assert_eq!(vista.nome, "Corte 3D ()");
    }
}
