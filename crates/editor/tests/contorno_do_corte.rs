//! O contorno guardado do corte, o retângulo do plano e a medição. Girar a câmera não refaz a conta; mudar o plano,
//! a cena ou a versão da cena refaz. O retângulo fica no plano e contém os cantos da cena. Realista não mostra o
//! contorno. O corte tira do lado retirado o que a seleção e a fita enxergam; o piso sob o bloco retirado continua sendo ponto de fita. A medição roda só em release (ver o `cfg_attr` dela).

use editor::TipoSnap;
use editor::camera::{TipoProjecao, VistaPronta};
use editor::exemplo::projeto_de_exemplo;
use editor::recurso_arquivo::hash_sha256;
use editor::selecao::Item;
use editor::sessao::Ferramenta;
use editor::{DirecaoDoCorte, Sessao};
use importador::Formato;
use importador::candidatas::Triangulo;
use importador::cena::{Cena, Eixo, Malha, Material, No};
use importador::escrita_glb::escrever_glb;
use modelo::{Id, ObjetoMalha, Recurso, Transformacao};
use std::collections::BTreeMap;
use vista3d::ModoVista;
use vista3d::corte::segmentos_do_corte;
use vista3d::matematica::{comprimento, cruz, dot, normalizar};
use vista3d::{Linha3d, PlanoDeCorte};

/// A cor do corte (laranja), como em `contorno_do_corte.rs`.
const COR: [u8; 4] = [255, 138, 0, 255];

fn sessao() -> Sessao {
    Sessao::com_projeto(projeto_de_exemplo())
}

/// Liga o corte na direção dada (com o ângulo, no Inclinado), na vista isométrica em perspectiva.
fn preparar(s: &mut Sessao, direcao: DirecaoDoCorte, angulo: Option<f64>) {
    s.definir_projecao(TipoProjecao::Perspectiva);
    s.definir_vista(VistaPronta::Isometrica);
    s.escolher_direcao_do_corte(direcao);
    if let Some(graus) = angulo {
        assert!(s.definir_angulo_do_corte(graus, 0.0));
    }
    s.alternar_corte_3d();
}

/// As linhas da cor do corte que a vista desenha agora.
fn linhas_do_corte(s: &mut Sessao) -> Vec<Linha3d> {
    s.anotacoes().into_iter().filter(|l| l.cor == COR).collect()
}

/// A distância de um ponto ao plano (mm).
fn distancia(plano: &PlanoDeCorte, p: [f64; 3]) -> f64 {
    plano.distancia(p)
}

#[test]
fn girar_a_camera_nao_refaz_o_contorno_e_mudar_o_plano_ou_a_cena_refaz() {
    let mut s = sessao();
    preparar(&mut s, DirecaoDoCorte::Deitado, None);
    s.cena();
    let _ = linhas_do_corte(&mut s);
    assert_eq!(s.contas_do_contorno(), 1);
    for i in 1..=10 {
        s.definir_azimute_da_camera(30.0 * i as f64);
        let _ = linhas_do_corte(&mut s);
    }
    assert_eq!(s.contas_do_contorno(), 1, "girar a câmera refez o contorno");

    s.definir_altura_corte_3d(900.0);
    let linhas = linhas_do_corte(&mut s);
    assert_eq!(
        s.contas_do_contorno(),
        2,
        "mudar a cota não refez o contorno"
    );
    let plano = s.corte_3d().expect("ligado");
    for l in linhas.iter().rev().take(4) {
        assert!(
            distancia(&plano, l.a).abs() < 1e-6,
            "o retângulo não está na cota nova"
        );
    }

    s.inverter_corte_3d();
    let _ = linhas_do_corte(&mut s);
    assert_eq!(s.contas_do_contorno(), 3, "inverter não refez o contorno");

    s.alternar_mostrar_a_demolir();
    s.cena();
    let _ = linhas_do_corte(&mut s);
    assert_eq!(
        s.contas_do_contorno(),
        4,
        "mudar a cena não refez o contorno"
    );
}

