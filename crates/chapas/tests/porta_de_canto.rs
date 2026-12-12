//! Porta de canto e ferragem de canto (F-PR1, motor 9): a porta de canto em L (folha de P, folha
//! de S e dobradiça de ligação), o canto cego e a régua, e as ferragens de canto no vão.
//!
//! Padrão do balcão de fábrica com caixa e frente de 18 mm e fundo de 6 mm: folga entre portas
//! de 3 mm e borda externa de 1,5 mm (as contas das folhas saem daí). Caixa de 720 mm de altura e
//! 560 de profundidade; A (que passa) tem a largura dada e B (que para) 340 mm.

mod comum;

use std::collections::BTreeMap;

use chapas::catalogo::CatalogoMapa;
use chapas::geometria::{Eixo, caixa_envolvente};
use chapas::pontos_de_partida::MateriaisPartida;
use chapas::verificacao::{Achado, Codigo, Nivel};
use chapas::{
    CodigoPendencia, Entrada, Geracao, IdsSequenciais, Pendencia, gerar, recalcular_movel,
    verificar,
};
use comum::*;
use modelo::*;

/// Ids dos itens novos deste PR no catálogo de teste.
const LIGACAO: u128 = 50;
const CARROSSEL: u128 = 51;
const MEIA_LUA: u128 = 52;
const CANTO_MAGICO: u128 = 53;
/// Canto mágico com a distância de profundidade de 37 mm (a de antes da correção): o furo cai
/// sobre o calço da dobradiça e a linha sobe um passo.
const CANTO_MAGICO_37: u128 = 54;

/// Tolerância das conferências em mm.
const TOL: f64 = 0.05;

fn catalogo_de_canto() -> CatalogoMapa {
    let mut lista = itens();
    lista.push((
        id(LIGACAO),
        item("dobradica de ligacao", RegraFuracao::dobradica_de_ligacao()),
    ));
    lista.push((id(CARROSSEL), item("carrossel", RegraFuracao::carrossel())));
    lista.push((id(MEIA_LUA), item("meia lua", RegraFuracao::meia_lua())));
    lista.push((
        id(CANTO_MAGICO),
        item("canto magico", RegraFuracao::canto_magico()),
    ));
    lista.push((
        id(CANTO_MAGICO_37),
        item(
            "canto magico 37",
            RegraFuracao::FerragemDeCanto(RegraFerragemDeCanto {
                distancia_profundidade: mm(37.0),
                ..RegraFerragemDeCanto::do_tipo(TipoFerragemDeCanto::CantoMagico)
            }),
        ),
    ));
    CatalogoMapa {
        materiais: materiais().into_iter().collect(),
        itens: lista.into_iter().collect(),
    }
}

fn materiais_de_canto() -> MateriaisPartida {
    MateriaisPartida {
        caixa: id(MDF18),
        fundo: id(MDF6),
        frente: id(MDF18),
        fita_caixa: Some(id(FITA)),
        fita_frente: Some(id(FITA)),
    }
}

