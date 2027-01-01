//! Apagar com cotas ligadas (etapa 3C): a cota não se apaga junto, perde a ligação com a entidade
//! que saiu, o aviso conta quantas ficaram sem ela e o desfazer devolve a ligação (o passo é um só).
//!
//! Porte de `ApagarComDesfazer` (a parte do aviso), `ApagarSoltaACotaEDesfazerDevolve` e
//! `ApagarVariasEDesfazer` (com cota ligada) do original, mais o caso da regra por posição.

mod comum;

use cad2d::documento::{
    Cota, Documento2D, Entidade2D, Forma2D, Id, LigacaoCota, TipoCota, Vetor3D,
};
use cad2d::edicao::{apagar_entidades, cotas_ligadas_a};
use cad2d::selecao::Selecao;
use comum::doc;
use comum::edicao::*;

fn selecao_de(ids: &[Id<Entidade2D>]) -> Selecao {
    let mut s = Selecao::nova();
    s.somar_varias(ids);
    s
}

/// As cotas (linear e alinhada) do `lista` ligadas pelo DIMASSOC à `alvo`, em qualquer ponta.
fn ligadas_a(d: &Documento2D, alvo: Id<Entidade2D>) -> Vec<Id<Entidade2D>> {
    d.modelo
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Cota(c) if c.ligacoes.iter().any(|l| l.entidade == Some(alvo)) => Some(e.id),
            _ => None,
        })
        .collect()
}

/// `ApagarComDesfazer`: apagar a linha do cad16 avisa quantas cotas perderam a ligação; a cota
/// fica no desenho sem a ligação com a linha; o desfazer devolve a linha e a ligação, igual.
// Pascal: TTesteEdicao.ApagarComDesfazer (o aviso)
#[test]
fn apagar_linha_avisa_quantas_cotas_perderam_a_ligacao() {
    let original = doc("autocad-2020-cad16-antes-r2018.dxf");
    assert!(original.tem_associacao, "o cad16 tem DIMASSOC");
    let (l, cota) = (linha_n(&original, 1), cota_n(&original, 1));
    let ligadas = ligadas_a(&original, l);
    assert!(!ligadas.is_empty() && ligadas.contains(&cota));
    let mut c = Cena::nova(original.clone());
    let r = c.editar("Apagar", |d| apagar_entidades(d, &so(l)));
    assert!(r.mudou, "{}", r.mensagem());
    let aviso = r.mensagem();
    assert!(
        aviso.contains(&format!("{} cota(s) perderam a ligação", ligadas.len())),
        "{aviso}"
    );
    assert!(
        aviso.contains(&format!("{} cota", ligadas.len())),
        "o Pascal procurava '1 cota' na mensagem: {aviso}"
    );
    // As cotas ficam; nenhuma aponta para a linha; o documento continua associativo.
    let d = c.doc();
    assert_eq!(d.modelo.len(), original.modelo.len() - 1);
    for &k in &ligadas {
        assert!(d.modelo.iter().any(|e| e.id == k), "a cota fica");
    }
    assert!(ligadas_a(d, l).is_empty(), "sem ligação para a linha");
    assert!(d.tem_associacao, "tem_associacao não muda");
    // Um desfazer só devolve a linha e a ligação.
    assert!(c.desfazer());
    assert!(!c.historico.pode_desfazer());
    igual("apagar desfeito", c.doc(), &original);
    assert_eq!(ligadas_a(c.doc(), l), ligadas, "as ligações voltaram");
    // Refazer apaga de novo, com o mesmo resultado.
    assert!(c.refazer());
    assert!(ligadas_a(c.doc(), l).is_empty());
}

