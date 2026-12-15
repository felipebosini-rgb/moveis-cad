//! A planta gerada do modelo: paredes cortadas (esquadria e T), aberturas, móveis, escopos e
//! entrada hostil. Números exatos.

mod comum_vistas;

use cad2d::vistas::{CodigoDeAviso, Escopo, ParametrosVista, Vista, camadas, gerar_planta};
use comum_vistas::*;
use modelo::{
    Acabamentos, Ambiente, Base, Caixa, Canto, Chave, Conteudo, Entidade2D, Forma2D, Id, Lado,
    LadoPorta, LadoReferencia, Medida, Movel, Origem, PadraoConstrutivo, Papel, Passa, Projeto,
    Receita, Tampo, TipoAbertura, TipoDeCanto, Transformacao, Trecho, Vao,
};

fn planta(p: &Projeto, escopo: Escopo) -> Vista {
    gerar_planta(p, escopo, &ParametrosVista::default())
}

fn por_camada<'a>(v: &'a Vista, camada: &'a str) -> impl Iterator<Item = &'a Entidade2D> + 'a {
    v.documento
        .modelo
        .iter()
        .filter(move |e| e.comuns.camada == camada)
}

/// As linhas da camada como pares de pontos arredondados ao micrômetro.
type Seg = ((f64, f64), (f64, f64));

fn linhas(v: &Vista, camada: &str) -> Vec<Seg> {
    let r = |x: f64| (x * 1000.0).round() / 1000.0;
    por_camada(v, camada)
        .filter_map(|e| match &e.forma {
            Forma2D::Linha(l) => Some(((r(l.inicio.x), r(l.inicio.y)), (r(l.fim.x), r(l.fim.y)))),
            _ => None,
        })
        .collect()
}

fn comprimento_total(l: &[Seg]) -> f64 {
    l.iter().map(|(a, b)| (a.0 - b.0).hypot(a.1 - b.1)).sum()
}

fn vertices(l: &[Seg]) -> Vec<(f64, f64)> {
    let mut v: Vec<(f64, f64)> = l.iter().flat_map(|&(a, b)| [a, b]).collect();
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v.dedup();
    v
}

fn projeto_com_sala(
    l: f64,
    pr: f64,
    e: f64,
) -> (
    Projeto,
    modelo::Id<modelo::Ambiente>,
    [modelo::Id<modelo::Parede>; 4],
) {
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "Sala", None);
    let ps = sala(&mut p, amb, l, pr, e);
    (p, amb, ps)
}

#[test]
fn sala_retangular_tem_contorno_externo_e_interno_exatos() {
    let (p, amb, _) = projeto_com_sala(4000.0, 3000.0, 150.0);
    let v = planta(&p, Escopo::Ambiente(amb));
    assert!(v.avisos.is_empty(), "{:?}", v.avisos);
    let l = linhas(&v, camadas::PAREDE);
    // Duas faces por parede, uma linha cada; nenhuma linha de junção (a esquadria é interna).
    assert_eq!(l.len(), 8, "{l:?}");
    // Perímetro externo 2 x (4150 + 3150) e interno 2 x (3850 + 2850).
    assert!((comprimento_total(&l) - (14600.0 + 13400.0)).abs() < 1e-6);
    let mut esperado = vec![
        (-75.0, -75.0),
        (4075.0, -75.0),
        (4075.0, 3075.0),
        (-75.0, 3075.0),
        (75.0, 75.0),
        (3925.0, 75.0),
        (3925.0, 2925.0),
        (75.0, 2925.0),
    ];
    esperado.sort_by(|a, b| a.partial_cmp(b).unwrap());
    assert_eq!(vertices(&l), esperado);
    // Uma hachura por parede, com um contorno (a parede não tem abertura).
    let h: Vec<_> = por_camada(&v, camadas::HACHURA).collect();
    assert_eq!(h.len(), 4);
}

