//! Detalhamento de marcenaria, M1a (D8, formato 26): cada conteúdo gera a vista vazia com o aviso
//! "ainda não disponível"; trecho que o móvel não tem, chapa de outro móvel e móvel que sumiu saem
//! com o aviso certo; na prancha a vista fica indisponível com o motivo; e a cota ligada a um canto
//! de chapa acompanha o móvel e a chapa, sai solta quando a chapa some e é mantida nas projeções que
//! não valem para ela.

mod comum_prancha;
mod comum_vistas;

use cad2d::prancha::{EstadoDaVista, gerar_vista};
use cad2d::vistas::{
    AvisoDaVista, CodigoDeAviso, Olhar, ParametrosVista, ProjecaoDaVista, Vista,
    gerar_detalhe_de_marcenaria, religar_cotas,
};
use comum_prancha::*;
use comum_vistas::*;
use modelo::{
    Ambiente, Base, Caixa, Canto, Chapa, Conteudo, ConteudoDaMarcenaria, Cota, Documento2D,
    Entidade2D, Forma2D, Id, IdQualquer, Lado, LigacaoObjeto, Medida, Movel, NomeTabela,
    PadraoConstrutivo, Passa, PontoPlanta, Projeto, Receita, ReferenciaObjeto, Tampo, TipoCota,
    TipoDaVista, TipoDeCanto, Transformacao, Vao, Vetor3D,
};

/// Rotação de 90 graus em torno de Z (linhas da matriz, como em `Transformacao`).
const GIRO_90: [[f64; 3]; 3] = [[0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]];

/// Rotação de 90 graus em torno de Y: `(x, y, z)` vai para `(z, y, -x)`. Põe o Z local da chapa na
/// horizontal (X do móvel) e o X local (o comprimento) na vertical.
const GIRO_Y_90: [[f64; 3]; 3] = [[0.0, 0.0, 1.0], [0.0, 1.0, 0.0], [-1.0, 0.0, 0.0]];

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

/// Um móvel girado 90 graus em torno de Z, em (1000, 500), com a primeira chapa em pé: o comprimento
/// (600, X local) vai para baixo (Z do móvel), a largura (400, Y local) fica em Y e a espessura (18,
/// Z local) vira X do móvel. O ambiente fica no nível de cota `cota_do_nivel`, se houver.
fn movel_com_chapa_em_pe(cota_do_nivel: Option<f64>) -> (Projeto, Id<Movel>, Id<Chapa>) {
    let mut p = Projeto::novo("t");
    let nivel_do_ambiente = cota_do_nivel.map(|cota| nivel(&mut p, "Nível", cota));
    let amb = ambiente(&mut p, "A", nivel_do_ambiente);
    let m = movel(
        &mut p,
        amb,
        "Armário",
        rot(GIRO_90, [1000.0, 500.0, 0.0]),
        (900.0, 600.0, 800.0),
    );
    let chapa = chapas_de(&p, m)[0];
    ajustar_chapa(
        &mut p,
        chapa,
        rot(GIRO_Y_90, [100.0, 50.0, 600.0]),
        (600.0, 400.0, 18.0),
    );
    (p, m, chapa)
}

