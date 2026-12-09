//! Pontos de partida do catálogo: receitas originais para o mesmo motor de caixa.
//!
//! | Ponto de partida | Tampo | Base | L × A × P (mm) | Interior e frentes (confirmado pelo dono do produto em 2026-12-07) |
//! | --- | --- | --- | --- | --- |
//! | Balcão | travessas (largura do padrão) | pés com rodapé de encaixe (do padrão) | 800 × 720 × 560 | 1 prateleira regulável, par de portas |
//! | Aéreo | inteiro | suspenso | 800 × 700 × 350 | 1 prateleira regulável, par de portas |
//! | Torre | inteiro | pés (do padrão) | 600 × 2100 × 560 | 4 prateleiras reguláveis, 1 porta com dobradiças à esquerda |
//! | Balcão gaveteiro | travessas | pés com rodapé | 600 × 720 × 560 | gaveteiro de 3 gavetas (1 : 1 : 2, gavetão embaixo), sem outra frente |
//! | Balcão misto | travessas | pés com rodapé | 1000 × 720 × 560 | vão dividido em duas partes iguais: à esquerda 1 prateleira regulável e 1 porta; à direita gaveteiro de 3 gavetas |
//! | Aéreo basculante | inteiro | suspenso | 800 × 350 × 350 | sem prateleira, 1 frente basculante (dobradiças de caneco em cima e um pistão em cada lateral) |
//! | Nicho aberto | inteiro | suspenso | 600 × 350 × 350 | sem prateleira e sem frente |
//! | Balcão de pia | travessas | pés com rodapé | 800 × 720 × 560 | sem prateleira, par de portas; **sem fundo** (decisão F4) |
//! | Roupeiro de correr | inteiro (o trilho de cima precisa dele) | pés (do padrão) | 1800 × 2400 × 560 (proposta) | vão dividido em duas partes iguais, 2 prateleiras reguláveis em cada, duas folhas de correr com trilho e roldanas do catálogo (montagem por dentro); o interior recua para o trilho |
//!
//! Todas com o padrão construtivo de fábrica ([`PadraoConstrutivo::default`]; a única diferença
//! é o balcão de pia, com [`Fundo::SemFundo`]), os itens de
//! ferragem dados, sobreposição total e laterais sem fita de lateral à vista. Os números de nó
//! da receita-base são 0 = vão da caixa, 1 = prateleiras e 2 = frente. O gaveteiro usa o nó 1
//! para o gaveteiro e não tem frente; o balcão misto acrescenta 3 e 4 (as duas partes do vão) e
//! 5 (o gaveteiro) e termina com `proximo_no` 6. As receitas com gavetas pedem o item de
//! corrediça, que o chamador escolhe.
//!
//! **Altura de instalação** (decisão do dono do produto, não faz parte da receita: quem insere
//! o móvel põe a base na posição): o aéreo e o nicho ficam com a base a 1500 mm do piso; o
//! aéreo basculante fica com o **topo a 2200 mm**, como o topo do aéreo comum (1500 + 700), ou
//! seja, base a 2200 − altura (1850 mm com os 350 de fábrica).