#[test]
fn canto_em_l_com_espessuras_e_lados_diferentes_fecha_sem_vazio_nem_sobra() {
    // Sul: eixo na face esquerda (cresce para a direita = para baixo, y negativo), 200 de
    // espessura. Leste: eixo na face direita (cresce para a esquerda = para dentro), 100.
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    parede(
        &mut p,
        amb,
        (0.0, 0.0),
        (3000.0, 0.0),
        200.0,
        LadoReferencia::Esquerdo,
    );
    parede(
        &mut p,
        amb,
        (3000.0, 0.0),
        (3000.0, 2000.0),
        100.0,
        LadoReferencia::Direito,
    );
    let v = planta(&p, Escopo::Ambiente(amb));
    let l = linhas(&v, camadas::PAREDE);
    // Sul: faixa [-200, 0] em y. Leste (u = +y, n = -x): faixa [0, 100] ao longo de n, ou seja x de
    // 3000 a 2900. O canto externo é (3000, -200); o interno, (2900, 0).
    let vs = vertices(&l);
    assert!(vs.contains(&(3000.0, -200.0)), "{vs:?}");
    assert!(vs.contains(&(2900.0, 0.0)), "{vs:?}");
    // Quatro cantos do início (0,0): sul em x = 0; leste termina em (3000, 2000).
    assert!(vs.contains(&(0.0, -200.0)) && vs.contains(&(0.0, 0.0)));
    assert!(vs.contains(&(3000.0, 2000.0)) && vs.contains(&(2900.0, 2000.0)));
    // Seis arestas: duas faces de cada parede e as pontas livres (início do sul e fim do leste).
    // A esquadria (de (3000,-200) a (2900,0)) não é desenhada.
    assert_eq!(l.len(), 4 + 2, "{l:?}");
    assert!(!l.contains(&((3000.0, -200.0), (2900.0, 0.0))));
    assert!(!l.contains(&((2900.0, 0.0), (3000.0, -200.0))));
}

#[test]
fn junta_em_t_a_divisoria_termina_na_face_da_parede_e_a_face_se_abre() {
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    let c = LadoReferencia::Centro;
    parede(&mut p, amb, (0.0, 0.0), (4000.0, 0.0), 150.0, c);
    parede(&mut p, amb, (2000.0, 0.0), (2000.0, 3000.0), 100.0, c);
    let v = planta(&p, Escopo::Ambiente(amb));
    assert!(v.avisos.is_empty(), "{:?}", v.avisos);
    let l = linhas(&v, camadas::PAREDE);
    // A divisória começa na face de cima da parede (y = 75): cantos (1950, 75) e (2050, 75).
    let vs = vertices(&l);
    assert!(
        vs.contains(&(1950.0, 75.0)) && vs.contains(&(2050.0, 75.0)),
        "{vs:?}"
    );
    // A face de cima da parede (y = 75) fica em dois pedaços: [-0.., 1950] e [2050, 4000].
    let de_cima: Vec<_> = l
        .iter()
        .filter(|(a, b)| a.1 == 75.0 && b.1 == 75.0)
        .collect();
    assert_eq!(de_cima.len(), 2, "{l:?}");
    // A face de baixo (y = -75) fica inteira.
    assert!(
        l.contains(&((0.0, -75.0), (4000.0, -75.0)))
            || l.contains(&((4000.0, -75.0), (0.0, -75.0)))
    );
    // Total: parede (4000 de baixo + 3900 de cima) + divisória (2 faces de 2925) + a ponta
    // livre da divisória (100) + as duas pontas livres da parede (150 cada).
    let esperado = 4000.0 + (1950.0 + 1950.0) + 2.0 * 2925.0 + 100.0 + 300.0;
    assert!(
        (comprimento_total(&l) - esperado).abs() < 1e-6,
        "{}",
        comprimento_total(&l)
    );
}

