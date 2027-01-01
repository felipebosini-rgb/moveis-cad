//! A vista 2D do corte 3D (PR 2 das linhas ocultas): a cena que a vista 3D desenha e o plano de corte viram a
//! entrada do `vista_corte`. O [`PedidoDeVistaDeCorte`] não guarda nada da sessão, então o cálculo (pesado, de 1 a
//! 2 s em cena grande) roda numa thread da janela; o resultado vira desenho 2D próprio (ver
//! `Sessao::guardar_vista_de_corte`).

use std::collections::BTreeSet;
use std::time::Duration;

use cad2d::vistas::{AvisoDaVista, CodigoDeAviso};
use modelo::{Id, ObjetoMalha};
use vista_corte::{
    ErroCorte, MalhaCorte, OpcoesCorte, Plano, VistaDeCorte, gerar_vista_corte,
    gerar_vista_corte_com_prazo,
};
use vista3d::{CenaVista, PlanoDeCorte, ReferenciaObjeto};

/// As malhas da cena para o `vista_corte`, em mm, e os nomes dos objetos que ficaram de fora.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MalhasDaCena {
    /// Uma malha por objeto (chapa, ferragem, decoração...), já no mundo: a malha de cada decoração instanciada
    /// tem a transformação aplicada (ver `CenaVista::adicionar_instancia_decoracao`). Os índices seguem a malha.
    pub malhas: Vec<MalhaCorte>,
    /// Os objetos cuja malha não serve (um número que não é finito, ou um índice fora da lista de posições). Não
    /// derrubam a vista: cada um sai com um aviso que dá o nome dele.
    pub ignoradas: Vec<String>,
}

/// As malhas da cena para o corte. Pontos técnicos (tomada, interruptor, ponto de água) são marcadores só de vista:
/// não entram, como não entram na exportação (R7). `excluidas` são as malhas que ficam fora do corte por inteiro
/// (a referência do arquiteto): não entram nem em `malhas` nem em `ignoradas`.
pub fn malhas_da_cena(cena: &CenaVista, excluidas: &BTreeSet<Id<ObjetoMalha>>) -> MalhasDaCena {
    let mut saida = MalhasDaCena::default();
    for objeto in &cena.objetos {
        if matches!(objeto.referencia, ReferenciaObjeto::Ponto { .. }) {
            continue;
        }
        if matches!(objeto.referencia, ReferenciaObjeto::Decoracao { malha } if excluidas.contains(&malha))
        {
            continue;
        }
        // Numa esquadria, as dobradiças, as maçanetas e os pinos ficam de fora da vista (M3 da revisão do PR 8).
        let do_corte = cena.malha_do_corte(objeto);
        let malha = MalhaCorte {
            posicoes: do_corte.posicoes,
            triangulos: do_corte.triangulos,
            arestas: do_corte.arestas,
        };
        if malha_servível(&malha) {
            saida.malhas.push(malha);
        } else {
            saida.ignoradas.push(objeto.nome.clone());
        }
    }
    saida
}

/// Uma malha serve se as posições são finitas e os índices (de triângulos e de arestas) apontam para elas.
fn malha_servível(malha: &MalhaCorte) -> bool {
    let n = malha.posicoes.len();
    let finitas = malha
        .posicoes
        .iter()
        .all(|p| p.iter().all(|v| v.is_finite()));
    let indices_ok = malha
        .triangulos
        .iter()
        .flatten()
        .chain(malha.arestas.iter().flatten())
        .all(|&k| (k as usize) < n);
    finitas && indices_ok
}

/// O plano do corte 3D (horizontal, em pé ou inclinado), no formato do `vista_corte` (o mesmo critério: a normal
/// aponta para o lado que fica). `None` se a normal ou o ponto não são números válidos.
pub fn plano_do_corte(plano: &PlanoDeCorte) -> Option<Plano> {
    Plano::novo(plano.normal(), plano.ponto())
}

/// O pedido da vista 2D: a entrada completa do cálculo, sem nada da sessão. Pode ir para outra thread.
#[derive(Clone, Debug, PartialEq)]
pub struct PedidoDeVistaDeCorte {
    pub malhas: Vec<MalhaCorte>,
    pub plano: Plano,
    pub opcoes: OpcoesCorte,
    /// Os objetos que ficaram de fora (ver [`MalhasDaCena::ignoradas`]): cada um vira um aviso da vista.
    pub ignoradas: Vec<String>,
}

impl PedidoDeVistaDeCorte {
    /// Calcula a vista. Cena vazia ou plano sem peças sai uma vista sem linhas (não é erro).
    pub fn calcular(&self) -> Result<VistaDeCorte, ErroCorte> {
        self.com_avisos(gerar_vista_corte(&self.malhas, &self.plano, &self.opcoes))
    }

