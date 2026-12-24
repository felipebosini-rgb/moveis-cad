//! Detalhamento de marcenaria, M1a (D8, formato 26): cada conteúdo gera a vista vazia com o aviso
//! "ainda não disponível"; trecho que o móvel não tem, chapa de outro móvel e móvel que sumiu saem
//! com o aviso certo; na prancha a vista fica indisponível com o motivo; e a cota ligada a um canto
//! de chapa acompanha o móvel e a chapa, sai solta quando a chapa some e é mantida nas projeções que
//! não valem para ela.

mod comum_prancha;
mod comum_vistas;

use cad2d::prancha::{EstadoDaVista, gerar_vista};
use cad2d::vistas::{
    AvisoDaVista, CodigoDeAviso, ParametrosVista, ProjecaoDaVista, Vista,
    gerar_detalhe_de_marcenaria, religar_cotas,
};
use comum_prancha::*;
use comum_vistas::*;
use modelo::{
    Ambiente, Chapa, ConteudoDaMarcenaria, Cota, Documento2D, Entidade2D, Forma2D, Id, IdQualquer,
    LigacaoObjeto, Medida, Movel, NomeTabela, Projeto, ReferenciaObjeto, TipoCota, TipoDaVista,
    Transformacao, Vetor3D,
};

/// Rotação de 90 graus em torno de Z (linhas da matriz, como em `Transformacao`).
const GIRO_90: [[f64; 3]; 3] = [[0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]];

/// Um ambiente e um móvel de 900 x 600 x 800 sem receita (só o trecho A), na posição dada.
fn com_movel(posicao: Transformacao) -> (Projeto, Id<Movel>) {
    let mut p = Projeto::novo("t");
    let amb: Id<Ambiente> = ambiente(&mut p, "A", None);
    let m = movel(&mut p, amb, "Armário", posicao, (900.0, 600.0, 800.0));
    (p, m)
}

fn gerar(p: &Projeto, m: Id<Movel>, c: ConteudoDaMarcenaria) -> Vista {
    gerar_detalhe_de_marcenaria(p, m, c, &ParametrosVista::default())
}

/// As chapas do móvel, em ordem.
fn chapas_de(p: &Projeto, m: Id<Movel>) -> Vec<Id<Chapa>> {
    p.chapas_do_movel(m).map(|(id, _)| id).collect()
}

/// Ajusta uma chapa: a posição e as três medidas (mm).
fn ajustar_chapa(
    p: &mut Projeto,
    chapa: Id<Chapa>,
    posicao: Transformacao,
    (c, l, e): (f64, f64, f64),
) {
    p.transacao("ajustar chapa", |tx| {
        tx.alterar(chapa, |ch: &mut Chapa| {
            ch.posicao = posicao;
            ch.comprimento = Medida::de_mm(c).unwrap();
            ch.largura = Medida::de_mm(l).unwrap();
            ch.espessura = Medida::de_mm(e).unwrap();
        })
    })
    .expect("ajustar chapa");
}

/// Uma cota linear com a ponta 0 ligada ao canto `canto` (x_max, y_max, z_max) da chapa.
fn cota_ligada_a_chapa(chapa: Id<Chapa>, canto: [bool; 3]) -> Cota {
    let mut c = Cota {
        tipo: TipoCota::Linear,
        estilo: "AX-COTA".into(),
        ponto13: Vetor3D::novo(0.0, 0.0, 0.0),
        ponto14: Vetor3D::novo(0.0, 0.0, 0.0),
        ..Cota::default()
    };
    c.ligacoes[0].objeto = Some(LigacaoObjeto {
        objeto: IdQualquer {
            tabela: NomeTabela::Chapas,
            id: chapa.uuid(),
        },
        referencia: ReferenciaObjeto::Chapa {
            x_max: canto[0],
            y_max: canto[1],
            z_max: canto[2],
        },
        vista: 0,
    });
    c
}

fn documento_com(c: Cota) -> Documento2D {
    let mut d = Documento2D::novo();
    d.modelo.push(Entidade2D::nova(Forma2D::Cota(c)));
    d
}

fn cota_do(d: &Documento2D) -> &Cota {
    match &d.modelo[0].forma {
        Forma2D::Cota(c) => c,
        o => panic!("não é cota: {o:?}"),
    }
}