#[test]
fn o_retangulo_fica_no_plano_e_contem_os_cantos_da_cena() {
    let combinacoes = [
        (DirecaoDoCorte::Deitado, None),
        (DirecaoDoCorte::DeFrente, None),
        (DirecaoDoCorte::Inclinado, Some(30.0)),
        (DirecaoDoCorte::Inclinado, Some(40.0)),
    ];
    for (direcao, angulo) in combinacoes {
        let mut s = sessao();
        preparar(&mut s, direcao, angulo);
        let caixa = s.cena().caixa();
        let linhas = linhas_do_corte(&mut s);
        let plano = s.corte_3d().expect("ligado");
        let retangulo = &linhas[linhas.len() - 4..];
        for l in retangulo {
            assert!(
                distancia(&plano, l.a).abs() < 1e-6,
                "{direcao:?}: canto fora do plano"
            );
            assert!(
                distancia(&plano, l.b).abs() < 1e-6,
                "{direcao:?}: canto fora do plano"
            );
        }
        // Os eixos do plano, como no módulo: u = normalizar(e × Z), ou X; v = e × u.
        let e = plano.normal();
        let cz = cruz(e, [0.0, 0.0, 1.0]);
        let u = if comprimento(cz) < 1e-6 {
            [1.0, 0.0, 0.0]
        } else {
            normalizar(cz)
        };
        let v = cruz(e, u);
        let coords = |p: [f64; 3]| (dot(u, p), dot(v, p));
        let (mut umin, mut umax, mut vmin, mut vmax) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
        for l in retangulo {
            for p in [l.a, l.b] {
                let (a, b) = coords(p);
                umin = umin.min(a);
                umax = umax.max(a);
                vmin = vmin.min(b);
                vmax = vmax.max(b);
            }
        }
        for p in caixa.cantos() {
            let (a, b) = coords(p);
            assert!(
                a >= umin - 1e-6 && a <= umax + 1e-6 && b >= vmin - 1e-6 && b <= vmax + 1e-6,
                "{direcao:?}: o canto {p:?} ficou fora do retângulo"
            );
        }
    }
}

#[test]
fn realista_nao_mostra_o_contorno_e_sombreado_mostra() {
    let mut s = sessao();
    preparar(&mut s, DirecaoDoCorte::Deitado, None);
    assert!(!linhas_do_corte(&mut s).is_empty());
    s.definir_modo_vista(ModoVista::Realista);
    assert!(
        linhas_do_corte(&mut s).is_empty(),
        "o Realista mostrou o contorno"
    );
    s.definir_modo_vista(ModoVista::Sombreado);
    assert!(
        !linhas_do_corte(&mut s).is_empty(),
        "o Sombreado não mostrou o contorno"
    );
}

#[test]
fn o_recorte_de_objetos_nao_muda_as_linhas_do_corte() {
    let combinacoes = [
        (DirecaoDoCorte::Deitado, None),
        (DirecaoDoCorte::DeFrente, None),
        (DirecaoDoCorte::Inclinado, Some(30.0)),
        (DirecaoDoCorte::Inclinado, Some(40.0)),
    ];
    for (direcao, angulo) in combinacoes {
        let mut s = sessao();
        preparar(&mut s, direcao, angulo);
        let cena = s.cena();
        let plano = s.corte_3d().expect("ligado");
        // A conta sem pular nenhum objeto, segmento a segmento, na ordem dos objetos.
        let mut esperado: Vec<([f64; 3], [f64; 3])> = Vec::new();
        for o in &cena.objetos {
            esperado.extend(segmentos_do_corte(&o.malha, &plano));
        }
        let linhas = linhas_do_corte(&mut s);
        let contorno = &linhas[..linhas.len() - 4];
        assert_eq!(
            contorno.len(),
            esperado.len(),
            "{direcao:?}: número de segmentos"
        );
        for (l, (a, b)) in contorno.iter().zip(&esperado) {
            assert_eq!((l.a, l.b), (*a, *b), "{direcao:?}: segmento diferente");
        }
    }
}

