//! O seletor de vista da planta, como no design (tela 4, "Arquitetura · planta"): **Desenho
//! livre**, **Planta**, **Elevação** Norte, Sul, Leste e Oeste, **Corte** e **Detalhe do móvel**.
//!
//! A escolha vira um [`QueMostrar`] com valores padrão que dependem do projeto:
//!
//! - **Planta**: o nível do primeiro ambiente por ordem (a planta de todos os ambientes do nível);
//!   sem nível nele, ou sem ambiente, o nível mais baixo do projeto.
//! - **Elevação "olhando para" X**: a parede do escopo que mais se atravessa à direção (mais
//!   perpendicular) e que está **mais longe do observador** nessa direção: "Elevação Sul" mostra a
//!   parede do fundo de quem olha para o sul, vista de dentro da sala. Sem parede que sirva, erro
//!   em português.
//! - **Corte**: o corte A-A horizontal pelo meio da caixa das paredes, olhando para o norte, com
//!   300 mm de sobra de cada lado.
//! - **Detalhe do móvel**: o móvel selecionado no 3D, senão o primeiro por nome.
//!
//! Tudo aqui é função pura do projeto: sem tela, sem GPU.

use cad2d::vistas::{Escopo, Olhar};
use modelo::{Id, Movel, Parede, Ponto2D, Projeto};

use super::vista::{Cardinal, QueMostrar};
use super::{Mundo, Planta};

/// Uma opção do seletor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpcaoDeVista {
    DesenhoLivre,
    Planta,
    Elevacao(Cardinal),
    Corte,
    DetalheDoMovel,
    /// Planta de forro (B5).
    PlantaDeForro,
    /// Paginação de piso (B5).
    PaginacaoDePiso,
}

/// O módulo da paginação de piso que o seletor oferece, em mm (lados iguais: 60 x 60 cm). A vista
/// guarda os lados, então o valor pode mudar depois sem mexer no formato.
pub const MODULO_DE_PAGINACAO_PADRAO_MM: f64 = 600.0;

impl OpcaoDeVista {
    /// As opções, na ordem do seletor.
    pub const TODAS: [OpcaoDeVista; 10] = [
        OpcaoDeVista::Planta,
        OpcaoDeVista::Elevacao(Cardinal::Norte),
        OpcaoDeVista::Elevacao(Cardinal::Sul),
        OpcaoDeVista::Elevacao(Cardinal::Leste),
        OpcaoDeVista::Elevacao(Cardinal::Oeste),
        OpcaoDeVista::Corte,
        OpcaoDeVista::DetalheDoMovel,
        OpcaoDeVista::PlantaDeForro,
        OpcaoDeVista::PaginacaoDePiso,
        OpcaoDeVista::DesenhoLivre,
    ];

    /// O texto do seletor.
    pub fn rotulo(self) -> String {
        match self {
            OpcaoDeVista::DesenhoLivre => "Desenho livre".to_owned(),
            OpcaoDeVista::Planta => "Planta".to_owned(),
            OpcaoDeVista::Elevacao(c) => format!("Elevação {}", c.nome()),
            OpcaoDeVista::Corte => "Corte".to_owned(),
            OpcaoDeVista::DetalheDoMovel => "Detalhe de móvel".to_owned(),
            OpcaoDeVista::PlantaDeForro => "Planta de forro".to_owned(),
            OpcaoDeVista::PaginacaoDePiso => "Paginação de piso".to_owned(),
        }
    }

    /// A posição na lista [`OpcaoDeVista::TODAS`].
    pub fn indice(self) -> usize {
        Self::TODAS
            .iter()
            .position(|o| *o == self)
            .unwrap_or_default()
    }

    /// A opção da posição `i` da lista (`None` fora dela).
    pub fn do_indice(i: i32) -> Option<OpcaoDeVista> {
        usize::try_from(i)
            .ok()
            .and_then(|i| Self::TODAS.get(i).copied())
    }

