//! Revisão do PR 34 (I1, I3): a busca por posição das cotas ligadas e a ligação por posição em
//! lote dão **o mesmo resultado** das definições diretas (a conta que olha cada entidade da lista),
//! em desenhos aleatórios cheios de coincidências. É o que garante que trocar a busca linear pela
//! árvore das origens (I1) e pelo gancho em lote (I3) não mudou o comportamento.

use cad2d::GanchosCotas;
use cad2d::documento::{
    Arco, Circulo, Cota, Documento2D, Entidade2D, Forma2D, Ganchos, GanchosPadrao, LigacaoCota,
    Linha, Polilinha, PontoCad, TipoCota, VerticePoli, Vetor3D,
};
use cad2d::edicao::entidades::pontos_da_entidade;
use cad2d::edicao::{
    cota_segue_entidade, cotas_ligadas_a, ligacao_da_posicao, ligacoes_da_posicao_em_lote,
    tolerancia_associacao,
};
use modelo::{Id, Ponto2D};

/// Gerador congruencial (os testes não têm dependência de números aleatórios).
struct Sorteio(u64);

impl Sorteio {
    fn proximo(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0 >> 33
    }
    fn ate(&mut self, n: u64) -> u64 {
        self.proximo() % n
    }
}

fn v3(x: f64, y: f64) -> Vetor3D {
    Vetor3D::novo(x, y, 0.0)
}

/// Um ponto da grade 5 x 5 (as coincidências são frequentes), às vezes com um desvio de 1e-12
/// (dentro da tolerância) ou de 1e-3 (fora).
fn ponto(s: &mut Sorteio) -> Vetor3D {
    let (x, y) = (s.ate(5) as f64 * 10.0, s.ate(5) as f64 * 10.0);
    match s.ate(8) {
        0 => v3(x + 1e-12, y),
        1 => v3(x, y + 1e-3),
        _ => v3(x, y),
    }
}

/// Um desenho aleatório: entidades de vários tipos e cotas lineares e alinhadas (e uma ou outra
/// de raio) com as origens nos pontos da grade.
fn desenho_aleatorio(semente: u64) -> Documento2D {
    let mut s = Sorteio(semente);
    let mut d = Documento2D::novo();
    for _ in 0..s.ate(12) + 4 {
        let forma = match s.ate(6) {
            0 | 1 => Forma2D::Linha(Linha {
                inicio: ponto(&mut s),
                fim: ponto(&mut s),
            }),
            2 => {
                let mut p = Polilinha::default();
                for _ in 0..s.ate(3) + 2 {
                    let q = ponto(&mut s);
                    p.vertices.push(VerticePoli {
                        x: q.x,
                        y: q.y,
                        ..VerticePoli::default()
                    });
                }
                Forma2D::Polilinha(p)
            }
            3 => Forma2D::Circulo(Circulo {
                centro: ponto(&mut s),
                raio: 10.0,
            }),
            4 => Forma2D::Arco(Arco {
                centro: ponto(&mut s),
                raio: 10.0,
                angulo_inicio: 0.0,
                angulo_fim: 90.0,
            }),
            _ => Forma2D::Ponto(PontoCad {
                posicao: ponto(&mut s),
            }),
        };
        d.modelo.push(Entidade2D::nova(forma));
    }
    for _ in 0..s.ate(10) + 3 {
        let tipo = match s.ate(6) {
            0 => TipoCota::Alinhada,
            1 => TipoCota::Raio,
            _ => TipoCota::Linear,
        };
        let c = Cota {
            tipo,
            ponto13: ponto(&mut s),
            ponto14: ponto(&mut s),
            ponto_definicao: v3(5.0, 45.0),
            ..Cota::default()
        };
        d.modelo.push(Entidade2D::nova(Forma2D::Cota(c)));
    }
    d
}

fn em_cima(q: Vetor3D, p: Ponto2D) -> bool {
    (q.x - p.x).hypot(q.y - p.y) <= tolerancia_associacao(p)
}

/// A definição direta de `CotasLigadas` sem associação: a cota (linear ou alinhada) com uma
/// origem em cima de um ponto da entidade e que a regra de pertença deixa seguir, na ordem da
/// lista.
fn cotas_ligadas_direto(d: &Documento2D, e: &Entidade2D) -> Vec<Id<Entidade2D>> {
    let pontos = pontos_da_entidade(&e.forma);
    d.modelo
        .iter()
        .filter_map(|c| match &c.forma {
            Forma2D::Cota(cota)
                if matches!(cota.tipo, TipoCota::Linear | TipoCota::Alinhada)
                    && pontos
                        .iter()
                        .any(|&p| em_cima(cota.ponto13, p) || em_cima(cota.ponto14, p))
                    && cota_segue_entidade(&d.modelo, cota, e.id, &pontos) =>
            {
                Some(c.id)
            }
            _ => None,
        })
        .collect()
}