#[test]
fn porta_para_dentro_e_para_fora_giram_para_o_lado_certo() {
    // Parede sul no eixo (0,0) a (4000,0), centro: +n = +y = dentro da sala.
    for (abre_para_ref, esperado_y) in [(true, 75.0), (false, -75.0)] {
        let mut p = Projeto::novo("t");
        let amb = ambiente(&mut p, "A", None);
        let sul = parede(
            &mut p,
            amb,
            (0.0, 0.0),
            (4000.0, 0.0),
            150.0,
            LadoReferencia::Centro,
        );
        // Dobradiça à esquerda de quem olha do lado de referência: no fim do vão (x = 1000).
        abertura(
            &mut p,
            sul,
            TipoAbertura::Porta,
            100.0,
            900.0,
            sentido(LadoPorta::Esquerda, abre_para_ref),
        );
        let v = planta(&p, Escopo::Ambiente(amb));
        let arco = por_camada(&v, camadas::ABERTURA)
            .find_map(|e| match &e.forma {
                Forma2D::Arco(a) => Some(a.clone()),
                _ => None,
            })
            .expect("arco de giro");
        assert_eq!(
            (arco.centro.x, arco.centro.y),
            (1000.0, esperado_y),
            "{abre_para_ref}"
        );
        assert_eq!(arco.raio, 900.0);
        // Folha aberta: retângulo fino que sai da dobradiça perpendicular à parede.
        let folha = por_camada(&v, camadas::ABERTURA)
            .find_map(|e| match &e.forma {
                Forma2D::Polilinha(pl) => Some(pl.clone()),
                _ => None,
            })
            .expect("folha");
        let pts: Vec<(f64, f64)> = folha.vertices.iter().map(|q| (q.x, q.y)).collect();
        let fim_y = esperado_y + if abre_para_ref { 900.0 } else { -900.0 };
        assert_eq!(pts[0], (1000.0, esperado_y));
        assert_eq!(pts[1], (1000.0, fim_y));
        // O vão está entre x = 100 e 1000, e a folha ocupa o lado do vão: x de 960 a 1000.
        assert_eq!(pts[2], (960.0, fim_y));
        // O arco vai do vão fechado (direção -x, 180 graus) ao aberto (+-y).
        let (ini, fim) = (arco.angulo_inicio, arco.angulo_fim);
        if abre_para_ref {
            assert_eq!((ini, fim), (90.0, 180.0));
        } else {
            assert_eq!((ini, fim), (180.0, 270.0));
        }
    }
}

#[test]
fn dobradica_a_direita_poe_o_pivo_no_comeco_do_vao() {
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    let sul = parede(
        &mut p,
        amb,
        (0.0, 0.0),
        (4000.0, 0.0),
        150.0,
        LadoReferencia::Centro,
    );
    abertura(
        &mut p,
        sul,
        TipoAbertura::Porta,
        100.0,
        900.0,
        sentido(LadoPorta::Direita, true),
    );
    let v = planta(&p, Escopo::Ambiente(amb));
    let arco = por_camada(&v, camadas::ABERTURA)
        .find_map(|e| match &e.forma {
            Forma2D::Arco(a) => Some(a.clone()),
            _ => None,
        })
        .unwrap();
    assert_eq!((arco.centro.x, arco.centro.y), (100.0, 75.0));
    assert_eq!((arco.angulo_inicio, arco.angulo_fim), (0.0, 90.0));
}

#[test]
fn janela_tem_tres_linhas_e_o_vao_corta_a_parede_em_duas_pecas() {
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    let sul = parede(
        &mut p,
        amb,
        (0.0, 0.0),
        (4000.0, 0.0),
        150.0,
        LadoReferencia::Centro,
    );
    abertura(&mut p, sul, TipoAbertura::Janela, 1000.0, 1500.0, None);
    abertura(&mut p, sul, TipoAbertura::Vao, 3000.0, 500.0, None);
    let v = planta(&p, Escopo::Ambiente(amb));
    assert_eq!(v.aberturas, 2);
    let jan = linhas(&v, camadas::ABERTURA);
    assert_eq!(jan.len(), 3);
    for y in [-75.0, 0.0, 75.0] {
        assert!(jan.contains(&((1000.0, y), (2500.0, y))), "{jan:?}");
    }
    // A hachura da parede tem três contornos (antes, entre e depois dos vãos).
    let h = por_camada(&v, camadas::HACHURA).next().unwrap();
    let Forma2D::Hachura(h) = &h.forma else {
        panic!()
    };
    assert_eq!(h.contornos.len(), 3);
    // Contorno: as faces têm três pedaços cada, mais as ombreiras dos dois vãos (4 linhas de 150).
    let l = linhas(&v, camadas::PAREDE);
    assert_eq!(l.len(), 6 + 2 * 2 + 2, "{l:?}");
}

