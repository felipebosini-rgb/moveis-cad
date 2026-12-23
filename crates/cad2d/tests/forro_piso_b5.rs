//! B5 do Modo Arquitetura: planta de forro e paginação de piso (geradores puros de vista).

use cad2d::vistas::{
    Escopo, ParametrosVista, gerar_paginacao_de_piso, gerar_planta_de_forro, grade_no_poligono,
};
use modelo::{Ambiente, Comodo, Fase, Forro, Nivel, Piso, PontoPlanta, Projeto};

fn p(x: f64, y: f64) -> PontoPlanta {
    PontoPlanta::novo(x, y)
}

type Segmento = ((f64, f64), (f64, f64));

/// Segmentos com as pontas em ordem crescente, para comparar sem depender da ordem de saída.
fn normalizar(segs: &[Segmento]) -> Vec<Segmento> {
    let mut v: Vec<_> = segs
        .iter()
        .map(|&(a, b)| if a <= b { (a, b) } else { (b, a) })
        .collect();
    v.sort_by(|x, y| x.partial_cmp(y).unwrap());
    v
}

fn quadrado(lado: f64) -> Vec<PontoPlanta> {
    vec![p(0.0, 0.0), p(lado, 0.0), p(lado, lado), p(0.0, lado)]
}

/// Projeto com um nível, um ambiente e um cômodo 3000 x 2000 (sem forro nem piso).
fn projeto_com_comodo() -> (
    Projeto,
    modelo::Id<Ambiente>,
    modelo::Id<Comodo>,
    modelo::Id<Nivel>,
) {
    let mut projeto = Projeto::novo("Sala B5");
    let ids = projeto
        .transacao("sala", |tx| {
            let nivel = tx.inserir(Nivel {
                nome: "Térreo".into(),
                elevacao: 0.0,
                pe_direito: 2700.0,
                ordem: 0,
                etiquetas: vec![],
            });
            let ambiente = tx.inserir(Ambiente {
                nome: "Sala".into(),
                pe_direito: 2700.0,
                ordem: 0,
                nivel: Some(nivel),
                etiquetas: vec![],
                codigo: 1,
            });
            let comodo = tx.inserir(Comodo {
                nome: "Sala".into(),
                nivel,
                ambiente: Some(ambiente),
                pe_direito: None,
                contorno: vec![
                    p(0.0, 0.0),
                    p(3000.0, 0.0),
                    p(3000.0, 2000.0),
                    p(0.0, 2000.0),
                ],
                etiquetas: vec![],
                medidas_travadas: Vec::new(),
            });
            Ok((ambiente, comodo, nivel))
        })
        .expect("transação de teste aceita")
        .0;
    (projeto, ids.0, ids.1, ids.2)
}

fn camada(vista: &modelo::Documento2D, nome: &str) -> usize {
    vista
        .modelo
        .iter()
        .filter(|e| e.comuns.camada == nome)
        .count()
}

#[test]
fn grade_no_quadrado_sai_so_o_que_fica_dentro_e_sem_a_borda_do_fim() {
    // Módulo 500 alinhado à origem: x = 0 e 500, y = 0 e 500. As linhas da borda do fim (x = 1000
    // e y = 1000) ficam para o contorno do cômodo; não duplicamos a borda.
    let segs = grade_no_poligono(&quadrado(1000.0), (0.0, 0.0), (500.0, 500.0));
    assert_eq!(
        normalizar(&segs),
        normalizar(&[
            ((0.0, 0.0), (0.0, 1000.0)),
            ((500.0, 0.0), (500.0, 1000.0)),
            ((0.0, 0.0), (1000.0, 0.0)),
            ((0.0, 500.0), (1000.0, 500.0)),
        ])
    );
}

#[test]
fn grade_respeita_o_recorte_de_um_u() {
    // Um U: o vão do meio (x entre 1000 e 2000, y acima de 500) não pode ter linha de grade dentro.
    let u = vec![
        p(0.0, 0.0),
        p(3000.0, 0.0),
        p(3000.0, 2000.0),
        p(2000.0, 2000.0),
        p(2000.0, 500.0),
        p(1000.0, 500.0),
        p(1000.0, 2000.0),
        p(0.0, 2000.0),
    ];
    let segs = grade_no_poligono(&u, (0.0, 0.0), (1000.0, 1000.0));
    assert!(
        segs.iter().any(|&(a, b)| {
            let (x, y0, y1) = (a.0, a.1.min(b.1), a.1.max(b.1));
            (x - 1000.0).abs() < 1e-9 && (y0 - 0.0).abs() < 1e-9 && (y1 - 500.0).abs() < 1e-9
        }),
        "a parede de fundo do vão deve parar no y = 500: {segs:?}"
    );
    for &((ax, ay), (bx, by)) in &segs {
        let interior = |x: f64, y: f64| x > 1000.0 + 1e-6 && x < 2000.0 - 1e-6 && y > 500.0 + 1e-6;
        let meio = ((ax + bx) / 2.0, (ay + by) / 2.0);
        assert!(
            !interior(meio.0, meio.1),
            "linha dentro do vão: {ax:?} {bx:?}"
        );
    }
}

