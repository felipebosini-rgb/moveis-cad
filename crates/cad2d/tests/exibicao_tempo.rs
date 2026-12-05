//! O **tempo** da montagem da exibição tem teto (revisão do PR 32, segunda passada, achados N1,
//! N4 e N5). O tempo de uma hachura de padrão ou de uma janela se repetia a cada inserção do bloco
//! que a continha e não entrava em teto nenhum: 900 cópias de uma hachura de 100 mil lados levavam
//! 6,7 s, 1000 famílias de linhas 2,4 s, 20 mil anéis concêntricos 4 s e um leque de três níveis
//! levaria cerca de uma hora. Agora a mesma hachura é calculada uma vez por montagem, o trabalho
//! de todas as hachuras tem teto (com aviso) e a janela dentro de bloco não monta o polígono.
//!
//! Os limites de tempo têm folga larga (e um valor para debug) para não falhar por máquina lenta;
//! o que eles pegam é a diferença de ordem de grandeza.

use std::time::{Duration, Instant};

use cad2d::documento::{
    Bloco, Documento2D, Entidade2D, Folha, Forma2D, Hachura, Insercao, Janela, LinhaPadrao,
    Polilinha, Ponto2D, Vetor3D,
};
use cad2d::exibicao::{Exibicao, FormaPrimitiva, OpcoesExibicao};

fn limite_de_tempo(release_s: u64, debug_s: u64) -> Duration {
    Duration::from_secs(if cfg!(debug_assertions) {
        debug_s
    } else {
        release_s
    })
}

fn tem_aviso(x: &Exibicao, trecho: &str) -> bool {
    x.avisos.iter().any(|a| a.contains(trecho))
}

/// Polígono fechado de `n` vértices num círculo de raio 1000, todos com o mesmo `bojo`.
fn poligono(n: usize, bojo: f64) -> Polilinha {
    let mut p = Polilinha {
        fechada: true,
        ..Polilinha::default()
    };
    for k in 0..n {
        let a = std::f64::consts::TAU * k as f64 / n as f64;
        p.acrescentar(1000.0 * a.cos(), 1000.0 * a.sin(), bojo);
    }
    p
}

/// Hachura de padrão de `familias` famílias de linhas a 45 graus, com espaçamento `esp`.
fn hachura_padrao(contorno: &Polilinha, esp: f64, familias: usize) -> Hachura {
    let mut h = Hachura {
        solida: false,
        nome_padrao: "_USER".into(),
        ..Hachura::default()
    };
    h.acrescentar_polilinha(contorno, true);
    for f in 0..familias {
        h.linhas.push(LinhaPadrao {
            angulo: 45.0 + f as f64 * 1e-3,
            base: Ponto2D::novo(0.0, 0.0),
            deslocamento: Ponto2D::novo(
                -esp * std::f64::consts::FRAC_1_SQRT_2,
                esp * std::f64::consts::FRAC_1_SQRT_2,
            ),
            tracos: Vec::new(),
        });
    }
    h
}

fn insercao(nome: &str, k: usize) -> Entidade2D {
    Entidade2D::nova(Forma2D::Insercao(Insercao {
        nome_bloco: nome.into(),
        posicao: Vetor3D::novo(k as f64, 0.0, 0.0),
        ..Insercao::default()
    }))
}

/// Cadeia de blocos: `H` com `conteudo`; cada nível `(nome, filho, n)` insere `n` vezes o filho;
/// o modelo insere uma vez o último nível. Dá `n1 * n2 * ...` cópias do conteúdo.
fn doc_em_leque(conteudo: Entidade2D, niveis: &[(&str, &str, usize)]) -> Documento2D {
    let mut d = Documento2D::novo();
    let mut h = Bloco::novo("H");
    h.entidades.push(conteudo);
    d.blocos.push(h);
    for (nome, filho, n) in niveis {
        let mut b = Bloco::novo(*nome);
        for k in 0..*n {
            b.entidades.push(insercao(filho, k));
        }
        d.blocos.push(b);
    }
    if let Some((ultimo, _, _)) = niveis.last() {
        d.modelo.push(insercao(ultimo, 0));
    }
    d
}