    /// A opção que corresponde ao que a planta mostra.
    pub fn de(que: &QueMostrar) -> OpcaoDeVista {
        match que {
            QueMostrar::Desenho => OpcaoDeVista::DesenhoLivre,
            QueMostrar::Planta(_) => OpcaoDeVista::Planta,
            QueMostrar::Elevacao { olhando_para, .. } => OpcaoDeVista::Elevacao(*olhando_para),
            QueMostrar::Corte { .. } => OpcaoDeVista::Corte,
            QueMostrar::Detalhe(_) => OpcaoDeVista::DetalheDoMovel,
            QueMostrar::PlantaDeForro(_) => OpcaoDeVista::PlantaDeForro,
            QueMostrar::PaginacaoDePiso { .. } => OpcaoDeVista::PaginacaoDePiso,
        }
    }
}

/// O escopo da planta: o nível do primeiro ambiente por ordem. Se ele não tem nível, ou se não há
/// ambiente, o nível mais baixo do projeto (sem nível nenhum, o nível implícito). A Planta não abre
/// num nível vazio quando o projeto já tem nível.
pub fn escopo_padrao(projeto: &Projeto) -> Escopo {
    let primeiro = projeto
        .ambientes()
        .iter()
        .map(|(_, a)| a)
        .min_by_key(|a| (a.ordem, a.codigo));
    Escopo::Nivel(
        primeiro
            .and_then(|a| a.nivel)
            .or_else(|| projeto.vista().nivel_mais_baixo()),
    )
}

/// As paredes do escopo. Parede sem nível próprio nem de ambiente conta no nível mais baixo (S3),
/// como no desenho (`cad2d`, `parede_do_nivel`); o mais baixo é calculado uma vez, fora do filtro.
/// Escopo sem nível (`Nivel(None)`) pega só as paredes sem nível nenhum.
pub fn paredes_do_escopo(projeto: &Projeto, escopo: Escopo) -> Vec<(Id<Parede>, &Parede)> {
    let mais_baixo = projeto.vista().nivel_mais_baixo();
    projeto
        .paredes()
        .iter()
        .filter(|(_, p)| match escopo {
            Escopo::Ambiente(a) => p.ambiente == a,
            Escopo::Nivel(Some(n)) => projeto.vista().nivel_da_parede(p).or(mais_baixo) == Some(n),
            Escopo::Nivel(None) => projeto.vista().nivel_da_parede(p).is_none(),
            // O prédio inteiro não é escolhido na planta da tela: nenhuma parede dele entra aqui.
            Escopo::Predio => false,
        })
        .collect()
}

/// A parede da "Elevação olhando para" `para`: das que não são paralelas à direção (|cosseno| de
/// pelo menos 0,7 entre a normal e a direção), a que fica mais adiante nessa direção (o ponto
/// médio mais longe do observador); no empate, a mais comprida.
pub fn parede_da_elevacao(projeto: &Projeto, escopo: Escopo, para: Cardinal) -> Option<Id<Parede>> {
    let (vx, vy) = para.vetor();
    let mut melhor: Option<(f64, f64, Id<Parede>)> = None;
    for (id, p) in paredes_do_escopo(projeto, escopo) {
        let (dx, dy) = (p.fim.x - p.inicio.x, p.fim.y - p.inicio.y);
        let c = dx.hypot(dy);
        if !(c.is_finite() && c > 0.0) {
            continue;
        }
        let (nx, ny) = (-dy / c, dx / c);
        if (nx * vx + ny * vy).abs() < 0.7 {
            continue;
        }
        let adiante = ((p.inicio.x + p.fim.x) / 2.0) * vx + ((p.inicio.y + p.fim.y) / 2.0) * vy;
        let melhor_que = match melhor {
            None => true,
            Some((a, comp, _)) => adiante > a + 1e-6 || ((adiante - a).abs() <= 1e-6 && c > comp),
        };
        if melhor_que {
            melhor = Some((adiante, c, id));
        }
    }
    melhor.map(|(_, _, id)| id)
}

/// O corte padrão: a linha horizontal pelo meio da caixa das paredes do escopo, com 300 mm de
/// sobra. `None` sem paredes (ou com medida que não é finita).
pub fn corte_padrao(projeto: &Projeto, escopo: Escopo) -> Option<(Ponto2D, Ponto2D)> {
    let mut caixa: Option<(f64, f64, f64, f64)> = None;
    for (_, p) in paredes_do_escopo(projeto, escopo) {
        for q in [p.inicio, p.fim] {
            if !(q.x.is_finite() && q.y.is_finite()) {
                continue;
            }
            caixa = Some(match caixa {
                None => (q.x, q.y, q.x, q.y),
                Some((a, b, c, d)) => (a.min(q.x), b.min(q.y), c.max(q.x), d.max(q.y)),
            });
        }
    }
    let (x0, y0, x1, y1) = caixa?;
    let y = (y0 + y1) / 2.0;
    Some((Ponto2D::novo(x0 - 300.0, y), Ponto2D::novo(x1 + 300.0, y)))
}

