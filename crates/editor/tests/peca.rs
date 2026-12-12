//! O painel da peça (PR C): profundidade, recuos, material e ajustes da peça, gravados como
//! ajustes do móvel, um passo de desfazer por ação.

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
        ligacao: None,
        ferragem_de_canto: None,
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
fn faixa_y(c: &Chapa) -> (Medida, Medida) {
    let caixa = caixa_envolvente(c).unwrap();
    (caixa.min[1], caixa.max[1])
}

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

// ------------------------------------------------------------------ o que o painel mostra

#[test]
fn sem_chapa_da_receita_selecionada_o_painel_fica_fechado() {
    let (mut s, m, _) = com_balcao();
    assert!(s.pecas_do_painel().is_none(), "nada selecionado");
    let (id, _) = peca(&s, m, Papel::Base, 0);
    selecionar(&mut s, m, &[id]);
    assert!(s.pecas_do_painel().is_some());
    s.tecla_esc();
    assert!(s.pecas_do_painel().is_none(), "fora do contexto do móvel");
}

#[test]
fn o_painel_mostra_a_lateral_com_as_medidas_e_o_material() {
    let (mut s, m, _) = com_balcao();
    let (id, lateral) = peca(&s, m, Papel::LateralEsquerda, 0);
    selecionar(&mut s, m, &[id]);
    let p = s.pecas_do_painel().unwrap();
    assert_eq!(p.movel, m);
    assert_eq!(p.quantas(), 1);
    assert_eq!(p.titulo, "Lateral esquerda");
    let u = p.principal();
    assert_eq!(
        (u.comprimento, u.largura, u.espessura),
        (mm(720.0), mm(560.0), mm(18.0))
    );
    assert_eq!(u.material, lateral.material);
    assert_eq!(u.nome_do_material, "MDF Branco 18");
    assert_eq!(p.profundidade, Comum::Igual(mm(560.0)));
    assert_eq!(p.recuo_frontal, Comum::Igual(Medida::ZERO));
    assert_eq!(p.recuo_do_fundo, Comum::Igual(Medida::ZERO));
    assert_eq!(p.espessura, Comum::Igual(mm(18.0)));
    assert!(p.ajustes().is_empty() && !p.tem_ajuste);
    assert!(u.motivo_sem_profundidade.is_none());
    // A lista de materiais traz só as chapas (as três do catálogo, não a fita).
    let nomes: Vec<&str> = p.materiais.iter().map(|x| x.nome.as_str()).collect();
    assert!(
        nomes.contains(&"MDF Branco 18") && !nomes.contains(&"Fita branca"),
        "{nomes:?}"
    );
}

#[test]
fn o_painel_mostra_o_recuo_real_que_o_motor_ja_deu_a_prateleira() {
    let (mut s, m, _) = com_balcao();
    let (id, prateleira) = peca(&s, m, Papel::PrateleiraRegulavel, 0);
    selecionar(&mut s, m, &[id]);
    let p = s.pecas_do_painel().unwrap();
    let (frente, fundo) = faixa_y(&prateleira);
    assert_eq!(p.recuo_frontal, Comum::Igual(frente));
    assert_eq!(p.recuo_do_fundo, Comum::Igual(mm(560.0) - fundo));
    assert_eq!(p.profundidade, Comum::Igual(fundo - frente));
    assert!(frente > Medida::ZERO, "o motor recua a prateleira");
    assert_eq!(p.titulo, "Prateleira regulável 1 (nó 1)");
}

#[test]
fn porta_fundo_e_rodape_nao_tem_profundidade() {
    let (mut s, m, _) = com_balcao();
    for papel in [Papel::Porta, Papel::Fundo, Papel::Rodape] {
        let (id, _) = peca(&s, m, papel.clone(), 0);
        selecionar(&mut s, m, &[id]);
        let p = s.pecas_do_painel().unwrap();
        assert_eq!(p.profundidade, Comum::NaoSeAplica, "{papel:?}");
        assert!(p.principal().motivo_sem_profundidade.is_some(), "{papel:?}");
        let erro = s
            .aplicar_no_painel_da_peca(CampoDaPeca::Profundidade, "100")
            .unwrap_err();
        assert!(
            erro_da_peca(erro).starts_with("esta peça não tem profundidade"),
            "{papel:?}"
        );
    }
    assert!(ajustes(&s, m).is_empty());
}

// ------------------------------------------------------------------ gravar

#[test]
fn profundidade_da_lateral_segura_o_fundo_e_a_frente_anda() {
    let (mut s, m, id) = com_a_peca_selecionada(Papel::LateralEsquerda, 0);
    let antes = s.projeto().clone();
    let r = s
        .aplicar_no_painel_da_peca(CampoDaPeca::Profundidade, "50cm")
        .unwrap();
    assert!(r.mudou && r.aplicadas == 1 && r.puladas == 0);
    // O fundo da lateral continua em 560; a frente foi para 60.
    assert_eq!(faixa_y(&chapa_atual(&s, id)), (mm(60.0), mm(560.0)));
    assert_eq!(chapa_atual(&s, id).largura, mm(500.0));
    // Gravado como Somar no campo que cai em Y (a largura) e Deslocar só em Y.
    let a = ajustes(&s, m);
    let k = Alvo::Chapa(Chave::nova(0, Papel::LateralEsquerda, 0));
    assert_eq!(
        a,
        vec![
            Ajuste {
                alvo: k.clone(),
                mudanca: Mudanca::Medida {
                    campo: Campo::Largura,
                    valor: Valor::Somar(mm(-60.0))
                }
            },
            Ajuste {
                alvo: k,
                mudanca: Mudanca::Deslocar {
                    dx: Medida::ZERO,
                    dy: mm(60.0),
                    dz: Medida::ZERO
                }
            },
        ]
    );
    // Um passo de desfazer, que devolve o projeto exato.
    s.desfazer().unwrap();
    assert_eq!(*s.projeto(), antes);
    s.refazer().unwrap();
    assert_eq!(faixa_y(&chapa_atual(&s, id)), (mm(60.0), mm(560.0)));
}

