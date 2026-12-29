//! Elevação pela face vista (D9): a origem de `h` fica no eixo; as bordas da parede são as da face
//! que o observador vê, com as junções das vizinhas. Os números são contas à mão, nos comentários.

mod comum_vistas;

use cad2d::vistas::{
    Olhar, ParametrosVista, ProjecaoDaVista, Vista, camadas, gerar_elevacao, religar_cotas,
};
use comum_vistas::*;
use modelo::{
    ApoioDoPonto, Entidade2D, Fase, Forma2D, LadoPorta, LadoReferencia, Ponto, PontoPlanta,
    Projeto, TipoAbertura, TipoDePonto,
};

/// Os retângulos (caixa dos vértices) das polilinhas da camada.
fn retangulos(v: &Vista, camada: &str) -> Vec<[f64; 4]> {
    v.documento
        .modelo
        .iter()
        .filter(|e| e.comuns.camada == camada)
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

/// Os vértices (e as extremidades das linhas) da camada dos pontos de instalação, onde sai o
/// símbolo com a haste.
fn vertices_dos_pontos(v: &Vista) -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    for e in v
        .documento
        .modelo
        .iter()
        .filter(|e| e.comuns.camada == camadas::PONTOS)
    {
        match &e.forma {
            Forma2D::Polilinha(p) => out.extend(p.vertices.iter().map(|q| (q.x, q.y))),
            Forma2D::Linha(l) => {
                out.push((l.inicio.x, l.inicio.y));
                out.push((l.fim.x, l.fim.y));
            }
            _ => {}
        }
    }
    out
}

/// As linhas da camada, como (x mínimo, x máximo, y): o piso e a laje são horizontais.
fn linhas(v: &Vista, camada: &str) -> Vec<(f64, f64, f64)> {
    v.documento
        .modelo
        .iter()
        .filter(|e| e.comuns.camada == camada)
        .filter_map(|e| match &e.forma {
            Forma2D::Linha(l) => {
                Some((l.inicio.x.min(l.fim.x), l.inicio.x.max(l.fim.x), l.inicio.y))
            }
            _ => None,
        })
        .collect()
}

/// O x da linha de cota de cada cota de altura de 2700 mm (a cota da altura da parede).
fn x_da_cota_de_altura(v: &Vista) -> Vec<f64> {
    v.documento
        .modelo
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Cota(c) if c.medida.round() as i64 == 2700 => {
                Some((c.ponto_definicao.x * 1e6).round() / 1e6)
            }
            _ => None,
        })
        .collect()
}

/// As medidas das cotas de um conjunto de entidades, ordenadas, em mm inteiros.
fn medidas_de<'a>(itens: impl Iterator<Item = &'a Entidade2D>) -> Vec<i64> {
    let mut m: Vec<i64> = itens
        .filter_map(|e| match &e.forma {
            Forma2D::Cota(c) => Some(c.medida.round() as i64),
            _ => None,
        })
        .collect();
    m.sort_unstable();
    m
}

fn medidas(v: &Vista) -> Vec<i64> {
    medidas_de(v.documento.modelo.iter())
}

/// A sala de 4000 x 3000 com as paredes de lado `lado` (o sul é a primeira).
fn sala_com(
    p: &mut Projeto,
    amb: modelo::Id<modelo::Ambiente>,
    lado: LadoReferencia,
) -> [modelo::Id<modelo::Parede>; 4] {
    [
        parede(p, amb, (0.0, 0.0), (4000.0, 0.0), 150.0, lado),
        parede(p, amb, (4000.0, 0.0), (4000.0, 3000.0), 150.0, lado),
        parede(p, amb, (4000.0, 3000.0), (0.0, 3000.0), 150.0, lado),
        parede(p, amb, (0.0, 3000.0), (0.0, 0.0), 150.0, lado),
    ]
}

