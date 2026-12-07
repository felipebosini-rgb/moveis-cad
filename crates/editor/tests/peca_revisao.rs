//! Testes do PR C que vieram da revisão (as sondas, já com as regras novas): a recusa da
//! edição do móvel que deixaria a peça fora da caixa, o desfazer conferido pelo ajuste, a linha da
//! profundidade com deslocamento em X e Z, o aviso de espessura, o Enter com várias peças num
//! passo só, e a propriedade das faces em todos os pontos de partida.
#![allow(dead_code, unused_imports)]

use catalogo::CatalogoDaEmpresa;
use chapas::geometria::caixa_envolvente;
use editor::{
    CampoDaPeca, Comum, EdicaoDoMovel, ErroEdicao, ModoSelecao, NaturezaDeAjuste, PedidoDeInsercao,
    PedidoDoPainel, PontoDePartida, Sessao,
};
use modelo::{
    Ajuste, Alvo, Campo, Chapa, Chave, Id, ItemFerragem, Material, Medida, Movel, Mudanca, Papel,
    Projeto, RegraFuracao, TipoMaterial, Valor,
};

fn chapa(codigo: &str, nome: &str, espessura_mm: i32, veio: bool) -> Material {
    Material {
        nome: nome.into(),
        codigo: codigo.into(),
        revisao: 1,
        codigos_externos: Default::default(),
        tipo: TipoMaterial::Chapa {
            espessura: Medida::de_decimos(espessura_mm * 10),
            comprimento: Medida::de_decimos(27500),
            largura: Medida::de_decimos(18500),
            tem_veio: veio,
            refilo: Medida::ZERO,
        },
        cor: Some([200, 200, 200]),
        textura: None,
        aparencia: None,
    }
}

fn fita(codigo: &str) -> Material {
    Material {
        nome: "Fita branca".into(),
        codigo: codigo.into(),
        revisao: 1,
        codigos_externos: Default::default(),
        tipo: TipoMaterial::Fita {
            largura: Medida::de_decimos(220),
            espessura: Medida::de_um(450),
            combina_com: None,
        },
        cor: None,
        textura: None,
        aparencia: None,
    }
}

fn item(codigo: &str, regra: RegraFuracao) -> ItemFerragem {
    ItemFerragem {
        nome: codigo.into(),
        codigo: codigo.into(),
        revisao: 1,
        tipo: "ferragem".into(),
        unidade: "un".into(),
        pecas_por_unidade: 1,
        codigos_externos: Default::default(),
        regra,
        conferido_em: None,
    }
}

fn catalogo() -> CatalogoDaEmpresa {
    CatalogoDaEmpresa {
        materiais: vec![
            chapa("MDF-B18", "MDF Branco 18", 18, false),
            chapa("MDF-B06", "MDF Branco 6", 6, false),
            chapa("MDF-M18", "MDF Madeirado 18", 18, true),
            fita("FITA-B"),
        ],
        itens: vec![
            item("MINIFIX", RegraFuracao::minifix()),
            item("CAVILHA", RegraFuracao::cavilha()),
            item("SUPORTE", RegraFuracao::suporte_prateleira()),
            item("DOB-35", RegraFuracao::dobradica_caneco()),
            item("PUX-128", RegraFuracao::puxador()),
            item("COR-45", RegraFuracao::corredica_telescopica()),
            item("PIS-80", RegraFuracao::pistao()),
        ],
        ..CatalogoDaEmpresa::default()
    }
}

fn pedido(partida: PontoDePartida) -> PedidoDeInsercao {
    PedidoDeInsercao {
        partida,
        nome: None,
        ambiente: None,
        material_caixa: "MDF-B18".into(),
        material_fundo: "MDF-B06".into(),
        material_frente: "MDF-M18".into(),
        fita_caixa: Some("FITA-B".into()),
        fita_frente: Some("FITA-B".into()),
        minifix: Some("MINIFIX".into()),
        cavilha: Some("CAVILHA".into()),
        parafuso: None,
        suporte_prateleira: Some("SUPORTE".into()),
        dobradica: Some("DOB-35".into()),
        puxador: Some("PUX-128".into()),
        pistao: Some("PIS-80".into()),
        corredica: Some("COR-45".into()),
    }
}

/// Uma sessão vazia com um balcão inserido.
fn com_balcao() -> (Sessao, Id<Movel>, CatalogoDaEmpresa) {
    let mut s = Sessao::nova();
    let c = catalogo();
    let m = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Balcao), &c)
        .unwrap();
    (s, m, c)
}