#[test]
fn movel_girado_90_graus_sai_com_o_contorno_certo_e_a_frente_marcada() {
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    // 1000 de largura x 500 de profundidade; girado 90 graus em torno da origem do móvel e
    // levado para (2000, 1000): X do móvel -> +Y, Y do móvel -> -X.
    movel(
        &mut p,
        amb,
        "M",
        Transformacao::rotacao_z(90.0).com_translacao(2000.0, 1000.0, 0.0),
        (1000.0, 500.0, 800.0),
    );
    let v = planta(&p, Escopo::Ambiente(amb));
    let pl = por_camada(&v, camadas::MOVEL)
        .find_map(|e| match &e.forma {
            Forma2D::Polilinha(pl) => Some(pl.clone()),
            _ => None,
        })
        .expect("contorno");
    let pts: Vec<(f64, f64)> = pl.vertices.iter().map(|q| (q.x, q.y)).collect();
    // A caixa tem 1000 x 500 x 800, e a porta (y de -18 a 0) alarga a profundidade para 518:
    // o ponto (x, y) do móvel vai para (2000 - y, 1000 + x).
    assert_eq!(
        pts,
        vec![
            (2018.0, 1000.0),
            (2018.0, 2000.0),
            (1500.0, 2000.0),
            (1500.0, 1000.0)
        ]
    );
    // A frente (y do móvel mínimo = -18) cai em x = 2018; a marca fica um pouco para dentro
    // (8% de 518, mínimo 10: 41,44 mm).
    let frente: Vec<_> = linhas(&v, camadas::MOVEL);
    assert_eq!(frente.len(), 1);
    let (a, b) = frente[0];
    assert!((a.0 - (2018.0 - 41.44)).abs() < 1e-3 && (b.0 - (2018.0 - 41.44)).abs() < 1e-3);
    assert_eq!((a.1, b.1), (1000.0, 2000.0));
}

#[test]
fn movel_alto_comeca_acima_do_corte_e_sai_tracejado() {
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    movel(
        &mut p,
        amb,
        "Aéreo",
        Transformacao::translacao(0.0, 0.0, 1600.0),
        (800.0, 350.0, 700.0),
    );
    movel_em(&mut p, amb, "Balcão", 1000.0, 0.0, (800.0, 600.0, 900.0));
    let v = planta(&p, Escopo::Ambiente(amb));
    assert_eq!(
        por_camada(&v, camadas::MOVEL_ACIMA).count(),
        2,
        "contorno e frente"
    );
    assert_eq!(por_camada(&v, camadas::MOVEL).count(), 2);
    assert_eq!(por_camada(&v, camadas::TEXTO).count(), 2, "os dois nomes");
}

#[test]
fn ambiente_vazio_e_escopo_inexistente_nao_geram_nada_e_nao_quebram() {
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "Vazio", None);
    let v = planta(&p, Escopo::Ambiente(amb));
    assert!(v.documento.modelo.is_empty());
    assert!(v.avisos.is_empty());
    let fantasma = modelo::Id::<modelo::Ambiente>::novo();
    let v = planta(&p, Escopo::Ambiente(fantasma));
    assert!(v.documento.modelo.is_empty());
    assert_eq!(v.avisos.len(), 1);
    assert_eq!(v.avisos[0].codigo, CodigoDeAviso::ObjetoInexistente);
    let v = planta(&p, Escopo::Nivel(Some(modelo::Id::novo())));
    assert_eq!(v.avisos[0].codigo, CodigoDeAviso::ObjetoInexistente);
}