fn gerar_de_canto(receita: &Receita) -> Geracao {
    let cat = catalogo_de_canto();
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

/// Um trecho de 720 × 560 de caixa com a raiz de vãos dada.
fn trecho_de(largura: f64, raiz: Vao) -> Trecho {
    let mut r = chapas::pontos_de_partida::balcao(&materiais_de_canto(), &ferragens_partida());
    let mut t = r.trechos.remove(0);
    t.caixa.largura = mm(largura);
    t.caixa.altura = mm(720.0);
    t.caixa.profundidade = mm(560.0);
    t.caixa.base = Base::Chao;
    t.caixa.tampo = Tampo::Inteiro;
    t.interior = raiz;
    t.frentes = Vec::new();
    t
}

fn livre(no: u32, itens: Vec<Item>) -> Vao {
    Vao {
        no,
        conteudo: Conteudo::Livre(itens),
    }
}

fn prateleiras(no: u32, quantidade: u8) -> Item {
    Item::PrateleirasRegulaveis {
        no,
        quantidade,
        recuo: mm(20.0),
    }
}

fn canto(virada: Lado, passa: Passa, tipo: TipoDeCanto, regua: f64) -> Canto {
    Canto {
        virada,
        passa,
        tipo,
        regua: mm(regua),
    }
}

fn aberto(virada: Lado, passa: Passa) -> Canto {
    canto(virada, passa, TipoDeCanto::Aberto, 0.0)
}

/// A porta de canto que cobre o vão `cobre`, com a dobradiça de caneco e, se `ligacao`, a
/// dobradiça de ligação.
fn porta_de_canto(no: u32, cobre: u32, ligacao: bool) -> Frente {
    Frente {
        no,
        cobre: vec![cobre],
        tipo: TipoFrente::PortaDeCanto,
        sobreposicao: Sobreposicao::Total,
        dobradica: Some(id(DOBRADICA)),
        puxador: None,
        pistao: None,
        ligacao: ligacao.then(|| id(LIGACAO)),
        correr: None,
    }
}

/// O L: `trechos` na ordem da receita, com os `cantos` dados.
fn receita(trechos: Vec<Trecho>, cantos: Vec<Canto>) -> Receita {
    let mut r = chapas::pontos_de_partida::balcao(&materiais_de_canto(), &ferragens_partida());
    r.trechos = trechos;
    r.cantos = cantos;
    r.proximo_no = 100;
    r
}

/// O L da especificação: A (passa, 900 mm, vão livre com uma prateleira, nó 10 e 11) e B (para,
/// 340 mm, vão livre vazio, nó 20). A porta cobre o vão 10.
fn l_de_canto(ligacao: bool) -> Receita {
    let a = trecho_de(900.0, livre(10, vec![prateleiras(11, 1)]));
    let b = trecho_de(340.0, livre(20, vec![]));
    let mut r = receita(vec![a, b], vec![aberto(Lado::Direita, Passa::Primeiro)]);
    r.trechos[0].frentes = vec![porta_de_canto(30, 10, ligacao)];
    r
}

/// A peça de um papel, trecho, nó e índice, se saiu.
fn peca(g: &Geracao, papel: Papel, trecho: u8, no: u32, indice: u16) -> Option<&Chapa> {
    let chave = Chave::no_trecho(trecho, no, papel, indice);
    g.chapas
        .iter()
        .map(|c| &c.chapa)
        .find(|c| c.chave() == Some(&chave))
}

/// A caixa da peça no móvel: (min, max) de X, Y e Z.
fn bbox(c: &Chapa) -> [(f64, f64); 3] {
    let cx = caixa_envolvente(c).expect("caixa");
    [Eixo::X, Eixo::Y, Eixo::Z].map(|e| (cx.min_em(e).mm(), cx.max_em(e).mm()))
}

fn assert_bbox(c: &Chapa, x: (f64, f64), y: (f64, f64), z: (f64, f64), qual: &str) {
    let b = bbox(c);
    for (obtido, esperado) in b.iter().zip([x, y, z]) {
        assert!(
            (obtido.0 - esperado.0).abs() < TOL && (obtido.1 - esperado.1).abs() < TOL,
            "{qual}: obtido {b:?}, esperado X {x:?} Y {y:?} Z {z:?}"
        );
    }
}

/// Os furos da peça no móvel (o ponto de cada furo na face dele).
fn furos_no_movel(c: &Chapa) -> Vec<[f64; 3]> {
    let g = chapas::geometria::ChapaNoEspaco::de_chapa(c).expect("geometria");
    c.usinagens
        .iter()
        .filter_map(|u| match u {
            Usinagem::Furo { face, x, y, .. } => {
                let p = g.ponto_da_face(*face, *x, *y);
                Some([p[0].mm(), p[1].mm(), p[2].mm()])
            }
            _ => None,
        })
        .collect()
}

fn tem_furo_em(furos: &[[f64; 3]], esperado: [f64; 3]) -> bool {
    furos
        .iter()
        .any(|f| (0..3).all(|i| (f[i] - esperado[i]).abs() < TOL))
}

/// As chaves das ferragens geradas de um tipo.
fn ferragens_do_tipo(g: &Geracao, tipo: TipoFerragem) -> Vec<ChaveFerragem> {
    g.ferragens
        .iter()
        .filter_map(|f| match &f.ferragem.origem {
            Origem::Gerada { chave } if chave.tipo == tipo => Some(chave.clone()),
            _ => None,
        })
        .collect()
}

fn pendencias_de(g: &Geracao, codigo: CodigoPendencia) -> Vec<String> {
    g.pendencias
        .iter()
        .filter(|p| p.codigo == codigo)
        .map(|p| p.mensagem.clone())
        .collect()
}

fn sem_pendencias(g: &Geracao) {
    assert!(g.pendencias.is_empty(), "pendências: {:#?}", g.pendencias);
}

// ---------- 1. canto aberto em L ----------

#[test]
fn canto_aberto_em_l_sai_com_as_duas_folhas_e_a_ligacao() {
    let g = gerar_de_canto(&l_de_canto(true));
    sem_pendencias(&g);

    // Folha de P: X da borda esquerda até X_c − 18 − 3 (X_c = 900 − 560 = 340), a face de fora em
    // Y = −18 e Z entre as bordas (1,5 mm) do vão.
    let folha_p = peca(&g, Papel::Porta, 0, 30, 0).expect("folha de P");
    assert_bbox(
        folha_p,
        (1.5, 319.0),
        (-18.0, 0.0),
        (1.5, 718.5),
        "folha de P",
    );

    // Folha de S: na frente de S (X de 322 a 340, a espessura de 18 mm contra o canto), de
    // Y = −338,5 (a outra ponta de S) a −1,5 (a folga da ponta de canto).
    let folha_s = peca(&g, Papel::Porta, 0, 30, 1).expect("folha de S");
    assert_bbox(
        folha_s,
        (322.0, 340.0),
        (-338.5, -1.5),
        (1.5, 718.5),
        "folha de S",
    );

    // Duas ligações, com o caneco na folha de S e dois calços na de P.
    assert_eq!(
        ferragens_do_tipo(&g, TipoFerragem::DobradicaDeLigacao).len(),
        2
    );
    let furos_s = furos_no_movel(folha_s);
    assert_eq!(furos_s.len(), 2, "{furos_s:?}");
    assert!(tem_furo_em(&furos_s, [340.0, -24.0, 101.5]), "{furos_s:?}");
    assert!(tem_furo_em(&furos_s, [340.0, -24.0, 618.5]), "{furos_s:?}");
    let furos_p = furos_no_movel(folha_p);
    // Dobradiça de caneco (2, em X = 1,5 + 22,5) e calços de ligação (X = 319 − 37 = 282).
    for z in [85.5, 117.5, 602.5, 634.5] {
        assert!(
            tem_furo_em(&furos_p, [282.0, 0.0, z]),
            "calço em Z {z}: {furos_p:?}"
        );
    }

    // A prateleira de A vira a de canto em L: o recorte a leva até a face interna da lateral de S
    // (Y = −340 + 18 da lateral, com 1 mm de folga: −321). Sem a transformação ela iria só até a
    // frente de A (Y = 0).
    let prateleira = peca(&g, Papel::PrateleiraRegulavel, 0, 11, 0).expect("prateleira de A");
    let y_min = bbox(prateleira)[1].0;
    assert!(
        (y_min + 321.0).abs() < TOL,
        "prateleira de canto: Y mínimo {y_min}"
    );

    // As duas dobradiças de caneco (comum) na lateral esquerda de A: quatro calços em X = 18 e
    // Y = 37, dois por dobradiça, nas alturas da tabela (2 para 720 mm de folha).
    let lateral_a = peca(&g, Papel::LateralEsquerda, 0, 10, 0).expect("lateral esquerda de A");
    let calcos = furos_no_movel(lateral_a);
    for z in [85.5, 117.5, 602.5, 634.5] {
        assert!(
            tem_furo_em(&calcos, [18.0, 37.0, z]),
            "calço em Z {z}: {calcos:?}"
        );
    }

    // Na verificação do projeto, nenhuma chapa atravessa outra.
    let mut p = projeto_de_canto(l_de_canto(true));
    let (resumo, _) = recalcular_movel(&mut p, id(MOVEL), &mut IdsSequenciais::novo(INICIO_IDS))
        .expect("recalcular");
    assert!(resumo.pendencias.is_empty(), "{:#?}", resumo.pendencias);
    let achados = verificar(&p);
    assert!(
        !achados
            .iter()
            .any(|a| a.codigo == Codigo::ChapasSeAtravessam),
        "{achados:#?}"
    );
    // A folha de S tem a dobradiça de ligação: a verificação não acusa porta sem dobradiça.
    assert!(
        !achados
            .iter()
            .any(|a| a.codigo == Codigo::PortaSemDobradica),
        "{achados:#?}"
    );
    // Achado 6: o caneco da ligação (Ø35 a 22,5 da borda) não é furo perto da borda.
    assert!(
        !achados.iter().any(|a| a.codigo == Codigo::FuroPertoDaBorda),
        "{achados:#?}"
    );
}

// ---------- 2. o mesmo L espelhado ----------

#[test]
fn canto_aberto_espelhado_tem_as_folhas_do_outro_lado() {
    // B à esquerda (trecho 0), A à direita (trecho 1, o que passa, `Segundo`).
    let a = trecho_de(900.0, livre(10, vec![prateleiras(11, 1)]));
    let b = trecho_de(340.0, livre(20, vec![]));
    let mut r = receita(vec![b, a], vec![aberto(Lado::Esquerda, Passa::Segundo)]);
    r.trechos[1].frentes = vec![porta_de_canto(30, 10, true)];
    let g = gerar_de_canto(&r);
    sem_pendencias(&g);

    // Aqui X_c = profundidade de S = 560 (S está à esquerda, com as costas na parede X = 0): a
    // folha de P vai de 560 + 18 + 3 = 581 até a borda direita (900 − 1,5), e a de S sai de X = 560
    // até 578, na frente de S.
    let folha_p = peca(&g, Papel::Porta, 1, 30, 0).expect("folha de P");
    assert_bbox(
        folha_p,
        (581.0, 898.5),
        (-18.0, 0.0),
        (1.5, 718.5),
        "folha de P",
    );
    let folha_s = peca(&g, Papel::Porta, 1, 30, 1).expect("folha de S");
    assert_bbox(
        folha_s,
        (560.0, 578.0),
        (-338.5, -1.5),
        (1.5, 718.5),
        "folha de S",
    );
    assert_eq!(
        ferragens_do_tipo(&g, TipoFerragem::DobradicaDeLigacao).len(),
        2
    );
    // Caneco na face interna de S (X = 560, a 22,5 da borda de P, Y = −24) e calços na folha de P
    // a 37 da borda do canto (X = 581 + 37 = 618): o espelho do L.
    let furos_s = furos_no_movel(folha_s);
    assert_eq!(furos_s.len(), 2, "{furos_s:?}");
    assert!(tem_furo_em(&furos_s, [560.0, -24.0, 101.5]), "{furos_s:?}");
    assert!(tem_furo_em(&furos_s, [560.0, -24.0, 618.5]), "{furos_s:?}");
    let furos_p = furos_no_movel(folha_p);
    for z in [85.5, 117.5, 602.5, 634.5] {
        assert!(
            tem_furo_em(&furos_p, [618.0, 0.0, z]),
            "calço em Z {z}: {furos_p:?}"
        );
    }
}

// ---------- 3. régua e canto cego ----------

#[test]
fn regua_no_canto_aberto_sai_so_a_folha_de_p_com_pendencia() {
    let a = trecho_de(900.0, livre(10, vec![prateleiras(11, 1)]));
    let b = trecho_de(340.0, livre(20, vec![]));
    let mut r = receita(
        vec![a, b],
        vec![canto(
            Lado::Direita,
            Passa::Primeiro,
            TipoDeCanto::Aberto,
            50.0,
        )],
    );
    r.trechos[0].frentes = vec![porta_de_canto(30, 10, true)];
    let g = gerar_de_canto(&r);
    assert!(
        peca(&g, Papel::Porta, 0, 30, 0).is_some(),
        "falta a folha de P"
    );
    assert!(
        peca(&g, Papel::Porta, 0, 30, 1).is_none(),
        "a folha de S não devia sair"
    );
    let pend = pendencias_de(&g, CodigoPendencia::ReceitaAdaptada);
    assert!(
        pend.iter().any(|m| m.contains("coluna do canto em 0")),
        "{pend:?}"
    );
    assert!(g.ferragens.iter().all(|f| !matches!(
        &f.ferragem.origem,
        Origem::Gerada { chave } if chave.tipo == TipoFerragem::DobradicaDeLigacao
    )));
}

#[test]
fn canto_cego_sai_so_a_folha_de_p_na_parte_visivel() {
    // A 1100, B 1000 e régua de 50 (a folga do canto cego): X_c = 1100 − 560 = 540.
    let a = trecho_de(1100.0, livre(10, vec![prateleiras(11, 1)]));
    let b = trecho_de(1000.0, livre(20, vec![]));
    let mut r = receita(
        vec![a, b],
        vec![canto(
            Lado::Direita,
            Passa::Primeiro,
            TipoDeCanto::Cego,
            50.0,
        )],
    );
    r.trechos[0].frentes = vec![porta_de_canto(30, 10, true)];
    let g = gerar_de_canto(&r);
    sem_pendencias(&g);
    let folha_p = peca(&g, Papel::Porta, 0, 30, 0).expect("folha de P");
    assert_bbox(
        folha_p,
        (1.5, 519.0),
        (-18.0, 0.0),
        (1.5, 718.5),
        "folha de P",
    );
    assert!(peca(&g, Papel::Porta, 0, 30, 1).is_none());
}

// ---------- 4. frentes e vãos que não servem ----------

#[test]
fn frente_de_s_no_vao_do_canto_acusa_e_sai_so_a_folha_de_p() {
    let a = trecho_de(900.0, livre(10, vec![prateleiras(11, 1)]));
    let mut b = trecho_de(340.0, livre(20, vec![]));
    b.frentes = vec![Frente {
        no: 40,
        cobre: vec![20],
        tipo: TipoFrente::Fixa,
        sobreposicao: Sobreposicao::Total,
        dobradica: None,
        puxador: None,
        pistao: None,
        ligacao: None,
        correr: None,
    }];
    let mut r = receita(vec![a, b], vec![aberto(Lado::Direita, Passa::Primeiro)]);
    r.trechos[0].frentes = vec![porta_de_canto(30, 10, true)];
    let g = gerar_de_canto(&r);
    assert!(peca(&g, Papel::Porta, 0, 30, 0).is_some());
    assert!(peca(&g, Papel::Porta, 0, 30, 1).is_none());
    let pend = pendencias_de(&g, CodigoPendencia::ReceitaAdaptada);
    assert!(
        pend.iter().any(|m| m.contains("frente própria")),
        "{pend:?}"
    );
}

#[test]
fn porta_de_canto_no_trecho_que_para_ou_vao_que_nao_passa_do_canto_acusa() {
    // A porta de canto no trecho que para (B): FrenteInvalida e nenhuma chapa de porta de B.
    let a = trecho_de(900.0, livre(10, vec![prateleiras(11, 1)]));
    let b = trecho_de(340.0, livre(20, vec![]));
    let mut r = receita(vec![a, b], vec![aberto(Lado::Direita, Passa::Primeiro)]);
    r.trechos[1].frentes = vec![porta_de_canto(30, 20, true)];
    let g = gerar_de_canto(&r);
    assert!(peca(&g, Papel::Porta, 1, 30, 0).is_none());
    assert!(!pendencias_de(&g, CodigoPendencia::FrenteInvalida).is_empty());

    // Um vão de A que não passa de X_c (0 a 300, antes do canto): FrenteInvalida, sem folha.
    let a = trecho_de(
        900.0,
        Vao {
            no: 10,
            conteudo: Conteudo::Dividido {
                sentido: Sentido::Vertical,
                partes: vec![
                    Parte::nova(Tamanho::Fixo(mm(300.0)), livre(12, vec![])),
                    Parte::nova(Tamanho::Proporcao(1), livre(13, vec![])),
                ],
            },
        },
    );
    let b = trecho_de(340.0, livre(20, vec![]));
    let mut r = receita(vec![a, b], vec![aberto(Lado::Direita, Passa::Primeiro)]);
    r.trechos[0].frentes = vec![porta_de_canto(30, 12, true)];
    let g = gerar_de_canto(&r);
    assert!(peca(&g, Papel::Porta, 0, 30, 0).is_none());
    assert!(!pendencias_de(&g, CodigoPendencia::FrenteInvalida).is_empty());
}

#[test]
fn sem_dobradica_de_ligacao_a_folha_de_s_sai_com_pendencia() {
    let g = gerar_de_canto(&l_de_canto(false));
    assert!(peca(&g, Papel::Porta, 0, 30, 0).is_some());
    assert!(
        peca(&g, Papel::Porta, 0, 30, 1).is_some(),
        "a folha de S devia sair"
    );
    let pend = pendencias_de(&g, CodigoPendencia::ItemAusente);
    assert!(
        pend.iter().any(|m| m.contains("dobradiça de ligação")),
        "{pend:?}"
    );
    assert!(ferragens_do_tipo(&g, TipoFerragem::DobradicaDeLigacao).is_empty());
}

// ---------- 5. ferragens de canto ----------

/// O L com a ferragem `item` no vão de A (no lugar da prateleira), e a porta de canto sobre ele.
fn l_com_ferragem(a_largura: f64, item: u128, regua: f64, cego: bool) -> Receita {
    let raiz = livre(
        10,
        vec![Item::FerragemDeCanto {
            no: 15,
            item: id(item),
        }],
    );
    let a = trecho_de(a_largura, raiz);
    let b = trecho_de(1000.0, livre(20, vec![]));
    let tipo = if cego {
        TipoDeCanto::Cego
    } else {
        TipoDeCanto::Aberto
    };
    let mut r = receita(
        vec![a, b],
        vec![canto(Lado::Direita, Passa::Primeiro, tipo, regua)],
    );
    r.trechos[0].frentes = vec![porta_de_canto(30, 10, true)];
    r
}

#[test]
fn carrossel_no_vao_de_a_fura_base_e_tampo() {
    let g = gerar_de_canto(&l_com_ferragem(1100.0, CARROSSEL, 0.0, false));
    let carrossel = ferragens_do_tipo(&g, TipoFerragem::FerragemDeCanto);
    assert_eq!(carrossel.len(), 1, "{:#?}", g.pendencias);
    let base = peca(&g, Papel::Base, 0, 10, 0).expect("base");
    let tampo = peca(&g, Papel::Tampo, 0, 10, 0).expect("tampo");
    let furos_base = furos_no_movel(base);
    let furos_tampo = furos_no_movel(tampo);
    // Vão de A (X de 18 a 1082): a face do canto (1082) menos 450 do carrossel é o centro, com
    // 3 furos a 32 mm; Y = face do fundo do vão (535,8) menos 450; Z = a face de cima da base
    // (18) e a de baixo do tampo (702).
    let y = FUNDO_DO_VAO - 450.0;
    for x in [600.0, 632.0, 664.0] {
        assert!(
            tem_furo_em(&furos_base, [x, y, 18.0]),
            "base {furos_base:?}"
        );
        assert!(
            tem_furo_em(&furos_tampo, [x, y, 702.0]),
            "tampo {furos_tampo:?}"
        );
    }
}

#[test]
fn vao_pequeno_para_ferragem_de_canto_acusa_e_nao_fura() {
    let g = gerar_de_canto(&l_com_ferragem(600.0, CARROSSEL, 0.0, false));
    assert!(ferragens_do_tipo(&g, TipoFerragem::FerragemDeCanto).is_empty());
    let pend = pendencias_de(&g, CodigoPendencia::ReceitaAdaptada);
    assert!(
        pend.iter().any(|m| m.contains("pede um vão de pelo menos")),
        "{pend:?}"
    );
}

#[test]
fn canto_magico_no_canto_cego_fura_a_lateral_da_abertura() {
    // O caso cego da régua de 50 (A 1100), com o canto mágico no vão de A.
    let g = gerar_de_canto(&l_com_ferragem(1100.0, CANTO_MAGICO, 50.0, true));
    let magico = ferragens_do_tipo(&g, TipoFerragem::FerragemDeCanto);
    assert_eq!(magico.len(), 1, "{:#?}", g.pendencias);
    let lateral = peca(&g, Papel::LateralEsquerda, 0, 10, 0).expect("lateral esquerda");
    let furos = furos_no_movel(lateral);
    // Face interna (X = 18), Y = 70 da frente do vão, Z a partir de 100 mm acima do vão (z0 = 18).
    for z in [118.0, 150.0, 182.0, 214.0] {
        assert!(tem_furo_em(&furos, [18.0, 70.0, z]), "{furos:?}");
    }
}

/// Face do fundo do vão de A (Y) para a caixa de 560 mm de fábrica com o fundo de 6 mm (a mesma
/// conta da face do fundo de 600 mm, 575,8 mm, em `canto_aberto.rs`: profundidade − 24,2).
const FUNDO_DO_VAO: f64 = 535.8;

/// Projeto com o catálogo de canto, um ambiente e um móvel com a receita dada.
fn projeto_de_canto(receita: Receita) -> Projeto {
    let cat = catalogo_de_canto();
    let mut p = Projeto::novo("teste");
    p.transacao("montar", |tx| {
        for (i, m) in cat.materiais {
            tx.inserir_com_id(i, m)?;
        }
        for (i, it) in cat.itens {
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
                receita: Some(receita),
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

/// Recalcula o móvel da receita no projeto e devolve as pendências da geração e os achados da
/// verificação (de todo o projeto).
fn verificacao_de(receita: Receita) -> (Vec<Pendencia>, Vec<Achado>) {
    let mut p = projeto_de_canto(receita);
    let (resumo, _) = recalcular_movel(&mut p, id(MOVEL), &mut IdsSequenciais::novo(INICIO_IDS))
        .expect("recalcular");
    (resumo.pendencias, verificar(&p))
}

/// Os achados de erro ou aviso da verificação.
fn erros_e_avisos(achados: &[Achado]) -> Vec<&Achado> {
    achados
        .iter()
        .filter(|a| matches!(a.nivel, Nivel::Erro | Nivel::Aviso))
        .collect()
}

// ---------- 6. correções da revisão (PR 69) ----------

#[test]
fn carrossel_sem_erro_nem_aviso_na_verificacao() {
    // Achado 1: o carrossel une 2 chapas (base e tampo) e a verificação não pode pedir 1.
    let (pend, achados) = verificacao_de(l_com_ferragem(1100.0, CARROSSEL, 0.0, false));
    assert!(pend.is_empty(), "{pend:#?}");
    assert!(
        !achados.iter().any(|a| a.codigo == Codigo::FerragemNaoServe),
        "{achados:#?}"
    );
    // A única coisa que sobra é o aviso de porta larga: a porta cobre o vão de 1100 mm (997 mm de
    // folha), o mesmo aviso de qualquer porta desse tamanho. Erro nenhum.
    let avisos = erros_e_avisos(&achados);
    assert!(
        avisos
            .iter()
            .all(|a| a.nivel == Nivel::Aviso && a.codigo == Codigo::PortaLarga),
        "{achados:#?}"
    );
    assert!(
        !achados.iter().any(|a| a.nivel == Nivel::Erro),
        "{achados:#?}"
    );
}

#[test]
fn meia_lua_com_base_e_tampo_nao_acusa_ch005() {
    // Achado 1: a meia-lua une a base e o tampo (2 chapas) e a verificação aceita as 2. A conta
    // por fixação (1 ou 2 com base e tampo, 1 com a lateral) está nos testes do módulo.
    let (pend, achados) = verificacao_de(l_com_ferragem(1100.0, MEIA_LUA, 0.0, false));
    assert!(pend.is_empty(), "{pend:#?}");
    assert!(
        !achados.iter().any(|a| a.codigo == Codigo::FerragemNaoServe),
        "{achados:#?}"
    );
}

#[test]
fn canto_magico_com_a_distancia_nova_nao_fura_o_calco_e_passa_na_verificacao() {
    // Achado 2 (com 70 mm, a linha de furos sai da linha das dobradiças): verificação limpa.
    let (pend, achados) = verificacao_de(l_com_ferragem(1100.0, CANTO_MAGICO, 50.0, true));
    assert!(pend.is_empty(), "{pend:#?}");
    assert!(erros_e_avisos(&achados).is_empty(), "{achados:#?}");
}

#[test]
fn canto_magico_com_37_mm_sobe_a_linha_um_passo_fora_do_calco() {
    // Achado 2 (desvio de colisão): com 37 mm, o primeiro furo (Z = 118) cai sobre o calço da
    // dobradiça (Z = 117,5, Y = 37). A linha sobe 32 mm: Z = 150 a 246, e não sai pendência.
    let g = gerar_de_canto(&l_com_ferragem(1100.0, CANTO_MAGICO_37, 50.0, true));
    sem_pendencias(&g);
    assert_eq!(
        ferragens_do_tipo(&g, TipoFerragem::FerragemDeCanto).len(),
        1
    );
    let lateral = peca(&g, Papel::LateralEsquerda, 0, 10, 0).expect("lateral esquerda");
    let furos = furos_no_movel(lateral);
    for z in [150.0, 182.0, 214.0, 246.0] {
        assert!(tem_furo_em(&furos, [18.0, 37.0, z]), "{furos:?}");
    }
    assert!(!tem_furo_em(&furos, [18.0, 37.0, 118.0]), "{furos:?}");
    let (pend, achados) = verificacao_de(l_com_ferragem(1100.0, CANTO_MAGICO_37, 50.0, true));
    assert!(pend.is_empty(), "{pend:#?}");
    assert!(
        !achados
            .iter()
            .any(|a| a.codigo == Codigo::UsinagensSobrepostas),
        "{achados:#?}"
    );
}

#[test]
fn porta_de_canto_sobre_gaveteiro_nao_sai_e_acusa_conflito() {
    // Achado 3: a porta de canto não empresta a sobreposição ao gaveteiro do vão que ela cobre.
    // Sem o conflito, sairia por cima das frentes de gaveta.
    let gaveteiro = Item::Gaveteiro {
        no: 15,
        frentes: vec![Tamanho::Proporcao(1)],
        corredica: id(CORREDICA),
        puxador: None,
        construcao: Default::default(),
    };
    let a = trecho_de(900.0, livre(10, vec![gaveteiro]));
    let b = trecho_de(340.0, livre(20, vec![]));
    let mut r = receita(vec![a, b], vec![aberto(Lado::Direita, Passa::Primeiro)]);
    r.trechos[0].frentes = vec![porta_de_canto(30, 10, true)];
    let g = gerar_de_canto(&r);
    assert!(peca(&g, Papel::Porta, 0, 30, 0).is_none());
    assert!(peca(&g, Papel::Porta, 0, 30, 1).is_none());
    let pend = pendencias_de(&g, CodigoPendencia::ReceitaEmConflito);
    assert!(
        pend.iter().any(|m| m.contains("porta de canto")),
        "{pend:?}"
    );
    // A verificação não acusa a porta (o gaveteiro tem os próprios achados, que não são desta
    // peça): nenhum achado cita a porta de canto.
    let (_, achados) = verificacao_de(r);
    assert!(
        !achados.iter().any(|a| a.mensagem.contains("Porta (nó 30")),
        "{achados:#?}"
    );
}

#[test]
fn folha_de_p_recua_pela_frente_de_s_de_25_mm() {
    // Achado 5: a folha de P para antes da frente de S, que aqui é de 25 mm (X_c − 25 − 3 = 312).
    let mut r = l_de_canto(true);
    r.trechos[1].caixa.material_frente = id(MDF25);
    let g = gerar_de_canto(&r);
    sem_pendencias(&g);
    let folha_p = peca(&g, Papel::Porta, 0, 30, 0).expect("folha de P");
    assert_bbox(
        folha_p,
        (1.5, 312.0),
        (-18.0, 0.0),
        (1.5, 718.5),
        "folha de P",
    );
    let folha_s = peca(&g, Papel::Porta, 0, 30, 1).expect("folha de S");
    assert_bbox(
        folha_s,
        (315.0, 340.0),
        (-338.5, -1.5),
        (1.5, 718.5),
        "folha de S",
    );
    let (_, achados) = verificacao_de(r);
    assert!(
        !achados
            .iter()
            .any(|a| a.codigo == Codigo::ChapasSeAtravessam),
        "{achados:#?}"
    );
}

#[test]
fn porta_em_l_nao_acusa_furo_perto_da_borda_no_caneco_da_ligacao() {
    // Achado 6: o caneco da dobradiça de ligação tem a mesma isenção do caneco comum.
    let (_, achados) = verificacao_de(l_de_canto(true));
    assert!(
        !achados.iter().any(|a| a.codigo == Codigo::FuroPertoDaBorda),
        "{achados:#?}"
    );
}

#[test]
fn ferragem_de_canto_de_outra_regra_ou_ausente_acusa_pendencia() {
    // Achado 7: item de outra regra (dobradiça) ou fora do catálogo não sai em silêncio.
    let g = gerar_de_canto(&l_com_ferragem(1100.0, DOBRADICA, 0.0, false));
    assert!(ferragens_do_tipo(&g, TipoFerragem::FerragemDeCanto).is_empty());
    let pend = pendencias_de(&g, CodigoPendencia::RegraErrada);
    assert!(
        pend.iter().any(|m| m.contains("ferragem de canto")),
        "{pend:?}"
    );

    let g = gerar_de_canto(&l_com_ferragem(1100.0, 999, 0.0, false));
    assert!(ferragens_do_tipo(&g, TipoFerragem::FerragemDeCanto).is_empty());
    assert!(!pendencias_de(&g, CodigoPendencia::ItemAusente).is_empty());
}

#[test]
fn vao_com_ferragem_de_canto_e_prateleiras_conflita_e_cita_a_ferragem() {
    // Achado 8: a política de conflitos fica (o vão é só da ferragem), e a mensagem diz isso.
    let raiz = livre(
        10,
        vec![
            Item::FerragemDeCanto {
                no: 15,
                item: id(CARROSSEL),
            },
            prateleiras(16, 1),
        ],
    );
    let a = trecho_de(1100.0, raiz);
    let b = trecho_de(1000.0, livre(20, vec![]));
    let r = receita(
        vec![a, b],
        vec![canto(
            Lado::Direita,
            Passa::Primeiro,
            TipoDeCanto::Cego,
            0.0,
        )],
    );
    let g = gerar_de_canto(&r);
    let pend = pendencias_de(&g, CodigoPendencia::ReceitaEmConflito);
    assert!(
        pend.iter()
            .any(|m| m.contains("a ferragem de canto pede o vão só para ela")),
        "{pend:?}"
    );
    assert!(peca(&g, Papel::PrateleiraRegulavel, 0, 16, 0).is_none());
    assert_eq!(
        ferragens_do_tipo(&g, TipoFerragem::FerragemDeCanto).len(),
        1
    );
}

#[test]
fn cantos_demais_para_os_trechos_nao_entram_em_panico() {
    // Achado 9: dois cantos e dois trechos (o segundo canto aponta para um trecho que não existe).
    // A porta no trecho 1 é pendência; nada entra em pânico.
    let a = trecho_de(900.0, livre(10, vec![prateleiras(11, 1)]));
    let mut b = trecho_de(340.0, livre(20, vec![]));
    b.frentes = vec![porta_de_canto(30, 20, true)];
    let r = receita(
        vec![a, b],
        vec![
            aberto(Lado::Direita, Passa::Primeiro),
            aberto(Lado::Esquerda, Passa::Primeiro),
        ],
    );
    let g = gerar_de_canto(&r);
    assert!(peca(&g, Papel::Porta, 1, 30, 0).is_none());
    assert!(!pendencias_de(&g, CodigoPendencia::FrenteInvalida).is_empty());
}

#[test]
fn ferragem_de_canto_no_vao_que_nao_encosta_na_ponta_acusa() {
    // Achado 11, no P: o vão da esquerda (0 a 1100) não passa de X_c = 1800 − 560 = 1240, então
    // não encosta no canto da direita. Sem ferragem e com a pendência do canto.
    let raiz = Vao {
        no: 10,
        conteudo: Conteudo::Dividido {
            sentido: Sentido::Vertical,
            partes: vec![
                Parte::nova(
                    Tamanho::Fixo(mm(1100.0)),
                    livre(
                        12,
                        vec![Item::FerragemDeCanto {
                            no: 15,
                            item: id(CARROSSEL),
                        }],
                    ),
                ),
                Parte::nova(Tamanho::Proporcao(1), livre(13, vec![])),
            ],
        },
    };
    let a = trecho_de(1800.0, raiz);
    let b = trecho_de(340.0, livre(20, vec![]));
    let r = receita(
        vec![a, b],
        vec![canto(
            Lado::Direita,
            Passa::Primeiro,
            TipoDeCanto::Cego,
            0.0,
        )],
    );
    let g = gerar_de_canto(&r);
    assert!(ferragens_do_tipo(&g, TipoFerragem::FerragemDeCanto).is_empty());
    let pend = pendencias_de(&g, CodigoPendencia::ReceitaAdaptada);
    assert!(
        pend.iter()
            .any(|m| m.contains("a ferragem de canto fica no vão do canto")),
        "{pend:?}"
    );
}

/// O S com um vão dividido na vertical: a ponta de canto (x = 0 com `virada = Direita`) é a
/// primeira parte. A ferragem vai na parte `com_ferragem` (0 ou 1).
fn s_com_ferragem_em(parte: usize) -> Receita {
    let mut partes = vec![
        Parte::nova(Tamanho::Fixo(mm(800.0)), livre(21, vec![])),
        Parte::nova(Tamanho::Proporcao(1), livre(22, vec![])),
    ];
    partes[parte].vao.conteudo = Conteudo::Livre(vec![Item::FerragemDeCanto {
        no: 15,
        item: id(CARROSSEL),
    }]);
    let b = trecho_de(
        1500.0,
        Vao {
            no: 20,
            conteudo: Conteudo::Dividido {
                sentido: Sentido::Vertical,
                partes,
            },
        },
    );
    let a = trecho_de(900.0, livre(10, vec![]));
    receita(
        vec![a, b],
        vec![canto(
            Lado::Direita,
            Passa::Primeiro,
            TipoDeCanto::Cego,
            0.0,
        )],
    )
}

#[test]
fn ferragem_de_canto_na_ponta_do_s_sai_e_fora_da_ponta_acusa() {
    // Achado 11, no S: a parte da ponta (a primeira) recebe; a outra, não.
    let g = gerar_de_canto(&s_com_ferragem_em(0));
    sem_pendencias(&g);
    assert_eq!(
        ferragens_do_tipo(&g, TipoFerragem::FerragemDeCanto).len(),
        1
    );

    let g = gerar_de_canto(&s_com_ferragem_em(1));
    assert!(ferragens_do_tipo(&g, TipoFerragem::FerragemDeCanto).is_empty());
    let pend = pendencias_de(&g, CodigoPendencia::ReceitaAdaptada);
    assert!(
        pend.iter()
            .any(|m| m.contains("a ferragem de canto fica no vão do canto")),
        "{pend:?}"
    );
}

/// U com dois cantos: B (S à esquerda), A (o que passa, dividido em 1100 + resto + 1100, com um
/// carrossel em cada vão de canto) e C (S à direita). Cantos cegos, para não entrar a folha.
fn u_com_carrossel_em_cada_canto() -> Receita {
    let raiz = Vao {
        no: 10,
        conteudo: Conteudo::Dividido {
            sentido: Sentido::Vertical,
            partes: vec![
                Parte::nova(
                    Tamanho::Fixo(mm(1100.0)),
                    livre(
                        12,
                        vec![Item::FerragemDeCanto {
                            no: 15,
                            item: id(CARROSSEL),
                        }],
                    ),
                ),
                Parte::nova(Tamanho::Proporcao(1), livre(13, vec![])),
                Parte::nova(
                    Tamanho::Fixo(mm(1100.0)),
                    livre(
                        14,
                        vec![Item::FerragemDeCanto {
                            no: 16,
                            item: id(CARROSSEL),
                        }],
                    ),
                ),
            ],
        },
    };
    let b = trecho_de(340.0, livre(20, vec![]));
    let a = trecho_de(2600.0, raiz);
    let c = trecho_de(340.0, livre(30, vec![]));
    receita(
        vec![b, a, c],
        vec![
            canto(Lado::Esquerda, Passa::Segundo, TipoDeCanto::Cego, 0.0),
            canto(Lado::Direita, Passa::Primeiro, TipoDeCanto::Cego, 0.0),
        ],
    )
}

#[test]
fn u_com_carrossel_em_cada_canto_sai_com_duas_ferragens() {
    // Achado 4: a chave era a mesma nos dois vãos (mesma base), e uma ferragem sumia em silêncio.
    let g = gerar_de_canto(&u_com_carrossel_em_cada_canto());
    sem_pendencias(&g);
    assert_eq!(
        ferragens_do_tipo(&g, TipoFerragem::FerragemDeCanto).len(),
        2,
        "{:#?}",
        g.ferragens
    );
    // Cada uma fura a base do trecho A nos dois cantos: centro a 450 da face do canto (X = 18 no
    // canto de menor X, 2582 no de maior), então X de 436 a 500 e de 2100 a 2164.
    let base = peca(&g, Papel::Base, 1, 10, 0).expect("base de A");
    let furos = furos_no_movel(base);
    let y = FUNDO_DO_VAO - 450.0;
    for x in [436.0, 468.0, 500.0, 2100.0, 2132.0, 2164.0] {
        assert!(tem_furo_em(&furos, [x, y, 18.0]), "{furos:?}");
    }
    let (_, achados) = verificacao_de(u_com_carrossel_em_cada_canto());
    assert!(
        !achados
            .iter()
            .any(|a| a.codigo == Codigo::UsinagensSobrepostas),
        "{achados:#?}"
    );
}

#[test]
fn porta_de_canto_larga_avisa_com_a_saida_certa_e_continua_aviso() {
    // A de 1200: a folha da porta de canto passa do limite. O aviso fala da porta de canto (que
    // não vira par de portas) e segue como aviso, no mesmo código e com os mesmos objetos.
    let a = trecho_de(1200.0, livre(10, vec![prateleiras(11, 1)]));
    let b = trecho_de(340.0, livre(20, vec![]));
    let mut r = receita(vec![a, b], vec![aberto(Lado::Direita, Passa::Primeiro)]);
    r.trechos[0].frentes = vec![porta_de_canto(30, 10, true)];
    let (pend, achados) = verificacao_de(r);
    assert!(pend.is_empty(), "{pend:#?}");
    let larga: Vec<&Achado> = achados
        .iter()
        .filter(|a| a.codigo == Codigo::PortaLarga)
        .collect();
    assert!(!larga.is_empty(), "{achados:#?}");
    for a in &larga {
        assert_eq!(a.nivel, Nivel::Aviso, "{a:#?}");
        assert!(a.mensagem.contains("porta de canto"), "{}", a.mensagem);
        assert!(
            !a.mensagem.contains("Divida em duas portas"),
            "{}",
            a.mensagem
        );
    }
}

#[test]
fn motor_segue_na_versao_14() {
    // A onda 2 não mexe no motor: a versão gravada nos projetos continua a mesma.
    assert_eq!(chapas::VERSAO_MOTOR, 14);
}