#[test]
fn recuo_frontal_segura_o_fundo_e_recuo_do_fundo_segura_a_frente() {
    let (mut s, _m, id) = com_a_peca_selecionada(Papel::PrateleiraRegulavel, 0);
    let (f0, b0) = faixa_y(&chapa_atual(&s, id));
    s.aplicar_no_painel_da_peca(CampoDaPeca::RecuoFrontal, "50")
        .unwrap();
    assert_eq!(faixa_y(&chapa_atual(&s, id)), (mm(50.0), b0));
    s.aplicar_no_painel_da_peca(CampoDaPeca::RecuoDoFundo, "30")
        .unwrap();
    assert_eq!(faixa_y(&chapa_atual(&s, id)), (mm(50.0), mm(530.0)));
    // O painel devolve o que foi digitado.
    let p = s.pecas_do_painel().unwrap();
    assert_eq!(p.recuo_frontal, Comum::Igual(mm(50.0)));
    assert_eq!(p.recuo_do_fundo, Comum::Igual(mm(30.0)));
    assert_eq!(p.profundidade, Comum::Igual(mm(480.0)));
    assert!(p.tem_ajuste);
    let _ = f0;
}

#[test]
fn o_painel_substitui_nunca_empilha() {
    let (mut s, m, id) = com_a_peca_selecionada(Papel::LateralEsquerda, 0);
    s.aplicar_no_painel_da_peca(CampoDaPeca::Profundidade, "500")
        .unwrap();
    s.aplicar_no_painel_da_peca(CampoDaPeca::Profundidade, "400")
        .unwrap();
    s.aplicar_no_painel_da_peca(CampoDaPeca::RecuoDoFundo, "10")
        .unwrap();
    // Uma Medida e um Deslocar, qualquer que seja o número de edições.
    assert_eq!(ajustes(&s, m).len(), 2, "{:?}", ajustes(&s, m));
    // Frente 150 (fundo parado em 560 -> 550 depois do recuo do fundo, frente segue em 160).
    assert_eq!(faixa_y(&chapa_atual(&s, id)), (mm(160.0), mm(550.0)));
}

#[test]
fn voltar_exatamente_ao_calculado_remove_os_ajustes_de_medida() {
    let (mut s, m, id) = com_a_peca_selecionada(Papel::LateralEsquerda, 0);
    s.aplicar_no_painel_da_peca(CampoDaPeca::Profundidade, "500")
        .unwrap();
    assert!(!ajustes(&s, m).is_empty());
    s.aplicar_no_painel_da_peca(CampoDaPeca::Profundidade, "56cm")
        .unwrap();
    assert!(ajustes(&s, m).is_empty(), "peça desmarcada");
    assert_eq!(faixa_y(&chapa_atual(&s, id)), (Medida::ZERO, mm(560.0)));
    assert!(s.chapas_ajustadas(m).is_empty());
}

#[test]
fn pedido_que_ja_e_o_estado_da_peca_nao_gera_passo() {
    let (mut s, _m, _id) = com_a_peca_selecionada(Papel::LateralEsquerda, 0);
    let antes = s.projeto().clone();
    let r = s
        .aplicar_no_painel_da_peca(CampoDaPeca::Profundidade, "560")
        .unwrap();
    assert!(!r.mudou && r.aplicadas == 1);
    assert_eq!(*s.projeto(), antes);
    // E o passo de desfazer que sobra é o da inserção do móvel, não um passo vazio.
    assert!(s.desfazer().is_some());
    assert_ne!(*s.projeto(), antes);
}

#[test]
fn a_intencao_acompanha_o_movel_quando_a_caixa_muda_de_profundidade() {
    let (mut s, m, id) = com_a_peca_selecionada(Papel::LateralEsquerda, 0);
    s.aplicar_no_painel_da_peca(CampoDaPeca::RecuoFrontal, "60")
        .unwrap();
    assert_eq!(faixa_y(&chapa_atual(&s, id)), (mm(60.0), mm(560.0)));
    // A caixa fica mais funda: o recuo de 60 mm na frente é mantido (a lateral acompanha).
    s.editar_movel(
        m,
        EdicaoDoMovel::Dimensoes {
            trecho: 0,
            largura: None,
            altura: None,
            profundidade: Some(mm(600.0)),
        },
    )
    .unwrap();
    assert_eq!(faixa_y(&chapa_atual(&s, id)), (mm(60.0), mm(600.0)));
    let p = s.pecas_do_painel().unwrap();
    assert_eq!(p.recuo_frontal, Comum::Igual(mm(60.0)));
    assert_eq!(p.profundidade, Comum::Igual(mm(540.0)));
    // A direita, que não foi ajustada, acompanhou a caixa inteira.
    let (_, direita) = peca(&s, m, Papel::LateralDireita, 0);
    assert_eq!(faixa_y(&direita), (Medida::ZERO, mm(600.0)));
}

