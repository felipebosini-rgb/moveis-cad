//! O cabideiro no vão (motor 10): o tubo entre as peças do vão, os suportes nas laterais com os
//! furos na altura do eixo do tubo, as pendências e os avisos CH028 a CH030.
//!
//! As medidas são as da proposta (regra de tubo e de suporte, ver `modelo::RegraTuboCabideiro`):
//! 30 × 15 de seção, desconto de 4 mm no comprimento, 60 mm do topo, avisos a partir de 1000 mm de
//! vão livre, 500 mm de profundidade e 900 mm de altura; suporte com 2 furos de Ø3 mm a 10 mm de
//! profundidade, 32 mm um do outro. **A conferir com a ficha técnica do fabricante.**

mod comum;

use std::collections::BTreeMap;

use chapas::motor::{Entrada, FerragemGerada, Geracao, gerar};
use chapas::pontos_de_partida::torre;
use chapas::verificacao::{Achado, Codigo};
use chapas::{CatalogoMapa, CodigoPendencia, IdsSequenciais, recalcular_movel, verificar};
use comum::*;
use modelo::*;

/// Tubo e suporte do cabideiro no catálogo de teste (ids que o `comum` não usa).
const TUBO: u128 = 33;
const SUPORTE_CABIDEIRO: u128 = 34;

fn catalogo_com_cabideiro() -> CatalogoMapa {
    let mut cat = catalogo();
    cat.itens.insert(
        id(TUBO),
        item("tubo cabideiro", RegraFuracao::tubo_cabideiro()),
    );
    cat.itens.insert(
        id(SUPORTE_CABIDEIRO),
        item("suporte cabideiro", RegraFuracao::suporte_cabideiro()),
    );
    cat
}

/// A torre de teste: 800 × 2000 × 560, caixa de 18 mm, com o vão raiz (nó 0) ocupado só pelo
/// `interior` dado. Sem frentes.
fn torre_com(interior: Conteudo, largura: f64, altura: f64, profundidade: f64) -> Receita {
    let mut r = torre(&materiais_partida(), &ferragens_partida());
    r.trechos[0].caixa.largura = mm(largura);
    r.trechos[0].caixa.altura = mm(altura);
    r.trechos[0].caixa.profundidade = mm(profundidade);
    r.trechos[0].caixa.material_caixa = id(MDF18);
    r.trechos[0].caixa.material_frente = id(MDF18);
    r.trechos[0].interior = Vao {
        no: 0,
        conteudo: interior,
    };
    r.trechos[0].frentes = Vec::new();
    r.proximo_no = 2;
    r
}

fn cabideiro(suporte: Option<u128>, distancia_topo: Option<Medida>) -> Item {
    Item::Cabideiro {
        no: 1,
        tubo: id(TUBO),
        suporte: suporte.map(id),
        distancia_topo,
    }
}

fn gerar_com(receita: &Receita) -> Geracao {
    let cat = catalogo_com_cabideiro();
    let vazio_c = BTreeMap::new();
    let vazio_f = BTreeMap::new();
    gerar(
        &Entrada {
            movel: id(MOVEL),
            receita,
            ajustes: &[],
            catalogo: &cat,
            chapas_existentes: &vazio_c,
            ferragens_existentes: &vazio_f,
        },
        &mut IdsSequenciais::novo(INICIO_IDS),
    )
    .expect("geração")
}

/// Os avisos `codigo` do projeto com a receita, com o tubo e o suporte no catálogo.
fn avisos(receita: &Receita, codigo: Codigo) -> Vec<Achado> {
    let mut p = projeto_com_itens(
        Some(receita.clone()),
        vec![
            (
                id(TUBO),
                item("tubo cabideiro", RegraFuracao::tubo_cabideiro()),
            ),
            (
                id(SUPORTE_CABIDEIRO),
                item("suporte cabideiro", RegraFuracao::suporte_cabideiro()),
            ),
        ],
    );
    recalcular_movel(&mut p, id(MOVEL), &mut IdsSequenciais::novo(INICIO_IDS)).expect("recalcular");
    verificar(&p)
        .into_iter()
        .filter(|a| a.codigo == codigo)
        .collect()
}

fn pendencias(g: &Geracao, codigo: CodigoPendencia) -> Vec<&chapas::Pendencia> {
    g.pendencias.iter().filter(|p| p.codigo == codigo).collect()
}