// N1 (a): a mesma hachura, inserida 900 vezes (30 x 30), é calculada uma vez.
#[test]
fn novecentas_copias_de_uma_hachura_grande_nao_recalculam_o_contorno() {
    // Espaçamento maior que o contorno: 1 traço por cópia, o custo é todo do contorno.
    let h = hachura_padrao(&poligono(100_000, 0.0), 5000.0, 1);
    let d = doc_em_leque(
        Entidade2D::nova(Forma2D::Hachura(h)),
        &[("A", "H", 30), ("B", "A", 30)],
    );
    let t0 = Instant::now();
    let x = Exibicao::montar(&d, &OpcoesExibicao::default());
    assert!(
        t0.elapsed() < limite_de_tempo(1, 20),
        "demorou {:?}",
        t0.elapsed()
    );
    assert_eq!(x.primitivas.len(), 900);
    assert!(x.avisos.is_empty(), "{:?}", x.avisos);
}

// N1 (a): o leque de três níveis (27 mil cópias; antes, 27 mil vezes o custo do contorno).
#[test]
fn leque_de_tres_niveis_de_hachura_grande_termina_em_poucos_segundos() {
    let h = hachura_padrao(&poligono(100_000, 0.0), 5000.0, 1);
    let d = doc_em_leque(
        Entidade2D::nova(Forma2D::Hachura(h)),
        &[("A", "H", 30), ("B", "A", 30), ("C", "B", 30)],
    );
    let t0 = Instant::now();
    let x = Exibicao::montar(&d, &OpcoesExibicao::default());
    assert!(
        t0.elapsed() < limite_de_tempo(3, 60),
        "demorou {:?}",
        t0.elapsed()
    );
    assert_eq!(x.primitivas.len(), 27_000);
    assert!(x.avisos.is_empty(), "{:?}", x.avisos);
}

// N1 (a): o cache não muda o resultado: o mesmo que cada cópia calculada à parte (entidades
// clonadas têm outro endereço e não usam o cache).
#[test]
fn hachura_em_cache_sai_igual_a_calculada_a_cada_copia() {
    let contorno = poligono(40, 0.3);
    let h = hachura_padrao(&contorno, 37.0, 2);
    let mut so = Hachura::default();
    so.definir_solida();
    so.acrescentar_polilinha(&contorno, true);
    for (nome, h) in [("padrão", h), ("sólida", so)] {
        let n = 12;
        let em_bloco = doc_em_leque(
            Entidade2D::nova(Forma2D::Hachura(h.clone())),
            &[("A", "H", n)],
        );
        // Sem bloco: n entidades clonadas na mesma posição relativa (inserções de 1 em 1).
        let mut avulso = Documento2D::novo();
        for k in 0..n {
            let mut bloco = Bloco::novo(format!("B{k}"));
            bloco
                .entidades
                .push(Entidade2D::nova(Forma2D::Hachura(h.clone())));
            avulso.blocos.push(bloco);
            avulso.modelo.push(insercao(&format!("B{k}"), k));
        }
        let o = OpcoesExibicao::default();
        let a = Exibicao::montar(&em_bloco, &o);
        let b = Exibicao::montar(&avulso, &o);
        assert!(!a.primitivas.is_empty(), "{nome}");
        assert_eq!(a.primitivas.len(), b.primitivas.len(), "{nome}");
        for (pa, pb) in a.primitivas.iter().zip(&b.primitivas) {
            assert_eq!(pa.forma, pb.forma, "{nome}");
        }
        assert_eq!(a.avisos, b.avisos, "{nome}");
    }
}

// N1 (b): muitas famílias de linhas num contorno grande: o preparo de cada família entra no teto
// de trabalho, e a hachura sai cortada, com aviso, em vez de levar segundos.
#[test]
fn mil_familias_de_linhas_cortam_com_aviso_dentro_do_teto() {
    let h = hachura_padrao(&poligono(100_000, 0.0), 5000.0, 1_000);
    let mut d = Documento2D::novo();
    d.modelo.push(Entidade2D::nova(Forma2D::Hachura(h)));
    let t0 = Instant::now();
    let x = Exibicao::montar(&d, &OpcoesExibicao::default());
    assert!(
        t0.elapsed() < limite_de_tempo(1, 30),
        "demorou {:?}",
        t0.elapsed()
    );
    assert!(tem_aviso(&x, "trabalho demais"), "{:?}", x.avisos);
    assert!(
        !x.primitivas.is_empty() && x.primitivas.len() < 1_000,
        "{}",
        x.primitivas.len()
    );
}