#[test]
fn dentro_e_fora_saem_da_face_vista_e_nao_do_eixo() {
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    let [sul, _, _, _] = sala(&mut p, amb, 4000.0, 3000.0, 150.0);
    let par = ParametrosVista::default();
    // Dentro, ParaDireita, face 1: s de 75 a 3925 vira h = 4000 - s, de 75 a 3925. Cota 3850.
    let dentro = gerar_elevacao(&p, sul, Olhar::ParaDireita, &par);
    assert!(dentro.avisos.is_empty(), "{:?}", dentro.avisos);
    assert_eq!(
        retangulos(&dentro, camadas::PAREDE),
        vec![[75.0, 0.0, 3925.0, 2700.0]]
    );
    assert!(medidas(&dentro).contains(&3850), "{:?}", medidas(&dentro));
    // Fora, ParaEsquerda, face 0: s de -75 a 4075, h igual. Cota 4150.
    let fora = gerar_elevacao(&p, sul, Olhar::ParaEsquerda, &par);
    assert_eq!(
        retangulos(&fora, camadas::PAREDE),
        vec![[-75.0, 0.0, 4075.0, 2700.0]]
    );
    assert!(medidas(&fora).contains(&4150), "{:?}", medidas(&fora));
    // Piso e laje: a folga é 6 x escala (escala 50 por padrão, então 300 mm), a partir das bordas.
    let folga = 6.0 * par.escala;
    assert_eq!(folga, 300.0);
    assert_eq!(
        linhas(&dentro, camadas::PISO),
        vec![(75.0 - folga, 3925.0 + folga, 0.0)]
    );
    assert_eq!(
        linhas(&dentro, camadas::LAJE),
        vec![(75.0 - folga, 3925.0 + folga, 2700.0)]
    );
    assert_eq!(
        linhas(&fora, camadas::PISO),
        vec![(-75.0 - folga, 4075.0 + folga, 0.0)]
    );
    assert_eq!(
        linhas(&fora, camadas::LAJE),
        vec![(-75.0 - folga, 4075.0 + folga, 2700.0)]
    );
    // A cota de altura sai a 7 x escala = 350 mm da borda da face: de dentro, 75 - 350 = -275; de
    // fora, -75 - 350 = -425.
    assert_eq!(x_da_cota_de_altura(&dentro), vec![-275.0]);
    assert_eq!(x_da_cota_de_altura(&fora), vec![-425.0]);
}

#[test]
fn parede_desenhada_ao_contrario_da_o_mesmo_resultado() {
    // A mesma sala, com o sul no sentido (4000,0) -> (0,0). O interior (y > 0) é o lado -n agora,
    // então a face de dentro é a 0 e o observador de dentro é o ParaEsquerda.
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    let c = LadoReferencia::Centro;
    let sul = parede(&mut p, amb, (4000.0, 0.0), (0.0, 0.0), 150.0, c);
    parede(&mut p, amb, (0.0, 0.0), (0.0, 3000.0), 150.0, c);
    parede(&mut p, amb, (0.0, 3000.0), (4000.0, 3000.0), 150.0, c);
    parede(&mut p, amb, (4000.0, 3000.0), (4000.0, 0.0), 150.0, c);
    let par = ParametrosVista::default();
    let dentro = gerar_elevacao(&p, sul, Olhar::ParaEsquerda, &par);
    assert_eq!(
        retangulos(&dentro, camadas::PAREDE),
        vec![[75.0, 0.0, 3925.0, 2700.0]]
    );
    assert!(medidas(&dentro).contains(&3850), "{:?}", medidas(&dentro));
    let fora = gerar_elevacao(&p, sul, Olhar::ParaDireita, &par);
    assert_eq!(
        retangulos(&fora, camadas::PAREDE),
        vec![[-75.0, 0.0, 4075.0, 2700.0]]
    );
    assert!(medidas(&fora).contains(&4150), "{:?}", medidas(&fora));
}

#[test]
fn porta_fica_no_mesmo_h_e_a_cadeia_de_dentro_fecha_3850() {
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    let [sul, _, _, _] = sala(&mut p, amb, 4000.0, 3000.0, 150.0);
    abertura(
        &mut p,
        sul,
        TipoAbertura::Porta,
        100.0,
        900.0,
        sentido(LadoPorta::Esquerda, true),
    );
    let par = ParametrosVista::default();
    let dentro = gerar_elevacao(&p, sul, Olhar::ParaDireita, &par);
    // A porta de s 100 a 1000 vai a h 3000 a 3900 (h = 4000 - s), como antes da mudança.
    assert_eq!(
        retangulos(&dentro, camadas::ABERTURA)[0],
        [3000.0, 0.0, 3900.0, 2100.0]
    );
    // Cadeia de dentro: 75 a 3000 = 2925; 3000 a 3900 = 900; 3900 a 3925 = 25; total 3850.
    let m = medidas(&dentro);
    for esperado in [2925, 900, 25, 3850] {
        assert!(m.contains(&esperado), "{m:?}");
    }
}