/// Dois blocos em lados opostos do plano (1 m de cada lado do centro, ao longo do eixo). Sem corte, os dois entram na
/// seleção por caixa; com o corte, só o que fica; com o lado invertido, só o outro. Na fita, o bloco retirado não é
/// medido: com o corte ligado, o ponto do snap não é face do bloco retirado (pode ser o piso sob ele).
#[test]
fn o_objeto_retirado_nao_e_selecionado_nem_medido() {
    let (l, alt) = (1000.0, 700.0);
    let mods = Default::default();
    for (direcao, angulo) in [
        (DirecaoDoCorte::DeFrente, None),
        (DirecaoDoCorte::Inclinado, Some(30.0)),
    ] {
        let e = {
            let (mut sonda, _) = sessao_com_blocos(2, 10, &|_| [0.0; 3]);
            sonda.escolher_direcao_do_corte(direcao);
            if let Some(g) = angulo {
                assert!(sonda.definir_angulo_do_corte(g, 0.0));
            }
            sonda.corte_ajustavel().eixo()
        };
        let (mut s, ids) = sessao_com_blocos(2, 4000, &|k| {
            let sinal = if k == 0 { -1000.0 } else { 1000.0 };
            [sinal * e[0], sinal * e[1], sinal * e[2]]
        });
        // Os índices (0 e 1) dos dois blocos que entram na seleção, pelos ids que o builder devolveu.
        let dos_blocos = |itens: &[Item]| -> Vec<usize> {
            (0..2)
                .filter(|&k| itens.contains(&Item::Decoracao(ids[k])))
                .collect()
        };
        s.definir_viewport(l, alt);
        s.enquadrar_tudo();
        s.selecionar_caixa((0.0, 0.0), (l, alt), mods);
        let sem: Vec<Item> = s.selecao().itens().collect();
        assert_eq!(
            dos_blocos(&sem),
            vec![0, 1],
            "{direcao:?}: sem corte, os dois blocos devem entrar"
        );

        s.escolher_direcao_do_corte(direcao);
        if let Some(g) = angulo {
            assert!(s.definir_angulo_do_corte(g, 0.0));
        }
        s.alternar_corte_3d();
        plano_no_meio_dos_blocos(&mut s);
        let plano = s.corte_3d().expect("ligado");
        let (r, guarda) = {
            let cena = s.cena();
            let centro_de = |k: usize| {
                cena.objetos
                    .iter()
                    .find(|o| o.nome == format!("Bloco {k}"))
                    .expect("bloco na cena")
                    .caixa
                    .centro()
            };
            let r = (0..2)
                .find(|&k| plano.distancia(centro_de(k)) < 0.0)
                .expect("um bloco do lado retirado");
            (r, 1 - r)
        };
        s.selecionar_caixa((0.0, 0.0), (l, alt), mods);
        let com: Vec<Item> = s.selecao().itens().collect();
        assert_eq!(
            dos_blocos(&com),
            vec![guarda],
            "{direcao:?}: com o corte, só o bloco que fica"
        );

        s.inverter_corte_3d();
        s.selecionar_caixa((0.0, 0.0), (l, alt), mods);
        let invertido: Vec<Item> = s.selecao().itens().collect();
        assert_eq!(
            dos_blocos(&invertido),
            vec![r],
            "{direcao:?}: invertido, só o outro lado"
        );
        s.inverter_corte_3d();

        // Fita: com o corte ligado, o bloco retirado não é medido (o ponto do snap fica do lado que fica).
        let centro_r = {
            let cena = s.cena();
            cena.objetos
                .iter()
                .find(|o| o.nome == format!("Bloco {r}"))
                .expect("bloco na cena")
                .caixa
                .centro()
        };
        let p = s
            .camera_vista()
            .projetar(centro_r, l, alt)
            .expect("aparece");
        s.definir_ferramenta(Ferramenta::FitaMetrica);
        s.alternar_corte_3d();
        let sem_corte = s.fita_mover(p.0, p.1);
        assert!(
            sem_corte.is_some_and(
                |snap| snap.tipo != TipoSnap::Piso && plano.distancia(snap.ponto) < 0.0
            ),
            "{direcao:?}: sem corte, a fita tem de pegar o bloco retirado, não o piso"
        );
        s.alternar_corte_3d();
        let com_corte = s.fita_mover(p.0, p.1);
        // Com o corte, o ponteiro sobre o bloco retirado não acha face, aresta nem vértice dele. O que pode sair é o
        // piso sob o ponteiro (ele não é objeto da cena e o corte não o retira), ou um ponto do lado que fica.
        assert!(
            com_corte.is_none_or(
                |snap| snap.tipo == TipoSnap::Piso || plano.distancia(snap.ponto) >= -1e-6
            ),
            "{direcao:?}: a fita mediu o bloco retirado: {com_corte:?}"
        );
        s.definir_ferramenta(Ferramenta::Selecionar);
    }
}

