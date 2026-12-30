//! O contorno guardado do corte, o retângulo do plano e a medição. Girar a câmera não refaz a conta; mudar o plano,
//! a cena ou a versão da cena refaz. O retângulo fica no plano e contém os cantos da cena. Realista não mostra o
//! contorno. O corte não muda a seleção nem a fita. A medição roda só em release (ver o `cfg_attr` dela).

use editor::camera::{TipoProjecao, VistaPronta};
use editor::exemplo::projeto_de_exemplo;
use editor::recurso_arquivo::hash_sha256;
use editor::{DirecaoDoCorte, Sessao};
use importador::Formato;
use importador::candidatas::Triangulo;
use importador::cena::{Cena, Eixo, Malha, Material, No};
use importador::escrita_glb::escrever_glb;
use modelo::{ObjetoMalha, Recurso, Transformacao};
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

#[test]
fn o_corte_nao_muda_a_selecao_nem_a_fita() {
    // Mesma sessão e mesma câmera: só o corte muda entre as duas medidas (os ids dos objetos são da sessão).
    let (l, a) = (1000.0, 700.0);
    for (direcao, angulo) in [
        (DirecaoDoCorte::DeFrente, None),
        (DirecaoDoCorte::Inclinado, Some(30.0)),
    ] {
        let mut s = sessao();
        s.definir_viewport(l, a);
        s.definir_projecao(TipoProjecao::Perspectiva);
        s.definir_vista(VistaPronta::Frente);
        let mods = Default::default();
        s.selecionar_caixa((0.0, 0.0), (l, a), mods);
        let selecao_sem: Vec<_> = s.selecao().itens().collect();
        let fita_sem = s.fita_mover(l * 0.5, a * 0.5).map(|x| format!("{x:?}"));
        s.escolher_direcao_do_corte(direcao);
        if let Some(graus) = angulo {
            assert!(s.definir_angulo_do_corte(graus, 0.0));
        }
        s.alternar_corte_3d();
        s.selecionar_caixa((0.0, 0.0), (l, a), mods);
        // O corte só tira itens da seleção (o objeto do lado retirado não entra); não põe item novo.
        let selecao_com: Vec<_> = s.selecao().itens().collect();
        assert!(
            selecao_com.iter().all(|i| selecao_sem.contains(i)),
            "{direcao:?}: o corte pôs na seleção um item que não estava"
        );
        assert_eq!(
            fita_sem,
            s.fita_mover(l * 0.5, a * 0.5).map(|x| format!("{x:?}")),
            "{direcao:?}: o corte mudou a fita"
        );
    }
}

/// Um bloco de `triangulos` triângulos inclinados (z de 0 a cerca de 2 m), em grade, para o plano cruzar.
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

/// Uma sessão com 500 objetos, cada um de `triangulos_por_objeto` triângulos, deslocado em z por `zoff(k)` mm.
fn sessao_de_medicao(triangulos_por_objeto: usize, zoff: &dyn Fn(usize) -> f64) -> Sessao {
    let mut projeto = projeto_de_exemplo();
    let glb = escrever_glb(&cena_do_bloco(triangulos_por_objeto)).expect("escrever o GLB");
    let hash = hash_sha256(&glb);
    let mut recursos = BTreeMap::new();
    recursos.insert(format!("{hash}.glb"), glb);
    let ambiente = projeto.ambientes().iter().next().expect("ambiente").0;
    projeto
        .transacao("Blocos da medição", |tx| {
            let id_rec = tx.inserir(Recurso {
                nome_original: "bloco.glb".to_owned(),
                extensao: "glb".to_owned(),
                hash: hash.clone(),
            });
            for k in 0..500 {
                tx.inserir(ObjetoMalha {
                    credito: None,
                    parametrico: None,
                    nome: format!("Bloco {k}"),
                    recurso: id_rec,
                    posicao: Transformacao::translacao(k as f64 * 500.0, 0.0, zoff(k)),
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
                });
            }
            Ok(())
        })
        .expect("transação válida");
    let (sessao, avisos) = Sessao::de_arquivo(projeto, &recursos);
    assert!(avisos.is_empty(), "avisos inesperados: {avisos:?}");
    sessao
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
    let mut todos = sessao_de_medicao(4000, &|_| 0.0);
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

    // (ii): só 25 blocos (5%) cruzam; os outros estão 10 m acima do plano.
    let mut cinco = sessao_de_medicao(4000, &|k| if k < 25 { 0.0 } else { 10_000.0 });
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

    println!("medicao: objetos={objetos} triangulos={triangulos} repeticoes={REPETICOES}");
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