#[test]
fn cada_conteudo_sai_vazio_com_o_aviso_ainda_nao_disponivel() {
    let (p, m) = com_movel(Transformacao::translacao(0.0, 0.0, 0.0));
    let chapa = chapas_de(&p, m)[0];
    let casos: [(ConteudoDaMarcenaria, &str); 6] = [
        (
            ConteudoDaMarcenaria::Externa,
            "A vista externa do móvel ainda não está disponível nesta versão.",
        ),
        (
            ConteudoDaMarcenaria::Interna { trecho: 0 },
            "A vista interna do móvel ainda não está disponível nesta versão.",
        ),
        (
            ConteudoDaMarcenaria::Corte {
                trecho: 0,
                posicao: None,
            },
            "O corte do móvel ainda não está disponível nesta versão.",
        ),
        (
            ConteudoDaMarcenaria::QuadroDePecas { pagina: 0 },
            "O quadro de peças do móvel ainda não está disponível nesta versão.",
        ),
        (
            ConteudoDaMarcenaria::QuadroDeFerragens { pagina: 0 },
            "O quadro de ferragens do móvel ainda não está disponível nesta versão.",
        ),
        (
            ConteudoDaMarcenaria::FichaDePeca { chapa },
            "A ficha de peça ainda não está disponível nesta versão.",
        ),
    ];
    for (conteudo, texto) in casos {
        let v = gerar(&p, m, conteudo);
        assert!(v.documento.modelo.is_empty(), "{conteudo:?} sai vazio");
        assert_eq!(v.avisos.len(), 1, "{conteudo:?}: {:?}", v.avisos);
        let a: &AvisoDaVista = &v.avisos[0];
        assert_eq!(a.codigo, CodigoDeAviso::AindaNaoDisponivel, "{conteudo:?}");
        assert_eq!(
            a.objeto,
            Some(IdQualquer::de(m)),
            "{conteudo:?}: o aviso aponta o móvel"
        );
        assert_eq!(a.mensagem, texto);
    }
}

#[test]
fn trecho_que_o_movel_nao_tem_sai_com_vista_invalida() {
    // Sem receita o móvel só tem o trecho A (0): o B (1) e o C (2) não existem.
    let (p, m) = com_movel(Transformacao::translacao(0.0, 0.0, 0.0));
    for conteudo in [
        ConteudoDaMarcenaria::Interna { trecho: 1 },
        ConteudoDaMarcenaria::Corte {
            trecho: 2,
            posicao: Some(Medida::de_mm(100.0).unwrap()),
        },
    ] {
        let v = gerar(&p, m, conteudo);
        assert!(v.documento.modelo.is_empty());
        assert_eq!(v.avisos.len(), 1, "{conteudo:?}: {:?}", v.avisos);
        assert_eq!(
            v.avisos[0].codigo,
            CodigoDeAviso::VistaInvalida,
            "{conteudo:?}"
        );
        assert_eq!(v.avisos[0].objeto, Some(IdQualquer::de(m)));
        assert!(
            v.avisos[0].mensagem.contains("trecho"),
            "{}",
            v.avisos[0].mensagem
        );
    }
}

#[test]
fn movel_que_sumiu_sai_com_objeto_inexistente() {
    let (mut p, m) = com_movel(Transformacao::translacao(0.0, 0.0, 0.0));
    p.transacao("remover móvel", |tx| tx.remover_movel_em_cascata(m))
        .expect("remover móvel");
    let v = gerar(&p, m, ConteudoDaMarcenaria::Externa);
    assert!(v.documento.modelo.is_empty());
    assert_eq!(v.avisos.len(), 1);
    assert_eq!(v.avisos[0].codigo, CodigoDeAviso::ObjetoInexistente);
    assert_eq!(v.avisos[0].objeto, Some(IdQualquer::de(m)));
}

#[test]
fn ficha_de_chapa_de_outro_movel_sai_com_objeto_inexistente() {
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    let a = movel_em(&mut p, amb, "A", 0.0, 0.0, (900.0, 600.0, 800.0));
    let b = movel_em(&mut p, amb, "B", 2000.0, 0.0, (900.0, 600.0, 800.0));
    let chapa_de_a = chapas_de(&p, a)[0];
    let de_outro = gerar(
        &p,
        b,
        ConteudoDaMarcenaria::FichaDePeca { chapa: chapa_de_a },
    );
    assert!(de_outro.documento.modelo.is_empty());
    assert_eq!(de_outro.avisos.len(), 1, "{:?}", de_outro.avisos);
    assert_eq!(de_outro.avisos[0].codigo, CodigoDeAviso::ObjetoInexistente);
    assert_eq!(de_outro.avisos[0].objeto, Some(IdQualquer::de(chapa_de_a)));
    // A mesma ficha, na chapa do próprio móvel, passa da conferência e sai com o aviso do conteúdo.
    let do_proprio = gerar(
        &p,
        a,
        ConteudoDaMarcenaria::FichaDePeca { chapa: chapa_de_a },
    );
    assert_eq!(
        do_proprio.avisos[0].codigo,
        CodigoDeAviso::AindaNaoDisponivel
    );
}

#[test]
fn na_prancha_a_vista_de_marcenaria_fica_indisponivel_com_o_motivo() {
    let (mut p, m) = com_movel(Transformacao::translacao(0.0, 0.0, 0.0));
    let v = vista_nova(
        &mut p,
        "Externa de Armário",
        10,
        TipoDaVista::DetalheDeMarcenaria {
            movel: m,
            conteudo: ConteudoDaMarcenaria::Externa,
        },
    );
    let g = gerar_vista(&p, v, Default::default(), &Default::default());
    match &g.estado {
        EstadoDaVista::Indisponivel(motivo) => assert_eq!(
            motivo,
            "A vista externa do móvel ainda não está disponível nesta versão."
        ),
        outro => panic!("a vista deveria estar indisponível: {outro:?}"),
    }
    assert!(g.exibicao.primitivas.is_empty());
}