#[test]
fn movel_e_ponto_ficam_no_mesmo_h_de_hoje() {
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    let [sul, _, _, _] = sala(&mut p, amb, 4000.0, 3000.0, 150.0);
    // Móvel de s 1000 a 1400 (y de 75 a 675, encostado na face de dentro), altura 800.
    // Em ParaDireita, h = 4000 - s: de 2600 a 3000.
    let movel = movel_em(&mut p, amb, "Armário", 1000.0, 75.0, (400.0, 600.0, 800.0));
    encostar(&mut p, movel, sul);
    // Ponto de tomada a 300 mm do piso, em s = 1000: h = 3000.
    inserir(
        &mut p,
        Ponto {
            tipo: TipoDePonto::TomadaBaixa,
            apoio: ApoioDoPonto::Parede {
                parede: sul,
                posicao: 1000.0,
                lado_referencia: true,
            },
            altura: Some(300.0),
            cano: Vec::new(),
            potencia_w: None,
            comandos: Vec::new(),
            circuito: None,
            observacao: String::new(),
            fase: Fase::Existente,
            etiquetas: vec![],
        },
    );
    let par = ParametrosVista::default();
    let dentro = gerar_elevacao(&p, sul, Olhar::ParaDireita, &par);
    assert!(
        retangulos(&dentro, camadas::MOVEL).contains(&[2600.0, 0.0, 3000.0, 800.0]),
        "{:?}",
        retangulos(&dentro, camadas::MOVEL)
    );
    // O símbolo do ponto tem uma extremidade no centro (h 3000, z 300).
    assert!(
        vertices_dos_pontos(&dentro)
            .iter()
            .any(|&(x, z)| (x - 3000.0).abs() < 1e-6 && (z - 300.0).abs() < 1e-6),
        "{:?}",
        vertices_dos_pontos(&dentro)
    );
}

#[test]
fn movel_alem_da_borda_e_desenhado_sem_recorte() {
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    let [sul, _, _, _] = sala(&mut p, amb, 4000.0, 3000.0, 150.0);
    // Móvel de s 3900 a 4300: passa da borda de dentro (s = 3925). Em h, de -300 a 100.
    let movel = movel_em(&mut p, amb, "Bancada", 3900.0, 75.0, (400.0, 600.0, 800.0));
    encostar(&mut p, movel, sul);
    let par = ParametrosVista::default();
    let dentro = gerar_elevacao(&p, sul, Olhar::ParaDireita, &par);
    assert!(
        retangulos(&dentro, camadas::MOVEL).contains(&[-300.0, 0.0, 100.0, 800.0]),
        "{:?}",
        retangulos(&dentro, camadas::MOVEL)
    );
}

#[test]
fn parede_sozinha_continua_de_0_a_4000() {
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
    let par = ParametrosVista::default();
    let v = gerar_elevacao(&p, sul, Olhar::ParaDireita, &par);
    assert_eq!(
        retangulos(&v, camadas::PAREDE),
        vec![[0.0, 0.0, 4000.0, 2700.0]]
    );
    assert!(medidas(&v).contains(&4000), "{:?}", medidas(&v));
}

