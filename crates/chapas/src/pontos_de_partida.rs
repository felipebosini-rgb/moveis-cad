//! Os três pontos de partida do MVP: a mesma receita com valores diferentes.
//!
//! | Ponto de partida | Tampo | Base | L × A × P (mm) | Interior e frentes (proposta do programador) |
//! | --- | --- | --- | --- | --- |
//! | Balcão | travessas (largura do padrão) | pés com rodapé de encaixe (do padrão) | 800 × 720 × 560 | 1 prateleira regulável, par de portas |
//! | Aéreo | inteiro | suspenso | 800 × 700 × 350 | 1 prateleira regulável, par de portas |
//! | Torre | inteiro | pés (do padrão) | 600 × 2100 × 560 | 4 prateleiras reguláveis, 1 porta com dobradiças à esquerda |
//!
//! Todas com o padrão construtivo de fábrica ([`PadraoConstrutivo::default`]), os itens de
//! ferragem dados, sobreposição total e laterais sem fita de lateral à vista. Nós: 0 = vão da
//! caixa, 1 = prateleiras, 2 = frente.

use modelo::{
    Base, Caixa, Conteudo, Frente, Id, Item, ItemFerragem, ItensPadrao, LadoPorta, Material,
    Medida, PadraoConstrutivo, Receita, Sobreposicao, Tampo, TipoFrente, Vao,
};

use crate::VERSAO_MOTOR;
use crate::medidas::mm;

/// Materiais da receita.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MateriaisPartida {
    pub caixa: Id<Material>,
    pub fundo: Id<Material>,
    pub frente: Id<Material>,
    pub fita_caixa: Option<Id<Material>>,
    pub fita_frente: Option<Id<Material>>,
}

/// Itens de ferragem da receita (`None` = o motor não coloca essa ferragem).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FerragensPartida {
    pub minifix: Option<Id<ItemFerragem>>,
    pub cavilha: Option<Id<ItemFerragem>>,
    pub parafuso: Option<Id<ItemFerragem>>,
    pub suporte_prateleira: Option<Id<ItemFerragem>>,
    pub dobradica: Option<Id<ItemFerragem>>,
    pub puxador: Option<Id<ItemFerragem>>,
}

struct Partida {
    l: i32,
    a: i32,
    p: i32,
    tampo: fn(&PadraoConstrutivo) -> Tampo,
    base: fn(&PadraoConstrutivo) -> Base,
    prateleiras: u8,
    frente: TipoFrente,
}

fn receita(m: &MateriaisPartida, f: &FerragensPartida, d: Partida) -> Receita {
    let padrao = PadraoConstrutivo {
        itens: ItensPadrao {
            minifix: f.minifix,
            cavilha: f.cavilha,
            parafuso: f.parafuso,
            suporte_prateleira: f.suporte_prateleira,
        },
        ..PadraoConstrutivo::default()
    };
    let recuo: Medida = padrao.recuo_prateleira;
    Receita {
        motor: VERSAO_MOTOR,
        caixa: Caixa {
            largura: mm(d.l),
            altura: mm(d.a),
            profundidade: mm(d.p),
            material_caixa: m.caixa,
            material_fundo: m.fundo,
            material_frente: m.frente,
            material_fita_caixa: m.fita_caixa,
            material_fita_frente: m.fita_frente,
            tampo: (d.tampo)(&padrao),
            base: (d.base)(&padrao),
            lateral_a_vista: [false, false],
        },
        interior: Vao {
            no: 0,
            conteudo: Conteudo::Livre(vec![Item::PrateleirasRegulaveis {
                no: 1,
                quantidade: d.prateleiras,
                recuo,
            }]),
        },
        frentes: vec![Frente {
            no: 2,
            cobre: vec![0],
            tipo: d.frente,
            sobreposicao: Sobreposicao::Total,
            dobradica: f.dobradica,
            puxador: f.puxador,
        }],
        padrao,
        proximo_no: 3,
    }
}

/// Balcão 800 × 720 × 560, travessas, pés com rodapé de encaixe.
pub fn balcao(m: &MateriaisPartida, f: &FerragensPartida) -> Receita {
    receita(
        m,
        f,
        Partida {
            l: 800,
            a: 720,
            p: 560,
            tampo: |p| Tampo::Travessas {
                largura: p.largura_travessa,
            },
            base: |p| p.base,
            prateleiras: 1,
            frente: TipoFrente::ParDePortas,
        },
    )
}

/// Aéreo 800 × 700 × 350, tampo inteiro, suspenso.
pub fn aereo(m: &MateriaisPartida, f: &FerragensPartida) -> Receita {
    receita(
        m,
        f,
        Partida {
            l: 800,
            a: 700,
            p: 350,
            tampo: |_| Tampo::Inteiro,
            base: |_| Base::Suspenso,
            prateleiras: 1,
            frente: TipoFrente::ParDePortas,
        },
    )
}

/// Torre 600 × 2100 × 560, tampo inteiro, pés.
pub fn torre(m: &MateriaisPartida, f: &FerragensPartida) -> Receita {
    receita(
        m,
        f,
        Partida {
            l: 600,
            a: 2100,
            p: 560,
            tampo: |_| Tampo::Inteiro,
            base: |p| p.base,
            prateleiras: 4,
            frente: TipoFrente::Porta {
                lado: LadoPorta::Esquerda,
            },
        },
    )
}