/// Um bloco de `triangulos` triângulos inclinados (z de 0 a cerca de 400 mm), em grade, para o plano cruzar.
fn cena_do_bloco(triangulos: usize) -> Cena {
    let tris = (0..triangulos)
        .map(|i| {
            let (x, y, z) = (
                (i % 100) as f64 * 0.01,
                (i / 100) as f64 * 0.01,
                (i % 100) as f64 * 0.01,
            );
            Triangulo {
                posicoes: [[x, y, z], [x + 0.008, y, z + 0.5], [x, y + 0.008, z + 0.9]],
                material: Some(0),
                uvs: None,
                uv_para_veio: true,
            }
        })
        .collect();
    Cena {
        formato: Formato::Glb,
        mm_por_unidade: 1000.0,
        unidade_informada: true,
        eixo_para_cima: Eixo::Y,
        gerador: None,
        medicao_incompleta: None,
        malhas: vec![Malha {
            nome: Some("Malha".to_owned()),
            triangulos: tris,
            extras: None,
        }],
        nos: vec![No {
            nome: Some("Bloco".to_owned()),
            pai: None,
            filhos: Vec::new(),
            malha: Some(0),
            candidata: None,
            corpos: Vec::new(),
            matriz_local: [
                1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
            ],
            matriz_global: [
                1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
            ],
            indice_origem: 0,
            extras: None,
        }],
        raizes: vec![0],
        materiais: vec![Material {
            nome: Some("Padrao".to_owned()),
            cor_base: [0.8, 0.8, 0.8, 1.0],
            opacidade: 1.0,
            vidro: false,
            textura_cor_base: None,
            extras: None,
        }],
        texturas: Vec::new(),
        avisos: Vec::new(),
        ocorrencias: Vec::new(),
        extras: None,
    }
}

/// Uma sessão com `n` blocos de `triangulos` triângulos, cada um na posição `posicao(k)` (mm).
fn sessao_com_blocos(
    n: usize,
    triangulos: usize,
    posicao: &dyn Fn(usize) -> [f64; 3],
) -> (Sessao, Vec<Id<ObjetoMalha>>) {
    let mut projeto = projeto_de_exemplo();
    let glb = escrever_glb(&cena_do_bloco(triangulos)).expect("escrever o GLB");
    let hash = hash_sha256(&glb);
    let mut recursos = BTreeMap::new();
    recursos.insert(format!("{hash}.glb"), glb);
    let ambiente = projeto.ambientes().iter().next().expect("ambiente").0;
    let ids = projeto
        .transacao("Blocos do corte", |tx| {
            let id_rec = tx.inserir(Recurso {
                nome_original: "bloco.glb".to_owned(),
                extensao: "glb".to_owned(),
                hash: hash.clone(),
            });
            let mut ids = Vec::with_capacity(n);
            for k in 0..n {
                let p = posicao(k);
                ids.push(tx.inserir(ObjetoMalha {
                    credito: None,
                    parametrico: None,
                    nome: format!("Bloco {k}"),
                    recurso: id_rec,
                    posicao: Transformacao::translacao(p[0], p[1], p[2]),
                    ambiente,
                    etiquetas: Vec::new(),
                    dicas: None,
                    mm_por_unidade: None,
                    partes_ocultas: Vec::new(),
                    impressoes_das_partes: Vec::new(),
                    quarentena: None,
                    partes_em_quarentena: Vec::new(),
                    impressoes_das_partes_em_quarentena: Vec::new(),
                    liberado_pela_pessoa: false,
                    recurso_original: None,
                    arquivo_original: None,
                    laudo: None,
                }));
            }
            Ok(ids)
        })
        .expect("transação válida")
        .0;
    let (sessao, avisos) = Sessao::de_arquivo(projeto, &recursos);
    assert!(avisos.is_empty(), "avisos inesperados: {avisos:?}");
    (sessao, ids)
}

/// Põe o plano do corte entre os centros de `Bloco 0` e `Bloco 1`. A cota vem da caixa da cena (que inclui os blocos
/// e os móveis do exemplo), então não dá para prever onde o plano cai: mede a relação cota e posição ao longo da
/// normal com duas cotas e põe a cota que cai no meio. Confere que o plano separa os dois.
fn plano_no_meio_dos_blocos(s: &mut Sessao) {
    let (c0, c1) = {
        let cena = s.cena();
        let centro = |k: usize| {
            cena.objetos
                .iter()
                .find(|o| o.nome == format!("Bloco {k}"))
                .expect("bloco na cena")
                .caixa
                .centro()
        };
        (centro(0), centro(1))
    };
    let posicao = |s: &Sessao| {
        let p = s.corte_3d().expect("ligado");
        (p.normal(), dot(p.normal(), p.ponto()))
    };
    assert!(s.definir_posicao_do_corte(0.0));
    let (normal, a) = posicao(s);
    assert!(s.definir_posicao_do_corte(1000.0));
    let inclinacao = (posicao(s).1 - a) / 1000.0;
    assert!(
        (inclinacao.abs() - 1.0).abs() < 1e-9,
        "a cota deve andar 1 mm por mm: {inclinacao}"
    );
    let meio = [0, 1, 2].map(|i| (c0[i] + c1[i]) / 2.0);
    let cota = (dot(normal, meio) - a) / inclinacao;
    assert!(s.definir_posicao_do_corte(cota));
    let plano = s.corte_3d().expect("ligado");
    assert!(
        plano.distancia(c0) * plano.distancia(c1) < 0.0,
        "o plano deve separar os dois blocos"
    );
}