#[test]
fn junta_so_no_inicio_e_vizinha_grossa_no_fim() {
    let par = ParametrosVista::default();
    // L só no início: vizinha de 150 no (0,0). Face de dentro: s de 75 a 4000, que dá
    // h = 4000 - s, de 0 a 3925.
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    let c = LadoReferencia::Centro;
    let sul = parede(&mut p, amb, (0.0, 0.0), (4000.0, 0.0), 150.0, c);
    parede(&mut p, amb, (0.0, 3000.0), (0.0, 0.0), 150.0, c);
    let v = gerar_elevacao(&p, sul, Olhar::ParaDireita, &par);
    assert_eq!(
        retangulos(&v, camadas::PAREDE),
        vec![[0.0, 0.0, 3925.0, 2700.0]]
    );
    // Vizinha de 250 no fim: a face de dentro para em s = 4000 - 125 = 3875, que dá h = 125.
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    let sul = parede(&mut p, amb, (0.0, 0.0), (4000.0, 0.0), 150.0, c);
    parede(&mut p, amb, (4000.0, 0.0), (4000.0, 3000.0), 250.0, c);
    let v = gerar_elevacao(&p, sul, Olhar::ParaDireita, &par);
    assert_eq!(
        retangulos(&v, camadas::PAREDE),
        vec![[125.0, 0.0, 4000.0, 2700.0]]
    );
}

#[test]
fn t_no_meio_deixa_a_face_inteira_e_vizinha_de_outro_ambiente_conta_igual() {
    let par = ParametrosVista::default();
    let c = LadoReferencia::Centro;
    // T no meio: uma parede entra no sul em x = 2000. A face fica inteira: h de 0 a 4000.
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    let sul = parede(&mut p, amb, (0.0, 0.0), (4000.0, 0.0), 150.0, c);
    parede(&mut p, amb, (2000.0, 0.0), (2000.0, 1500.0), 150.0, c);
    let v = gerar_elevacao(&p, sul, Olhar::ParaDireita, &par);
    assert_eq!(
        retangulos(&v, camadas::PAREDE),
        vec![[0.0, 0.0, 4000.0, 2700.0]]
    );
    // Vizinha de outro ambiente, no mesmo nível (sem nível), no início: conta igual ao L, h de 0 a
    // 3925.
    let mut p = Projeto::novo("t");
    let a = ambiente(&mut p, "A", None);
    let b = ambiente(&mut p, "B", None);
    let sul = parede(&mut p, a, (0.0, 0.0), (4000.0, 0.0), 150.0, c);
    parede(&mut p, b, (0.0, 3000.0), (0.0, 0.0), 150.0, c);
    let v = gerar_elevacao(&p, sul, Olhar::ParaDireita, &par);
    assert_eq!(
        retangulos(&v, camadas::PAREDE),
        vec![[0.0, 0.0, 3925.0, 2700.0]]
    );
}

#[test]
fn no_de_tres_pontas_tira_o_interior_so_do_lado_da_parede_que_chega() {
    // Três paredes no ponto (0,0): o sul sai para a direita, a W3 chega de cima e a W7 sai para a
    // esquerda. A W3 chega no eixo do sul em x = 0 e tem 75 de cada lado: a face de dentro começa
    // em x = 75. Em h (ParaDireita, h = 4000 - s), de 0 a 3925; a cota total de dentro é 3925.
    // Pelo lado de fora, a W7 só fica em x <= 0: a face de fora vai de x = 0 a x = 4000 (h = s),
    // e a cota total de fora é 4000. A conferência com a planta (gerar_planta) não está neste
    // teste.
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    let c = LadoReferencia::Centro;
    let sul = parede(&mut p, amb, (0.0, 0.0), (4000.0, 0.0), 150.0, c);
    parede(&mut p, amb, (0.0, 3000.0), (0.0, 0.0), 150.0, c);
    parede(&mut p, amb, (0.0, 0.0), (-2000.0, 0.0), 150.0, c);
    let par = ParametrosVista::default();
    let dentro = gerar_elevacao(&p, sul, Olhar::ParaDireita, &par);
    assert_eq!(
        retangulos(&dentro, camadas::PAREDE),
        vec![[0.0, 0.0, 3925.0, 2700.0]]
    );
    assert!(medidas(&dentro).contains(&3925), "{:?}", medidas(&dentro));
    let fora = gerar_elevacao(&p, sul, Olhar::ParaEsquerda, &par);
    assert_eq!(
        retangulos(&fora, camadas::PAREDE),
        vec![[0.0, 0.0, 4000.0, 2700.0]]
    );
    assert!(medidas(&fora).contains(&4000), "{:?}", medidas(&fora));
}