/// O móvel do detalhe: o `preferido` (o selecionado no 3D) se existe, senão o primeiro por nome.
pub fn movel_do_detalhe(projeto: &Projeto, preferido: Option<Id<Movel>>) -> Option<Id<Movel>> {
    if let Some(m) = preferido.filter(|m| projeto.moveis().contem(*m)) {
        return Some(m);
    }
    projeto
        .moveis()
        .iter()
        .min_by(|(_, a), (_, b)| a.nome.cmp(&b.nome).then(a.numero.cmp(&b.numero)))
        .map(|(id, _)| id)
}

/// Resolve uma opção no que mostrar, com os valores padrão do projeto. `Err` é o motivo, em
/// português, de a opção não valer para este projeto.
pub fn resolver(
    opcao: OpcaoDeVista,
    projeto: &Projeto,
    movel_preferido: Option<Id<Movel>>,
) -> Result<QueMostrar, String> {
    let escopo = escopo_padrao(projeto);
    match opcao {
        OpcaoDeVista::DesenhoLivre => Ok(QueMostrar::Desenho),
        OpcaoDeVista::Planta => Ok(QueMostrar::Planta(escopo)),
        OpcaoDeVista::Elevacao(c) => parede_da_elevacao(projeto, escopo, c)
            .map(|parede| QueMostrar::Elevacao {
                parede,
                olhando_para: c,
            })
            .ok_or_else(|| {
                format!(
                    "Não há parede para a elevação {}: o projeto precisa de uma parede que \
                     atravesse essa direção.",
                    c.nome()
                )
            }),
        OpcaoDeVista::Corte => corte_padrao(projeto, escopo)
            .map(|(de, ate)| QueMostrar::Corte {
                escopo,
                de,
                ate,
                olhar: Olhar::ParaEsquerda,
            })
            .ok_or_else(|| "Não há paredes para cortar: construa uma parede primeiro.".to_owned()),
        OpcaoDeVista::DetalheDoMovel => movel_do_detalhe(projeto, movel_preferido)
            .map(QueMostrar::Detalhe)
            .ok_or_else(|| "Não há móvel para detalhar.".to_owned()),
        OpcaoDeVista::PlantaDeForro => Ok(QueMostrar::PlantaDeForro(escopo)),
        OpcaoDeVista::PaginacaoDePiso => Ok(QueMostrar::PaginacaoDePiso {
            escopo,
            largura: MODULO_DE_PAGINACAO_PADRAO_MM,
            altura: MODULO_DE_PAGINACAO_PADRAO_MM,
        }),
    }
}