#[test]
fn grade_com_modulo_maior_que_o_poligono_so_tem_as_linhas_da_origem() {
    // Origem (100, 100) e módulo de 5000: a única linha que cai no quadrado é a da própria origem,
    // x = 100 e y = 100, cada uma de borda a borda.
    let segs = grade_no_poligono(&quadrado(1000.0), (100.0, 100.0), (5000.0, 5000.0));
    assert_eq!(
        normalizar(&segs),
        normalizar(&[
            ((100.0, 0.0), (100.0, 1000.0)),
            ((0.0, 100.0), (1000.0, 100.0))
        ])
    );
}

#[test]
fn paginacao_sem_piso_no_escopo_avisa_e_nao_desenha_juntas() {
    let (projeto, _ambiente, _comodo, _nivel) = projeto_com_comodo();
    // Sem piso cadastrado, a paginação não tem o que paginar: o cômodo entra pelo contorno.
    let vista = gerar_paginacao_de_piso(
        &projeto,
        Escopo::Ambiente(_ambiente),
        600.0,
        600.0,
        &ParametrosVista::default(),
    );
    assert_eq!(camada(&vista.documento, "AX-PISO-JUNTA"), 0);
    assert!(
        !vista.avisos.is_empty(),
        "sem piso, a vista avisa que não há piso para paginar"
    );
}

#[test]
fn paginacao_de_piso_com_piso_do_comodo_desenha_9_juntas_de_600() {
    let (mut projeto, ambiente, comodo, _nivel) = projeto_com_comodo();
    projeto
        .transacao("piso", |tx| {
            tx.inserir(Piso {
                comodo,
                acabamento: "Porcelanato 60x60".into(),
                material: None,
                espessura: 10.0,
                contorno: None,
                fase: Fase::Construir,
                etiquetas: vec![],
            });
            Ok(())
        })
        .expect("transação de teste aceita");
    let vista = gerar_paginacao_de_piso(
        &projeto,
        Escopo::Ambiente(ambiente),
        600.0,
        600.0,
        &ParametrosVista::default(),
    );
    // 3000 / 600 = 5 linhas verticais (x = 0, 600, 1200, 1800, 2400) e 2000 / 600 = 4 horizontais
    // (y = 0, 600, 1200, 1800): 9 linhas de junta.
    assert_eq!(camada(&vista.documento, "AX-PISO-JUNTA"), 9);
    assert!(vista.avisos.is_empty(), "{:?}", vista.avisos);
}

#[test]
fn paginacao_com_modulo_invalido_recusa_com_aviso_do_modulo() {
    // Com piso no escopo: assim, só a checagem do módulo impede a grade. Sem piso, o aviso seria
    // o de "não há piso" e o teste passaria mesmo sem a checagem.
    let (mut projeto, ambiente, comodo, _n) = projeto_com_comodo();
    projeto
        .transacao("piso", |tx| {
            tx.inserir(Piso {
                comodo,
                acabamento: "Porcelanato 60x60".into(),
                material: None,
                espessura: 10.0,
                contorno: None,
                fase: Fase::Construir,
                etiquetas: vec![],
            });
            Ok(())
        })
        .expect("transação de teste aceita");
    let invalidos = [
        (0.0, 600.0),
        (600.0, -1.0),
        (f64::NAN, 600.0),
        (f64::INFINITY, 600.0),
        (9.99, 600.0),
        (600.0, 10_000.01),
    ];
    for (l, a) in invalidos {
        let vista = gerar_paginacao_de_piso(
            &projeto,
            Escopo::Ambiente(ambiente),
            l,
            a,
            &ParametrosVista::default(),
        );
        assert_eq!(
            camada(&vista.documento, "AX-PISO-JUNTA"),
            0,
            "módulo {l} x {a}"
        );
        assert_eq!(
            vista.avisos.len(),
            1,
            "módulo {l} x {a}: {:?}",
            vista.avisos
        );
        assert!(
            vista.avisos[0]
                .mensagem
                .starts_with("O módulo de paginação"),
            "módulo {l} x {a}: {:?}",
            vista.avisos
        );
    }
    // Controle: o mesmo piso com módulo válido desenha a grade (senão o teste acima seria vazio).
    let limite = gerar_paginacao_de_piso(
        &projeto,
        Escopo::Ambiente(ambiente),
        10.0,
        10_000.0,
        &ParametrosVista::default(),
    );
    assert!(camada(&limite.documento, "AX-PISO-JUNTA") > 0);
}