// N1 (b): 20 mil anéis concêntricos com ilhas (estilo 1): o aninhamento é quadrático e entra no
// teto de trabalho.
#[test]
fn vinte_mil_aneis_concentricos_cortam_com_aviso_dentro_do_teto() {
    let mut h = Hachura::default();
    h.definir_solida();
    h.estilo = 1;
    for k in 0..20_000 {
        h.acrescentar_circulo(Ponto2D::novo(0.0, 0.0), 1.0 + k as f64 * 0.001, k == 0);
    }
    let mut d = Documento2D::novo();
    d.modelo.push(Entidade2D::nova(Forma2D::Hachura(h)));
    let t0 = Instant::now();
    let x = Exibicao::montar(&d, &OpcoesExibicao::default());
    assert!(
        t0.elapsed() < limite_de_tempo(1, 30),
        "demorou {:?}",
        t0.elapsed()
    );
    assert!(tem_aviso(&x, "trabalho demais"), "{:?}", x.avisos);
    assert!(x.primitivas.is_empty(), "sem o nível dos anéis não desenha");
}

// N1 (b): o teto de trabalho é da montagem inteira: hachuras diferentes (cada uma barata) somam,
// e as que faltam depois do teto não são desenhadas, com aviso (nunca em silêncio).
#[test]
fn teto_de_trabalho_da_montagem_soma_as_hachuras_e_avisa() {
    let o = OpcoesExibicao {
        teto_de_trabalho_da_montagem: 60_000,
        ..OpcoesExibicao::default()
    };
    let mut d = Documento2D::novo();
    for k in 0..200 {
        // Hachuras distintas (cada uma com contorno de 2 000 lados: preparo de uns 4 500).
        let h = hachura_padrao(&poligono(2_000, 0.0), 300.0 + k as f64, 1);
        d.modelo.push(Entidade2D::nova(Forma2D::Hachura(h)));
    }
    let livre = Exibicao::montar(&d, &OpcoesExibicao::default());
    assert!(livre.avisos.is_empty(), "{:?}", livre.avisos);
    let x = Exibicao::montar(&d, &o);
    assert!(tem_aviso(&x, "trabalho demais"), "{:?}", x.avisos);
    assert!(
        x.primitivas.len() > 10 && x.primitivas.len() < livre.primitivas.len() / 2,
        "{} de {}",
        x.primitivas.len(),
        livre.primitivas.len()
    );
}

// N1 (c): janela dentro de bloco não é desenhada; o polígono do contorno dela (até 500 mil pontos)
// não deve ser calculado a cada inserção do bloco.
#[test]
fn janela_dentro_de_bloco_inserido_muitas_vezes_nao_monta_o_contorno() {
    let mut d = Documento2D::novo();
    let mut f = Folha::nova("F");
    let contorno = Entidade2D::nova(Forma2D::Polilinha(poligono(4_000, 1e6)));
    let id = contorno.id;
    f.entidades.push(contorno);
    let mut b = Bloco::novo("J");
    b.entidades.push(Entidade2D::nova(Forma2D::Janela(Janela {
        largura: 100.0,
        altura: 100.0,
        altura_vista: 100.0,
        contorno: Some(id),
        ..Janela::default()
    })));
    d.blocos.push(b);
    for k in 0..300 {
        f.entidades.push(insercao("J", k));
    }
    let t0 = Instant::now();
    let x = Exibicao::montar_folha(&d, &f, &OpcoesExibicao::default());
    assert!(
        t0.elapsed() < limite_de_tempo(1, 8),
        "demorou {:?}",
        t0.elapsed()
    );
    // Só a polilinha do contorno é desenhada (a janela dentro de bloco não existe no AutoCAD, e
    // com contorno a borda é o contorno).
    assert!(
        x.primitivas
            .iter()
            .all(|p| !matches!(p.forma, FormaPrimitiva::Texto(_))),
    );
    assert!(!tem_aviso(&x, "contorno de recorte"), "{:?}", x.avisos);
}

