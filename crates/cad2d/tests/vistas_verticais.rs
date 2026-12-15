//! Elevação de parede, corte simples e detalhe de móvel gerados do modelo.

mod comum_vistas;

use cad2d::vistas::{
    CodigoDeAviso, Escopo, Olhar, ParametrosVista, Vista, camadas, gerar_corte,
    gerar_detalhe_do_movel, gerar_elevacao,
};
use comum_vistas::*;
use modelo::{
    Entidade2D, Forma2D, LadoPorta, LadoReferencia, PontoPlanta, Projeto, TipoAbertura,
    Transformacao,
};

fn por_camada<'a>(v: &'a Vista, camada: &'a str) -> impl Iterator<Item = &'a Entidade2D> + 'a {
    v.documento
        .modelo
        .iter()
        .filter(move |e| e.comuns.camada == camada)
}

/// Os retângulos (caixa dos vértices) das polilinhas da camada, em ordem de geração.
fn retangulos(v: &Vista, camada: &str) -> Vec<[f64; 4]> {
    por_camada(v, camada)
        .filter_map(|e| match &e.forma {
            Forma2D::Polilinha(p) => {
                let xs = p.vertices.iter().map(|q| q.x);
                let ys = p.vertices.iter().map(|q| q.y);
                Some([
                    xs.clone().fold(f64::INFINITY, f64::min),
                    ys.clone().fold(f64::INFINITY, f64::min),
                    xs.fold(f64::NEG_INFINITY, f64::max),
                    ys.fold(f64::NEG_INFINITY, f64::max),
                ])
            }
            _ => None,
        })
        .collect()
}

fn projeto_com_parede() -> (
    Projeto,
    modelo::Id<modelo::Ambiente>,
    modelo::Id<modelo::Parede>,
) {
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
    (p, amb, sul)
}

#[test]
fn elevacao_poe_a_abertura_no_lugar_e_espelha_com_o_observador() {
    let (mut p, _, sul) = projeto_com_parede();
    abertura(
        &mut p,
        sul,
        TipoAbertura::Porta,
        100.0,
        900.0,
        sentido(LadoPorta::Esquerda, true),
    );
    abertura(&mut p, sul, TipoAbertura::Janela, 2000.0, 1500.0, None);
    let par = ParametrosVista::default();
    let v = gerar_elevacao(&p, sul, Olhar::ParaEsquerda, &par);
    assert!(v.avisos.is_empty(), "{:?}", v.avisos);
    let r = retangulos(&v, camadas::ABERTURA);
    // Porta: x 100..1000, z 0..2100. Janela: x 2000..3500, z 900..2100; a moldura é menor.
    assert_eq!(r[0], [100.0, 0.0, 1000.0, 2100.0]);
    assert!(r.contains(&[2000.0, 900.0, 3500.0, 2100.0]), "{r:?}");
    assert!(r.contains(&[2050.0, 950.0, 3450.0, 2050.0]), "{r:?}");
    // A face da parede: 4000 x 2700.
    assert_eq!(
        retangulos(&v, camadas::PAREDE),
        vec![[0.0, 0.0, 4000.0, 2700.0]]
    );
    // Do outro lado a vista espelha: a porta cai em 3000..3900.
    let w = gerar_elevacao(&p, sul, Olhar::ParaDireita, &par);
    assert_eq!(
        retangulos(&w, camadas::ABERTURA)[0],
        [3000.0, 0.0, 3900.0, 2100.0]
    );
    // O triângulo de giro converge na dobradiça (fim do vão: x = 1000 do lado esquerdo).
    let giro: Vec<_> = por_camada(&v, camadas::GIRO)
        .filter_map(|e| match &e.forma {
            Forma2D::Linha(l) => Some(((l.inicio.x, l.inicio.y), (l.fim.x, l.fim.y))),
            _ => None,
        })
        .collect();
    assert_eq!(
        giro,
        vec![
            ((100.0, 0.0), (1000.0, 1050.0)),
            ((100.0, 2100.0), (1000.0, 1050.0))
        ]
    );
}