/// O móvel girado 90 graus em (1000, 500), com a chapa 0 girada 90 graus em (100, 0) dentro dele, de
/// 600 x 400 x 18. O canto de maior X e de maior Y da chapa (`[true, true, false]`) cai, em conta à mão:
/// no sistema do móvel `R90 * (600, 400, 0) + (100, 0, 0) = (-300, 600, 0)`; no ambiente
/// `R90 * (-300, 600, 0) + (1000, 500, 0) = (400, 200, 0)`, com `R90 * (x, y, z) = (-y, x, z)`.
#[test]
fn cota_ligada_ao_canto_de_chapa_girada_cai_no_ponto_calculado_a_mao() {
    let (mut p, m) = com_movel(rot(GIRO_90, [1000.0, 500.0, 0.0]));
    let chapa = chapas_de(&p, m)[0];
    ajustar_chapa(
        &mut p,
        chapa,
        rot(GIRO_90, [100.0, 0.0, 0.0]),
        (600.0, 400.0, 18.0),
    );
    let par = ParametrosVista::default();
    let mut d = documento_com(cota_ligada_a_chapa(chapa, [true, true, false]));
    let avisos = religar_cotas(&p, &mut d, &ProjecaoDaVista::Planta, &par);
    assert!(avisos.is_empty(), "{avisos:?}");
    let c = cota_do(&d);
    assert!(
        (c.ponto13.x - 400.0).abs() < 1e-6 && (c.ponto13.y - 200.0).abs() < 1e-6,
        "ponta em {:?}",
        (c.ponto13.x, c.ponto13.y)
    );

    // Mover o móvel 100 mm em X e 50 mm em Y: a ponta anda junto, e a ligação fica.
    let ligacao = c.ligacoes[0].objeto;
    mover_movel(&mut p, m, 100.0, 50.0);
    let avisos = religar_cotas(&p, &mut d, &ProjecaoDaVista::Planta, &par);
    assert!(avisos.is_empty(), "{avisos:?}");
    let c = cota_do(&d);
    assert!(
        (c.ponto13.x - 500.0).abs() < 1e-6 && (c.ponto13.y - 250.0).abs() < 1e-6,
        "depois de mover, ponta em {:?}",
        (c.ponto13.x, c.ponto13.y)
    );
    assert_eq!(c.ligacoes[0].objeto, ligacao, "a ligação fica");
}

#[test]
fn ligacao_a_chapa_sai_solta_com_aviso_quando_a_chapa_some() {
    let (mut p, m) = com_movel(Transformacao::translacao(0.0, 0.0, 0.0));
    let chapa = chapas_de(&p, m)[0];
    let mut d = documento_com(cota_ligada_a_chapa(chapa, [false, false, false]));
    p.transacao("remover chapa", |tx| tx.remover(chapa).map(|_| ()))
        .expect("remover chapa");
    let avisos = religar_cotas(
        &p,
        &mut d,
        &ProjecaoDaVista::Planta,
        &ParametrosVista::default(),
    );
    assert_eq!(avisos.len(), 1, "{avisos:?}");
    assert_eq!(avisos[0].codigo, CodigoDeAviso::LigacaoSolta);
    assert_eq!(avisos[0].objeto, Some(IdQualquer::de(chapa)));
    assert!(
        cota_do(&d).ligacoes[0].objeto.is_none(),
        "a ponta fica solta"
    );
}

#[test]
fn detalhe_e_marcenaria_mantem_a_ligacao_a_chapa_sem_mexer_na_cota() {
    let (p, m) = com_movel(Transformacao::translacao(0.0, 0.0, 0.0));
    let chapa = chapas_de(&p, m)[0];
    let projecoes = [
        ProjecaoDaVista::Detalhe,
        ProjecaoDaVista::DetalheDeMarcenaria {
            movel: m,
            conteudo: ConteudoDaMarcenaria::Externa,
        },
    ];
    for projecao in projecoes {
        let mut d = documento_com(cota_ligada_a_chapa(chapa, [true, false, true]));
        let antes = cota_do(&d).clone();
        let avisos = religar_cotas(&p, &mut d, &projecao, &ParametrosVista::default());
        assert_eq!(avisos.len(), 1, "{projecao:?}: {avisos:?}");
        assert_eq!(
            avisos[0].codigo,
            CodigoDeAviso::LigacaoNaoAvaliavel,
            "{projecao:?}"
        );
        let depois = cota_do(&d);
        assert_eq!(
            depois.ligacoes[0].objeto, antes.ligacoes[0].objeto,
            "{projecao:?}: ligação mantida"
        );
        assert_eq!(
            depois.ponto13, antes.ponto13,
            "{projecao:?}: a cota não mexe"
        );
    }
}