fn ferragens_do_tipo(g: &Geracao, tipo: TipoFerragem) -> Vec<&FerragemGerada> {
    g.ferragens
        .iter()
        .filter(|f| match &f.ferragem.origem {
            Origem::Gerada { chave } => chave.tipo == tipo,
            _ => false,
        })
        .collect()
}

/// Os furos que a ferragem `id` fez na peça dela (de todas as usinagens da chapa).
fn furos_da_ferragem(g: &Geracao, id: Id<FerragemAplicada>) -> Vec<Usinagem> {
    g.chapas
        .iter()
        .flat_map(|c| c.chapa.usinagens.iter())
        .filter(
            |u| matches!(u, Usinagem::Furo { origem: OrigemUsinagem::Ferragem(f), .. } if *f == id),
        )
        .cloned()
        .collect()
}

/// Vão de 800 × 2000 × 560 (caixa de 18 mm, rodapé de 100 mm): o vão livre vai de 118 a 2082 mm
/// em Z (o tampo ocupa 2082 a 2100), então o eixo fica a 2082 − 60 = 2022 mm.
const EIXO_Z: f64 = 2022.0;

fn furos_do_suporte(g: &Geracao, s: &FerragemGerada) -> Vec<(Medida, Medida, Medida, Medida)> {
    let mut v: Vec<_> = furos_da_ferragem(g, s.id)
        .into_iter()
        .filter_map(|u| match u {
            Usinagem::Furo {
                x,
                y,
                diametro,
                profundidade,
                ..
            } => Some((x, y, diametro, profundidade)),
            _ => None,
        })
        .collect();
    v.sort_by_key(|f| f.0.um());
    v
}

#[test]
fn cabideiro_no_vao_gera_tubo_e_dois_suportes_sem_chapa_nova() {
    let r = torre_com(
        Conteudo::Livre(vec![cabideiro(Some(SUPORTE_CABIDEIRO), None)]),
        800.0,
        2000.0,
        560.0,
    );
    let g = gerar_com(&r);
    assert!(g.pendencias.is_empty(), "{:?}", g.pendencias);

    // O tubo: 800 − 36 de vão, menos o desconto de 4 mm; sem furo nenhum.
    let tubos = ferragens_do_tipo(&g, TipoFerragem::TuboCabideiro);
    assert_eq!(tubos.len(), 1);
    assert_eq!(tubos[0].ferragem.comprimento_nominal, Some(mm(760.0)));
    assert_eq!(tubos[0].ferragem.chapas.len(), 2);
    assert!(furos_da_ferragem(&g, tubos[0].id).is_empty());

    // Os dois suportes, nas laterais, na altura do eixo, com 2 furos de Ø3 a 10 mm.
    let suportes = ferragens_do_tipo(&g, TipoFerragem::SuporteCabideiro);
    assert_eq!(suportes.len(), 2);
    for s in &suportes {
        assert_eq!(s.ferragem.posicao, mm(EIXO_Z));
        let furos = furos_do_suporte(&g, s);
        assert_eq!(furos.len(), 2, "{furos:?}");
        for (_, _, diametro, profundidade) in &furos {
            assert_eq!(*diametro, mm(3.0));
            assert_eq!(*profundidade, mm(10.0));
        }
        // Dois furos a 32 mm um do outro, centrados no eixo.
        assert_eq!(furos[1].0.um() - furos[0].0.um(), mm(32.0).um());
    }
    // Esquerda: a lateral espelhada (2100 − Z); direita: Z − 100. Os dois pares caem em Z 2006 e 2038.
    let esq = furos_do_suporte(&g, suportes[0]);
    let dir = furos_do_suporte(&g, suportes[1]);
    assert_eq!(esq[0].0, mm(62.0));
    assert_eq!(esq[1].0, mm(94.0));
    assert_eq!(dir[0].0, mm(1906.0));
    assert_eq!(dir[1].0, mm(1938.0));
    assert_eq!(esq[0].1, dir[0].1, "mesma altura Y nos dois lados");

    // Nenhuma chapa nova: só as peças da caixa.
    assert_eq!(
        g.chapas.len(),
        6,
        "{:?}",
        g.chapas.iter().map(|c| &c.chapa.papel).collect::<Vec<_>>()
    );
}