/// `ApagarSoltaACotaEDesfazerDevolve` (e `ApagarVariasEDesfazer` com cota ligada): uma entidade e depois várias (as duas pontas ligadas), com o
/// DXF gravado de antes e de depois do desfazer byte a byte igual.
// Pascal: TTesteEdicao.ApagarSoltaACotaEDesfazerDevolve
#[test]
fn apagar_solta_a_cota_e_desfazer_devolve() {
    let original = doc("autocad-2020-cad22-r2018.dxf");
    let bytes_antes = gravar_exemplo(&original, "apagar-cad22-antes.dxf");
    // Entidade ligada a duas cotas ao mesmo tempo ou a uma só: tanto faz, qualquer ligada.
    let alvos: Vec<Id<Entidade2D>> = {
        let mut v: Vec<Id<Entidade2D>> = Vec::new();
        for e in &original.modelo {
            if let Forma2D::Cota(c) = &e.forma {
                for l in &c.ligacoes {
                    if let Some(x) = l.entidade
                        && !v.contains(&x)
                    {
                        v.push(x);
                    }
                }
            }
        }
        v
    };
    assert!(alvos.len() >= 3, "o cad22 tem várias entidades ligadas");

    // Uma por vez.
    for &alvo in &alvos {
        let n = ligadas_a(&original, alvo).len();
        let mut c = Cena::nova(original.clone());
        let r = c.editar("Apagar", |d| apagar_entidades(d, &so(alvo)));
        assert!(r.mudou, "{}", r.mensagem());
        assert!(
            r.mensagem()
                .contains(&format!("{n} cota(s) perderam a ligação")),
            "{n}: {}",
            r.mensagem()
        );
        assert!(ligadas_a(c.doc(), alvo).is_empty());
        assert!(c.desfazer());
        igual("uma entidade", c.doc(), &original);
        assert_eq!(
            gravar_exemplo(c.doc(), "apagar-cad22-depois.dxf"),
            bytes_antes
        );
    }

    // Todas de uma vez: as cotas contadas uma só vez, mesmo ligadas a duas das apagadas.
    let esperadas: std::collections::HashSet<Id<Entidade2D>> = alvos
        .iter()
        .flat_map(|&a| ligadas_a(&original, a))
        .filter(|k| !alvos.contains(k))
        .collect();
    let mut c = Cena::nova(original.clone());
    let s = selecao_de(&alvos);
    let r = c.editar("Apagar todas", |d| apagar_entidades(d, &s));
    assert!(r.mudou, "{}", r.mensagem());
    assert!(
        r.mensagem()
            .contains(&format!("{} cota(s) perderam a ligação", esperadas.len())),
        "{} esperadas: {}",
        esperadas.len(),
        r.mensagem()
    );
    for e in &c.doc().modelo {
        if let Forma2D::Cota(k) = &e.forma {
            assert!(
                k.ligacoes.iter().all(|l| l.entidade.is_none_or(|x| c
                    .doc()
                    .modelo
                    .iter()
                    .any(|y| y.id == x))),
                "nenhuma ligação para entidade que saiu"
            );
        }
    }
    assert!(c.desfazer());
    igual("todas", c.doc(), &original);
    assert_eq!(
        gravar_exemplo(c.doc(), "apagar-cad22-depois.dxf"),
        bytes_antes
    );
}

/// Apagar a linha **e** a cota ligada a ela: a cota que sai não conta como "perdeu a ligação".
#[test]
fn cota_apagada_junto_nao_conta() {
    let original = doc("autocad-2020-cad16-antes-r2018.dxf");
    let l = linha_n(&original, 1);
    let ligadas = ligadas_a(&original, l);
    let mut d = original.clone();
    let s = selecao_de(&[&[l][..], &ligadas[..]].concat());
    let r = apagar_entidades(&mut d, &s);
    assert!(r.mudou, "{}", r.mensagem());
    assert!(!r.mensagem().contains("perderam"), "{}", r.mensagem());
}

/// Cota de raio (que o programa não redesenha) ligada ao círculo também perde a ligação e é contada.
#[test]
fn cota_de_raio_ligada_tambem_perde_a_ligacao() {
    let mut d = Documento2D::novo();
    let circulo = Entidade2D::nova(Forma2D::Circulo(cad2d::documento::Circulo {
        centro: Vetor3D::novo(0.0, 0.0, 0.0),
        raio: 10.0,
    }));
    let id = circulo.id;
    d.modelo.push(circulo);
    let mut cota = Cota {
        tipo: TipoCota::Raio,
        ponto_definicao: Vetor3D::novo(10.0, 0.0, 0.0),
        ponto13: Vetor3D::novo(0.0, 0.0, 0.0),
        ..Cota::default()
    };
    cota.ligacoes[0] = LigacaoCota {
        entidade: Some(id),
        osnap: 3,
        ..LigacaoCota::default()
    };
    let k = Entidade2D::nova(Forma2D::Cota(cota));
    let id_cota = k.id;
    d.modelo.push(k);
    let original = d.clone();
    let mut c = Cena::nova(d);
    let r = c.editar("Apagar", |d| apagar_entidades(d, &so(id)));
    assert!(r.mudou, "{}", r.mensagem());
    assert!(
        r.mensagem().contains("1 cota(s) perderam a ligação"),
        "{}",
        r.mensagem()
    );
    assert!(!cota_do(c.doc(), id_cota).ligada());
    assert!(c.desfazer());
    igual("raio", c.doc(), &original);
}