#[test]
fn peca_espelhada_a_direita_fica_igual_a_esquerda() {
    let (mut s, m, _) = com_balcao();
    let (e, _) = peca(&s, m, Papel::LateralEsquerda, 0);
    let (d, _) = peca(&s, m, Papel::LateralDireita, 0);
    for id in [e, d] {
        selecionar(&mut s, m, &[id]);
        s.aplicar_no_painel_da_peca(CampoDaPeca::Profundidade, "500")
            .unwrap();
    }
    assert_eq!(faixa_y(&chapa_atual(&s, e)), (mm(60.0), mm(560.0)));
    assert_eq!(faixa_y(&chapa_atual(&s, d)), (mm(60.0), mm(560.0)));
    // O comprimento (a altura da lateral) não foi mexido.
    assert_eq!(chapa_atual(&s, d).comprimento, mm(720.0));
    assert_eq!(s.chapas_ajustadas(m).len(), 2);
}

/// Uma peça que cresce para a **frente** (a medida local aponta para −Y, como a lateral direita
/// da gaveta) mantém a face de trás parada: o sinal vem da orientação da chapa calculada.
#[test]
fn medida_que_cresce_para_a_frente_segura_a_face_de_tras() {
    use chapas::geometria::{ChapaNoEspaco, Eixo};
    use editor::MedidasEmY;
    let mut s = Sessao::nova();
    let m = s
        .inserir_movel_de_partida(&pedido(PontoDePartida::Gaveteiro), &catalogo())
        .unwrap();
    let (id, lateral) = s
        .projeto()
        .chapas_do_movel(m)
        .find(|(_, c)| {
            c.papel == Papel::LateralGaveta
                && ChapaNoEspaco::de_chapa(c)
                    .unwrap()
                    .orientacao
                    .local_no_eixo(Eixo::Y)
                    == (0, false)
        })
        .map(|(id, c)| (id, c.clone()))
        .expect("lateral de gaveta com +local para a frente");
    let (frente, fundo) = faixa_y(&lateral);
    let y = MedidasEmY {
        campo: Campo::Comprimento,
        cresce_para_o_fundo: false,
        calculada: (frente, fundo),
        real: (frente, fundo),
        plano: (Medida::ZERO, mm(560.0)),
    };
    // Quer a frente 30 mm mais para trás, o fundo parado: só a medida muda.
    let (delta, dy) = y.mudancas_para(frente + mm(30.0), fundo);
    assert_eq!((delta, dy), (Some(mm(-30.0)), None));
    // Quer o fundo 10 mm mais para a frente: a medida e o deslocamento.
    let (delta, dy) = y.mudancas_para(frente, fundo - mm(10.0));
    assert_eq!((delta, dy), (Some(mm(-10.0)), Some(mm(-10.0))));
    // O motor de verdade confirma: aplica esses ajustes e mede.
    let mut movel = s.projeto().obter(m).unwrap().clone();
    let alvo = Alvo::Chapa(chave_da(&lateral));
    movel.ajustes.push(Ajuste {
        alvo: alvo.clone(),
        mudanca: Mudanca::Medida {
            campo: Campo::Comprimento,
            valor: Valor::Somar(mm(-10.0)),
        },
    });
    movel.ajustes.push(Ajuste {
        alvo,
        mudanca: Mudanca::Deslocar {
            dx: Medida::ZERO,
            dy: mm(-10.0),
            dz: Medida::ZERO,
        },
    });
    let mut p = s.projeto().clone();
    p.transacao("ajuste", |tx| {
        tx.substituir(m, movel)?;
        Ok(())
    })
    .unwrap();
    chapas::recalcular_movel(&mut p, m, &mut chapas::IdsAleatorios).unwrap();
    let depois = p.obter(id).unwrap();
    assert_eq!(faixa_y(depois), (frente, fundo - mm(10.0)));
}

// ------------------------------------------------------------------ recusas

#[test]
fn recusas_com_frase_sem_mudar_nada() {
    let (mut s, _m, _) = com_a_peca_selecionada(Papel::PrateleiraRegulavel, 0);
    let antes = s.projeto().clone();
    let casos = [
        (CampoDaPeca::Profundidade, "0", "maior que zero"),
        (CampoDaPeca::Profundidade, "-10", "maior que zero"),
        (CampoDaPeca::Profundidade, "4cm", "o mínimo é"),
        (
            CampoDaPeca::Profundidade,
            "70cm",
            "passa da profundidade da caixa",
        ),
        (CampoDaPeca::RecuoFrontal, "-5", "negativo"),
        (
            CampoDaPeca::RecuoFrontal,
            "60cm",
            "passa a profundidade da caixa",
        ),
        (CampoDaPeca::RecuoDoFundo, "53cm", "o mínimo é"),
        (
            CampoDaPeca::RecuoDoFundo,
            "55cm",
            "passa a profundidade da caixa",
        ),
        (CampoDaPeca::RecuoDoFundo, "abc", "Medida não entendida"),
        (CampoDaPeca::Profundidade, "", "Digite uma medida"),
    ];
    for (campo, texto, trecho) in casos {
        let erro = s.aplicar_no_painel_da_peca(campo, texto).unwrap_err();
        let frase = erro_da_peca(erro);
        assert!(frase.contains(trecho), "{campo:?} {texto:?}: {frase}");
        assert!(
            s.mensagem().starts_with("Não foi possível mudar a peça"),
            "{}",
            s.mensagem()
        );
        assert_eq!(*s.projeto(), antes, "{campo:?} {texto:?}");
    }
}

#[test]
fn recuos_somados_que_passam_a_caixa_dizem_os_dois_valores() {
    let (mut s, _m, _) = com_a_peca_selecionada(Papel::LateralEsquerda, 0);
    s.aplicar_no_painel_da_peca(CampoDaPeca::RecuoDoFundo, "300")
        .unwrap();
    let erro = s
        .aplicar_no_painel_da_peca(CampoDaPeca::RecuoFrontal, "300")
        .unwrap_err();
    let frase = erro_da_peca(erro);
    assert!(
        frase.contains("o recuo frontal de 300 mm somado ao recuo do fundo de 300 mm passa a profundidade da caixa (560 mm)"),
        "{frase}"
    );
}