#[test]
fn distancia_do_topo_do_item_muda_o_eixo() {
    let r = torre_com(
        Conteudo::Livre(vec![cabideiro(Some(SUPORTE_CABIDEIRO), Some(mm(100.0)))]),
        800.0,
        2000.0,
        560.0,
    );
    let g = gerar_com(&r);
    assert!(g.pendencias.is_empty(), "{:?}", g.pendencias);
    for s in ferragens_do_tipo(&g, TipoFerragem::SuporteCabideiro) {
        assert_eq!(s.ferragem.posicao, mm(2082.0 - 100.0));
    }
}

#[test]
fn sem_suporte_gera_so_o_tubo() {
    let r = torre_com(
        Conteudo::Livre(vec![cabideiro(None, None)]),
        800.0,
        2000.0,
        560.0,
    );
    let g = gerar_com(&r);
    assert!(g.pendencias.is_empty(), "{:?}", g.pendencias);
    assert_eq!(ferragens_do_tipo(&g, TipoFerragem::TuboCabideiro).len(), 1);
    assert!(ferragens_do_tipo(&g, TipoFerragem::SuporteCabideiro).is_empty());
}

#[test]
fn distancia_fora_do_vao_nao_gera_e_pede_medida_possivel() {
    let r = torre_com(
        Conteudo::Livre(vec![cabideiro(Some(SUPORTE_CABIDEIRO), Some(mm(2000.0)))]),
        800.0,
        2000.0,
        560.0,
    );
    let g = gerar_com(&r);
    assert_eq!(
        pendencias(&g, CodigoPendencia::MedidaImpossivel).len(),
        1,
        "{:?}",
        g.pendencias
    );
    assert!(ferragens_do_tipo(&g, TipoFerragem::TuboCabideiro).is_empty());
    assert!(ferragens_do_tipo(&g, TipoFerragem::SuporteCabideiro).is_empty());
}

#[test]
fn tubo_com_regra_de_outro_item_e_recusado_sem_saida() {
    // Um suporte no lugar do tubo: a regra não serve; nada sai.
    let mut r = torre_com(
        Conteudo::Livre(vec![Item::Cabideiro {
            no: 1,
            tubo: id(SUPORTE_CABIDEIRO),
            suporte: Some(id(SUPORTE_CABIDEIRO)),
            distancia_topo: None,
        }]),
        800.0,
        2000.0,
        560.0,
    );
    r.proximo_no = 2;
    let g = gerar_com(&r);
    assert!(
        !pendencias(&g, CodigoPendencia::RegraErrada).is_empty(),
        "{:?}",
        g.pendencias
    );
    assert!(ferragens_do_tipo(&g, TipoFerragem::SuporteCabideiro).is_empty());
    assert!(ferragens_do_tipo(&g, TipoFerragem::TuboCabideiro).is_empty());
}

#[test]
fn vao_largo_gera_aviso_ch028() {
    let r = torre_com(
        Conteudo::Livre(vec![cabideiro(Some(SUPORTE_CABIDEIRO), None)]),
        1200.0,
        2000.0,
        560.0,
    );
    assert_eq!(avisos(&r, Codigo::CabideiroSemApoio).len(), 1);
    assert!(avisos(&r, Codigo::CabideiroSemEspaco).is_empty());
    // A ação do aviso é a que a divisão aceita: a divisão recusa vão com cabideiro, então o aviso
    // manda tirar o cabideiro antes de dividir (e pôr um em cada parte).
    let a = &avisos(&r, Codigo::CabideiroSemApoio)[0];
    assert!(
        a.mensagem.ends_with(
            "Tire o cabideiro, divida o vão e ponha um em cada parte; ou aceite o aviso."
        ),
        "{}",
        a.mensagem
    );
}

#[test]
fn vao_raso_gera_aviso_ch029() {
    let r = torre_com(
        Conteudo::Livre(vec![cabideiro(Some(SUPORTE_CABIDEIRO), None)]),
        800.0,
        2000.0,
        400.0,
    );
    assert_eq!(avisos(&r, Codigo::CabideiroSemEspaco).len(), 1);
}

#[test]
fn vao_baixo_gera_aviso_ch029() {
    let r = torre_com(
        Conteudo::Livre(vec![cabideiro(Some(SUPORTE_CABIDEIRO), None)]),
        800.0,
        700.0,
        560.0,
    );
    assert_eq!(avisos(&r, Codigo::CabideiroSemEspaco).len(), 1);
}