use modelo::{
    Base, Caixa, Conteudo, FOLHAS_MAXIMAS, FOLHAS_MINIMAS, FolhasDeCorrer, Frente, Fundo, Id, Item,
    ItemFerragem, ItensPadrao, LadoPorta, Material, Medida, PadraoConstrutivo, Parte, Receita,
    Sentido, Sobreposicao, Tamanho, Tampo, TipoFrente, Vao,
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
    /// Pistão (articulador) da frente basculante.
    pub pistao: Option<Id<ItemFerragem>>,
    /// Trilho da porta de correr (item com regra de trilho).
    pub trilho: Option<Id<ItemFerragem>>,
    /// Roldanas da porta de correr (um kit por folha; item sem usinagem).
    pub roldanas: Option<Id<ItemFerragem>>,
    /// Dobradiça de ligação entre as folhas da porta de canto em L.
    pub ligacao: Option<Id<ItemFerragem>>,
    /// Ferragem de canto (carrossel ou canto mágico) no vão de canto.
    pub ferragem_de_canto: Option<Id<ItemFerragem>>,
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
            tubo_cabideiro: None,
            suporte_cabideiro: None,
        },
        ..PadraoConstrutivo::default()
    };
    let recuo: Medida = padrao.recuo_prateleira;
    Receita::um_trecho(
        VERSAO_MOTOR,
        Caixa {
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
        Vao {
            no: 0,
            conteudo: Conteudo::Livre(vec![Item::PrateleirasRegulaveis {
                no: 1,
                quantidade: d.prateleiras,
                recuo,
            }]),
        },
        vec![Frente {
            no: 2,
            cobre: vec![0],
            tipo: d.frente,
            sobreposicao: Sobreposicao::Total,
            dobradica: f.dobradica,
            puxador: f.puxador,
            pistao: None,
            ligacao: None,
            correr: None,
        }],
        padrao,
        3,
    )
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

/// Balcão com três gavetas de alturas proporcionais, com gavetão inferior.
pub fn gaveteiro(
    m: &MateriaisPartida,
    f: &FerragensPartida,
    corredica: Id<ItemFerragem>,
) -> Receita {
    let mut r = balcao(m, f);
    r.trechos[0].caixa.largura = mm(600);
    r.trechos[0].interior.conteudo = Conteudo::Livre(vec![gavetas(1, corredica, f.puxador)]);
    r.trechos[0].frentes.clear();
    r
}

fn gavetas(no: u32, corredica: Id<ItemFerragem>, puxador: Option<Id<ItemFerragem>>) -> Item {
    Item::Gaveteiro {
        no,
        frentes: vec![
            Tamanho::Proporcao(1),
            Tamanho::Proporcao(1),
            Tamanho::Proporcao(2),
        ],
        corredica,
        puxador,
        construcao: Default::default(),
    }
}

/// Balcão com porta e prateleira à esquerda e gavetas à direita.
pub fn balcao_misto(
    m: &MateriaisPartida,
    f: &FerragensPartida,
    corredica: Id<ItemFerragem>,
) -> Receita {
    let mut r = balcao(m, f);
    r.trechos[0].caixa.largura = mm(1000);
    let prateleiras = std::mem::replace(
        &mut r.trechos[0].interior.conteudo,
        Conteudo::Livre(Vec::new()),
    );
    r.trechos[0].interior.conteudo = Conteudo::Dividido {
        sentido: Sentido::Vertical,
        partes: vec![
            Parte::nova(
                Tamanho::Proporcao(1),
                Vao {
                    no: 3,
                    conteudo: prateleiras,
                },
            ),
            Parte::nova(
                Tamanho::Proporcao(1),
                Vao {
                    no: 4,
                    conteudo: Conteudo::Livre(vec![gavetas(5, corredica, f.puxador)]),
                },
            ),
        ],
    };
    r.trechos[0].frentes[0].cobre = vec![3];
    r.trechos[0].frentes[0].tipo = TipoFrente::Porta {
        lado: LadoPorta::Esquerda,
    };
    r.proximo_no = 6;
    r
}

/// Aéreo com frente basculante: dobradiças de caneco em cima e um pistão (articulador) em cada
/// lateral; a ferragem segue o catálogo selecionado (sem item de pistão, o motor não o coloca).
pub fn aereo_basculante(m: &MateriaisPartida, f: &FerragensPartida) -> Receita {
    let mut r = aereo(m, f);
    r.trechos[0].caixa.altura = mm(350);
    r.trechos[0].interior.conteudo = Conteudo::Livre(Vec::new());
    r.trechos[0].frentes[0].tipo = TipoFrente::Basculante;
    r.trechos[0].frentes[0].pistao = f.pistao;
    r
}

/// Nicho aberto com caixa completa, suspenso na parede como o aéreo (base a 1500 mm), sem
/// frente e sem prateleira.
pub fn nicho(m: &MateriaisPartida, f: &FerragensPartida) -> Receita {
    let mut r = aereo(m, f);
    r.trechos[0].caixa.largura = mm(600);
    r.trechos[0].caixa.altura = mm(350);
    r.trechos[0].interior.conteudo = Conteudo::Livre(Vec::new());
    r.trechos[0].frentes.clear();
    r
}

/// Balcão para pia com interior livre (sem prateleira) e **sem fundo** (decisão F4 do dono do
/// produto: a caixa fica aberta atrás para a tubulação). Fora o fundo, usa o padrão construtivo
/// de fábrica: a travessa traseira e a base do balcão comum. O padrão da empresa não entra aqui.
pub fn balcao_de_pia(m: &MateriaisPartida, f: &FerragensPartida) -> Receita {
    let mut r = balcao(m, f);
    r.padrao.fundo = Fundo::SemFundo;
    r.trechos[0].interior.conteudo = Conteudo::Livre(Vec::new());
    r
}

/// Roupeiro de correr 1800 × 2400 × 560 (proposta do programador), tampo inteiro, pés: vão
/// dividido ao meio com duas prateleiras reguláveis em cada parte e **uma frente de correr de
/// duas folhas** (as do padrão: `padrao.correr.folhas_padrao`, proporcionais) sobre o vão
/// inteiro, com o trilho e as roldanas de `f` (`None` = pendência de porta de correr sem
/// trilho). O trilho superior vai no tampo e o inferior na base, por isso o tampo é inteiro. A
/// montagem (por dentro ou por fora) é a do padrão construtivo (`padrao.correr.montagem_padrao`,
/// por dentro de fábrica).
pub fn roupeiro_de_correr(m: &MateriaisPartida, f: &FerragensPartida) -> Receita {
    let mut r = receita(
        m,
        f,
        Partida {
            l: 1800,
            a: 2400,
            p: 560,
            tampo: |_| Tampo::Inteiro,
            base: |p| p.base,
            prateleiras: 2,
            frente: TipoFrente::Correr,
        },
    );
    let recuo = r.padrao.recuo_prateleira;
    let prateleiras = |no: u32| {
        Conteudo::Livre(vec![Item::PrateleirasRegulaveis {
            no,
            quantidade: 2,
            recuo,
        }])
    };
    r.trechos[0].interior.conteudo = Conteudo::Dividido {
        sentido: Sentido::Vertical,
        partes: vec![
            Parte::nova(
                Tamanho::Proporcao(1),
                Vao {
                    no: 3,
                    conteudo: prateleiras(1),
                },
            ),
            Parte::nova(
                Tamanho::Proporcao(1),
                Vao {
                    no: 4,
                    conteudo: prateleiras(5),
                },
            ),
        ],
    };
    let folhas = usize::from(r.padrao.correr.folhas_padrao).clamp(FOLHAS_MINIMAS, FOLHAS_MAXIMAS);
    let frente = &mut r.trechos[0].frentes[0];
    frente.dobradica = None;
    frente.correr = Some(FolhasDeCorrer {
        montagem: r.padrao.correr.montagem_padrao,
        larguras: vec![Tamanho::Proporcao(1); folhas],
        trilho: f.trilho,
        roldanas: f.roldanas,
    });
    r.proximo_no = 6;
    r
}