    /// Calcula a vista com um prazo de segurança: passado `prazo`, sai `ErroCorte::Cancelado`.
    pub fn calcular_com_prazo(&self, prazo: Duration) -> Result<VistaDeCorte, ErroCorte> {
        self.com_avisos(gerar_vista_corte_com_prazo(
            &self.malhas,
            &self.plano,
            &self.opcoes,
            prazo,
        ))
    }

    /// Acrescenta à vista um aviso por objeto que ficou de fora.
    fn com_avisos(
        &self,
        resultado: Result<VistaDeCorte, ErroCorte>,
    ) -> Result<VistaDeCorte, ErroCorte> {
        let mut vista = resultado?;
        for nome in &self.ignoradas {
            vista.vista.avisos.push(AvisoDaVista {
                codigo: CodigoDeAviso::MalhaIgnorada,
                objeto: None,
                mensagem: format!(
                    "O objeto «{nome}» ficou de fora da vista: a malha dele tem um número que não é finito ou um índice fora da lista."
                ),
            });
        }
        Ok(vista)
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

    /// Uma malha com um ponto que não é número (NaN): não serve para o corte.
    fn triangulo_com_nan() -> MalhaMundo {
        let mut m = triangulo(0.0);
        m.posicoes[1][0] = f64::NAN;
        m
    }

    fn pedido(malhas: Vec<MalhaCorte>, ignoradas: Vec<String>) -> PedidoDeVistaDeCorte {
        PedidoDeVistaDeCorte {
            malhas,
            plano: plano_do_corte(&PlanoDeCorte::horizontal(1500.0)).unwrap(),
            opcoes: OpcoesCorte::default(),
            ignoradas,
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
        let malhas = malhas_da_cena(&cena, &BTreeSet::new());
        assert_eq!(malhas.malhas.len(), 1);
        assert!(malhas.ignoradas.is_empty());
        assert_eq!(malhas.malhas[0].posicoes[0], [1000.0, 0.0, 0.0]);
        assert_eq!(malhas.malhas[0].triangulos, vec![[0, 1, 2]]);
        assert_eq!(malhas.malhas[0].arestas.len(), 3);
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
        let malhas = malhas_da_cena(&cena, &BTreeSet::new()).malhas;
        assert_eq!(malhas.len(), 1);
        assert_eq!(malhas[0].posicoes[0], [5000.0, 2000.0, 300.0]);
        assert_eq!(malhas[0].posicoes[1], [5100.0, 2000.0, 300.0]);
        assert_eq!(malhas[0].posicoes[2], [5000.0, 2100.0, 300.0]);
    }

    #[test]
    fn ponto_tecnico_nao_entra_no_corte() {
        // Tomada e chapa: só a chapa vai para o corte (R7, como a exportação).
        let mut cena = CenaVista::vazia();
        cena.adicionar(
            ReferenciaObjeto::Ponto { ponto: Id::novo() },
            "Tomada".into(),
            triangulo(0.0),
        );
        cena.adicionar(
            ReferenciaObjeto::Bancada { movel: Id::novo() },
            "bancada".into(),
            triangulo(1000.0),
        );
        let malhas = malhas_da_cena(&cena, &BTreeSet::new());
        assert_eq!(malhas.malhas.len(), 1);
        assert_eq!(malhas.malhas[0].posicoes[0], [1000.0, 0.0, 0.0]);
        assert!(malhas.ignoradas.is_empty());
    }

    #[test]
    fn malha_com_nan_fica_de_fora_com_o_nome_do_objeto_e_o_resto_sai() {
        // R6: a malha com NaN não derruba a vista; o aviso dá o nome do objeto (não o índice interno).
        let mut cena = CenaVista::vazia();
        cena.adicionar(
            ReferenciaObjeto::Bancada { movel: Id::novo() },
            "Lateral do armário".into(),
            triangulo_com_nan(),
        );
        cena.adicionar(
            ReferenciaObjeto::Bancada { movel: Id::novo() },
            "bancada".into(),
            triangulo(1000.0),
        );
        let malhas = malhas_da_cena(&cena, &BTreeSet::new());
        assert_eq!(malhas.malhas.len(), 1);
        assert_eq!(malhas.ignoradas, vec!["Lateral do armário".to_owned()]);
        let vista = pedido(malhas.malhas, malhas.ignoradas)
            .calcular()
            .expect("a vista sai");
        let aviso = vista
            .vista
            .avisos
            .iter()
            .find(|a| a.codigo == CodigoDeAviso::MalhaIgnorada)
            .expect("aviso da malha ignorada");
        assert!(
            aviso.mensagem.contains("«Lateral do armário»"),
            "{}",
            aviso.mensagem
        );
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
    fn pedido_com_cena_vazia_sai_sem_linhas_e_com_aviso() {
        let pedido = pedido(
            malhas_da_cena(&CenaVista::vazia(), &BTreeSet::new()).malhas,
            Vec::new(),
        );
        let vista = pedido.calcular().expect("cena vazia não é erro");
        assert!(vista.vista.documento.modelo.is_empty());
        assert_eq!(vista.nome, "Corte 3D ()");
        assert!(
            vista
                .vista
                .avisos
                .iter()
                .any(|a| a.codigo == CodigoDeAviso::VistaVazia)
        );
    }

    /// Uma caixa alinhada aos eixos, como a da vista 3D (triângulos e arestas).
    fn caixa_corte(x0: f64, x1: f64, y0: f64, y1: f64, z0: f64, z1: f64) -> MalhaCorte {
        MalhaCorte {
            posicoes: vec![
                [x0, y0, z0],
                [x1, y0, z0],
                [x1, y1, z0],
                [x0, y1, z0],
                [x0, y0, z1],
                [x1, y0, z1],
                [x1, y1, z1],
                [x0, y1, z1],
            ],
            triangulos: vec![
                [0, 2, 1],
                [0, 3, 2],
                [4, 5, 6],
                [4, 6, 7],
                [0, 1, 5],
                [0, 5, 4],
                [3, 7, 6],
                [3, 6, 2],
                [0, 4, 7],
                [0, 7, 3],
                [1, 2, 6],
                [1, 6, 5],
            ],
            arestas: vec![
                [0, 1],
                [1, 2],
                [2, 3],
                [3, 0],
                [4, 5],
                [5, 6],
                [6, 7],
                [7, 4],
                [0, 4],
                [1, 5],
                [2, 6],
                [3, 7],
            ],
        }
    }

    /// Corte em pé com normal -Y, pelo caminho inteiro do editor (`PlanoDeCorte` até `calcular`), com uma peça
    /// assimétrica: a base (x 0..1000, z 0..200) e a torre no canto x 0, y 0 (x 0..200, z 200..1000). A normal -Y
    /// põe a direita em -X: nada passa de x = 0, e a torre sai em x -200..0.
    #[test]
    fn corte_em_pe_com_normal_menos_y_sai_sem_espelho_pelo_pedido() {
        let malhas = vec![
            caixa_corte(0.0, 1000.0, 0.0, 1000.0, 0.0, 200.0),
            caixa_corte(0.0, 200.0, 0.0, 200.0, 200.0, 1000.0),
        ];
        // Fica y <= 5000: a peça inteira fica do lado da normal.
        let corte =
            PlanoDeCorte::novo([0.0, -1.0, 0.0], [500.0, 5000.0, 500.0]).expect("plano válido");
        let pedido = PedidoDeVistaDeCorte {
            malhas,
            plano: plano_do_corte(&corte).expect("plano válido"),
            opcoes: OpcoesCorte::default(),
            ignoradas: Vec::new(),
        };
        let vista = pedido.calcular().expect("a vista deveria sair");
        let tol = 2.5;
        let traços: Vec<[[f64; 2]; 2]> = vista
            .vista
            .documento
            .modelo
            .iter()
            .filter(|e| e.comuns.camada == vista_corte::CAMADA_VISTA)
            .filter_map(|e| match &e.forma {
                modelo::Forma2D::Linha(l) => Some([[l.inicio.x, l.inicio.y], [l.fim.x, l.fim.y]]),
                _ => None,
            })
            .collect();
        assert!(!traços.is_empty(), "a vista saiu sem traços");
        let x_max = traços
            .iter()
            .flatten()
            .map(|p| p[0])
            .fold(f64::NEG_INFINITY, f64::max);
        assert!(x_max <= tol, "traço com x positivo: {x_max}");
        let torre: Vec<[[f64; 2]; 2]> = traços
            .iter()
            .copied()
            .filter(|l| l.iter().any(|p| p[1] > 300.0))
            .collect();
        let x_torre_min = torre
            .iter()
            .flatten()
            .map(|p| p[0])
            .fold(f64::INFINITY, f64::min);
        let x_torre_max = torre
            .iter()
            .flatten()
            .map(|p| p[0])
            .fold(f64::NEG_INFINITY, f64::max);
        assert!(
            (x_torre_min + 200.0).abs() <= tol && x_torre_max.abs() <= tol,
            "torre em x {x_torre_min}..{x_torre_max}, esperado -200..0"
        );
    }
}