/// Os oito cantos da chapa em pé de `movel_com_chapa_em_pe`, na Planta (x, y), em conta à mão.
///
/// Um canto da caixa da chapa é `q = (bx, by, bz)`: `bx` é 600 se `x_max` (comprimento), `by` é 400 se
/// `y_max` (largura) e `bz` é 18 se `z_max` (espessura). Na chapa, `R_y90 * q + (100, 50, 600)`, com
/// `R_y90 * q = (bz, by, -bx)`, dá `(bz + 100, by + 50, 600 - bx)`. No móvel, `R_z90 * (a, b, c) =
/// (-b, a, c)` e a translação é `(1000, 500, 0)`, o que dá `(950 - by, 600 + bz, 600 - bx)` no
/// ambiente. Na planta: x = 950 - by (só a largura), y = 600 + bz (só a espessura). O comprimento
/// só mexe na altura.
#[test]
fn chapa_em_pe_os_oito_cantos_caem_na_planta_como_na_conta_a_mao() {
    // [x_max (comprimento), y_max (largura), z_max (espessura)] -> (x, y) na planta.
    let casos: [([bool; 3], (f64, f64)); 8] = [
        ([false, false, false], (950.0, 600.0)),
        ([false, false, true], (950.0, 618.0)),
        ([false, true, false], (550.0, 600.0)),
        ([false, true, true], (550.0, 618.0)),
        ([true, false, false], (950.0, 600.0)),
        ([true, false, true], (950.0, 618.0)),
        ([true, true, false], (550.0, 600.0)),
        ([true, true, true], (550.0, 618.0)),
    ];
    let (p, _m, chapa) = movel_com_chapa_em_pe(None);
    let par = ParametrosVista::default();
    for (canto, (x, y)) in casos {
        let mut d = documento_com(cota_ligada_a_chapa(chapa, canto));
        let avisos = religar_cotas(&p, &mut d, &ProjecaoDaVista::Planta, &par);
        assert!(avisos.is_empty(), "{canto:?}: {avisos:?}");
        let c = cota_do(&d);
        assert!(
            (c.ponto13.x - x).abs() < 1e-6 && (c.ponto13.y - y).abs() < 1e-6,
            "{canto:?}: ponta em {:?}, esperado {:?}",
            (c.ponto13.x, c.ponto13.y),
            (x, y)
        );
    }
}

/// Na projeção de corte (plano ao longo do X, de (0, 0) a (2000, 0)), o canto de cima da chapa
/// (`x_max` falso: Z do móvel 600) sai em `h = 950`, na altura 600 (no prédio, mais a cota do piso,
/// 3000: 3600). O canto de baixo (`x_max` verdadeiro: Z 0) sai na altura 0 (no prédio, 3000).
#[test]
fn chapa_em_pe_sai_na_altura_com_a_cota_do_piso_so_no_predio() {
    let (p, _m, chapa) = movel_com_chapa_em_pe(Some(3000.0));
    let par = ParametrosVista::default();
    let corte = |predio: bool| ProjecaoDaVista::Corte {
        de: PontoPlanta::novo(0.0, 0.0),
        ate: PontoPlanta::novo(2000.0, 0.0),
        olhar: Olhar::ParaEsquerda,
        predio,
    };
    // (canto, predio, (h, altura) esperado).
    let casos = [
        ([false, false, false], true, (950.0, 3600.0)),
        ([false, false, false], false, (950.0, 600.0)),
        ([true, false, false], true, (950.0, 3000.0)),
        ([true, false, false], false, (950.0, 0.0)),
    ];
    for (canto, predio, (h, z)) in casos {
        let mut d = documento_com(cota_ligada_a_chapa(chapa, canto));
        let avisos = religar_cotas(&p, &mut d, &corte(predio), &par);
        assert!(avisos.is_empty(), "{canto:?} predio {predio}: {avisos:?}");
        let c = cota_do(&d);
        assert!(
            (c.ponto13.x - h).abs() < 1e-6 && (c.ponto13.y - z).abs() < 1e-6,
            "{canto:?} predio {predio}: ponta em {:?}, esperado {:?}",
            (c.ponto13.x, c.ponto13.y),
            (h, z)
        );
    }
}

/// Um balcão de dois trechos ("A" e "B") com um canto cego entre eles: a receita mínima que a
/// validação aceita (o segundo trecho copia o primeiro, sem frentes, com outro nó de vão).
fn movel_de_dois_trechos() -> (Projeto, Id<Movel>) {
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    let m = movel(
        &mut p,
        amb,
        "Balcão",
        Transformacao::translacao(0.0, 0.0, 0.0),
        (900.0, 600.0, 800.0),
    );
    let mat = material(&mut p);
    let caixa = Caixa {
        largura: mm(450.0),
        altura: mm(720.0),
        profundidade: mm(560.0),
        material_caixa: mat,
        material_fundo: mat,
        material_frente: mat,
        material_fita_caixa: None,
        material_fita_frente: None,
        tampo: Tampo::Travessas { largura: mm(80.0) },
        base: Base::Pes {
            altura: mm(100.0),
            recuo_rodape: mm(50.0),
        },
        lateral_a_vista: [false, false],
    };
    let vazio = || Vao {
        no: 0,
        conteudo: Conteudo::Livre(Vec::new()),
    };
    let mut receita = Receita::um_trecho(
        1,
        caixa,
        vazio(),
        Vec::new(),
        PadraoConstrutivo::default(),
        1,
    );
    let mut segundo = receita.trechos[0].clone();
    segundo.interior = Vao {
        no: 101,
        conteudo: Conteudo::Livre(Vec::new()),
    };
    receita.trechos.push(segundo);
    receita.cantos = vec![Canto {
        virada: Lado::Esquerda,
        passa: Passa::Primeiro,
        tipo: TipoDeCanto::Cego,
        regua: Medida::ZERO,
    }];
    receita.proximo_no = 200;
    p.transacao("receita de dois trechos", |tx| {
        tx.alterar(m, |mv: &mut Movel| mv.receita = Some(receita))
    })
    .expect("receita de dois trechos");
    (p, m)
}