/// O tempo (ms) de uma chamada.
fn tempo_ms(f: impl FnOnce()) -> f64 {
    let t = std::time::Instant::now();
    f();
    t.elapsed().as_secs_f64() * 1e3
}

/// A mediana de uma lista de tempos (ms).
fn mediana(mut v: Vec<f64>) -> f64 {
    v.sort_by(|a, b| a.partial_cmp(b).expect("tempo finito"));
    v[v.len() / 2]
}

/// Medição de velocidade (release). Mede o contorno com o plano mudando e parado, com 5% dos blocos cruzados, e o
/// arrasto com o painel e a seta.
#[test]
#[cfg_attr(debug_assertions, ignore = "rodada diária: mede velocidade em release")]
fn medicao() {
    const REPETICOES: usize = 20;

    // (i) e (iii): os 500 blocos (z de 0 a 398 mm) são cortados pelo plano horizontal de 200 mm.
    let (mut todos, _) = sessao_com_blocos(500, 4000, &|k| [k as f64 * 500.0, 0.0, 0.0]);
    let triangulos: usize = todos
        .cena()
        .objetos
        .iter()
        .map(|o| o.malha.triangulos.len())
        .sum();
    let objetos = todos.cena().objetos.len();
    todos.alternar_corte_3d();
    todos.definir_altura_corte_3d(200.0);
    let _ = todos.anotacoes();
    let mut mudando = Vec::new();
    for k in 0..REPETICOES {
        todos.definir_altura_corte_3d(200.0 + (k % 2) as f64);
        mudando.push(tempo_ms(|| {
            let _ = todos.anotacoes();
        }));
    }
    let contas_mudando = todos.contas_do_contorno();
    let mut parado = Vec::new();
    for _ in 0..REPETICOES {
        parado.push(tempo_ms(|| {
            let _ = todos.anotacoes();
        }));
    }
    let contas_parado = todos.contas_do_contorno();
    let (med_i, med_iii) = (mediana(mudando), mediana(parado));

    // (ii): só 25 blocos (5%) cruzam; os outros 475 estão 10 m abaixo do plano, do lado que fica.
    let (mut cinco, _) = sessao_com_blocos(500, 4000, &|k| {
        [k as f64 * 500.0, 0.0, if k < 25 { 0.0 } else { -10_000.0 }]
    });
    cinco.alternar_corte_3d();
    cinco.definir_altura_corte_3d(200.0);
    let _ = cinco.anotacoes();
    let mut poucos = Vec::new();
    for k in 0..REPETICOES {
        cinco.definir_altura_corte_3d(200.0 + (k % 2) as f64);
        poucos.push(tempo_ms(|| {
            let _ = cinco.anotacoes();
        }));
    }
    let med_ii = mediana(poucos);

    // (iv): um arrasto de 1 px (definir_cota pelo arrasto), com o painel e a seta.
    let mut arrasto = Vec::new();
    for k in 0..REPETICOES {
        let base = todos.seta_do_corte().expect("há seta").base;
        arrasto.push(tempo_ms(|| {
            assert!(todos.iniciar_arrasto_alca_corte(base));
            let _ = todos.atualizar_arrasto_alca_corte((base.0, base.1 + 1.0 + (k % 2) as f64));
            todos.encerrar_arrasto_alca_corte();
            let _ = todos.painel_do_corte();
            let _ = todos.seta_do_corte();
        }));
    }
    let med_iv = mediana(arrasto);

    // (v): arrasto pela barra com os 2 milhões cruzando: o contorno leve, só o retângulo.
    todos.mover_corte_pela_barra(true);
    let mut arrastando = Vec::new();
    // Cotas que ainda não foram medidas: 200 e 201 estão guardadas da parte (i), e o guardado não é leve.
    for k in 0..REPETICOES {
        todos.definir_altura_corte_3d(202.0 + (k % 2) as f64);
        arrastando.push(tempo_ms(|| {
            let _ = todos.anotacoes();
        }));
        assert!(
            todos.contorno_leve(),
            "(v): o arrasto pela barra com 2 milhões cruzando é leve"
        );
    }
    todos.mover_corte_pela_barra(false);
    let med_v = mediana(arrastando);

    println!("medicao: objetos={objetos} triangulos={triangulos} repeticoes={REPETICOES}");
    println!("medicao: (v) anotacoes, arrasto pela barra, todos cruzam: {med_v:.2} ms");
    println!(
        "medicao: contas do contorno: {contas_mudando} com o plano mudando, {contas_parado} depois de {REPETICOES} com o plano parado"
    );
    println!("medicao: (i) anotacoes, plano mudando, todos cruzam: {med_i:.2} ms");
    println!("medicao: (ii) anotacoes, plano mudando, 5% cruzam: {med_ii:.2} ms");
    println!("medicao: (iii) anotacoes, plano parado: {med_iii:.2} ms");
    println!("medicao: (iv) arrasto + painel + seta: {med_iv:.2} ms");
    assert!(
        med_iii * 10.0 < med_i,
        "o plano parado ({med_iii:.2} ms) não ficou abaixo de 1/10 do plano mudando ({med_i:.2} ms)"
    );
}