#[test]
fn lado_de_referencia_esquerdo_e_direito_no_retangulo() {
    let par = ParametrosVista::default();
    // Esquerdo: o eixo é a face esquerda e a parede cresce para a direita de quem anda no sentido
    // do desenho. Na sala anti-horária, a direita é o lado de fora: o vão de dentro não tem corpo
    // nas pontas. De dentro, s de 0 a 4000, h = 4000 - s de 0 a 4000 (a face de dentro fica no
    // eixo, em y = 0). Cota 4000.
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    let [sul, _, _, _] = sala_com(&mut p, amb, LadoReferencia::Esquerdo);
    let v = gerar_elevacao(&p, sul, Olhar::ParaDireita, &par);
    assert_eq!(
        retangulos(&v, camadas::PAREDE),
        vec![[0.0, 0.0, 4000.0, 2700.0]]
    );
    assert!(medidas(&v).contains(&4000), "{:?}", medidas(&v));
    // Direito: o eixo é a face direita e a parede cresce para a esquerda de quem anda, ou seja, para
    // dentro da sala. W1 tem o corpo em y de 0 a 150; W2 (4000,0)->(4000,3000), em x de 3850 a
    // 4000; W4 (0,3000)->(0,0), em x de 0 a 150. O vão de dentro vai de x = 150 a x = 3850: em s, de
    // 150 a 3850; em h (ParaDireita, h = 4000 - s), de 150 a 3850. Cota 3700.
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    let [sul, _, _, _] = sala_com(&mut p, amb, LadoReferencia::Direito);
    let v = gerar_elevacao(&p, sul, Olhar::ParaDireita, &par);
    assert_eq!(
        retangulos(&v, camadas::PAREDE),
        vec![[150.0, 0.0, 3850.0, 2700.0]]
    );
    assert!(medidas(&v).contains(&3700), "{:?}", medidas(&v));
}

#[test]
fn religar_depois_de_mover_a_vizinha_da_mesma_medida_que_gerar_de_novo() {
    let par = ParametrosVista::default();
    let olhar = Olhar::ParaDireita;
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    let c = LadoReferencia::Centro;
    let sul = parede(&mut p, amb, (0.0, 0.0), (4000.0, 0.0), 150.0, c);
    let direita = parede(&mut p, amb, (4000.0, 0.0), (4000.0, 3000.0), 150.0, c);
    let antiga = gerar_elevacao(&p, sul, olhar, &par);
    // Move a vizinha 200 mm em x.
    alterar_parede(&mut p, direita, |w| {
        w.inicio = PontoPlanta::novo(4200.0, 0.0);
        w.fim = PontoPlanta::novo(4200.0, 3000.0);
    });
    let nova = gerar_elevacao(&p, sul, olhar, &par);
    let mut doc = antiga.documento.clone();
    let avisos = religar_cotas(
        &p,
        &mut doc,
        &ProjecaoDaVista::Elevacao { parede: sul, olhar },
        &par,
    );
    assert!(avisos.is_empty(), "{avisos:?}");
    assert_eq!(medidas_de(doc.modelo.iter()), medidas(&nova));
}

#[test]
fn porta_junto_do_canto_nao_parte_a_cadeia_de_vaos() {
    let par = ParametrosVista::default();
    // Porta de 900 na posição 0 da parede sul (s de 0 a 900): de dentro, h de 3100 a 4000. A borda
    // da face (3925) cai dentro do vão: a cadeia é 3025 (75 a 3100) e 900 (3100 a 4000); a total
    // continua 3850. Sem a regra, a cadeia dava 3025, 825 e 75.
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    let [sul, _, _, _] = sala(&mut p, amb, 4000.0, 3000.0, 150.0);
    abertura(
        &mut p,
        sul,
        TipoAbertura::Porta,
        0.0,
        900.0,
        sentido(LadoPorta::Esquerda, true),
    );
    let dentro = gerar_elevacao(&p, sul, Olhar::ParaDireita, &par);
    let m = medidas(&dentro);
    assert!(
        m.contains(&3025) && m.contains(&900) && m.contains(&3850),
        "{m:?}"
    );
    assert!(!m.contains(&825) && !m.contains(&75), "{m:?}");
}