#[test]
fn planta_de_forro_desenha_o_forro_do_comodo_e_recusa_o_que_sai() {
    let (mut projeto, ambiente, comodo, _nivel) = projeto_com_comodo();
    projeto
        .transacao("forro", |tx| {
            tx.inserir(Forro {
                comodo,
                acabamento: "Gesso liso".into(),
                material: None,
                altura: 2600.0,
                espessura: 20.0,
                contorno: None,
                fase: Fase::Construir,
                etiquetas: vec![],
            });
            Ok(())
        })
        .expect("transação de teste aceita");
    let vista = gerar_planta_de_forro(
        &projeto,
        Escopo::Ambiente(ambiente),
        &ParametrosVista::default(),
    );
    assert_eq!(camada(&vista.documento, "AX-FORRO"), 1);
    assert_eq!(camada(&vista.documento, "AX-COMODO"), 1);
}

#[test]
fn planta_de_forro_de_comodo_sem_forro_fica_sem_linha_de_forro() {
    let (projeto, ambiente, _c, _n) = projeto_com_comodo();
    let vista = gerar_planta_de_forro(
        &projeto,
        Escopo::Ambiente(ambiente),
        &ParametrosVista::default(),
    );
    assert_eq!(camada(&vista.documento, "AX-FORRO"), 0);
    assert_eq!(camada(&vista.documento, "AX-COMODO"), 1);
}

#[test]
fn escopo_sem_comodo_avisa_nas_duas_vistas() {
    let (mut projeto, _a, _c, _n) = projeto_com_comodo();
    // Um segundo nível, acima do térreo, sem cômodo: o escopo dele não tem o que desenhar.
    let acima = projeto
        .transacao("pavimento", |tx| {
            Ok(tx.inserir(Nivel {
                nome: "Pavimento".into(),
                elevacao: 3000.0,
                pe_direito: 2700.0,
                ordem: 1,
                etiquetas: vec![],
            }))
        })
        .expect("transação de teste aceita")
        .0;
    let vazio = gerar_planta_de_forro(
        &projeto,
        Escopo::Nivel(Some(acima)),
        &ParametrosVista::default(),
    );
    assert!(!vazio.avisos.is_empty());
    let vazio2 = gerar_paginacao_de_piso(
        &projeto,
        Escopo::Nivel(Some(acima)),
        600.0,
        600.0,
        &ParametrosVista::default(),
    );
    assert!(!vazio2.avisos.is_empty());
}

#[test]
fn escopo_sem_nivel_usa_o_nivel_mais_baixo_onde_estao_os_comodos() {
    // Os cômodos ficam no térreo, o nível mais baixo: o escopo sem nível os enxerga.
    let (mut projeto, _a, comodo, _n) = projeto_com_comodo();
    let vista = gerar_planta_de_forro(&projeto, Escopo::Nivel(None), &ParametrosVista::default());
    assert!(vista.avisos.is_empty(), "{:?}", vista.avisos);
    assert!(camada(&vista.documento, "AX-COMODO") >= 1);
    // A paginação de piso do escopo sem nível também enxerga o cômodo do térreo.
    projeto
        .transacao("piso", |tx| {
            tx.inserir(Piso {
                comodo,
                acabamento: "Porcelanato 60x60".into(),
                material: None,
                espessura: 10.0,
                contorno: None,
                fase: Fase::Construir,
                etiquetas: vec![],
            });
            Ok(())
        })
        .expect("transação de teste aceita");
    let pag = gerar_paginacao_de_piso(
        &projeto,
        Escopo::Nivel(None),
        600.0,
        600.0,
        &ParametrosVista::default(),
    );
    assert!(pag.avisos.is_empty(), "{:?}", pag.avisos);
    assert_eq!(camada(&pag.documento, "AX-PISO-JUNTA"), 9);
}

#[test]
fn escopo_sem_nivel_em_projeto_sem_nivel_avisa() {
    // Sem nenhum nível, não há cômodo para o escopo sem nível: aviso, nada desenhado.
    let projeto = Projeto::novo("Sem nível");
    let vazio = gerar_planta_de_forro(&projeto, Escopo::Nivel(None), &ParametrosVista::default());
    assert!(!vazio.avisos.is_empty());
}