/// Uma sessão com `n` blocos de 4000 triângulos, todos na origem, e o corte Deitado ligado a 200 mm: os blocos cruzam
/// o plano (os blocos vão de 0 a 398 mm).
fn sessao_com_corte_nos_blocos(n: usize) -> Sessao {
    let (mut s, _) = sessao_com_blocos(n, 4000, &|_| [0.0, 0.0, 0.0]);
    preparar(&mut s, DirecaoDoCorte::Deitado, None);
    assert!(s.definir_altura_corte_3d(200.0));
    s
}

#[test]
fn arrasto_com_muitos_triangulos_desenha_so_o_retangulo_e_volta_ao_soltar() {
    // 60 blocos de 4000 triângulos: 240 mil cruzando, acima do limite do arrasto leve.
    let mut s = sessao_com_corte_nos_blocos(60);
    let _ = linhas_do_corte(&mut s);
    let contas = s.contas_do_contorno();
    s.mover_corte_pela_barra(true);
    assert!(s.definir_altura_corte_3d(250.0));
    let durante = linhas_do_corte(&mut s);
    assert_eq!(
        durante.len(),
        4,
        "durante o arrasto, só o retângulo do plano"
    );
    assert!(s.contorno_leve());
    assert_eq!(s.contas_do_contorno(), contas, "o arrasto leve não conta");
    s.mover_corte_pela_barra(false);
    let depois = linhas_do_corte(&mut s);
    assert!(depois.len() > 4, "ao soltar, o contorno volta");
    assert!(!s.contorno_leve());
    assert_eq!(s.contas_do_contorno(), contas + 1);
}

#[test]
fn arrasto_com_160_e_200_mil_triangulos_acompanha() {
    // 40 blocos (160 mil) e 49 blocos (196 mil, mais 216 do móvel de exemplo que cruza o plano): abaixo do limite.
    for n in [40, 49] {
        let mut s = sessao_com_corte_nos_blocos(n);
        let _ = linhas_do_corte(&mut s);
        let contas = s.contas_do_contorno();
        s.mover_corte_pela_barra(true);
        assert!(s.definir_altura_corte_3d(250.0));
        let durante = linhas_do_corte(&mut s);
        assert!(durante.len() > 4, "{n} blocos: a linha acompanha o arrasto");
        assert!(!s.contorno_leve(), "{n} blocos: não é leve");
        assert_eq!(s.contas_do_contorno(), contas + 1, "{n} blocos");
        s.mover_corte_pela_barra(false);
    }
}

#[test]
fn parar_completa_o_contorno_e_mover_de_novo_volta_ao_leve() {
    let mut s = sessao_com_corte_nos_blocos(60);
    let _ = linhas_do_corte(&mut s);
    s.mover_corte_pela_barra(true);
    assert!(s.definir_altura_corte_3d(250.0));
    assert_eq!(linhas_do_corte(&mut s).len(), 4);
    s.completar_contorno_do_corte();
    let parado = linhas_do_corte(&mut s);
    assert!(parado.len() > 4, "parado, o contorno completo volta");
    assert!(!s.contorno_leve());
    assert!(s.definir_altura_corte_3d(300.0));
    assert_eq!(
        linhas_do_corte(&mut s).len(),
        4,
        "mover de novo volta ao leve"
    );
    assert!(s.contorno_leve());
    s.mover_corte_pela_barra(false);
}