#[test]
fn elevacao_mostra_os_moveis_encostados_e_as_frentes_so_do_lado_da_frente() {
    let (mut p, amb, sul) = projeto_com_parede();
    // Frente para o norte (para dentro da sala), encostado na parede sul.
    let m = movel(
        &mut p,
        amb,
        "Balcão",
        Transformacao::rotacao_z(180.0).com_translacao(2000.0, 750.0, 0.0),
        (1000.0, 600.0, 900.0),
    );
    encostar(&mut p, m, sul);
    // Outro móvel que não está encostado nessa parede não entra.
    movel_em(&mut p, amb, "Solto", 3000.0, 1000.0, (500.0, 500.0, 500.0));
    let par = ParametrosVista::default();
    // De dentro (olhando para o sul = para a direita do eixo): o observador vê a frente.
    let de_dentro = gerar_elevacao(&p, sul, Olhar::ParaDireita, &par);
    assert_eq!(de_dentro.moveis, 1);
    // Contorno do móvel: x de 1000 a 2000 na planta; espelhado (h = 4000 - s): 2000..3000.
    assert_eq!(
        retangulos(&de_dentro, camadas::MOVEL),
        vec![[2000.0, 0.0, 3000.0, 900.0]]
    );
    assert_eq!(por_camada(&de_dentro, camadas::CHAPA).count(), 1, "a porta");
    // De fora o móvel está atrás da parede: não aparece (ver o teste do móvel do outro lado).
    let de_fora = gerar_elevacao(&p, sul, Olhar::ParaEsquerda, &par);
    assert_eq!(de_fora.moveis, 0);
    assert_eq!(retangulos(&de_fora, camadas::MOVEL), Vec::<[f64; 4]>::new());
    assert_eq!(por_camada(&de_fora, camadas::CHAPA).count(), 0);
}

/// Móvel do lado do observador com a frente virada para a parede (de costas para quem olha): o
/// contorno aparece e as frentes não.
#[test]
fn elevacao_do_movel_de_costas_para_o_observador_mostra_o_contorno_sem_as_frentes() {
    let (mut p, amb, sul) = projeto_com_parede();
    // Sem rotação a frente aponta para o sul, isto é, para a parede.
    let m = movel(
        &mut p,
        amb,
        "De costas",
        Transformacao::translacao(2000.0, 750.0, 0.0),
        (1000.0, 600.0, 900.0),
    );
    encostar(&mut p, m, sul);
    let par = ParametrosVista::default();
    let v = gerar_elevacao(&p, sul, Olhar::ParaDireita, &par);
    assert_eq!(v.moveis, 1);
    assert_eq!(
        retangulos(&v, camadas::MOVEL),
        vec![[1000.0, 0.0, 2000.0, 900.0]]
    );
    assert_eq!(por_camada(&v, camadas::CHAPA).count(), 0);
}

/// Revisão do PR 36, M5: o móvel encostado do **outro lado** da parede (atrás de quem olha) não
/// é desenhado: nem o contorno, nem o nome, nem as cotas dele. Do lado do observador, aparece.
#[test]
fn elevacao_nao_desenha_o_movel_encostado_do_outro_lado_da_parede() {
    let (mut p, amb, sul) = projeto_com_parede();
    // Dentro (y > 0, o lado +n) e fora (y < 0, o lado -n), os dois encostados na parede sul.
    let dentro = movel_em(&mut p, amb, "Dentro", 1000.0, 75.0, (1200.0, 600.0, 900.0));
    let fora = movel_em(&mut p, amb, "Fora", 2500.0, -675.0, (800.0, 600.0, 700.0));
    encostar(&mut p, dentro, sul);
    encostar(&mut p, fora, sul);
    let par = ParametrosVista::default();
    let textos = |v: &Vista| -> Vec<String> {
        v.documento
            .modelo
            .iter()
            .filter_map(|e| match &e.forma {
                Forma2D::Texto(t) => Some(t.valor.clone()),
                _ => None,
            })
            .collect()
    };
    let medidas = |v: &Vista| -> Vec<i64> {
        v.documento
            .modelo
            .iter()
            .filter_map(|e| match &e.forma {
                Forma2D::Cota(c) => Some(c.medida.round() as i64),
                _ => None,
            })
            .collect()
    };

    // Observador de dentro (olha para o lado -n): só o móvel de dentro.
    let de_dentro = gerar_elevacao(&p, sul, Olhar::ParaDireita, &par);
    assert_eq!(de_dentro.moveis, 1);
    assert_eq!(retangulos(&de_dentro, camadas::MOVEL).len(), 1);
    assert!(textos(&de_dentro).iter().any(|t| t == "Dentro"));
    assert!(!textos(&de_dentro).iter().any(|t| t == "Fora"));
    assert!(medidas(&de_dentro).contains(&1200));
    assert!(!medidas(&de_dentro).contains(&800));

    // Observador de fora (olha para o lado +n): só o móvel de fora.
    let de_fora = gerar_elevacao(&p, sul, Olhar::ParaEsquerda, &par);
    assert_eq!(de_fora.moveis, 1);
    assert_eq!(
        retangulos(&de_fora, camadas::MOVEL),
        vec![[2500.0, 0.0, 3300.0, 700.0]]
    );
    assert!(textos(&de_fora).iter().any(|t| t == "Fora"));
    assert!(!textos(&de_fora).iter().any(|t| t == "Dentro"));
    assert!(medidas(&de_fora).contains(&800));
    assert!(!medidas(&de_fora).contains(&1200));
}

