//! Catálogo e projeto de teste, com identificadores fixos.
#![allow(dead_code)]

pub mod receitas;
pub mod rica;

use std::collections::BTreeMap;

use chapas::pontos_de_partida::{FerragensPartida, MateriaisPartida};
use chapas::{CatalogoMapa, Entrada, Geracao, IdsSequenciais, gerar};
use modelo::*;

pub fn id<T>(n: u128) -> Id<T> {
    Id::de_uuid(Uuid::from_u128(n))
}

pub fn mm(v: f64) -> Medida {
    Medida::de_mm(v).expect("medida de teste")
}

pub const MDF15: u128 = 10;
pub const MDF6: u128 = 11;
pub const MDF18: u128 = 12;
pub const FITA: u128 = 13;
pub const MDF25: u128 = 14;
pub const MINIFIX: u128 = 20;
pub const CAVILHA: u128 = 21;
pub const PARAFUSO: u128 = 22;
pub const DOBRADICA: u128 = 23;
pub const CORREDICA: u128 = 24;
pub const SUPORTE: u128 = 25;
pub const PUXADOR: u128 = 26;
pub const DOBRADICA_EMBUTIDA: u128 = 27;
pub const DOBRADICA_MEIA: u128 = 28;
pub const PISTAO: u128 = 29;
pub const TRILHO: u128 = 31;
pub const ROLDANAS: u128 = 32;
pub const AMBIENTE: u128 = 30;
pub const MOVEL: u128 = 40;
/// Primeiro UUID da fonte determinística de teste.
pub const INICIO_IDS: u128 = 0x1000;

pub fn chapa_mat(nome: &str, codigo: &str, espessura: f64) -> Material {
    chapa_mat_veio(nome, codigo, espessura, false)
}

pub fn chapa_mat_veio(nome: &str, codigo: &str, espessura: f64, tem_veio: bool) -> Material {
    Material {
        nome: nome.into(),
        codigo: codigo.into(),
        revisao: 1,
        codigos_externos: Default::default(),
        tipo: TipoMaterial::Chapa {
            espessura: mm(espessura),
            comprimento: mm(2750.0),
            largura: mm(1850.0),
            tem_veio,
            refilo: mm(10.0),
        },
        cor: None,
        textura: None,
        aparencia: None,
    }
}

pub fn item(nome: &str, regra: RegraFuracao) -> ItemFerragem {
    ItemFerragem {
        forma: Default::default(),
        nome: nome.into(),
        codigo: nome.to_uppercase(),
        revisao: 1,
        tipo: nome.into(),
        unidade: "un".into(),
        pecas_por_unidade: 1,
        codigos_externos: Default::default(),
        regra,
        conferido_em: None,
    }
}

pub fn materiais() -> Vec<(Id<Material>, Material)> {
    vec![
        (id(MDF15), chapa_mat("MDF branco 15", "MDF15", 15.0)),
        (id(MDF6), chapa_mat("MDF branco 6", "MDF6", 6.0)),
        (
            id(MDF18),
            chapa_mat_veio("MDF carvalho 18", "MDF18", 18.0, true),
        ),
        (id(MDF25), chapa_mat("MDF branco 25", "MDF25", 25.0)),
        (
            id(FITA),
            Material {
                nome: "Fita branca 22 × 1".into(),
                codigo: "FT22".into(),
                revisao: 1,
                codigos_externos: Default::default(),
                tipo: TipoMaterial::Fita {
                    largura: mm(22.0),
                    espessura: mm(1.0),
                    combina_com: None,
                },
                cor: None,
                textura: None,
                aparencia: None,
            },
        ),
    ]
}

pub fn itens() -> Vec<(Id<ItemFerragem>, ItemFerragem)> {
    let com_sobreposicao = |s: Sobreposicao| match RegraFuracao::dobradica_caneco() {
        RegraFuracao::DobradicaCaneco(mut r) => {
            r.sobreposicao = s;
            RegraFuracao::DobradicaCaneco(r)
        }
        outra => outra,
    };
    let embutida = com_sobreposicao(Sobreposicao::Embutida);
    let meia = com_sobreposicao(Sobreposicao::Meia);
    vec![
        (id(MINIFIX), item("minifix", RegraFuracao::minifix())),
        (id(CAVILHA), item("cavilha", RegraFuracao::cavilha())),
        (
            id(PARAFUSO),
            item("parafuso", RegraFuracao::parafuso_montagem()),
        ),
        (
            id(DOBRADICA),
            item("dobradica", RegraFuracao::dobradica_caneco()),
        ),
        (id(DOBRADICA_EMBUTIDA), item("dobradica embutida", embutida)),
        (id(DOBRADICA_MEIA), item("dobradica meia", meia)),
        (
            id(CORREDICA),
            item("corredica", RegraFuracao::corredica_telescopica()),
        ),
        (
            id(SUPORTE),
            item("suporte", RegraFuracao::suporte_prateleira()),
        ),
        (id(PUXADOR), item("puxador", RegraFuracao::puxador())),
        (id(PISTAO), item("pistao", RegraFuracao::pistao())),
        (
            id(TRILHO),
            ItemFerragem {
                forma: Default::default(),
                pecas_por_unidade: 2,
                ..item("trilho", RegraFuracao::trilho())
            },
        ),
        (id(ROLDANAS), item("roldanas", RegraFuracao::sem_usinagem())),
    ]
}

pub fn catalogo() -> CatalogoMapa {
    CatalogoMapa {
        materiais: materiais().into_iter().collect(),
        itens: itens().into_iter().collect(),
    }
}