// N4: o teto de pontos de polígonos da montagem acabou: a hachura de padrão e a polilinha fina
// com bojo (que não são polígonos) continuam sendo desenhadas, e o aviso só fala do que sumiu.
#[test]
fn teto_de_pontos_de_poligonos_gasto_nao_derruba_o_que_nao_e_poligono() {
    let o = OpcoesExibicao {
        teto_de_pontos: 1_000,
        ..OpcoesExibicao::default()
    };
    let padrao = hachura_padrao(&poligono(4, 0.0), 10.0, 1);
    let mut fina = Bloco::novo("P");
    fina.entidades
        .push(Entidade2D::nova(Forma2D::Polilinha(poligono(8, 0.4142))));
    let mut sem_solidas = Documento2D::novo();
    sem_solidas.blocos.push(fina);
    sem_solidas
        .modelo
        .push(Entidade2D::nova(Forma2D::Hachura(padrao)));
    // Escala não uniforme: o bojo vira segmentos, e não polígonos.
    sem_solidas
        .modelo
        .push(Entidade2D::nova(Forma2D::Insercao(Insercao {
            nome_bloco: "P".into(),
            escala: Vetor3D::novo(1.0, 2.0, 1.0),
            ..Insercao::default()
        })));
    let mut com_solidas = Documento2D::novo();
    for _ in 0..4 {
        let mut s = Hachura::default();
        s.definir_solida();
        s.acrescentar_polilinha(&poligono(400, 0.0), true);
        com_solidas
            .modelo
            .push(Entidade2D::nova(Forma2D::Hachura(s)));
    }
    com_solidas.blocos = sem_solidas.blocos.clone();
    com_solidas.modelo.extend(sem_solidas.modelo.clone());
    let base = Exibicao::montar(&sem_solidas, &o);
    assert!(base.primitivas.len() > 100, "{}", base.primitivas.len());
    let x = Exibicao::montar(&com_solidas, &o);
    // O teto acabou de fato (alguma sólida deixou de ser desenhada, com o aviso dos polígonos)...
    assert!(tem_aviso(&x, "pontos de polígonos"), "{:?}", x.avisos);
    // ... e o que não é polígono saiu inteiro e sem aviso enganoso.
    let nao_poligonos = x
        .primitivas
        .iter()
        .filter(|p| !matches!(p.forma, FormaPrimitiva::Poligono { .. }))
        .count();
    assert_eq!(nao_poligonos, base.primitivas.len());
    assert!(
        !tem_aviso(&x, "Polilinha com arcos demais"),
        "{:?}",
        x.avisos
    );
}

// N5: bojo de ruído (1e-6, arco quase reto de raio enorme): a varredura só visita os pedaços que a
// reta pode cruzar, e a hachura sai inteira como a do contorno reto (antes, 997 de 1999 traços e
// o aviso de trabalho demais).
#[test]
fn bojo_de_ruido_nao_faz_a_varredura_visitar_todos_os_pedacos() {
    let reta = hachura_padrao(&poligono(20_000, 0.0), 1.0, 1);
    let ruido = hachura_padrao(&poligono(20_000, 1e-6), 1.0, 1);
    let o = OpcoesExibicao::default();
    let mut d = Documento2D::novo();
    d.modelo.push(Entidade2D::nova(Forma2D::Hachura(reta)));
    let esperado = Exibicao::montar(&d, &o);
    let mut d = Documento2D::novo();
    d.modelo.push(Entidade2D::nova(Forma2D::Hachura(ruido)));
    let t0 = Instant::now();
    let x = Exibicao::montar(&d, &o);
    assert!(
        t0.elapsed() < limite_de_tempo(1, 20),
        "demorou {:?}",
        t0.elapsed()
    );
    assert!(!tem_aviso(&x, "trabalho demais"), "{:?}", x.avisos);
    assert_eq!(x.primitivas.len(), esperado.primitivas.len());
    assert!(x.primitivas.len() >= 1_900, "{}", x.primitivas.len());
}