#[test]
fn sem_pisca_pisca_o_leve_continua_ate_soltar() {
    let mut s = sessao_com_corte_nos_blocos(60);
    let _ = linhas_do_corte(&mut s);
    s.mover_corte_pela_barra(true);
    assert!(s.definir_altura_corte_3d(250.0));
    assert_eq!(linhas_do_corte(&mut s).len(), 4);
    let contas = s.contas_do_contorno();
    // Acima dos blocos, onde quase nada cruza: o leve continua até soltar.
    assert!(s.definir_altura_corte_3d(5000.0));
    assert_eq!(linhas_do_corte(&mut s).len(), 4);
    assert!(s.contorno_leve());
    assert_eq!(s.contas_do_contorno(), contas, "o leve não virou completo");
    s.mover_corte_pela_barra(false);
}

#[test]
fn esc_no_arrasto_da_seta_volta_a_completa() {
    let mut s = sessao_com_corte_nos_blocos(60);
    let _ = linhas_do_corte(&mut s);
    let contas = s.contas_do_contorno();
    let posicao = s.painel_do_corte().posicao;
    let ponta = s.seta_do_corte().expect("há seta").ponta_mais;
    assert!(s.iniciar_arrasto_alca_corte(ponta), "a seta pega na ponta");
    // Sem mexer o plano, o guardado ainda vale (o contorno completo). Com o ponteiro movido, o arrasto fica leve.
    assert!(
        s.atualizar_arrasto_alca_corte((ponta.0, ponta.1 + 10.0)),
        "o ponteiro move a cota"
    );
    assert_eq!(
        linhas_do_corte(&mut s).len(),
        4,
        "arrastando a seta, só o retângulo"
    );
    assert!(s.contorno_leve());
    assert!(s.cancelar_arrasto_alca_corte(), "o Esc cancela o arrasto");
    assert_eq!(
        s.painel_do_corte().posicao,
        posicao,
        "o Esc volta à cota do começo"
    );
    let depois = linhas_do_corte(&mut s);
    assert!(depois.len() > 4, "depois do Esc, o contorno completo volta");
    assert!(!s.contorno_leve());
    assert_eq!(
        s.contas_do_contorno(),
        contas,
        "o Esc volta ao contorno guardado, sem conta nova"
    );
}

#[test]
fn barra_com_definir_posicao_fica_leve_ate_soltar() {
    let mut s = sessao_com_corte_nos_blocos(60);
    let _ = linhas_do_corte(&mut s);
    let contas = s.contas_do_contorno();
    let posicao = s.painel_do_corte().posicao;
    s.mover_corte_pela_barra(true);
    assert!(
        s.definir_posicao_do_corte(posicao + 50.0),
        "a barra move o corte"
    );
    assert_eq!(linhas_do_corte(&mut s).len(), 4);
    assert!(s.contorno_leve());
    assert!(
        s.definir_posicao_do_corte(posicao + 5000.0),
        "para fora dos blocos"
    );
    assert_eq!(linhas_do_corte(&mut s).len(), 4);
    assert_eq!(s.contas_do_contorno(), contas, "a barra não vira completo");
    s.mover_corte_pela_barra(false);
    let _ = linhas_do_corte(&mut s);
    assert_eq!(
        s.contas_do_contorno(),
        contas + 1,
        "ao soltar, a conta completa volta"
    );
}

#[test]
fn soltar_a_seta_traz_a_linha_e_o_proximo_arrasto_nao_herda_o_leve() {
    // 60 blocos (240 mil cruzando): o arrasto da seta fica leve. Soltar a seta traz a linha de volta; um arrasto novo
    // pela barra, com o plano acima dos blocos (nada cruza), não pode herdar o leve: a conta completa roda.
    let mut s = sessao_com_corte_nos_blocos(60);
    let _ = linhas_do_corte(&mut s);
    let ponta = s.seta_do_corte().expect("há seta").ponta_mais;
    assert!(s.iniciar_arrasto_alca_corte(ponta), "a seta pega na ponta");
    assert!(s.atualizar_arrasto_alca_corte((ponta.0, ponta.1 + 10.0)));
    assert_eq!(
        linhas_do_corte(&mut s).len(),
        4,
        "arrastando a seta, só o retângulo"
    );
    assert!(s.contorno_leve());
    s.encerrar_arrasto_alca_corte();
    assert!(
        linhas_do_corte(&mut s).len() > 4,
        "soltar a seta traz a linha"
    );
    assert!(!s.contorno_leve());
    let contas = s.contas_do_contorno();
    s.mover_corte_pela_barra(true);
    assert!(s.definir_altura_corte_3d(5000.0));
    let _ = linhas_do_corte(&mut s);
    assert!(
        !s.contorno_leve(),
        "o arrasto novo não herda o leve da seta"
    );
    assert_eq!(s.contas_do_contorno(), contas + 1, "a conta completa roda");
    s.mover_corte_pela_barra(false);
}