#[test]
fn parede_de_comprimento_zero_e_abertura_fora_dela_viram_aviso() {
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    parede(
        &mut p,
        amb,
        (100.0, 100.0),
        (100.0, 200.0),
        150.0,
        LadoReferencia::Centro,
    );
    let boa = parede(
        &mut p,
        amb,
        (0.0, 0.0),
        (1000.0, 0.0),
        150.0,
        LadoReferencia::Centro,
    );
    abertura(&mut p, boa, TipoAbertura::Porta, 2000.0, 900.0, None);
    abertura(&mut p, boa, TipoAbertura::Janela, 100.0, 0.0, None);
    // Um arquivo com a parede de comprimento zero (o da regra antiga): ele abre e a vista avisa.
    let p = com_parede_de_comprimento_zero(&p, (100.0, 100.0));
    let v = planta(&p, Escopo::Ambiente(amb));
    let codigos: Vec<_> = v.avisos.iter().map(|a| a.codigo).collect();
    assert_eq!(
        codigos
            .iter()
            .filter(|c| **c == CodigoDeAviso::ParedeSemCorpo)
            .count(),
        1,
        "{codigos:?}"
    );
    assert_eq!(
        codigos
            .iter()
            .filter(|c| **c == CodigoDeAviso::AberturaSemTrecho)
            .count(),
        2,
        "{codigos:?}"
    );
    assert_eq!(v.paredes, 1);
    assert_eq!(v.aberturas, 0);
    // A parede boa foi desenhada inteira.
    assert_eq!(linhas(&v, camadas::PAREDE).len(), 4);
}

#[test]
fn medidas_enormes_do_modelo_nao_quebram_a_planta() {
    // O modelo aceita medida grande (o IFC avisa); a planta avisa e segue.
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    let r = p.transacao("p", |tx| {
        Ok(tx.inserir(modelo::Parede {
            ambiente: amb,
            nivel: None,
            inicio: modelo::PontoPlanta::novo(0.0, 0.0),
            fim: modelo::PontoPlanta::novo(1e300, 0.0),
            espessura: 150.0,
            altura: 2700.0,
            lado_referencia: LadoReferencia::Centro,
            fase: modelo::Fase::Existente,
            etiquetas: vec![],
            material_face_esquerda: None,
            material_face_direita: None,
        }))
    });
    assert!(r.is_ok(), "o modelo aceita medida grande (o IFC avisa)");
    parede(
        &mut p,
        amb,
        (0.0, 0.0),
        (1000.0, 0.0),
        150.0,
        LadoReferencia::Centro,
    );
    movel(
        &mut p,
        amb,
        "Longe",
        Transformacao::translacao(1e300, 0.0, 0.0),
        (800.0, 350.0, 700.0),
    );
    let v = planta(&p, Escopo::Ambiente(amb));
    let ruins = v
        .avisos
        .iter()
        .filter(|a| a.codigo == CodigoDeAviso::NumeroNaoFinito);
    assert_eq!(ruins.count(), 2, "a parede e o móvel: {:?}", v.avisos);
    assert_eq!(v.paredes, 1);
    assert_eq!(v.moveis, 0);
    assert!(v.documento.modelo.iter().all(Entidade2D::numeros_finitos));
}

#[test]
fn regerar_da_o_mesmo_documento_e_os_mesmos_ids() {
    let (mut p, amb, ps) = projeto_com_sala(4000.0, 3000.0, 150.0);
    abertura(
        &mut p,
        ps[0],
        TipoAbertura::Porta,
        500.0,
        900.0,
        sentido(LadoPorta::Esquerda, true),
    );
    movel_em(&mut p, amb, "M", 1000.0, 200.0, (900.0, 600.0, 900.0));
    let a = planta(&p, Escopo::Ambiente(amb));
    let b = planta(&p, Escopo::Ambiente(amb));
    assert_eq!(a, b);
    assert_eq!(
        serde_json::to_string(&a.documento).unwrap(),
        serde_json::to_string(&b.documento).unwrap()
    );
    // Ids únicos.
    let mut ids: Vec<_> = a.documento.modelo.iter().map(|e| e.id).collect();
    ids.sort();
    let n = ids.len();
    ids.dedup();
    assert_eq!(ids.len(), n);
}