/// Sem DIMASSOC e sem nenhuma cota ligada, as cotas que acompanhavam a linha pela posição também
/// são contadas (ficam no desenho sem a linha), e nada é gravado de ligação.
#[test]
fn sem_associacao_conta_as_cotas_pela_posicao() {
    let original = cad16_sem_ligacoes();
    assert!(!original.tem_associacao);
    let l = linha_n(&original, 1);
    let seguem = cotas_ligadas_a(&original.modelo, entidade(&original, l), false);
    assert!(
        !seguem.is_empty(),
        "há cota que acompanha a linha pela posição"
    );
    let mut c = Cena::nova(original.clone());
    let r = c.editar("Apagar", |d| apagar_entidades(d, &so(l)));
    assert!(r.mudou, "{}", r.mensagem());
    assert!(
        r.mensagem()
            .contains(&format!("{} cota(s) perderam a ligação", seguem.len())),
        "{}",
        r.mensagem()
    );
    assert!(!c.doc().tem_associacao);
    for k in &seguem {
        assert!(c.doc().modelo.iter().any(|e| e.id == *k), "a cota fica");
    }
    assert!(c.desfazer());
    igual("posição", c.doc(), &original);
}

/// Apagar uma entidade sem cota nenhuma ligada a ela não avisa de ligação.
#[test]
fn entidade_sem_cota_ligada_nao_avisa_ao_apagar() {
    let mut d = Documento2D::novo();
    let a = nova_linha(&mut d, 0.0, 0.0, 10.0, 0.0);
    nova_linha(&mut d, 50.0, 50.0, 60.0, 50.0);
    let r = apagar_entidades(&mut d, &so(a));
    assert!(r.mudou);
    assert_eq!(r.mensagem(), "");
}

/// Muitas entidades e muitas cotas: apagar todas as linhas continua rápido (teto absoluto). Este
/// teste sozinho **não** pega um custo quadrático (1 500 entidades, sem blocos `*D`, sem razão de
/// crescimento; M7 da revisão do PR 34): a prova do custo linear, com blocos `*D`, origens no mesmo
/// X e a razão N -> 16N (limite 112x), está em `revisao_pr34_tempo.rs`.
#[test]
fn apagar_muitas_entidades_com_muitas_cotas_nao_e_quadratico() {
    for associativo in [false, true] {
        let mut d = Documento2D::novo();
        let n = 1500usize;
        let mut linhas = Vec::new();
        for k in 0..n {
            let y = 20.0 * k as f64;
            linhas.push(nova_linha(&mut d, 0.0, y, 100.0, y));
        }
        for (k, &linha) in linhas.iter().enumerate() {
            let y = 20.0 * k as f64;
            let mut cota = Cota {
                tipo: TipoCota::Linear,
                ponto13: Vetor3D::novo(0.0, y, 0.0),
                ponto14: Vetor3D::novo(100.0, y, 0.0),
                ponto_definicao: Vetor3D::novo(100.0, y + 5.0, 0.0),
                ..Cota::default()
            };
            if associativo {
                for (p, ponto) in [cota.ponto13, cota.ponto14].into_iter().enumerate() {
                    cota.ligacoes[p] = LigacaoCota {
                        entidade: Some(linha),
                        osnap: 1,
                        subentidade: 2,
                        ponto,
                        ..LigacaoCota::default()
                    };
                }
            }
            d.modelo.push(Entidade2D::nova(Forma2D::Cota(cota)));
        }
        let original = d.clone();
        let inicio = std::time::Instant::now();
        let r = apagar_entidades(&mut d, &selecao_de(&linhas));
        let gasto = inicio.elapsed();
        assert!(r.mudou, "{}", r.mensagem());
        assert!(
            r.mensagem()
                .contains(&format!("{n} cota(s) perderam a ligação")),
            "{}",
            r.mensagem()
        );
        assert!(
            gasto < std::time::Duration::from_secs(5),
            "associativo={associativo}: {gasto:?}"
        );
        assert_eq!(d.modelo.len(), n);
        assert_ne!(d, original);
    }
}