#[test]
fn vao_direito_de_dois_pendura_na_divisoria_e_na_lateral() {
    // Vão raiz dividido em dois (nós 1 e 2); o cabideiro (nó 3) está no da direita, que tem a
    // divisória do lado esquerdo e a lateral direita do lado direito.
    let mut r = torre_com(
        Conteudo::Dividido {
            sentido: Sentido::Vertical,
            partes: vec![
                Parte::nova(
                    Tamanho::Proporcao(1),
                    Vao {
                        no: 1,
                        conteudo: Conteudo::Livre(vec![]),
                    },
                ),
                Parte::nova(
                    Tamanho::Proporcao(1),
                    Vao {
                        no: 2,
                        conteudo: Conteudo::Livre(vec![Item::Cabideiro {
                            no: 3,
                            tubo: id(TUBO),
                            suporte: Some(id(SUPORTE_CABIDEIRO)),
                            distancia_topo: None,
                        }]),
                    },
                ),
            ],
        },
        800.0,
        2000.0,
        560.0,
    );
    r.proximo_no = 4;
    let g = gerar_com(&r);
    assert!(g.pendencias.is_empty(), "{:?}", g.pendencias);
    let tubos = ferragens_do_tipo(&g, TipoFerragem::TuboCabideiro);
    assert_eq!(tubos.len(), 1);
    let suportes = ferragens_do_tipo(&g, TipoFerragem::SuporteCabideiro);
    assert_eq!(suportes.len(), 2);
    // Cada suporte fica preso numa peça: a divisória e a lateral direita.
    for s in &suportes {
        assert_eq!(s.ferragem.chapas.len(), 1);
    }
}

// ---------- chaves e vãos que dividem a mesma peça ----------

/// A torre com o vão raiz dividido em duas partes (nós 1 e 2), cada uma com um cabideiro (nós 3
/// e 4). `Vertical` põe as partes lado a lado (a divisória entre elas); `Horizontal`, empilhadas.
fn torre_dividida_com_dois_cabideiros(sentido: Sentido, distancia_topo: Option<Medida>) -> Receita {
    let parte = |no: u32, item: u32| {
        Parte::nova(
            Tamanho::Proporcao(1),
            Vao {
                no,
                conteudo: Conteudo::Livre(vec![Item::Cabideiro {
                    no: item,
                    tubo: id(TUBO),
                    suporte: Some(id(SUPORTE_CABIDEIRO)),
                    distancia_topo,
                }]),
            },
        )
    };
    let mut r = torre_com(
        Conteudo::Dividido {
            sentido,
            partes: vec![parte(1, 3), parte(2, 4)],
        },
        800.0,
        2000.0,
        560.0,
    );
    r.proximo_no = 5;
    r
}

/// O papel da peça que prende o suporte (a primeira chapa dele).
fn papel_da_peca(g: &Geracao, s: &FerragemGerada) -> Papel {
    let id = s.ferragem.chapas[0];
    g.chapas
        .iter()
        .find(|c| c.id == id)
        .map(|c| c.chapa.papel.clone())
        .expect("a peça do suporte está na geração")
}

/// Gera com um catálogo e ajustes dados (`gerar_com` usa o catálogo padrão e nenhum ajuste).
fn gerar_com_ajustes(receita: &Receita, cat: &CatalogoMapa, ajustes: &[Ajuste]) -> Geracao {
    let (vazio_c, vazio_f) = (BTreeMap::new(), BTreeMap::new());
    gerar(
        &Entrada {
            movel: id(MOVEL),
            receita,
            ajustes,
            catalogo: cat,
            chapas_existentes: &vazio_c,
            ferragens_existentes: &vazio_f,
        },
        &mut IdsSequenciais::novo(INICIO_IDS),
    )
    .expect("geração")
}

/// O catálogo de teste com o suporte de regra trocada (ver `RegraSuporteCabideiro`).
fn catalogo_com_suporte(distancia_entre_furos: f64) -> CatalogoMapa {
    let RegraFuracao::SuporteCabideiro(mut r) = RegraFuracao::suporte_cabideiro() else {
        unreachable!("a regra de suporte de cabideiro")
    };
    r.distancia_entre_furos = mm(distancia_entre_furos);
    let mut cat = catalogo_com_cabideiro();
    cat.itens.insert(
        id(SUPORTE_CABIDEIRO),
        item("suporte cabideiro", RegraFuracao::SuporteCabideiro(r)),
    );
    cat
}