#[test]
fn ao_soltar_a_seta_as_linhas_voltam_iguais_a_uma_sessao_nova_na_mesma_cota() {
    let mut s = sessao_com_corte_nos_blocos(60);
    let _ = linhas_do_corte(&mut s);
    let ponta = s.seta_do_corte().expect("há seta").ponta_mais;
    assert!(s.iniciar_arrasto_alca_corte(ponta));
    assert!(s.atualizar_arrasto_alca_corte((ponta.0, ponta.1 + 10.0)));
    s.encerrar_arrasto_alca_corte();
    let solta = ordenadas(linhas_do_corte(&mut s));
    let cota = s.corte_ajustavel().cota();
    let mut nova = sessao_com_corte_nos_blocos(60);
    assert!(nova.definir_altura_corte_3d(cota));
    let limpa = ordenadas(linhas_do_corte(&mut nova));
    assert_eq!(solta.len(), limpa.len(), "mesmo número de linhas");
    for (a, b) in solta.iter().zip(limpa.iter()) {
        assert_eq!(
            a, b,
            "a linha volta igual, uma a uma (na mesma ordem depois de ordenar)"
        );
    }
}

#[test]
fn desligar_com_a_barra_apertada_nao_prende_o_leve() {
    let mut s = sessao_com_corte_nos_blocos(60);
    let _ = linhas_do_corte(&mut s);
    s.mover_corte_pela_barra(true);
    assert!(s.definir_altura_corte_3d(250.0));
    assert_eq!(linhas_do_corte(&mut s).len(), 4);
    s.alternar_corte_3d();
    s.alternar_corte_3d();
    assert!(
        linhas_do_corte(&mut s).len() > 4,
        "ligado de novo, a linha volta completa"
    );
    assert!(!s.contorno_leve());
    // Pegar e soltar a seta depois disso: o soltar traz a linha (a barra não ficou presa).
    let ponta = s.seta_do_corte().expect("há seta").ponta_mais;
    assert!(s.iniciar_arrasto_alca_corte(ponta));
    assert!(s.atualizar_arrasto_alca_corte((ponta.0, ponta.1 + 10.0)));
    s.encerrar_arrasto_alca_corte();
    assert!(
        linhas_do_corte(&mut s).len() > 4,
        "soltar a seta traz a linha"
    );
    assert!(!s.contorno_leve());
}

#[test]
fn completar_se_parou_so_vale_com_arrasto_em_curso() {
    let mut s = sessao_com_corte_nos_blocos(60);
    let _ = linhas_do_corte(&mut s);
    s.mover_corte_pela_barra(true);
    assert!(s.definir_altura_corte_3d(250.0));
    assert_eq!(linhas_do_corte(&mut s).len(), 4);
    assert!(
        s.completar_se_parou(),
        "com a barra em curso, a parada completa"
    );
    assert!(linhas_do_corte(&mut s).len() > 4, "a linha volta completa");
    assert!(!s.contorno_leve());
    s.mover_corte_pela_barra(false);
    assert!(!s.completar_se_parou(), "sem arrasto, nada");
    let ponta = s.seta_do_corte().expect("há seta").ponta_mais;
    assert!(s.iniciar_arrasto_alca_corte(ponta));
    assert!(
        s.completar_se_parou(),
        "com a seta em curso, a parada completa"
    );
    s.encerrar_arrasto_alca_corte();
    s.alternar_corte_3d();
    assert!(!s.completar_se_parou(), "desligado, nada");
}

/// As linhas na ordem das coordenadas: a comparação de duas sessões não depende da ordem em que cada uma as devolve.
fn ordenadas(mut linhas: Vec<Linha3d>) -> Vec<Linha3d> {
    linhas.sort_by(|p, q| {
        p.a.partial_cmp(&q.a)
            .expect("coordenada finita")
            .then(p.b.partial_cmp(&q.b).expect("coordenada finita"))
    });
    linhas
}