#[test]
fn mover_um_movel_move_so_as_entidades_dele() {
    let (mut p, amb, _) = projeto_com_sala(4000.0, 3000.0, 150.0);
    let m1 = movel_em(&mut p, amb, "M1", 500.0, 200.0, (900.0, 600.0, 900.0));
    let _m2 = movel_em(&mut p, amb, "M2", 2000.0, 200.0, (900.0, 600.0, 900.0));
    let antes = planta(&p, Escopo::Ambiente(amb));
    mover_movel(&mut p, m1, 100.0, 0.0);
    let depois = planta(&p, Escopo::Ambiente(amb));
    assert_eq!(antes.documento.modelo.len(), depois.documento.modelo.len());
    let mut mudaram = 0;
    let mut cotas_que_mudaram = 0;
    for (a, d) in antes.documento.modelo.iter().zip(&depois.documento.modelo) {
        assert_eq!(a.id, d.id, "os Id não mudam");
        if a != d {
            mudaram += 1;
            // Tudo o que muda é do M1: o contorno, a marca da frente, o nome e as cotas dele.
            if let modelo::Forma2D::Cota(c) = &d.forma {
                cotas_que_mudaram += 1;
                assert!(
                    c.ligacoes[..2]
                        .iter()
                        .all(|l| l.objeto.is_some_and(|o| o.objeto.id == m1.uuid())),
                    "só as cotas do M1 mudam"
                );
            }
        }
    }
    assert_eq!(mudaram, 5);
    assert_eq!(cotas_que_mudaram, 2, "largura e profundidade do M1");
}

#[test]
fn planta_de_nivel_junta_ambientes_e_o_escopo_de_ambiente_so_desenha_o_dele() {
    let mut p = Projeto::novo("t");
    let a = ambiente(&mut p, "A", None);
    let b = ambiente(&mut p, "B", None);
    let c = LadoReferencia::Centro;
    parede(&mut p, a, (0.0, 0.0), (2000.0, 0.0), 150.0, c);
    parede(&mut p, b, (2000.0, 0.0), (4000.0, 0.0), 150.0, c);
    let so_a = planta(&p, Escopo::Ambiente(a));
    assert_eq!(so_a.paredes, 1);
    let nivel_todo = planta(&p, Escopo::Nivel(None));
    assert_eq!(nivel_todo.paredes, 2);
    // Paredes colineares que se encostam de ponta (de ambientes diferentes) formam um retângulo
    // só: quatro lados e nenhuma linha entre elas.
    let l = linhas(&nivel_todo, camadas::PAREDE);
    assert_eq!(l.len(), 6, "{l:?}");
    assert!(!l.iter().any(|(a, b)| a.0 == 2000.0 && b.0 == 2000.0));
}

#[test]
fn teto_de_paredes_corta_com_aviso() {
    let mut p = Projeto::novo("t");
    let a = ambiente(&mut p, "A", None);
    for k in 0..5 {
        parede(
            &mut p,
            a,
            (0.0, k as f64 * 1000.0),
            (500.0, k as f64 * 1000.0),
            100.0,
            LadoReferencia::Centro,
        );
    }
    let mut par = ParametrosVista::default();
    par.limites.max_paredes = 3;
    let v = gerar_planta(&p, Escopo::Ambiente(a), &par);
    assert_eq!(v.paredes, 3);
    assert!(
        v.avisos
            .iter()
            .any(|x| x.codigo == CodigoDeAviso::LimiteDeObjetos)
    );
}