#[test]
fn dois_cabideiros_empilhados_no_mesmo_trecho_saem_os_dois() {
    // Vão dividido na horizontal: um cabideiro em cada parte, presos pelas mesmas laterais. As
    // chaves levam o nó do vão, então o de baixo não some (antes, as duas tinham a mesma chave).
    let r = torre_dividida_com_dois_cabideiros(Sentido::Horizontal, None);
    let g = gerar_com(&r);
    assert!(g.pendencias.is_empty(), "{:?}", g.pendencias);
    assert_eq!(ferragens_do_tipo(&g, TipoFerragem::TuboCabideiro).len(), 2);
    assert_eq!(
        ferragens_do_tipo(&g, TipoFerragem::SuporteCabideiro).len(),
        4
    );
}

#[test]
fn duas_colunas_com_divisoria_saem_dois_tubos_e_quatro_suportes() {
    // Vão dividido na vertical: a divisória prende um suporte de cada vão (cada um numa face).
    let r = torre_dividida_com_dois_cabideiros(Sentido::Vertical, None);
    let g = gerar_com(&r);
    assert_eq!(ferragens_do_tipo(&g, TipoFerragem::TuboCabideiro).len(), 2);
    let suportes = ferragens_do_tipo(&g, TipoFerragem::SuporteCabideiro);
    assert_eq!(suportes.len(), 4);
    let na_divisoria = suportes
        .iter()
        .filter(|s| papel_da_peca(&g, s) == Papel::Divisoria)
        .count();
    assert_eq!(na_divisoria, 2);
}

#[test]
fn furos_opostos_na_divisoria_deslizam_32_no_fundo_so_no_vao_da_direita() {
    // Os dois suportes da divisória têm o mesmo Z e o mesmo Y, em faces opostas: 10 + 10 mm de
    // furo numa divisória de 18 se encontram. Quem desliza é o do vão da direita, 32 mm no fundo
    // (Y crescente), e a pendência informa.
    let r = torre_dividida_com_dois_cabideiros(Sentido::Vertical, None);
    let g = gerar_com(&r);
    assert!(
        pendencias(&g, CodigoPendencia::RegraNaoServe).is_empty(),
        "{:?}",
        g.pendencias
    );
    let na_divisoria: Vec<_> = ferragens_do_tipo(&g, TipoFerragem::SuporteCabideiro)
        .into_iter()
        .filter(|s| papel_da_peca(&g, s) == Papel::Divisoria)
        .collect();
    assert_eq!(na_divisoria.len(), 2, "{:?}", g.pendencias);
    // O suporte do vão 1 (à esquerda) fica no Y do meio; o do vão 2 (à direita), 32 mm atrás.
    let y_do_vao = |no: u16| {
        let s = na_divisoria
            .iter()
            .find(|s| match &s.ferragem.origem {
                Origem::Gerada { chave } => chave.indice == no,
                _ => false,
            })
            .expect("suporte do vão");
        furos_do_suporte(&g, s)[0].1
    };
    assert_eq!(y_do_vao(2) - y_do_vao(1), mm(32.0));
    assert_eq!(pendencias(&g, CodigoPendencia::ReceitaAdaptada).len(), 1);
}

#[test]
fn furo_que_nao_cabe_nem_deslocado_vira_regra_nao_serve() {
    // Passo de 300 mm: o suporte do vão da direita, deslocado, sairia pelo fundo do móvel. Ele
    // não é colocado; o da esquerda, sim. Eixo a 700 do topo, para os furos caberem em Z.
    let r = torre_dividida_com_dois_cabideiros(Sentido::Vertical, Some(mm(700.0)));
    let cat = catalogo_com_suporte(300.0);
    let g = gerar_com_ajustes(&r, &cat, &[]);
    assert_eq!(
        ferragens_do_tipo(&g, TipoFerragem::SuporteCabideiro).len(),
        3
    );
    assert_eq!(pendencias(&g, CodigoPendencia::RegraNaoServe).len(), 1);
    assert!(pendencias(&g, CodigoPendencia::ReceitaAdaptada).is_empty());
}