#[test]
fn elevacao_de_parede_que_nao_existe_ou_sem_corpo_avisa() {
    let (mut p, amb, _) = projeto_com_parede();
    let par = ParametrosVista::default();
    let v = gerar_elevacao(&p, modelo::Id::novo(), Olhar::ParaEsquerda, &par);
    assert!(v.documento.modelo.is_empty());
    assert_eq!(v.avisos[0].codigo, CodigoDeAviso::ObjetoInexistente);
    let zero = parede(
        &mut p,
        amb,
        (5.0, 5.0),
        (5.0, 50.0),
        150.0,
        LadoReferencia::Centro,
    );
    // A parede de comprimento zero só existe no arquivo antigo (R2 do PR 139): o projeto abre com ela.
    let p = com_parede_de_comprimento_zero(&p, (5.0, 5.0));
    let v = gerar_elevacao(&p, zero, Olhar::ParaEsquerda, &par);
    assert!(v.documento.modelo.is_empty());
    assert_eq!(v.avisos[0].codigo, CodigoDeAviso::ParedeSemCorpo);
}

#[test]
fn corte_pega_as_paredes_cortadas_com_medidas_exatas() {
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    let ps = sala(&mut p, amb, 4000.0, 3000.0, 150.0);
    let par = ParametrosVista::default();
    let v = gerar_corte(
        &p,
        Escopo::Ambiente(amb),
        PontoPlanta::novo(-500.0, 1500.0),
        PontoPlanta::novo(4500.0, 1500.0),
        Olhar::ParaEsquerda,
        &par,
    );
    assert!(v.avisos.is_empty(), "{:?}", v.avisos);
    // O plano corta a parede oeste (x de -75 a 75) e a leste (3925 a 4075); h = x + 500.
    let h = por_camada(&v, camadas::HACHURA)
        .next()
        .map(|e| match &e.forma {
            Forma2D::Hachura(h) => h.contornos.len(),
            _ => 0,
        });
    assert_eq!(h, Some(1), "uma hachura por parede cortada");
    let linhas: Vec<[f64; 4]> = por_camada(&v, camadas::PAREDE)
        .filter_map(|e| match &e.forma {
            Forma2D::Linha(l) => Some([l.inicio.x, l.inicio.y, l.fim.x, l.fim.y]),
            _ => None,
        })
        .collect();
    assert_eq!(linhas.len(), 8, "{linhas:?}");
    let verticais_em = |x: f64| {
        linhas
            .iter()
            .filter(|l| l[0] == x && l[2] == x && (l[1] - l[3]).abs() == 2700.0)
            .count()
    };
    for x in [425.0, 575.0, 4425.0, 4575.0] {
        assert_eq!(verticais_em(x), 1, "{x}: {linhas:?}");
    }
    assert_eq!(v.paredes, 4);
    let _ = ps;
    // Espelhado: a parede oeste vai para a direita (h = 5000 - (x + 500)).
    let w = gerar_corte(
        &p,
        Escopo::Ambiente(amb),
        PontoPlanta::novo(-500.0, 1500.0),
        PontoPlanta::novo(4500.0, 1500.0),
        Olhar::ParaDireita,
        &par,
    );
    let l2: Vec<f64> = por_camada(&w, camadas::PAREDE)
        .filter_map(|e| match &e.forma {
            Forma2D::Linha(l) => Some(l.inicio.x),
            _ => None,
        })
        .collect();
    assert!(l2.contains(&4425.0) && l2.contains(&4575.0) && l2.contains(&425.0));
}