#[test]
fn material_que_nao_e_chapa_e_recusado() {
    let (mut s, _m, _) = com_a_peca_selecionada(Papel::Base, 0);
    let fita = material_por_nome(&s, "Fita branca");
    let antes = s.projeto().clone();
    let erro = s.trocar_material_da_peca(fita).unwrap_err();
    assert!(erro_da_peca(erro).contains("não é uma chapa"));
    assert_eq!(*s.projeto(), antes);
    // O mesmo recusa na edição de baixo nível: nunca grava ajuste de material de fita.
    let (_, base) = peca(
        &s,
        s.projeto().moveis().iter().next().unwrap().0,
        Papel::Base,
        0,
    );
    let erro = s
        .editar_movel(
            base.movel,
            EdicaoDoMovel::AjustesDaPeca {
                alvo: chave_da(&base),
                naturezas: vec![NaturezaDeAjuste::Material],
                novos: vec![Mudanca::Material(fita)],
            },
        )
        .unwrap_err();
    assert!(erro_da_peca(erro).contains("não é uma chapa"));
    assert_eq!(*s.projeto(), antes);
}

#[test]
fn a_edicao_de_baixo_nivel_recusa_natureza_que_nao_e_do_painel() {
    let (mut s, m, id) = com_a_peca_selecionada(Papel::Base, 0);
    let antes = s.projeto().clone();
    let alvo = chave_da(&chapa_atual(&s, id));
    let nota = || Mudanca::Nota("x".into());
    for edicao in [
        EdicaoDoMovel::AjustesDaPeca {
            alvo: alvo.clone(),
            naturezas: vec![NaturezaDeAjuste::Material],
            novos: vec![nota()],
        },
        EdicaoDoMovel::AjustesDaPeca {
            alvo: alvo.clone(),
            naturezas: vec![NaturezaDeAjuste::Deslocar],
            novos: vec![
                Mudanca::Deslocar {
                    dx: Medida::ZERO,
                    dy: mm(1.0),
                    dz: Medida::ZERO,
                },
                Mudanca::Deslocar {
                    dx: Medida::ZERO,
                    dy: mm(2.0),
                    dz: Medida::ZERO,
                },
            ],
        },
        EdicaoDoMovel::RemoverAjustes {
            alvo: alvo.clone(),
            esperados: vec![(
                0,
                Ajuste {
                    alvo: Alvo::Chapa(alvo.clone()),
                    mudanca: Mudanca::Suprimir,
                },
            )],
            deixar: None,
        },
        EdicaoDoMovel::RemoverAjustes {
            alvo: alvo.clone(),
            esperados: vec![],
            deixar: None,
        },
        EdicaoDoMovel::RemoverAjustesOrfaos,
        EdicaoDoMovel::LoteDeAjustes(vec![]),
        EdicaoDoMovel::LoteDeAjustes(vec![EdicaoDoMovel::RemoverAjustesOrfaos]),
        EdicaoDoMovel::LoteDeAjustes(vec![EdicaoDoMovel::Recalcular]),
    ] {
        assert!(s.editar_movel(m, edicao.clone()).is_err(), "{edicao:?}");
        assert_eq!(*s.projeto(), antes, "{edicao:?}");
    }
}

// ------------------------------------------------------------------ material

#[test]
fn trocar_o_material_grava_um_ajuste_e_a_espessura_vem_do_material() {
    let (mut s, m, id) = com_a_peca_selecionada(Papel::Base, 0);
    let fino = material_por_nome(&s, "MDF Branco 6");
    let antes = s.projeto().clone();
    let r = s.trocar_material_da_peca(fino).unwrap();
    assert!(r.mudou);
    // Base é da estrutura e a espessura mudou: o aviso das vizinhas.
    assert!(
        r.aviso
            .as_deref()
            .unwrap()
            .contains("vizinhas não acompanham"),
        "{:?}",
        r.aviso
    );
    let c = chapa_atual(&s, id);
    assert_eq!((c.material, c.espessura), (fino, mm(6.0)));
    // Nenhum ajuste de espessura solto: só o de material.
    assert_eq!(
        ajustes(&s, m),
        vec![Ajuste {
            alvo: Alvo::Chapa(chave_da(&c)),
            mudanca: Mudanca::Material(fino)
        }]
    );
    let p = s.pecas_do_painel().unwrap();
    assert_eq!(p.principal().ajustes.len(), 1);
    assert_eq!(
        p.principal().ajustes[0].frase,
        "Material trocado para MDF Branco 6"
    );
    assert!(p.aviso_de_espessura.is_some());
    assert_eq!(p.espessura, Comum::Igual(mm(6.0)));
    // Voltar ao material do calculado tira o ajuste (nada empilhado).
    let normal = material_por_nome(&s, "MDF Branco 18");
    s.trocar_material_da_peca(normal).unwrap();
    assert!(ajustes(&s, m).is_empty());
    s.desfazer().unwrap();
    s.desfazer().unwrap();
    assert_eq!(*s.projeto(), antes);
}