pub fn materiais_partida() -> MateriaisPartida {
    MateriaisPartida {
        caixa: id(MDF15),
        fundo: id(MDF6),
        frente: id(MDF18),
        fita_caixa: Some(id(FITA)),
        fita_frente: Some(id(FITA)),
    }
}

pub fn ferragens_partida() -> FerragensPartida {
    FerragensPartida {
        minifix: Some(id(MINIFIX)),
        cavilha: Some(id(CAVILHA)),
        parafuso: Some(id(PARAFUSO)),
        suporte_prateleira: Some(id(SUPORTE)),
        dobradica: Some(id(DOBRADICA)),
        puxador: Some(id(PUXADOR)),
        pistao: Some(id(PISTAO)),
        trilho: Some(id(TRILHO)),
        roldanas: Some(id(ROLDANAS)),
        ligacao: None,
        ferragem_de_canto: None,
    }
}

/// O exemplo da especificação: balcão 1200 com gaveteiro de 400 à esquerda (3 gavetas,
/// frentes 140, 140 e sobra), 1 prateleira regulável e par de portas à direita.
pub fn exemplo_especificacao() -> Receita {
    let mut r = chapas::pontos_de_partida::balcao(&materiais_partida(), &ferragens_partida());
    r.trechos[0].caixa.largura = mm(1200.0);
    r.trechos[0].interior = Vao {
        no: 0,
        conteudo: Conteudo::Dividido {
            sentido: Sentido::Vertical,
            partes: vec![
                Parte::nova(
                    Tamanho::Fixo(mm(400.0)),
                    Vao {
                        no: 1,
                        conteudo: Conteudo::Livre(vec![Item::Gaveteiro {
                            no: 3,
                            frentes: vec![
                                Tamanho::Fixo(mm(140.0)),
                                Tamanho::Fixo(mm(140.0)),
                                Tamanho::Proporcao(1),
                            ],
                            corredica: id(CORREDICA),
                            puxador: None,
                            construcao: Default::default(),
                        }]),
                    },
                ),
                Parte::nova(
                    Tamanho::Proporcao(1),
                    Vao {
                        no: 2,
                        conteudo: Conteudo::Livre(vec![Item::PrateleirasRegulaveis {
                            no: 4,
                            quantidade: 1,
                            recuo: mm(20.0),
                        }]),
                    },
                ),
            ],
        },
    };
    r.trechos[0].frentes = vec![Frente {
        ligacao: None,
        no: 5,
        cobre: vec![2],
        tipo: TipoFrente::ParDePortas,
        sobreposicao: Sobreposicao::Total,
        dobradica: Some(id(DOBRADICA)),
        puxador: Some(id(PUXADOR)),
        pistao: None,
        correr: None,
    }];
    r.proximo_no = 6;
    r
}

/// Gera com catálogo de teste, sem chaves existentes, ids sequenciais.
pub fn gerar_simples(receita: &Receita, ajustes: &[Ajuste]) -> Geracao {
    let cat = catalogo();
    let vazio_c = BTreeMap::new();
    let vazio_f = BTreeMap::new();
    gerar(
        &Entrada {
            movel: id(MOVEL),
            receita,
            ajustes,
            catalogo: &cat,
            chapas_existentes: &vazio_c,
            ferragens_existentes: &vazio_f,
        },
        &mut IdsSequenciais::novo(INICIO_IDS),
    )
    .expect("geração")
}

/// Projeto com o catálogo de teste, um ambiente e um móvel com a receita dada (sem chapas).
pub fn projeto_com(receita: Option<Receita>) -> Projeto {
    projeto_com_itens(receita, Vec::new())
}

/// Como [`projeto_com`], com mais itens de ferragem no catálogo (ids que o `comum` não usa).
pub fn projeto_com_itens(
    receita: Option<Receita>,
    extras: Vec<(Id<ItemFerragem>, ItemFerragem)>,
) -> Projeto {
    let mut p = Projeto::novo("teste");
    p.transacao("montar", |tx| {
        for (i, m) in materiais() {
            tx.inserir_com_id(i, m)?;
        }
        for (i, it) in itens().into_iter().chain(extras) {
            tx.inserir_com_id(i, it)?;
        }
        tx.inserir_com_id(
            id(AMBIENTE),
            Ambiente {
                codigo: 0,
                nome: "Cozinha".into(),
                pe_direito: 2600.0,
                ordem: 1,
                nivel: None,
                etiquetas: vec![],
            },
        )?;
        tx.inserir_com_id(
            id(MOVEL),
            Movel {
                proximo_numero_peca: 1,
                ambiente: id(AMBIENTE),
                nome: "Móvel".into(),
                posicao: Transformacao::identidade(),
                receita,
                ajustes: vec![],
                encostado_em: None,
                etiquetas: vec![],
                numero: 0,
                bancada: None,
            },
        )?;
        Ok(())
    })
    .expect("montar projeto");
    p
}

/// Uma chapa pelo papel e índice (nó qualquer).
pub fn chapa(g: &Geracao, papel: Papel, indice: u16) -> &Chapa {
    &g.chapas
        .iter()
        .find(|c| c.chapa.papel == papel && c.chapa.chave().is_some_and(|k| k.indice == indice))
        .unwrap_or_else(|| panic!("sem chapa {papel:?} {indice}"))
        .chapa
}

/// Lista de corte legível: papel, chave, C × L × E.
pub fn lista_de_corte(g: &Geracao) -> String {
    let mut s = String::new();
    for c in &g.chapas {
        let ch = &c.chapa;
        s.push_str(&format!(
            "{:<45} {} × {} × {}\n",
            ch.chave().map(|k| k.to_string()).unwrap_or_default(),
            ch.comprimento,
            ch.largura,
            ch.espessura
        ));
    }
    s
}