#[test]
fn corte_por_uma_porta_deixa_a_verga_e_por_uma_janela_a_soleira_e_a_verga() {
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    let ps = sala(&mut p, amb, 4000.0, 3000.0, 150.0);
    // Parede oeste (4ª) vai de (0,3000) a (0,0): u = (0,-1). Janela de 1000 a 2000 ao longo dela:
    // y de 2000 a 1000. Porta no começo da parede leste.
    abertura(&mut p, ps[3], TipoAbertura::Janela, 1000.0, 1000.0, None);
    abertura(&mut p, ps[1], TipoAbertura::Porta, 1000.0, 900.0, None);
    let par = ParametrosVista::default();
    let v = gerar_corte(
        &p,
        Escopo::Ambiente(amb),
        PontoPlanta::novo(-500.0, 1500.0),
        PontoPlanta::novo(4500.0, 1500.0),
        Olhar::ParaEsquerda,
        &par,
    );
    // y = 1500 cai na janela da oeste (y de 1000 a 2000) e na porta da leste (y de 1000 a 1900).
    // Janela: soleira 0..900 e verga 2100..2700, em x de -75 a 75 (h de 425 a 575). Porta: só a
    // verga (2100..2700) em h de 4425 a 4575.
    let hachura = por_camada(&v, camadas::HACHURA);
    let contornos: usize = hachura
        .map(|e| match &e.forma {
            Forma2D::Hachura(h) => h.contornos.len(),
            _ => 0,
        })
        .sum();
    assert_eq!(contornos, 3, "soleira e verga da janela, verga da porta");
    let verticais: Vec<[f64; 4]> = por_camada(&v, camadas::PAREDE)
        .filter_map(|e| match &e.forma {
            Forma2D::Linha(l) => Some([l.inicio.x, l.inicio.y, l.fim.x, l.fim.y]),
            _ => None,
        })
        .collect();
    // A soleira da janela: de z = 0 a 900 em x = 425.
    assert!(
        verticais.iter().any(|l| l[0] == 425.0
            && l[2] == 425.0
            && l[1].min(l[3]) == 0.0
            && l[1].max(l[3]) == 900.0),
        "{verticais:?}"
    );
    // A verga da porta: de 2100 a 2700 em x = 4425.
    assert!(
        verticais.iter().any(|l| l[0] == 4425.0
            && l[2] == 4425.0
            && l[1].min(l[3]) == 2100.0
            && l[1].max(l[3]) == 2700.0),
        "{verticais:?}"
    );
    // E nenhuma linha entre z = 0 e 2100 na porta da leste.
    assert!(!verticais.iter().any(|l| l[0] == 4425.0
        && l[1].min(l[3]) < 2100.0
        && l[1].max(l[3]) > 0.0
        && l[1].min(l[3]) < 100.0));
}

#[test]
fn corte_mostra_o_movel_cortado_em_contorno_e_ignora_o_que_o_plano_nao_toca() {
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    sala(&mut p, amb, 4000.0, 3000.0, 150.0);
    movel_em(&mut p, amb, "Corta", 1000.0, 1000.0, (800.0, 600.0, 900.0));
    movel_em(&mut p, amb, "Longe", 1000.0, 2400.0, (800.0, 300.0, 900.0));
    let par = ParametrosVista::default();
    let v = gerar_corte(
        &p,
        Escopo::Ambiente(amb),
        PontoPlanta::novo(0.0, 1500.0),
        PontoPlanta::novo(4000.0, 1500.0),
        Olhar::ParaEsquerda,
        &par,
    );
    // A caixa vai de y = 1000-18 a 1600: o plano y = 1500 a corta; x de 1000 a 1800.
    assert_eq!(
        retangulos(&v, camadas::MOVEL),
        vec![[1000.0, 0.0, 1800.0, 900.0]]
    );
    assert_eq!(v.moveis, 1);
}