#[test]
fn copiar_e_colar_material_usa_a_area_da_sessao() {
    let (mut s, m, _) = com_balcao();
    let (base, _) = peca(&s, m, Papel::Base, 0);
    let (porta, _) = peca(&s, m, Papel::Porta, 0);
    let (porta1, _) = peca(&s, m, Papel::Porta, 1);
    // Colar sem copiar: recusa com frase.
    selecionar(&mut s, m, &[base]);
    let erro = s.colar_material().unwrap_err();
    assert!(erro_da_peca(erro).contains("nenhum material copiado"));
    // Copia o madeirado da porta e cola na base: um passo.
    selecionar(&mut s, m, &[porta]);
    let madeirado = s.copiar_material_da_peca().unwrap();
    assert_eq!(s.material_copiado(), Some(madeirado));
    assert!(
        s.mensagem().contains("MDF Madeirado 18"),
        "{}",
        s.mensagem()
    );
    selecionar(&mut s, m, &[base]);
    let r = s.colar_material().unwrap();
    assert!(r.mudou);
    assert_eq!(chapa_atual(&s, base).material, madeirado);
    // Mesma espessura (18): sem aviso de vizinhas.
    assert!(r.aviso.is_none(), "{:?}", r.aviso);
    // Colar numa seleção de várias: todas, num passo. A porta 0 já tem o material (sem
    // mudança); a 1 também; a base já foi: nada a gravar.
    selecionar(&mut s, m, &[base, porta, porta1]);
    let r = s.colar_material().unwrap();
    assert!(!r.mudou && r.aplicadas == 3);
    let (lat, _) = peca(&s, m, Papel::LateralEsquerda, 0);
    let (tampo_ou_travessa, _) = peca(&s, m, Papel::TravessaFrontal, 0);
    selecionar(&mut s, m, &[base, lat, tampo_ou_travessa]);
    let passos_antes = s.projeto().clone();
    let r = s.colar_material().unwrap();
    assert!(r.mudou && r.aplicadas == 3);
    assert_eq!(ajustes(&s, m).len(), 3);
    // Um passo só.
    assert_eq!(s.desfazer().unwrap(), "Mudar material de 2 peças de Balcão");
    assert_eq!(*s.projeto(), passos_antes);
}

// ------------------------------------------------------------------ várias peças

#[test]
fn aplicar_as_selecionadas_pula_a_peca_sem_o_campo_e_conta_um_passo() {
    let (mut s, m, _) = com_balcao();
    let (lat, _) = peca(&s, m, Papel::LateralEsquerda, 0);
    let (dir, _) = peca(&s, m, Papel::LateralDireita, 0);
    let (prat, _) = peca(&s, m, Papel::PrateleiraRegulavel, 0);
    let (porta, _) = peca(&s, m, Papel::Porta, 0);
    let (fundo, _) = peca(&s, m, Papel::Fundo, 0);
    selecionar(&mut s, m, &[lat, dir, prat, porta, fundo]);
    let p = s.pecas_do_painel().unwrap();
    assert_eq!(p.titulo, "5 peças");
    assert_eq!(
        p.texto_de_aplicar_as_selecionadas(),
        "Aplicar às selecionadas (5)"
    );
    // Os valores divergem entre as que têm profundidade.
    assert_eq!(p.profundidade, Comum::Diverge);
    assert_eq!(p.material, Comum::Diverge);
    assert!(
        p.ajustes().is_empty(),
        "com várias, a lista é da principal só quando há uma"
    );
    let antes = s.projeto().clone();
    let r = s
        .aplicar_as_selecionadas_do_painel(PedidoDoPainel::Campo(
            CampoDaPeca::RecuoFrontal,
            "40".into(),
        ))
        .unwrap();
    assert_eq!((r.aplicadas, r.puladas), (3, 2));
    assert_eq!(
        r.aviso.as_deref(),
        Some("2 de 5 peças não têm recuo frontal; ficaram como estavam")
    );
    assert!(
        s.mensagem().contains("2 de 5 peças não têm recuo frontal"),
        "{}",
        s.mensagem()
    );
    for id in [lat, dir, prat] {
        assert_eq!(faixa_y(&chapa_atual(&s, id)).0, mm(40.0));
    }
    assert_eq!(
        faixa_y(&chapa_atual(&s, porta)),
        faixa_y(&s_chapa(&antes, porta))
    );
    assert_eq!(
        chapa_atual(&s, porta).largura,
        s_chapa(&antes, porta).largura
    );
    // Um passo de desfazer para tudo.
    assert_eq!(s.desfazer().unwrap(), "Mudar medidas de 3 peças de Balcão");
    assert_eq!(*s.projeto(), antes);
    // Agora todas iguais: o campo passa a ter valor comum.
    selecionar(&mut s, m, &[lat, dir]);
    assert_eq!(
        s.pecas_do_painel().unwrap().profundidade,
        Comum::Igual(mm(560.0))
    );
}

fn s_chapa(p: &Projeto, id: Id<Chapa>) -> Chapa {
    p.obter(id).unwrap().clone()
}

#[test]
fn aplicar_as_selecionadas_recusa_tudo_se_uma_nao_cabe() {
    let (mut s, m, _) = com_balcao();
    let (lat, _) = peca(&s, m, Papel::LateralEsquerda, 0);
    let (prat, _) = peca(&s, m, Papel::PrateleiraRegulavel, 0);
    selecionar(&mut s, m, &[lat, prat]);
    let antes = s.projeto().clone();
    // 550 de profundidade cabe na lateral (560) mas não na prateleira, que já tem 20 mm de
    // recuo na frente (o fundo dela fica parado, 535,8, e 535,8 − 550 sairia pela frente).
    let erro = s
        .aplicar_as_selecionadas_do_painel(PedidoDoPainel::Campo(
            CampoDaPeca::Profundidade,
            "55cm".into(),
        ))
        .unwrap_err();
    let frase = erro_da_peca(erro);
    assert!(
        frase.contains("Prateleira regulável") && frase.contains("nada foi mudado"),
        "{frase}"
    );
    assert_eq!(*s.projeto(), antes);
}