/// Um L de dois trechos: o A de 1000 x 500 (X e Y) e o B de 500 x 1000, a partir de y = 500. Cada
/// peça leva a chave do trecho, como as que o motor gera. Com `tamponamento`, a chapa do lado de
/// fora do A (x de -18 a 0); com `arremate`, a chapa de arremate ao lado dela (x de -36 a -18), que
/// não entra no contorno.
fn movel_em_l(p: &mut Projeto, amb: Id<Ambiente>, tamponamento: bool, arremate: bool) -> Id<Movel> {
    let mat = material(p);
    let caixa = |largura: f64, profundidade: f64| Caixa {
        largura: mm(largura),
        altura: mm(800.0),
        profundidade: mm(profundidade),
        material_caixa: mat,
        material_fundo: mat,
        material_frente: mat,
        material_fita_caixa: None,
        material_fita_frente: None,
        tampo: Tampo::Inteiro,
        base: Base::Chao,
        lateral_a_vista: [false, false],
    };
    let trecho = |c: Caixa, no: u32| Trecho {
        caixa: c,
        interior: Vao {
            no,
            conteudo: Conteudo::Livre(vec![]),
        },
        frentes: vec![],
        acabamentos: Acabamentos::default(),
    };
    let receita = Receita {
        motor: 1,
        trechos: vec![
            trecho(caixa(1000.0, 500.0), 1),
            trecho(caixa(500.0, 1000.0), 2),
        ],
        cantos: vec![Canto {
            virada: Lado::Esquerda,
            passa: Passa::Primeiro,
            tipo: TipoDeCanto::Cego,
            regua: Medida::ZERO,
        }],
        padrao: PadraoConstrutivo::default(),
        proximo_no: 3,
    };
    let id = inserir(
        p,
        Movel {
            ambiente: amb,
            nome: "L".into(),
            posicao: rot(
                [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
                [0.0; 3],
            ),
            receita: Some(receita),
            ajustes: vec![],
            encostado_em: None,
            etiquetas: vec![],
            numero: 0,
            proximo_numero_peca: 1,
            bancada: None,
        },
    );
    let ident = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    // Lateral de fora: o comprimento (Z) é o X local, a largura (Y), a espessura (-X).
    let lateral = [[0.0, 0.0, -1.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]];
    let mut pecas = vec![
        (
            0,
            1,
            Papel::Base,
            1000.0,
            500.0,
            rot(ident, [0.0, 0.0, 0.0]),
        ),
        (
            1,
            2,
            Papel::Base,
            500.0,
            1000.0,
            rot(ident, [0.0, 500.0, 0.0]),
        ),
    ];
    if tamponamento {
        pecas.push((
            0,
            3,
            Papel::Tamponamento,
            800.0,
            500.0,
            rot(lateral, [0.0; 3]),
        ));
    }
    if arremate {
        pecas.push((
            0,
            4,
            Papel::Fechamento,
            800.0,
            500.0,
            rot(lateral, [-18.0, 0.0, 0.0]),
        ));
    }
    for (trecho, no, papel, c, l, posicao) in pecas {
        let chave = Chave::no_trecho(trecho, no, papel.clone(), 0);
        let mut peca = chapa(id, mat, papel, c, l, posicao);
        peca.origem = Origem::Gerada { chave };
        inserir(p, peca);
    }
    id
}

/// Os vértices do contorno do móvel na camada dele, ordenados e sem repetição (em mm, ao micrômetro).
fn vertices_do_contorno(v: &Vista) -> Vec<(f64, f64)> {
    let r = |x: f64| (x * 1000.0).round() / 1000.0;
    let mut pontos: Vec<(f64, f64)> = por_camada(v, camadas::MOVEL)
        .filter_map(|e| match &e.forma {
            Forma2D::Polilinha(pl) => Some(
                pl.vertices
                    .iter()
                    .map(|q| (r(q.x), r(q.y)))
                    .collect::<Vec<_>>(),
            ),
            _ => None,
        })
        .flatten()
        .collect();
    pontos.sort_by(|a, b| a.partial_cmp(b).unwrap());
    pontos.dedup();
    pontos
}

#[test]
fn contorno_do_l_alarga_pela_espessura_do_tamponamento_lateral_e_nao_conta_o_arremate() {
    let contorno = |tamponamento: bool, arremate: bool| {
        let mut p = Projeto::novo("t");
        let amb = ambiente(&mut p, "A", None);
        movel_em_l(&mut p, amb, tamponamento, arremate);
        vertices_do_contorno(&planta(&p, Escopo::Ambiente(amb)))
    };
    // O L sem nada: 1000 x 500 mais 500 x 1000.
    let sem = vec![
        (0.0, 0.0),
        (0.0, 1500.0),
        (500.0, 500.0),
        (500.0, 1500.0),
        (1000.0, 0.0),
        (1000.0, 500.0),
    ];
    let sem_sem = contorno(false, false);
    assert_eq!(sem_sem, sem);
    // Com o tamponamento lateral do A, o contorno sai 18 mm para fora, só na altura do A.
    let com = vec![
        (-18.0, 0.0),
        (-18.0, 500.0),
        (0.0, 500.0),
        (0.0, 1500.0),
        (500.0, 500.0),
        (500.0, 1500.0),
        (1000.0, 0.0),
        (1000.0, 500.0),
    ];
    assert_eq!(contorno(true, false), com);
    // O arremate ao lado do tamponamento (fora da caixa) não muda o contorno.
    assert_eq!(contorno(true, true), com);
    assert_eq!(contorno(false, true), sem);
}