impl Planta {
    /// Escolhe a vista do seletor e a **enquadra**. `Err` (e nada muda) se a opção não vale para o
    /// projeto (sem parede para a elevação, sem móvel para o detalhe...).
    pub fn escolher_vista(
        &mut self,
        mundo: &Mundo<'_>,
        opcao: OpcaoDeVista,
        movel_preferido: Option<Id<Movel>>,
    ) -> Result<(), String> {
        let que = resolver(opcao, mundo.projeto, movel_preferido)?;
        let antes = self.desenho_livre(mundo.projeto);
        self.mostrar(que);
        self.largar_edicao_se_mudou(mundo.projeto, antes);
        self.enquadrar_tudo(mundo);
        Ok(())
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::exemplo::{projeto_de_exemplo, projeto_de_exemplo_com_obra};

    #[test]
    fn a_lista_e_os_indices_batem() {
        for (i, o) in OpcaoDeVista::TODAS.iter().enumerate() {
            assert_eq!(o.indice(), i);
            assert_eq!(OpcaoDeVista::do_indice(i as i32), Some(*o));
        }
        assert_eq!(OpcaoDeVista::do_indice(-1), None);
        assert_eq!(
            OpcaoDeVista::do_indice(OpcaoDeVista::TODAS.len() as i32),
            None
        );
        assert_eq!(OpcaoDeVista::Planta.rotulo(), "Planta");
        assert_eq!(
            OpcaoDeVista::Elevacao(Cardinal::Leste).rotulo(),
            "Elevação Leste"
        );
        assert_eq!(OpcaoDeVista::DetalheDoMovel.rotulo(), "Detalhe de móvel");
    }

    #[test]
    fn de_um_que_mostrar_volta_a_opcao() {
        let p = projeto_de_exemplo_com_obra();
        for o in OpcaoDeVista::TODAS {
            let q = resolver(o, &p, None).unwrap_or_else(|e| panic!("{o:?}: {e}"));
            assert_eq!(OpcaoDeVista::de(&q), o, "{q:?}");
        }
    }

    #[test]
    fn a_elevacao_escolhe_a_parede_do_fundo_de_quem_olha() {
        let p = projeto_de_exemplo_com_obra();
        let escopo = escopo_padrao(&p);
        let parede = |c| {
            let id = parede_da_elevacao(&p, escopo, c).expect("tem parede");
            let q = p.paredes().obter(id).unwrap();
            (q.inicio, q.fim)
        };
        // Olhando para o sul: a parede de baixo (y = 0); para o norte: a de cima (y = 3000).
        let (a, b) = parede(Cardinal::Sul);
        assert!(a.y == 0.0 && b.y == 0.0, "{a:?} {b:?}");
        let (a, b) = parede(Cardinal::Norte);
        assert!(a.y == 3000.0 && b.y == 3000.0);
        // Leste: x = 3600; oeste: x = 0.
        let (a, b) = parede(Cardinal::Leste);
        assert!(a.x == 3600.0 && b.x == 3600.0);
        let (a, b) = parede(Cardinal::Oeste);
        assert!(a.x == 0.0 && b.x == 0.0);
    }

    #[test]
    fn o_corte_padrao_passa_pelo_meio_com_sobra() {
        let p = projeto_de_exemplo_com_obra();
        let (de, ate) = corte_padrao(&p, escopo_padrao(&p)).unwrap();
        // As paredes vão de x = 0 a 3600 e de y = 0 a 3000 (pelo eixo).
        assert_eq!((de.x, ate.x), (-300.0, 3900.0));
        assert_eq!((de.y, ate.y), (1500.0, 1500.0));
    }

    #[test]
    fn projeto_sem_obra_recusa_em_portugues_sem_panico() {
        let p = projeto_de_exemplo();
        assert!(resolver(OpcaoDeVista::Planta, &p, None).is_ok());
        assert!(resolver(OpcaoDeVista::DesenhoLivre, &p, None).is_ok());
        let e = resolver(OpcaoDeVista::Elevacao(Cardinal::Norte), &p, None).unwrap_err();
        assert!(e.contains("Elevação") || e.contains("elevação"), "{e}");
        let e = resolver(OpcaoDeVista::Corte, &p, None).unwrap_err();
        assert!(e.contains("parede"), "{e}");
        // O detalhe do móvel vale (o exemplo tem móveis) e prefere o dado.
        let detalhe = resolver(OpcaoDeVista::DetalheDoMovel, &p, None).unwrap();
        assert!(matches!(detalhe, QueMostrar::Detalhe(_)));
        let vazio = Projeto::novo("vazio");
        let e = resolver(OpcaoDeVista::DetalheDoMovel, &vazio, None).unwrap_err();
        assert!(e.contains("móvel"), "{e}");
    }

    #[test]
    fn o_detalhe_prefere_o_movel_pedido_e_ignora_um_que_nao_existe() {
        let p = projeto_de_exemplo();
        let ids: Vec<_> = p.moveis().iter().map(|(i, _)| i).collect();
        assert_eq!(movel_do_detalhe(&p, Some(ids[1])), Some(ids[1]));
        let fantasma = Id::<Movel>::novo();
        let padrao = movel_do_detalhe(&p, Some(fantasma)).unwrap();
        assert!(ids.contains(&padrao));
        // O padrão é o primeiro por nome: "Aéreo" vem antes de "Balcão".
        assert_eq!(p.moveis().obter(padrao).unwrap().nome, "Aéreo");
    }
}