#[test]
fn aplicar_a_peca_que_nao_tem_o_campo_em_nenhuma_e_recusado() {
    let (mut s, m, _) = com_balcao();
    let (porta, _) = peca(&s, m, Papel::Porta, 0);
    let (porta1, _) = peca(&s, m, Papel::Porta, 1);
    selecionar(&mut s, m, &[porta, porta1]);
    let erro = s
        .aplicar_as_selecionadas_do_painel(PedidoDoPainel::Campo(
            CampoDaPeca::Profundidade,
            "30".into(),
        ))
        .unwrap_err();
    assert_eq!(erro_da_peca(erro), "nenhuma das 2 peças tem profundidade");
}

// ------------------------------------------------------------------ a lista de ajustes

#[test]
fn lista_de_ajustes_em_frases_com_desfazer_individual_e_voltar_ao_calculado() {
    let (mut s, m, id) = com_a_peca_selecionada(Papel::LateralEsquerda, 0);
    // Ajustes de outros tipos, postos à mão: o painel não os toca.
    let alvo = Alvo::Chapa(chave_da(&chapa_atual(&s, id)));
    let mut movel = s.projeto().obter(m).unwrap().clone();
    movel.ajustes.push(Ajuste {
        alvo: alvo.clone(),
        mudanca: Mudanca::Nota("furar depois".into()),
    });
    movel.ajustes.push(Ajuste {
        alvo: alvo.clone(),
        mudanca: Mudanca::Medida {
            campo: Campo::Comprimento,
            valor: Valor::Somar(mm(-10.0)),
        },
    });
    s = com_movel_trocado(&s, m, movel);
    selecionar(&mut s, m, &[id]);
    s.aplicar_no_painel_da_peca(CampoDaPeca::Profundidade, "540")
        .unwrap();
    s.trocar_material_da_peca(material_por_nome(&s, "MDF Madeirado 18"))
        .unwrap();
    let p = s.pecas_do_painel().unwrap();
    let frases: Vec<&str> = p.ajustes().iter().map(|a| a.frase.as_str()).collect();
    assert_eq!(
        frases,
        [
            "Nota: furar depois",
            "Comprimento 10 mm menor",
            "Recuada 20 mm na frente (profundidade 20 mm menor)",
            "Material trocado para MDF Madeirado 18",
        ]
    );
    // A medida do comprimento (outro campo) e a nota seguem intocadas depois da edição da
    // profundidade.
    assert_eq!(chapa_atual(&s, id).comprimento, mm(710.0));
    // A linha da profundidade junta a medida e o deslocamento: desfazer tira os dois num passo.
    let linha = p.ajustes()[2].clone();
    assert_eq!(linha.indices.len(), 2);
    let antes = s.projeto().clone();
    s.desfazer_ajuste(&linha).unwrap();
    assert_eq!(faixa_y(&chapa_atual(&s, id)), (Medida::ZERO, mm(560.0)));
    assert_eq!(s.pecas_do_painel().unwrap().principal().ajustes.len(), 3);
    s.desfazer().unwrap();
    assert_eq!(*s.projeto(), antes);
    s.refazer().unwrap();
    // Linha velha (a lista mudou): recusa sem mudar nada.
    let antes = s.projeto().clone();
    let mut velha = linha.clone();
    velha.indices = vec![40];
    let erro = s.desfazer_ajuste(&velha).unwrap_err();
    assert!(erro_da_peca(erro).contains("a lista de ajustes mudou"));
    assert_eq!(*s.projeto(), antes);
    // Voltar ao calculado: todos os ajustes da peça, um passo.
    s.voltar_ao_calculado().unwrap();
    assert!(ajustes(&s, m).is_empty());
    let c = chapa_atual(&s, id);
    assert_eq!((c.comprimento, c.largura), (mm(720.0), mm(560.0)));
    assert_eq!(s.desfazer().unwrap(), "Voltar peça ao calculado em Balcão");
    assert_eq!(*s.projeto(), antes);
    // Sem ajuste, voltar ao calculado diz isso.
    s.voltar_ao_calculado().unwrap();
    let erro = s.voltar_ao_calculado().unwrap_err();
    assert!(erro_da_peca(erro).contains("já está como a receita a calcula"));
}

#[test]
fn deslocamento_em_x_e_z_feito_a_mao_sobrevive_a_edicao_da_profundidade() {
    let (mut s, m, id) = com_a_peca_selecionada(Papel::PrateleiraRegulavel, 0);
    let alvo = Alvo::Chapa(chave_da(&chapa_atual(&s, id)));
    let mut movel = s.projeto().obter(m).unwrap().clone();
    movel.ajustes.push(Ajuste {
        alvo: alvo.clone(),
        mudanca: Mudanca::Deslocar {
            dx: mm(5.0),
            dy: Medida::ZERO,
            dz: mm(-3.0),
        },
    });
    s = com_movel_trocado(&s, m, movel);
    selecionar(&mut s, m, &[id]);
    s.aplicar_no_painel_da_peca(CampoDaPeca::RecuoFrontal, "60")
        .unwrap();
    let desloca: Vec<Mudanca> = ajustes(&s, m)
        .into_iter()
        .map(|a| a.mudanca)
        .filter(|x| matches!(x, Mudanca::Deslocar { .. }))
        .collect();
    assert_eq!(
        desloca,
        vec![Mudanca::Deslocar {
            dx: mm(5.0),
            dy: mm(40.0),
            dz: mm(-3.0)
        }]
    );
}

// ------------------------------------------------------------------ trecho B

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