fn mm(v: f64) -> Medida {
    Medida::de_mm(v).unwrap()
}

/// A chapa do trecho `trecho` com o papel e o índice.
fn peca_do_trecho(
    s: &Sessao,
    m: Id<Movel>,
    trecho: u8,
    papel: Papel,
    indice: u16,
) -> (Id<Chapa>, Chapa) {
    s.projeto()
        .chapas_do_movel(m)
        .find(|(_, c)| {
            c.chave()
                .is_some_and(|k| k.trecho == trecho && k.papel == papel && k.indice == indice)
        })
        .map(|(id, c)| (id, c.clone()))
        .unwrap_or_else(|| panic!("sem a chapa {papel:?} {indice} do trecho {trecho}"))
}

fn peca(s: &Sessao, m: Id<Movel>, papel: Papel, indice: u16) -> (Id<Chapa>, Chapa) {
    peca_do_trecho(s, m, 0, papel, indice)
}

fn chapa_atual(s: &Sessao, id: Id<Chapa>) -> Chapa {
    s.projeto().obter(id).unwrap().clone()
}

/// As faces da frente e de trás (Y) da chapa.
fn faixa_y(c: &Chapa) -> (Medida, Medida) {
    let caixa = caixa_envolvente(c).unwrap();
    (caixa.min[1], caixa.max[1])
}

fn ajustes(s: &Sessao, m: Id<Movel>) -> Vec<Ajuste> {
    s.projeto().obter(m).unwrap().ajustes.clone()
}

/// Troca o móvel por `movel` (ajustes postos à mão) por fora da sessão, recalcula as chapas e
/// devolve a sessão nova (sem histórico nem seleção).
fn com_movel_trocado(s: &Sessao, m: Id<Movel>, movel: Movel) -> Sessao {
    let mut p = s.projeto().clone();
    let com_receita = movel.receita.is_some();
    p.transacao("à mão", |tx| {
        tx.substituir(m, movel)?;
        Ok(())
    })
    .unwrap();
    if com_receita {
        chapas::recalcular_movel(&mut p, m, &mut chapas::IdsAleatorios).unwrap();
    }
    Sessao::com_projeto(p)
}

fn selecionar(s: &mut Sessao, m: Id<Movel>, ids: &[Id<Chapa>]) {
    s.selecionar_chapas(m, ids, ModoSelecao::Substituir);
}

fn material_por_nome(s: &Sessao, nome: &str) -> Id<Material> {
    s.projeto()
        .materiais()
        .iter()
        .find(|(_, x)| x.nome == nome)
        .map(|(id, _)| id)
        .unwrap_or_else(|| panic!("sem o material {nome}"))
}

fn chave_da(c: &Chapa) -> Chave {
    c.chave().unwrap().clone()
}

/// O balcão com a chapa selecionada.
fn com_a_peca_selecionada(papel: Papel, indice: u16) -> (Sessao, Id<Movel>, Id<Chapa>) {
    let (mut s, m, _) = com_balcao();
    let (id, _) = peca(&s, m, papel, indice);
    selecionar(&mut s, m, &[id]);
    (s, m, id)
}

fn erro_da_peca(e: ErroEdicao) -> String {
    match e {
        ErroEdicao::DaPeca(f) | ErroEdicao::ForaDosLimites(f) => f,
        outro => outro.to_string(),
    }
}

use chapas::geometria::{ChapaNoEspaco, Eixo};

// ============================================================ caixa que encolhe depois do recuo
fn dimensoes(profundidade: f64) -> EdicaoDoMovel {
    EdicaoDoMovel::Dimensoes {
        trecho: 0,
        largura: None,
        altura: None,
        profundidade: Some(mm(profundidade)),
    }
}