/// I1: a árvore das origens acha as mesmas cotas que a definição direta, para toda entidade de
/// 400 desenhos aleatórios (e o resultado vem na ordem da lista).
#[test]
fn cotas_ligadas_pela_arvore_das_origens_igual_a_definicao_direta() {
    let mut conferidas = 0usize;
    let mut com_cota = 0usize;
    for semente in 0..400u64 {
        let d = desenho_aleatorio(semente);
        for e in &d.modelo {
            if matches!(e.forma, Forma2D::Cota(_)) {
                continue;
            }
            let direto = cotas_ligadas_direto(&d, e);
            let achadas = cotas_ligadas_a(&d.modelo, e, false);
            assert_eq!(achadas, direto, "semente {semente}, entidade {:?}", e.forma);
            conferidas += 1;
            com_cota += usize::from(!direto.is_empty());
        }
    }
    // O sorteio tem de exercitar o caso (senão o teste não prova nada).
    assert!(conferidas > 2000, "{conferidas}");
    assert!(com_cota > 300, "{com_cota}");
}

/// I3: o lote dá, para cada ponta de cada cota, a mesma ligação que `ligacao_da_posicao` (a mais
/// próxima, a primeira da lista no empate, só a dona leva a cota) em 400 desenhos aleatórios.
#[test]
fn ligacoes_da_posicao_em_lote_igual_a_ligacao_da_posicao_por_ponta() {
    let mut cotas = 0usize;
    let mut ligadas = 0usize;
    for semente in 0..400u64 {
        let d = desenho_aleatorio(semente);
        let lote = ligacoes_da_posicao_em_lote(&d.modelo);
        assert_eq!(lote.len(), d.modelo.len());
        for (n, e) in d.modelo.iter().enumerate() {
            let Forma2D::Cota(c) = &e.forma else {
                assert_eq!(
                    lote[n],
                    [None, None],
                    "semente {semente}: só a cota tem ligação"
                );
                continue;
            };
            for (ponta, em_lote) in lote[n].iter().enumerate() {
                let direto = ligacao_da_posicao(&d.modelo, c, ponta);
                assert_eq!(
                    *em_lote, direto,
                    "semente {semente}, cota {n} ({:?}), ponta {ponta}",
                    c.tipo
                );
                cotas += 1;
                ligadas += usize::from(direto.is_some());
            }
        }
    }
    assert!(cotas > 2000, "{cotas}");
    assert!(ligadas > 800, "{ligadas}");
}

/// I3: o lote do gancho padrão chama `ligacao_por_posicao` por cota e por ponta (quem implementa só
/// o gancho antigo continua funcionando), e só nas cotas lineares e alinhadas.
#[test]
fn gancho_em_lote_padrao_usa_o_gancho_por_ponta() {
    struct Sempre(LigacaoCota);
    impl Ganchos for Sempre {
        fn ligacao_por_posicao(
            &self,
            _lista: &[Entidade2D],
            _cota: &Cota,
            ponta: usize,
        ) -> Option<LigacaoCota> {
            (ponta == 1).then_some(self.0)
        }
    }
    let d = desenho_aleatorio(7);
    let fixa = LigacaoCota {
        osnap: 1,
        subentidade: 2,
        ..LigacaoCota::default()
    };
    let lote = Sempre(fixa).ligacoes_por_posicao(&d.modelo);
    assert_eq!(lote.len(), d.modelo.len());
    let mut lineares = 0;
    for (e, par) in d.modelo.iter().zip(&lote) {
        match &e.forma {
            Forma2D::Cota(c) if matches!(c.tipo, TipoCota::Linear | TipoCota::Alinhada) => {
                assert_eq!(*par, [None, Some(fixa)]);
                lineares += 1;
            }
            _ => assert_eq!(*par, [None, None]),
        }
    }
    assert!(lineares > 0);
    // O gancho dos ganchos da etapa 1 não liga nada.
    assert!(
        GanchosPadrao
            .ligacoes_por_posicao(&d.modelo)
            .iter()
            .all(|p| *p == [None, None])
    );
    // E o das cotas é o lote de verdade.
    assert_eq!(
        GanchosCotas::default().ligacoes_por_posicao(&d.modelo),
        ligacoes_da_posicao_em_lote(&d.modelo)
    );
}