#[test]
fn trecho_b_usa_os_planos_da_caixa_dele() {
    let (mut s, m) = com_dois_trechos_de_profundidades_diferentes();
    let (la, _) = peca_do_trecho(&s, m, 0, Papel::LateralEsquerda, 0);
    let (lb, lateral_b) = peca_do_trecho(&s, m, 1, Papel::LateralEsquerda, 0);
    assert_eq!(
        faixa_y(&no_sistema_do_trecho(&s, m, &lateral_b)),
        (Medida::ZERO, mm(400.0))
    );
    selecionar(&mut s, m, &[lb]);
    let p = s.pecas_do_painel().unwrap();
    assert_eq!(p.titulo, "Lateral esquerda — trecho B");
    assert_eq!(p.profundidade, Comum::Igual(mm(400.0)));
    s.aplicar_no_painel_da_peca(CampoDaPeca::RecuoDoFundo, "30")
        .unwrap();
    assert_eq!(
        faixa_y(&no_sistema_do_trecho(&s, m, &chapa_atual(&s, lb))),
        (Medida::ZERO, mm(370.0))
    );
    // O ajuste é do B: a lateral do A segue inteira.
    assert_eq!(faixa_y(&chapa_atual(&s, la)), (Medida::ZERO, mm(560.0)));
    let k = ajustes(&s, m)[0].alvo.clone();
    assert_eq!(k, Alvo::Chapa(chave_da(&lateral_b)));
    // Recusa pela caixa do B (400), não pela do A (560).
    let erro = s
        .aplicar_no_painel_da_peca(CampoDaPeca::Profundidade, "45cm")
        .unwrap_err();
    assert!(erro_da_peca(erro).contains("(400 mm)"));
    // A e B juntos num lote.
    selecionar(&mut s, m, &[la, lb]);
    let r = s
        .aplicar_as_selecionadas_do_painel(PedidoDoPainel::Campo(
            CampoDaPeca::RecuoFrontal,
            "10".into(),
        ))
        .unwrap();
    assert_eq!(r.aplicadas, 2);
    assert_eq!(faixa_y(&chapa_atual(&s, la)).0, mm(10.0));
    assert_eq!(
        faixa_y(&no_sistema_do_trecho(&s, m, &chapa_atual(&s, lb))),
        (mm(10.0), mm(370.0))
    );
}

// ------------------------------------------------------------------ gravar e abrir

#[test]
fn o_ajuste_sobrevive_a_gravar_e_abrir() {
    let (mut s, m, id) = com_a_peca_selecionada(Papel::LateralEsquerda, 0);
    s.aplicar_no_painel_da_peca(CampoDaPeca::Profundidade, "500")
        .unwrap();
    s.trocar_material_da_peca(material_por_nome(&s, "MDF Madeirado 18"))
        .unwrap();
    // O que o `.axarq` guarda do projeto, ida e volta pelo JSON do modelo.
    let json = serde_json::to_string(s.projeto()).unwrap();
    let lido: Projeto = serde_json::from_str(&json).unwrap();
    assert_eq!(lido.obter(m).unwrap().ajustes, ajustes(&s, m));
    let (mut s2, _) = Sessao::de_arquivo(lido, &Default::default());
    selecionar(&mut s2, m, &[id]);
    let p = s2.pecas_do_painel().unwrap();
    assert_eq!(p.profundidade, Comum::Igual(mm(500.0)));
    assert_eq!(p.principal().ajustes.len(), 2);
    assert_eq!(chapa_atual(&s2, id).largura, mm(500.0));
    // E segue editável: voltar a 560 limpa a medida e deixa o material.
    s2.aplicar_no_painel_da_peca(CampoDaPeca::Profundidade, "560")
        .unwrap();
    assert_eq!(ajustes(&s2, m).len(), 1);
}

// ------------------------------------------------------------------ marca e órfãos

#[test]
fn peca_ajustada_e_marcada_e_o_ajuste_de_peca_que_some_fica_orfao() {
    let (mut s, m, id) = com_a_peca_selecionada(Papel::PrateleiraRegulavel, 0);
    assert!(s.chapas_ajustadas(m).is_empty());
    s.aplicar_no_painel_da_peca(CampoDaPeca::RecuoFrontal, "50")
        .unwrap();
    assert_eq!(s.chapas_ajustadas(m), vec![id]);
    assert!(s.ajustes_orfaos_do_movel(m).is_empty());
    // A prateleira some da receita: o ajuste fica guardado, órfão, e é listado.
    let no_do_vao = s.parametros_do_movel(m).unwrap().vaos[0].no;
    s.editar_movel(
        m,
        EdicaoDoMovel::Prateleiras {
            no: no_do_vao,
            quantidade: 0,
        },
    )
    .unwrap();
    assert!(s.projeto().obter(id).is_none());
    assert_eq!(ajustes(&s, m).len(), 2, "o ajuste continua guardado");
    assert!(s.chapas_ajustadas(m).is_empty());
    let orfaos = s.ajustes_orfaos_do_movel(m);
    assert_eq!(orfaos.len(), 2);
    assert!(
        orfaos[0]
            .frase
            .contains("órfão: chapa «nó 1 / prateleira regulável / 0»"),
        "{}",
        orfaos[0].frase
    );
    assert_eq!(s.parametros_do_movel(m).unwrap().ajustes_manuais, 2);
    // Apagar os órfãos: um passo, que o desfazer devolve.
    let antes = s.projeto().clone();
    s.apagar_ajustes_orfaos(m).unwrap();
    assert!(ajustes(&s, m).is_empty());
    assert!(s.ajustes_orfaos_do_movel(m).is_empty());
    let erro = s.apagar_ajustes_orfaos(m).unwrap_err();
    assert!(erro_da_peca(erro).contains("não tem ajustes órfãos"));
    s.desfazer().unwrap();
    assert_eq!(*s.projeto(), antes);
    // Uma prateleira nova leva número de nó novo (nó nunca é reaproveitado): o ajuste segue
    // órfão. A peça só volta com a mesma chave, por exemplo desfazendo a remoção.
    s.editar_movel(
        m,
        EdicaoDoMovel::Prateleiras {
            no: no_do_vao,
            quantidade: 1,
        },
    )
    .unwrap();
    assert_eq!(s.ajustes_orfaos_do_movel(m).len(), 2);
    s.desfazer().unwrap();
    s.desfazer().unwrap();
    assert!(s.ajustes_orfaos_do_movel(m).is_empty());
    let (_, volta) = peca(&s, m, Papel::PrateleiraRegulavel, 0);
    assert_eq!(faixa_y(&volta).0, mm(50.0));
    assert_eq!(s.chapas_ajustadas(m).len(), 1);
}