/// A lateral com recuo frontal de 400 numa caixa de 560: a caixa passa a 350 e o recuo não cabe.
/// O motor ignoraria a medida e aplicaria só o deslocamento (a peça iria parar em 400..750); a
/// edição é recusada, com a frase, e o projeto fica idêntico.
#[test]
fn caixa_que_encolhe_depois_do_recuo_grande_e_recusada() {
    let (mut s, m, id) = com_a_peca_selecionada(Papel::LateralEsquerda, 0);
    s.aplicar_no_painel_da_peca(CampoDaPeca::RecuoFrontal, "400")
        .unwrap();
    assert_eq!(faixa_y(&chapa_atual(&s, id)), (mm(400.0), mm(560.0)));
    let antes = s.projeto().clone();
    let passos = s.pode_desfazer();
    let erro = s.editar_movel(m, dimensoes(350.0)).unwrap_err();
    let frase = erro_da_peca(erro);
    assert!(
        frase.contains("Lateral esquerda") && frase.contains("recuo"),
        "{frase}"
    );
    assert!(frase.contains("painel da peça"), "{frase}");
    assert_eq!(*s.projeto(), antes, "a recusa não muda nada");
    assert_eq!(s.pode_desfazer(), passos);
    assert_eq!(faixa_y(&chapa_atual(&s, id)), (mm(400.0), mm(560.0)));
}

/// Variante plausível: prateleira "meia-profundidade" (recuo frontal 300) e o balcão passa a ter
/// 300 de fundo. Recusada; depois de baixar o recuo no painel da peça a mesma edição passa.
#[test]
fn prateleira_meia_profundidade_e_caixa_que_encolhe() {
    let (mut s, m, id) = com_a_peca_selecionada(Papel::PrateleiraRegulavel, 0);
    s.aplicar_no_painel_da_peca(CampoDaPeca::RecuoFrontal, "300")
        .unwrap();
    let antes = s.projeto().clone();
    let erro = s.editar_movel(m, dimensoes(300.0)).unwrap_err();
    let frase = erro_da_peca(erro);
    assert!(frase.contains("Prateleira regulável"), "{frase}");
    assert_eq!(*s.projeto(), antes);
    // Baixando o recuo antes, a caixa menor passa e a prateleira fica dentro da caixa.
    s.aplicar_no_painel_da_peca(CampoDaPeca::RecuoFrontal, "50")
        .unwrap();
    s.editar_movel(m, dimensoes(300.0)).unwrap();
    let (_, lateral) = peca(&s, m, Papel::LateralEsquerda, 0);
    let f = faixa_y(&chapa_atual(&s, id));
    assert!(
        f.1 <= faixa_y(&lateral).1,
        "prateleira saiu pelo fundo: {f:?}"
    );
}

/// A caixa que cresce, e a que encolhe sem passar do recuo, continuam valendo.
#[test]
fn caixa_que_encolhe_sem_passar_do_recuo_e_aceita() {
    let (mut s, m, id) = com_a_peca_selecionada(Papel::LateralEsquerda, 0);
    s.aplicar_no_painel_da_peca(CampoDaPeca::RecuoFrontal, "100")
        .unwrap();
    s.editar_movel(m, dimensoes(400.0)).unwrap();
    assert_eq!(faixa_y(&chapa_atual(&s, id)).0, mm(100.0));
    s.editar_movel(m, dimensoes(700.0)).unwrap();
    assert_eq!(faixa_y(&chapa_atual(&s, id)), (mm(100.0), mm(700.0)));
}

// ============================================================ desfazer conferido pelo ajuste
/// "Desfazer este ajuste" com a lista velha: a linha do material, usada duas vezes, não pode
/// tirar o ajuste da profundidade que passou a ocupar a mesma posição.
#[test]
fn desfazer_com_a_lista_velha_e_recusado_e_nao_tira_outro_ajuste_da_peca() {
    let (mut s, m, id) = com_a_peca_selecionada(Papel::LateralEsquerda, 0);
    s.trocar_material_da_peca(material_por_nome(&s, "MDF Madeirado 18"))
        .unwrap();
    s.aplicar_no_painel_da_peca(CampoDaPeca::Profundidade, "500")
        .unwrap();
    let velho = s.pecas_do_painel().unwrap();
    let material = velho
        .ajustes()
        .iter()
        .find(|l| l.frase.starts_with("Material"))
        .unwrap()
        .clone();
    // A pessoa desfaz o material (a lista muda) ...
    s.desfazer_ajuste(&material).unwrap();
    // ... e um clique com a lista velha repete a linha do material.
    let antes = s.projeto().clone();
    let erro = s.desfazer_ajuste(&material).unwrap_err();
    assert!(erro_da_peca(erro).contains("a lista de ajustes mudou"));
    assert_eq!(*s.projeto(), antes);
    assert_eq!(faixa_y(&chapa_atual(&s, id)), (mm(60.0), mm(560.0)));
    assert_eq!(ajustes(&s, m).len(), 2, "a medida e o deslocamento ficam");
}