#[test]
fn corte_com_pontos_iguais_ou_hostis_da_aviso_sem_quebrar() {
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    sala(&mut p, amb, 4000.0, 3000.0, 150.0);
    let par = ParametrosVista::default();
    for (a, b) in [
        ((10.0, 10.0), (10.0, 10.0)),
        ((f64::NAN, 0.0), (10.0, 10.0)),
        ((0.0, 0.0), (f64::INFINITY, 10.0)),
        ((0.0, 0.0), (1e20, 10.0)),
    ] {
        let v = gerar_corte(
            &p,
            Escopo::Ambiente(amb),
            PontoPlanta::novo(a.0, a.1),
            PontoPlanta::novo(b.0, b.1),
            Olhar::ParaEsquerda,
            &par,
        );
        assert!(v.documento.modelo.is_empty(), "{a:?} {b:?}");
        assert_eq!(v.avisos[0].codigo, CodigoDeAviso::NumeroNaoFinito);
    }
}

#[test]
fn detalhe_do_movel_poe_frontal_superior_e_lateral_no_primeiro_diedro() {
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    let m = movel_em(
        &mut p,
        amb,
        "Armário",
        5000.0,
        700.0,
        (1000.0, 500.0, 800.0),
    );
    let par = ParametrosVista::default();
    let v = gerar_detalhe_do_movel(&p, m, &par);
    assert!(v.avisos.is_empty(), "{:?}", v.avisos);
    // Caixa: 1000 x 518 (a porta, em y de -18 a 0) x 800. Folga entre vistas: 12 x 50 = 600.
    let r = retangulos(&v, camadas::MOVEL);
    assert_eq!(r[0], [0.0, 0.0, 1000.0, 800.0], "frontal");
    assert_eq!(
        r[1],
        [0.0, -1118.0, 1000.0, -600.0],
        "superior, abaixo da frontal"
    );
    assert_eq!(
        r[2],
        [1600.0, 0.0, 2118.0, 800.0],
        "lateral, à direita da frontal"
    );
    // Cinco chapas em três vistas.
    assert_eq!(por_camada(&v, camadas::CHAPA).count(), 15);
    // A porta (a frente) na vista superior fica na borda de baixo (a frente é o y mínimo):
    // y de -1118 a -1100 (18 mm de espessura).
    let sup: Vec<[f64; 4]> = retangulos(&v, camadas::CHAPA)
        .into_iter()
        .filter(|c| c[1] >= -1118.0 && c[3] <= -600.0)
        .collect();
    assert!(sup.contains(&[0.0, -1118.0, 1000.0, -1100.0]), "{sup:?}");
    // Na lateral esquerda a frente fica à direita: a porta ocupa x de 2100 a 2118.
    assert!(retangulos(&v, camadas::CHAPA).contains(&[2100.0, 0.0, 2118.0, 800.0]));
}

#[test]
fn detalhe_de_movel_inexistente_ou_sem_chapas_avisa() {
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    let par = ParametrosVista::default();
    let v = gerar_detalhe_do_movel(&p, modelo::Id::novo(), &par);
    assert_eq!(v.avisos[0].codigo, CodigoDeAviso::ObjetoInexistente);
    let vazio = inserir(
        &mut p,
        modelo::Movel {
            ambiente: amb,
            nome: "Sem chapas".into(),
            posicao: Transformacao::identidade(),
            receita: None,
            ajustes: vec![],
            encostado_em: None,
            etiquetas: vec![],
            numero: 0,
            proximo_numero_peca: 1,
            bancada: None,
        },
    );
    let v = gerar_detalhe_do_movel(&p, vazio, &par);
    assert_eq!(v.avisos[0].codigo, CodigoDeAviso::MovelSemChapas);
}

#[test]
fn vistas_verticais_sao_deterministicas_e_com_ids_unicos() {
    let (mut p, amb, sul) = projeto_com_parede();
    abertura(&mut p, sul, TipoAbertura::Porta, 100.0, 900.0, None);
    let m = movel_em(&mut p, amb, "M", 1000.0, 100.0, (800.0, 500.0, 800.0));
    encostar(&mut p, m, sul);
    let par = ParametrosVista::default();
    let a = gerar_elevacao(&p, sul, Olhar::ParaDireita, &par);
    let b = gerar_elevacao(&p, sul, Olhar::ParaDireita, &par);
    assert_eq!(a, b);
    let c1 = gerar_detalhe_do_movel(&p, m, &par);
    let c2 = gerar_detalhe_do_movel(&p, m, &par);
    assert_eq!(c1, c2);
    for v in [&a, &c1] {
        let mut ids: Vec<_> = v.documento.modelo.iter().map(|e| e.id).collect();
        let n = ids.len();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), n);
    }
}