#[test]
fn ajuste_orfao_e_listado_e_apagado_sem_tocar_nos_outros() {
    let (mut s, m, id) = com_a_peca_selecionada(Papel::Base, 0);
    s.aplicar_no_painel_da_peca(CampoDaPeca::RecuoFrontal, "20")
        .unwrap();
    let mut movel = s.projeto().obter(m).unwrap().clone();
    movel.ajustes.insert(
        0,
        Ajuste {
            alvo: Alvo::Chapa(Chave::nova(999, Papel::PrateleiraFixa, 0)),
            mudanca: Mudanca::Suprimir,
        },
    );
    s = com_movel_trocado(&s, m, movel);
    selecionar(&mut s, m, &[id]);
    let orfaos = s.ajustes_orfaos_do_movel(m);
    assert_eq!(orfaos.len(), 1);
    assert_eq!(orfaos[0].indice, 0);
    assert!(
        orfaos[0]
            .frase
            .starts_with("Suprimida (órfão: chapa «nó 999"),
        "{}",
        orfaos[0].frase
    );
    s.apagar_ajustes_orfaos(m).unwrap();
    // Só o órfão saiu: os da base ficam.
    assert_eq!(ajustes(&s, m).len(), 2);
    assert_eq!(s.chapas_ajustadas(m), vec![id]);
}

#[test]
fn lote_de_ajustes_so_aceita_ajustes_de_peca() {
    let (mut s, m, id) = com_a_peca_selecionada(Papel::Base, 0);
    let antes = s.projeto().clone();
    let erro = s
        .editar_movel(
            m,
            EdicaoDoMovel::LoteDeAjustes(vec![
                EdicaoDoMovel::RemoverAjustesDaPeca {
                    alvo: chave_da(&chapa_atual(&s, id)),
                },
                EdicaoDoMovel::Nome("x".into()),
            ]),
        )
        .unwrap_err();
    assert_eq!(erro, ErroEdicao::LoteDeAjustesSo { posicao: 2 });
    assert_eq!(*s.projeto(), antes);
    // O lote de vãos segue sem aceitar ajuste.
    let erro = s
        .editar_movel(
            m,
            EdicaoDoMovel::Lote(vec![EdicaoDoMovel::RemoverAjustesOrfaos]),
        )
        .unwrap_err();
    assert_eq!(erro, ErroEdicao::LoteSoDeVaos { posicao: 1 });
}

#[test]
fn movel_livre_nao_tem_painel_de_ajuste() {
    use modelo::{Ambiente, Transformacao};
    let mut projeto = Projeto::novo("livre");
    let (m, _) = projeto
        .transacao("Móvel livre", |tx| {
            let ambiente = tx.inserir(Ambiente {
                codigo: 0,
                nome: "Ambiente 1".into(),
                pe_direito: 2700.0,
                ordem: 0,
                nivel: None,
                etiquetas: vec![],
            });
            Ok(tx.inserir_movel(Movel {
                proximo_numero_peca: 1,
                ambiente,
                nome: "Livre".into(),
                posicao: Transformacao::identidade(),
                receita: None,
                ajustes: vec![],
                encostado_em: None,
                etiquetas: vec![],
                numero: 0,
                bancada: None,
            }))
        })
        .unwrap();
    let mut s = Sessao::com_projeto(projeto);
    s.selecionar_chapa(m, Id::novo());
    assert!(s.pecas_do_painel().is_none());
    let erro = s
        .editar_movel(m, EdicaoDoMovel::RemoverAjustesOrfaos)
        .unwrap_err();
    assert_eq!(erro, ErroEdicao::MovelLivre);
}

/// O painel de peça não refaz as ferragens (fora do escopo): o motor recalcula, e o que não
/// couber (a dobradiça da porta numa lateral recuada) volta como pendência do motor, sem
/// estragar o móvel.
#[test]
fn recuo_que_tira_a_ferragem_do_lugar_volta_como_pendencia_do_motor() {
    let (mut s, m, _) = com_balcao();
    let (lat, _) = peca(&s, m, Papel::LateralEsquerda, 0);
    selecionar(&mut s, m, &[lat]);
    let r = s
        .aplicar_no_painel_da_peca(CampoDaPeca::RecuoFrontal, "40")
        .unwrap();
    assert!(r.mudou);
    assert!(!r.resultado.pendencias().is_empty());
    assert!(
        s.mensagem().contains("pendências do motor"),
        "{}",
        s.mensagem()
    );
    // Desfazer tira a pendência junto: o móvel volta inteiro.
    s.desfazer().unwrap();
    s.projeto().validar().unwrap();
    assert!(ajustes(&s, m).is_empty());
}