// ============================================================ deslocar com dx/dz
/// Peça com `Deslocar{dx: 5}` feito à mão (a profundidade 500 vem depois): a frase da linha
/// da profundidade diz que a **frente** recuou, o dx vira uma linha própria, e desfazer a
/// profundidade deixa o dx (`Deslocar{dx: 5, 0, 0}`) em vez de remover o deslocamento todo.
#[test]
fn linha_da_profundidade_com_deslocar_em_x() {
    let (mut s, m, id) = com_a_peca_selecionada(Papel::LateralEsquerda, 0);
    let alvo = Alvo::Chapa(chave_da(&chapa_atual(&s, id)));
    let mut movel = s.projeto().obter(m).unwrap().clone();
    movel.ajustes.push(Ajuste {
        alvo: alvo.clone(),
        mudanca: Mudanca::Deslocar {
            dx: mm(5.0),
            dy: Medida::ZERO,
            dz: Medida::ZERO,
        },
    });
    s = com_movel_trocado(&s, m, movel);
    selecionar(&mut s, m, &[id]);
    s.aplicar_no_painel_da_peca(CampoDaPeca::Profundidade, "500")
        .unwrap();
    assert_eq!(faixa_y(&chapa_atual(&s, id)), (mm(60.0), mm(560.0)));
    let p = s.pecas_do_painel().unwrap();
    let frases: Vec<_> = p.ajustes().iter().map(|l| l.frase.clone()).collect();
    assert_eq!(frases.len(), 2, "{frases:?}");
    let profundidade = p
        .ajustes()
        .iter()
        .find(|l| l.frase.contains("profundidade"))
        .unwrap()
        .clone();
    assert!(
        profundidade.frase.contains("na frente"),
        "{}",
        profundidade.frase
    );
    assert!(
        !profundidade.frase.contains("no fundo"),
        "{}",
        profundidade.frase
    );
    let em_x = p
        .ajustes()
        .iter()
        .find(|l| l.frase.contains("em X"))
        .unwrap()
        .clone();
    assert_eq!(em_x.frase, "Deslocada 5 mm em X");

    // Desfazer a profundidade: a peça volta à caixa e o dx fica.
    s.desfazer_ajuste(&profundidade).unwrap();
    assert_eq!(faixa_y(&chapa_atual(&s, id)), (Medida::ZERO, mm(560.0)));
    assert_eq!(
        ajustes(&s, m),
        vec![Ajuste {
            alvo: alvo.clone(),
            mudanca: Mudanca::Deslocar {
                dx: mm(5.0),
                dy: Medida::ZERO,
                dz: Medida::ZERO
            },
        }]
    );
}

/// O contrário: desfazer a linha do dx deixa o dy (e a medida).
#[test]
fn desfazer_a_linha_do_dx_deixa_o_recuo_da_profundidade() {
    let (mut s, m, id) = com_a_peca_selecionada(Papel::LateralEsquerda, 0);
    let alvo = Alvo::Chapa(chave_da(&chapa_atual(&s, id)));
    let mut movel = s.projeto().obter(m).unwrap().clone();
    movel.ajustes.push(Ajuste {
        alvo: alvo.clone(),
        mudanca: Mudanca::Deslocar {
            dx: mm(5.0),
            dy: Medida::ZERO,
            dz: Medida::ZERO,
        },
    });
    s = com_movel_trocado(&s, m, movel);
    selecionar(&mut s, m, &[id]);
    s.aplicar_no_painel_da_peca(CampoDaPeca::Profundidade, "500")
        .unwrap();
    let p = s.pecas_do_painel().unwrap();
    let em_x = p
        .ajustes()
        .iter()
        .find(|l| l.frase.contains("em X"))
        .unwrap()
        .clone();
    s.desfazer_ajuste(&em_x).unwrap();
    assert_eq!(faixa_y(&chapa_atual(&s, id)), (mm(60.0), mm(560.0)));
    let aj = ajustes(&s, m);
    assert!(aj.iter().any(|a| matches!(
        a.mudanca,
        Mudanca::Deslocar { dx, dy, dz } if dx == Medida::ZERO && dy == mm(60.0) && dz == Medida::ZERO
    )), "{aj:?}");
    assert!(
        aj.iter()
            .any(|a| matches!(a.mudanca, Mudanca::Medida { .. }))
    );
}