#[test]
fn movel_com_dois_trechos_aceita_o_a_e_o_b_e_recusa_o_c() {
    let (p, m) = movel_de_dois_trechos();
    p.validar().expect("a receita de dois trechos é válida");
    for conteudo in [
        ConteudoDaMarcenaria::Interna { trecho: 0 },
        ConteudoDaMarcenaria::Interna { trecho: 1 },
        ConteudoDaMarcenaria::Corte {
            trecho: 0,
            posicao: None,
        },
        ConteudoDaMarcenaria::Corte {
            trecho: 1,
            posicao: Some(mm(100.0)),
        },
    ] {
        let v = gerar(&p, m, conteudo);
        assert!(v.documento.modelo.is_empty(), "{conteudo:?}");
        assert_eq!(v.avisos.len(), 1, "{conteudo:?}: {:?}", v.avisos);
        assert_eq!(
            v.avisos[0].codigo,
            CodigoDeAviso::AindaNaoDisponivel,
            "{conteudo:?}"
        );
    }
    for conteudo in [
        ConteudoDaMarcenaria::Interna { trecho: 2 },
        ConteudoDaMarcenaria::Corte {
            trecho: 2,
            posicao: None,
        },
    ] {
        let v = gerar(&p, m, conteudo);
        assert!(v.documento.modelo.is_empty(), "{conteudo:?}");
        assert_eq!(v.avisos.len(), 1, "{conteudo:?}: {:?}", v.avisos);
        assert_eq!(
            v.avisos[0].codigo,
            CodigoDeAviso::VistaInvalida,
            "{conteudo:?}"
        );
        assert_eq!(v.avisos[0].objeto, Some(IdQualquer::de(m)));
        assert_eq!(
            v.avisos[0].mensagem,
            "O móvel não tem o trecho C: ele tem 2 trecho(s)."
        );
    }
}

#[test]
fn na_prancha_trecho_inexistente_e_chapa_de_outro_movel_saem_indisponiveis_com_o_motivo() {
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    let a = movel_em(&mut p, amb, "A", 0.0, 0.0, (900.0, 600.0, 800.0));
    let b = movel_em(&mut p, amb, "B", 2000.0, 0.0, (900.0, 600.0, 800.0));
    let chapa_de_a = chapas_de(&p, a)[0];
    let casos = [
        (
            TipoDaVista::DetalheDeMarcenaria {
                movel: a,
                conteudo: ConteudoDaMarcenaria::Interna { trecho: 1 },
            },
            "O móvel não tem o trecho B: ele tem 1 trecho(s).",
        ),
        (
            TipoDaVista::DetalheDeMarcenaria {
                movel: b,
                conteudo: ConteudoDaMarcenaria::FichaDePeca { chapa: chapa_de_a },
            },
            "A chapa da ficha não existe no projeto ou não é do móvel dela.",
        ),
    ];
    for (i, (tipo, motivo)) in casos.into_iter().enumerate() {
        let quem = format!("{tipo:?}");
        let v = vista_nova(&mut p, &format!("Marcenaria {i}"), 10, tipo);
        let g = gerar_vista(&p, v, Default::default(), &Default::default());
        match &g.estado {
            EstadoDaVista::Indisponivel(m) => assert_eq!(m, motivo, "{quem}"),
            outro => panic!("a vista {quem} deveria estar indisponível: {outro:?}"),
        }
    }
}