#[test]
fn no_de_vao_grande_demais_para_a_chave_vira_pendencia_sem_saida() {
    // O nó do vão não cabe no índice (u16) das chaves: o cabideiro não sai, e a pendência diz.
    let mut r = torre_com(
        Conteudo::Livre(vec![cabideiro(Some(SUPORTE_CABIDEIRO), None)]),
        800.0,
        2000.0,
        560.0,
    );
    r.trechos[0].interior.no = 70_000;
    let g = gerar_com(&r);
    assert!(ferragens_do_tipo(&g, TipoFerragem::TuboCabideiro).is_empty());
    assert!(ferragens_do_tipo(&g, TipoFerragem::SuporteCabideiro).is_empty());
    assert_eq!(pendencias(&g, CodigoPendencia::RegraNaoServe).len(), 1);
}

// ---------- medidas que saem do vão e peças suprimidas ----------

#[test]
fn tubo_que_sai_pelo_topo_vira_medida_impossivel_e_nada_sai() {
    // Distância de 5: o eixo a 2077, e o topo do tubo (7,5 acima) passa do tampo (2082).
    let r = torre_com(
        Conteudo::Livre(vec![cabideiro(Some(SUPORTE_CABIDEIRO), Some(mm(5.0)))]),
        800.0,
        2000.0,
        560.0,
    );
    let g = gerar_com(&r);
    assert_eq!(pendencias(&g, CodigoPendencia::MedidaImpossivel).len(), 1);
    assert!(ferragens_do_tipo(&g, TipoFerragem::TuboCabideiro).is_empty());
    assert!(ferragens_do_tipo(&g, TipoFerragem::SuporteCabideiro).is_empty());
}

#[test]
fn furo_do_suporte_que_passa_do_topo_vira_medida_impossivel() {
    // Distância de 10: o tubo ainda cabe (topo a 2079,5), mas o furo de cima do suporte (eixo
    // + 16 + 1,5) passa de 2082. Nada sai.
    let r = torre_com(
        Conteudo::Livre(vec![cabideiro(Some(SUPORTE_CABIDEIRO), Some(mm(10.0)))]),
        800.0,
        2000.0,
        560.0,
    );
    let g = gerar_com(&r);
    assert_eq!(pendencias(&g, CodigoPendencia::MedidaImpossivel).len(), 1);
    assert!(ferragens_do_tipo(&g, TipoFerragem::TuboCabideiro).is_empty());
    assert!(ferragens_do_tipo(&g, TipoFerragem::SuporteCabideiro).is_empty());
}

#[test]
fn furo_fora_da_peca_em_y_vira_regra_nao_serve() {
    // A lateral esquerda deslocada 300 no fundo: os furos do suporte (Y 268) caem antes da peça.
    let r = torre_com(
        Conteudo::Livre(vec![cabideiro(Some(SUPORTE_CABIDEIRO), None)]),
        800.0,
        2000.0,
        560.0,
    );
    let cat = catalogo_com_cabideiro();
    let ajustes = [Ajuste {
        alvo: Alvo::Chapa(Chave::no_trecho(0, 0, Papel::LateralEsquerda, 0)),
        mudanca: Mudanca::Deslocar {
            dx: Medida::ZERO,
            dy: mm(300.0),
            dz: Medida::ZERO,
        },
    }];
    let g = gerar_com_ajustes(&r, &cat, &ajustes);
    assert_eq!(
        ferragens_do_tipo(&g, TipoFerragem::SuporteCabideiro).len(),
        1
    );
    assert_eq!(pendencias(&g, CodigoPendencia::RegraNaoServe).len(), 1);
}

#[test]
fn suprimir_as_duas_pecas_do_vao_leva_o_cabideiro_com_pendencia() {
    let r = torre_com(
        Conteudo::Livre(vec![cabideiro(Some(SUPORTE_CABIDEIRO), None)]),
        800.0,
        2000.0,
        560.0,
    );
    let cat = catalogo_com_cabideiro();
    let ajustes = [
        Ajuste {
            alvo: Alvo::Chapa(Chave::no_trecho(0, 0, Papel::LateralEsquerda, 0)),
            mudanca: Mudanca::Suprimir,
        },
        Ajuste {
            alvo: Alvo::Chapa(Chave::no_trecho(0, 0, Papel::LateralDireita, 0)),
            mudanca: Mudanca::Suprimir,
        },
    ];
    let g = gerar_com_ajustes(&r, &cat, &ajustes);
    assert!(ferragens_do_tipo(&g, TipoFerragem::TuboCabideiro).is_empty());
    assert!(ferragens_do_tipo(&g, TipoFerragem::SuporteCabideiro).is_empty());
    assert_eq!(
        pendencias(&g, CodigoPendencia::SuprimidaLevouFerragem).len(),
        1
    );
}