#[test]
fn porta_encostada_no_fim_nao_parte_a_cadeia() {
    let par = ParametrosVista::default();
    // Porta na posição 3100 (s de 3100 a 4000): de dentro, h de 0 a 900. A borda de dentro (75)
    // cai dentro do vão: a cadeia é 900 (0 a 900) e 3025 (900 a 3925).
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    let [sul, _, _, _] = sala(&mut p, amb, 4000.0, 3000.0, 150.0);
    abertura(
        &mut p,
        sul,
        TipoAbertura::Porta,
        3100.0,
        900.0,
        sentido(LadoPorta::Esquerda, true),
    );
    let dentro = gerar_elevacao(&p, sul, Olhar::ParaDireita, &par);
    let m = medidas(&dentro);
    assert!(
        m.contains(&900) && m.contains(&3025) && m.contains(&3850),
        "{m:?}"
    );
    assert!(!m.contains(&75), "{m:?}");
}

#[test]
fn duas_portas_juntas_dao_900_2200_900() {
    let par = ParametrosVista::default();
    // Portas em s 0 a 900 (h 3100 a 4000) e em s 3100 a 4000 (h 0 a 900). Cadeia: 900, 2200, 900.
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    let [sul, _, _, _] = sala(&mut p, amb, 4000.0, 3000.0, 150.0);
    abertura(
        &mut p,
        sul,
        TipoAbertura::Porta,
        0.0,
        900.0,
        sentido(LadoPorta::Esquerda, true),
    );
    abertura(
        &mut p,
        sul,
        TipoAbertura::Porta,
        3100.0,
        900.0,
        sentido(LadoPorta::Esquerda, true),
    );
    let dentro = gerar_elevacao(&p, sul, Olhar::ParaDireita, &par);
    let m = medidas(&dentro);
    assert!(m.contains(&2200) && m.contains(&3850), "{m:?}");
    assert!(!m.contains(&825) && !m.contains(&75), "{m:?}");
}

#[test]
fn porta_do_canto_vista_de_fora_tem_cadeia_de_quatro_pontos() {
    let par = ParametrosVista::default();
    // Porta na posição 0 vista de fora: h = s, de 0 a 900. As bordas da face de fora são -75 e
    // 4075; a cadeia tem os quatro pontos -75, 0, 900, 4075: 75, 900 e 3175. Total 4150.
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "A", None);
    let [sul, _, _, _] = sala(&mut p, amb, 4000.0, 3000.0, 150.0);
    abertura(
        &mut p,
        sul,
        TipoAbertura::Porta,
        0.0,
        900.0,
        sentido(LadoPorta::Esquerda, true),
    );
    let fora = gerar_elevacao(&p, sul, Olhar::ParaEsquerda, &par);
    let m = medidas(&fora);
    assert!(
        m.contains(&75) && m.contains(&900) && m.contains(&3175),
        "{m:?}"
    );
    assert!(m.contains(&4150), "{m:?}");
}

#[test]
fn nivel_do_avaliador_junta_como_o_contorno() {
    // Sem nível: a parede sul fica no ambiente A; o nível dela é o mais baixo (Térreo), como no
    // contorno. A parede de B, no Térreo, chega no início do sul: a cota total é 3925 (h de 0 a
    // 3925), igual ao contorno.
    let par = ParametrosVista::default();
    let mut p = Projeto::novo("t");
    let terreo = nivel(&mut p, "Térreo", 0.0);
    let a = ambiente(&mut p, "A", None);
    let b = ambiente(&mut p, "B", Some(terreo));
    let c = LadoReferencia::Centro;
    let sul = parede(&mut p, a, (0.0, 0.0), (4000.0, 0.0), 150.0, c);
    parede(&mut p, b, (0.0, 3000.0), (0.0, 0.0), 150.0, c);
    let v = gerar_elevacao(&p, sul, Olhar::ParaDireita, &par);
    assert_eq!(
        retangulos(&v, camadas::PAREDE),
        vec![[0.0, 0.0, 3925.0, 2700.0]]
    );
    assert!(medidas(&v).contains(&3925), "{:?}", medidas(&v));
    assert!(!medidas(&v).contains(&4000), "{:?}", medidas(&v));
}
