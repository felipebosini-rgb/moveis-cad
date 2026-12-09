//! Testes do PR C que vieram da revisão (as sondas, já com as regras novas): a recusa da
//! edição do móvel que deixaria a peça fora da caixa, o desfazer conferido pelo ajuste, a linha da
//! profundidade com deslocamento em X e Z, o aviso de espessura, o Enter com várias peças num
//! passo só, e a propriedade das faces em todos os pontos de partida.

use catalogo::CatalogoDaEmpresa;
use chapas::geometria::caixa_envolvente;
use editor::{
    CampoDaPeca, Comum, EdicaoDoMovel, ErroEdicao, ModoSelecao, PedidoDeInsercao, PontoDePartida,
    Sessao,
};
use modelo::{
    Ajuste, Alvo, Campo, Chapa, Chave, Id, ItemFerragem, Material, Medida, Movel, Mudanca, Papel,
    RegraFuracao, TipoMaterial,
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
        forma: Default::default(),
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
            item("LIGACAO", RegraFuracao::dobradica_de_ligacao()),
            item("CARROSSEL", RegraFuracao::carrossel()),
            item("CANTO-MAGICO", RegraFuracao::canto_magico()),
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
        trilho: None,
        ligacao: Some("LIGACAO".into()),
        ferragem_de_canto: match partida.ferragem_de_canto() {
            Some(modelo::TipoFerragemDeCanto::CantoMagico) => Some("CANTO-MAGICO".into()),
            Some(_) => Some("CARROSSEL".into()),
            None => None,
        },
        roldanas: None,
        larguras: [None; 3],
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
/// A chapa no sistema RETO do seu trecho, onde o painel mede a peça (o trecho B de um L é girado
/// no móvel; o mundo não é esse sistema).
fn no_sistema_do_trecho(s: &Sessao, m: Id<Movel>, c: &Chapa) -> Chapa {
    let r = s
        .projeto()
        .obter(m)
        .and_then(|mv| mv.receita.as_ref())
        .expect("móvel de receita");
    let t = usize::from(c.chave().map_or(0, |k| k.trecho));
    let mut reta = c.clone();
    reta.posicao = r.transformacao_do_trecho(t).inversa().compor(&c.posicao);
    reta
}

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

// ============================================================ S1: propriedade das faces
/// Para cada ponto de partida (e o móvel de dois trechos), cada peça com profundidade e cada
/// campo: o que o painel grava leva a peça **exatamente** às faces que `nova_faixa` promete, a
/// medida da outra direção não muda, há no máximo um Medida(campo Y) e um Deslocar da peça, a
/// recusa não muda nada, e voltar aos recuos calculados tira os ajustes.
fn conferir_movel(mut s: Sessao, m: Id<Movel>, rotulo: &str) -> usize {
    let mut conferidas = 0;
    let ids: Vec<Id<Chapa>> = s
        .projeto()
        .chapas_do_movel(m)
        .filter(|(_, c)| c.chave().is_some())
        .map(|(id, _)| id)
        .collect();
    for id in ids {
        let Some(c0) = s.projeto().obter(id).cloned() else {
            continue;
        };
        selecionar(&mut s, m, &[id]);
        let Some(p) = s.pecas_do_painel() else {
            continue;
        };
        let Some(y0) = p.principal().em_y else {
            continue;
        };
        let chave = chave_da(&c0);
        let alvo = Alvo::Chapa(chave.clone());
        let outro = |c: &Chapa| match y0.campo {
            Campo::Comprimento => c.largura,
            Campo::Largura => c.comprimento,
        };
        let pedidos: Vec<(CampoDaPeca, Medida)> = vec![
            (CampoDaPeca::RecuoFrontal, mm(15.0)),
            (CampoDaPeca::RecuoDoFundo, mm(25.0)),
            (CampoDaPeca::Profundidade, y0.profundidade() - mm(70.0)),
            (CampoDaPeca::RecuoFrontal, Medida::ZERO),
            (
                CampoDaPeca::Profundidade,
                y0.profundidade_da_caixa() + mm(10.0),
            ),
            (CampoDaPeca::RecuoDoFundo, y0.profundidade_da_caixa()),
            (CampoDaPeca::Profundidade, mm(40.0)),
        ];
        for (campo, valor) in pedidos {
            let y = s.pecas_do_painel().unwrap().principal().em_y.unwrap();
            let antes = s.projeto().clone();
            let texto = format!("{}", valor.mm());
            let esperado = y.nova_faixa(campo, valor);
            let r = s.aplicar_no_painel_da_peca(campo, &texto);
            let c = s.projeto().obter(id).cloned().unwrap();
            let reta = no_sistema_do_trecho(&s, m, &c);
            match (&esperado, &r) {
                (Err(_), Err(_)) => {
                    assert_eq!(
                        *s.projeto(),
                        antes,
                        "{rotulo} {chave}: recusa mudou o projeto"
                    );
                }
                (Ok((f, b)), Ok(_)) => {
                    assert_eq!(
                        faixa_y(&reta),
                        (*f, *b),
                        "{rotulo} {chave} {campo:?}={valor}: faces erradas (cresce_para_o_fundo={})",
                        y.cresce_para_o_fundo
                    );
                    assert_eq!(
                        outro(&c),
                        outro(&c0),
                        "{rotulo} {chave}: a outra medida mudou"
                    );
                    let aj = ajustes(&s, m);
                    let medidas = aj
                        .iter()
                        .filter(|a| a.alvo == alvo)
                        .filter(|a| matches!(a.mudanca, Mudanca::Medida { campo, .. } if campo == y0.campo))
                        .count();
                    let desl = aj
                        .iter()
                        .filter(|a| a.alvo == alvo && matches!(a.mudanca, Mudanca::Deslocar { .. }))
                        .count();
                    assert!(
                        medidas <= 1 && desl <= 1,
                        "{rotulo} {chave}: empilhou {aj:?}"
                    );
                    let y2 = s.pecas_do_painel().unwrap().principal().em_y.unwrap();
                    assert_eq!(
                        y2.valor(campo),
                        valor,
                        "{rotulo} {chave}: o painel não mostra o valor"
                    );
                }
                _ => {
                    panic!("{rotulo} {chave} {campo:?}={valor}: esperado {esperado:?}, veio {r:?}")
                }
            }
        }
        // Volta aos recuos calculados (quando não negativos): os ajustes de Y somem.
        let rf = y0.calculada.0 - y0.plano.0;
        let rb = y0.plano.1 - y0.calculada.1;
        if !rf.e_negativa() && !rb.e_negativa() {
            s.aplicar_no_painel_da_peca(CampoDaPeca::RecuoFrontal, &format!("{}", rf.mm()))
                .unwrap();
            s.aplicar_no_painel_da_peca(CampoDaPeca::RecuoDoFundo, &format!("{}", rb.mm()))
                .unwrap();
            assert!(
                ajustes(&s, m).iter().all(|a| a.alvo != alvo),
                "{rotulo} {chave}: voltar aos recuos calculados deixou {:?}",
                ajustes(&s, m)
            );
            assert_eq!(faixa_y(s.projeto().obter(id).unwrap()), faixa_y(&c0));
        }
        conferidas += 1;
    }
    conferidas
}

#[test]
fn propriedade_das_faces_em_todos_os_pontos_de_partida() {
    let c = catalogo();
    let mut total = 0;
    for partida in PontoDePartida::TODOS {
        let mut s = Sessao::nova();
        let m = s.inserir_movel_de_partida(&pedido(partida), &c).unwrap();
        total += conferir_movel(s, m, &format!("{partida:?}"));
    }
    let (s, m) = com_dois_trechos_de_profundidades_diferentes();
    total += conferir_movel(s, m, "dois trechos");
    eprintln!("peças conferidas: {total}");
    assert!(total > 20);
}

fn com_dois_trechos_de_profundidades_diferentes() -> (Sessao, Id<Movel>) {
    let (s, m, _) = com_balcao();
    let mut p = s.projeto().clone();
    p.transacao("segundo trecho", |tx| {
        tx.alterar(m, |mv| {
            let r = mv.receita.as_mut().unwrap();
            let base = r.proximo_no;
            let mut t = r.trechos[0].clone();
            t.caixa.largura = Medida::de_decimos(6000);
            t.caixa.profundidade = Medida::de_decimos(4000);
            t.interior.no = base;
            match &mut t.interior.conteudo {
                modelo::Conteudo::Livre(itens) => match &mut itens[0] {
                    modelo::Item::PrateleirasRegulaveis { no, .. } => *no = base + 1,
                    outro => panic!("item inesperado {outro:?}"),
                },
                outro => panic!("conteúdo inesperado {outro:?}"),
            }
            t.frentes[0].no = base + 2;
            t.frentes[0].cobre = vec![base];
            r.trechos.push(t);
            r.cantos.push(modelo::Canto {
                virada: modelo::Lado::Direita,
                passa: modelo::Passa::Primeiro,
                tipo: modelo::TipoDeCanto::Cego,
                regua: modelo::Medida::ZERO,
            });
            r.proximo_no = base + 3;
        })
    })
    .unwrap();
    chapas::recalcular_movel(&mut p, m, &mut chapas::IdsAleatorios).unwrap();
    (Sessao::com_projeto(p), m)
}

// ============================================================ aviso de espessura ao voltar
/// Voltar ao material que a receita dá (a espessura calculada) não avisa que as vizinhas não
/// acompanham; ir para outra espessura avisa.
#[test]
fn voltar_ao_material_calculado_nao_avisa_a_espessura() {
    let (mut s, _m, _id) = com_a_peca_selecionada(Papel::LateralEsquerda, 0);
    let r = s
        .trocar_material_da_peca(material_por_nome(&s, "MDF Branco 6"))
        .unwrap();
    assert!(r.aviso.is_some());
    let r = s
        .trocar_material_da_peca(material_por_nome(&s, "MDF Branco 18"))
        .unwrap();
    assert!(r.mudou);
    assert!(
        r.aviso.is_none(),
        "voltou à espessura calculada mas avisou: {:?}",
        r.aviso
    );
}

// ============================================================ várias peças: Enter num passo só
/// Com duas laterais selecionadas, Enter num campo e a escolha do material mudam as **duas** num
/// passo só de desfazer (a seleção não tem ordem de escolha: não há "primeira" peça).
#[test]
fn enter_com_duas_selecionadas_muda_as_duas_num_passo() {
    let (mut s, m, _) = com_balcao();
    let (e, _) = peca(&s, m, Papel::LateralEsquerda, 0);
    let (d, _) = peca(&s, m, Papel::LateralDireita, 0);
    selecionar(&mut s, m, &[e, d]);
    let antes = s.projeto().clone();
    let r = s
        .aplicar_no_painel_da_peca(CampoDaPeca::Profundidade, "500")
        .unwrap();
    assert!(r.mudou && r.aplicadas == 2);
    assert_eq!(faixa_y(&chapa_atual(&s, e)), (mm(60.0), mm(560.0)));
    assert_eq!(faixa_y(&chapa_atual(&s, d)), (mm(60.0), mm(560.0)));
    assert_eq!(
        s.pecas_do_painel().unwrap().profundidade,
        Comum::Igual(mm(500.0))
    );
    // Um desfazer volta tudo.
    s.desfazer().unwrap();
    assert_eq!(*s.projeto(), antes);
    // O material também: as duas, num passo.
    let r = s
        .trocar_material_da_peca(material_por_nome(&s, "MDF Madeirado 18"))
        .unwrap();
    assert!(r.mudou && r.aplicadas == 2);
    for id in [e, d] {
        assert_eq!(
            chapa_atual(&s, id).material,
            material_por_nome(&s, "MDF Madeirado 18")
        );
    }
    assert_eq!(s.desfazer().unwrap(), "Mudar material de 2 peças de Balcão");
    assert_eq!(*s.projeto(), antes);
}

/// "Copiar material" com várias peças só vale quando o material é comum.
#[test]
fn copiar_material_so_vale_quando_o_material_e_comum() {
    let (mut s, m, _) = com_balcao();
    let (e, _) = peca(&s, m, Papel::LateralEsquerda, 0);
    let (d, _) = peca(&s, m, Papel::LateralDireita, 0);
    let madeirado = material_por_nome(&s, "MDF Madeirado 18");
    selecionar(&mut s, m, &[e]);
    s.trocar_material_da_peca(madeirado).unwrap();
    selecionar(&mut s, m, &[e, d]);
    let erro = s.copiar_material_da_peca().unwrap_err();
    assert!(erro_da_peca(erro).contains("materiais diferentes"));
    assert_eq!(s.material_copiado(), None);
    // As duas com o mesmo material: copia.
    s.trocar_material_da_peca(madeirado).unwrap();
    assert_eq!(s.copiar_material_da_peca().unwrap(), madeirado);
    assert_eq!(s.material_copiado(), Some(madeirado));
}

/// O desfazer do lote diz o que foi feito.
#[test]
fn o_lote_de_ajustes_tem_nome_conforme_o_que_fez() {
    let (mut s, m, _) = com_balcao();
    let (e, _) = peca(&s, m, Papel::LateralEsquerda, 0);
    let (d, _) = peca(&s, m, Papel::LateralDireita, 0);
    selecionar(&mut s, m, &[e, d]);
    s.aplicar_no_painel_da_peca(CampoDaPeca::RecuoFrontal, "30")
        .unwrap();
    s.voltar_ao_calculado_das_selecionadas().unwrap();
    assert_eq!(
        s.desfazer().unwrap(),
        "Voltar 2 peças ao calculado em Balcão"
    );
    assert_eq!(s.desfazer().unwrap(), "Mudar medidas de 2 peças de Balcão");
}

/// A lista de materiais vem em ordem de nome e cada peça sabe o material que a receita lhe dá.
#[test]
fn a_lista_de_materiais_vem_por_nome_e_traz_o_calculado() {
    let (mut s, m, id) = com_a_peca_selecionada(Papel::LateralEsquerda, 0);
    let p = s.pecas_do_painel().unwrap();
    let nomes: Vec<&str> = p.materiais.iter().map(|x| x.nome.as_str()).collect();
    let mut ordenados = nomes.clone();
    ordenados.sort_unstable();
    assert_eq!(nomes, ordenados);
    let calculado = material_por_nome(&s, "MDF Branco 18");
    assert_eq!(p.principal().material_calculado, Some(calculado));
    s.trocar_material_da_peca(material_por_nome(&s, "MDF Madeirado 18"))
        .unwrap();
    let p = s.pecas_do_painel().unwrap();
    assert_eq!(p.principal().material_calculado, Some(calculado));
    assert_ne!(p.principal().material, calculado);
    let _ = (m, id);
}

// ============================================================ medida em Y abaixo do mínimo (M1)
/// Prateleira com recuo frontal 300 e a caixa passando a 330 de fundo: a medida não zera (o motor
/// não a ignora), mas a prateleira ficaria com uns 6 mm de profundidade, abaixo dos 50 mm que o
/// painel exige. A edição é recusada, sem mudar nada, com a frase da peça (sem número de recuo).
#[test]
fn caixa_que_deixa_a_peca_com_poucos_milimetros_e_recusada() {
    let (mut s, m, id) = com_a_peca_selecionada(Papel::PrateleiraRegulavel, 0);
    s.aplicar_no_painel_da_peca(CampoDaPeca::RecuoFrontal, "300")
        .unwrap();
    let antes = s.projeto().clone();
    let passos = s.pode_desfazer();
    let frase = erro_da_peca(s.editar_movel(m, dimensoes(330.0)).unwrap_err());
    assert!(frase.contains("Prateleira regulável"), "{frase}");
    assert!(frase.contains("profundidade/recuo"), "{frase}");
    assert!(frase.contains("painel da peça"), "{frase}");
    assert!(!frase.contains(" mm"), "sem número enganoso: {frase}");
    assert_eq!(*s.projeto(), antes, "a recusa não muda nada");
    assert_eq!(s.pode_desfazer(), passos);
    // Com folga (acima de 50 mm) a mesma peça passa.
    s.editar_movel(m, dimensoes(400.0)).unwrap();
    let f = faixa_y(&chapa_atual(&s, id));
    assert!(f.1 - f.0 >= mm(50.0), "{f:?}");
}

/// A frase da recusa de medida ignorada também fala da peça, sem o "recuo de N mm" calculado
/// (o recuo digitado era 400, não o dy da peça).
#[test]
fn a_frase_da_recusa_nao_traz_numero_de_recuo() {
    let (mut s, m, _) = com_a_peca_selecionada(Papel::LateralEsquerda, 0);
    s.aplicar_no_painel_da_peca(CampoDaPeca::RecuoFrontal, "400")
        .unwrap();
    let frase = erro_da_peca(s.editar_movel(m, dimensoes(350.0)).unwrap_err());
    assert!(frase.contains("Lateral esquerda"), "{frase}");
    assert!(frase.contains("profundidade/recuo"), "{frase}");
    assert!(
        !frase.contains(" mm") && !frase.chars().any(|c| c.is_ascii_digit()),
        "{frase}"
    );
}

// ============================================================ `deixar` só aceita Deslocar (M3)
/// A linha da profundidade com `deixar: Suprimir` (ou qualquer outra mudança) é recusada: o
/// "desfazer" de baixo nível não pode gravar outra coisa no lugar do ajuste.
#[test]
fn remover_ajustes_so_deixa_um_deslocamento() {
    let (mut s, m, id) = com_a_peca_selecionada(Papel::LateralEsquerda, 0);
    s.aplicar_no_painel_da_peca(CampoDaPeca::Profundidade, "500")
        .unwrap();
    let linha = s
        .pecas_do_painel()
        .unwrap()
        .ajustes()
        .iter()
        .find(|l| l.frase.starts_with("Recuada") || l.frase.starts_with("Avançada"))
        .unwrap()
        .clone();
    let antes = s.projeto().clone();
    let passos = s.pode_desfazer();
    for deixar in [
        Mudanca::Suprimir,
        Mudanca::Nota("x".into()),
        Mudanca::Material(material_por_nome(&s, "MDF Madeirado 18")),
    ] {
        let mut ruim = linha.clone();
        ruim.deixar = Some(deixar);
        let erro = s.editar_movel(m, ruim.edicao_de_desfazer()).unwrap_err();
        assert!(erro_da_peca(erro).contains("deslocamento"));
        assert_eq!(*s.projeto(), antes, "a recusa não muda nada");
        assert_eq!(s.pode_desfazer(), passos);
    }
    assert_eq!(ajustes(&s, m).len(), 2);
    // Um `Deslocar` continua valendo.
    let mut boa = linha.clone();
    boa.deixar = Some(Mudanca::Deslocar {
        dx: mm(5.0),
        dy: Medida::ZERO,
        dz: Medida::ZERO,
    });
    s.editar_movel(m, boa.edicao_de_desfazer()).unwrap();
    assert_eq!(ajustes(&s, m).len(), 1);
    assert_eq!(faixa_y(&chapa_atual(&s, id)).0, mm(0.0));
}
