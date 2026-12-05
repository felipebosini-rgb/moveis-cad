//! Mover a alça de uma entidade comum com cotas ligadas (etapa 3C): as cotas ligadas aos pontos que
//! andaram acompanham, num passo só (um desfazer volta a entidade e as cotas), com a mensagem
//! "N cota(s) ligada(s) foi/foram refeita(s)" e o aviso das que o programa não sabe refazer.
//!
//! Porte de `TTesteEdicao` (cad16, cota em folha, cota vizinha, medida zero, o ensaio da distância
//! à origem mais próxima) e `TTesteSelecao.CotasLigadasAMesmaPonta`. O cad22 e o `DIMASSOC` estão
//! em `cota_ligada_dimassoc.rs`; apagar e desfazer em `cota_ligada_apagar.rs`.

mod comum;

use cad2d::GanchosCotas;
use cad2d::documento::{
    Circulo, Cota, Documento2D, Entidade2D, Forma2D, Ganchos, GanchosPadrao, Id, Linha, TipoCota,
    Vetor3D,
};
use cad2d::edicao::{Recusa, TipoAlca, mover_alca};
use comum::edicao::*;
use comum::{doc, gravar, perto};

const TOL: f64 = 1e-9;

fn linha_de(d: &Documento2D, id: Id<Entidade2D>) -> Linha {
    match &entidade(d, id).forma {
        Forma2D::Linha(l) => l.clone(),
        o => panic!("não é linha: {o:?}"),
    }
}

/// Teste.edicao.pas: `CirculoComCotaDeRaioAvisa`. O círculo com uma cota de raio presa a ele (sem
/// associação, pela posição): mudar o raio funciona e avisa que a cota não foi refeita; a cota não
/// é mexida nem marcada.
// Pascal: TTesteEdicao.CirculoComCotaDeRaioAvisa
#[test]
fn circulo_com_cota_de_raio_avisa() {
    let mut d = Documento2D::novo();
    let circulo = Entidade2D::nova(Forma2D::Circulo(Circulo {
        centro: Vetor3D::novo(50.0, 0.0, 0.0),
        raio: 10.0,
    }));
    let id_circulo = circulo.id;
    d.modelo.push(circulo);
    let cota = Cota {
        tipo: TipoCota::Raio,
        ponto_definicao: Vetor3D::novo(50.0, 0.0, 0.0),
        ponto15: Vetor3D::novo(60.0, 0.0, 0.0),
        ..Cota::default()
    };
    let id_cota = {
        let e = Entidade2D::nova(Forma2D::Cota(cota));
        let id = e.id;
        d.modelo.push(e);
        id
    };
    let antes = cota_do(&d, id_cota).clone();
    let r = mover(&mut d, id_circulo, TipoAlca::Quadrante, 0, pt(65.0, 0.0));
    assert!(r.mudou, "{}", r.mensagem());
    assert!(r.mensagem().contains("Aviso"), "avisa: {}", r.mensagem());
    assert!(
        r.mensagem().contains("1 cota(s) de raio"),
        "{}",
        r.mensagem()
    );
    assert_eq!(cota_do(&d, id_cota), &antes, "cota não mexida");
    assert!(!cota_do(&d, id_cota).desatualizada, "cota não marcada");
    match &entidade(&d, id_circulo).forma {
        Forma2D::Circulo(c) => perto(15.0, c.raio, TOL),
        _ => unreachable!(),
    }
    // Uma cota de raio que não está no círculo (longe) não conta.
    let mut d2 = d.clone();
    if let Forma2D::Cota(c) = &mut d2.modelo[1].forma {
        c.ponto15 = Vetor3D::novo(500.0, 500.0, 0.0);
        c.ponto_definicao = Vetor3D::novo(400.0, 400.0, 0.0);
    }
    let r = mover(&mut d2, id_circulo, TipoAlca::Quadrante, 1, pt(50.0, 20.0));
    assert!(r.mudou);
    assert_eq!(r.mensagem(), "");
}

/// Teste.edicao.pas: `DesfazerLinhaCotadaVoltaByteAByte` e `LinhaCotadaComoAutoCadCad16`, a ponta
/// da linha: a cota ligada acompanha, "1 cota ligada foi refeita.", a medida 120, o bloco novo com
/// o mesmo nome e no mesmo lugar, as outras cotas intocadas; e a linha inteira leva as duas origens.
// Pascal: TTesteEdicao.DesfazerLinhaCotadaVoltaByteAByte
#[test]
fn ponta_da_linha_leva_a_cota_ligada() {
    let original = doc("autocad-2020-cad16-antes-r2018.dxf");
    let mut d = original.clone();
    let (linha1, cota1) = (linha_n(&d, 1), cota_n(&d, 1));
    let nome = cota_do(&d, cota1).nome_bloco.clone();
    let lugar = |d: &Documento2D| {
        d.blocos
            .iter()
            .position(|b| b.nome.eq_ignore_ascii_case(&nome))
    };
    let r = mover_ok(&mut d, linha1, TipoAlca::Ponta, 1, pt(120.0, 10.0), "ponta");
    assert_eq!(r.mensagem(), "1 cota ligada foi refeita.");
    assert_eq!(r.cotas_refeitas, 1);
    assert_eq!(r.cotas_a_redesenhar, vec![cota1]);
    assert!(r.ids_afetados.contains(&linha1) && r.ids_afetados.contains(&cota1));
    let c = cota_do(&d, cota1);
    perto(120.0, c.medida, TOL);
    perto(120.0, c.ponto14.x, 0.0);
    perto(10.0, c.ponto14.y, 0.0);
    perto(0.0, c.ponto13.x, 0.0);
    assert_eq!(c.nome_bloco, nome, "mesmo nome do bloco");
    assert_eq!(lugar(&d), lugar(&original), "mesmo lugar do bloco");
    assert_ne!(d.bloco(&nome), original.bloco(&nome), "bloco novo");
    assert_eq!(d.blocos.len(), original.blocos.len());
    for (k, (a, b)) in original.blocos.iter().zip(&d.blocos).enumerate() {
        if Some(k) != lugar(&original) {
            assert_eq!(a, b, "bloco {k} intocado");
        }
    }
    for k in 2..=11 {
        assert!(!cota_do(&d, cota_n(&d, k)).desatualizada, "cota {k}");
    }
    // A ligação continua na linha (a cota segue ligada).
    assert!(c.ligacoes[1].entidade == Some(linha1));
    // Mover a linha inteira leva as duas origens.
    let mut d = original.clone();
    let (linha2, cota2) = (linha_n(&d, 2), cota_n(&d, 2));
    let r = mover_ok(
        &mut d,
        linha2,
        TipoAlca::Mover,
        0,
        pt(260.0, 20.0),
        "linha 2",
    );
    assert_eq!(r.mensagem(), "1 cota ligada foi refeita.");
    let c = cota_do(&d, cota2);
    perto(210.0, c.ponto13.x, TOL);
    perto(310.0, c.ponto14.x, TOL);
    perto(100.0, c.medida, TOL);
}

/// Teste.edicao.pas: `LinhaECotaEmFolha`. Linha e cota na mesma folha se ligam; linha numa folha e
/// cota no modelo não.
// Pascal: TTesteEdicao.LinhaECotaEmFolha
#[test]
fn linha_e_cota_em_folha() {
    let original = doc("autocad-2020-cad16-antes-r2018.dxf");
    assert!(!original.folhas.is_empty(), "tem folha");
    let (l, c1) = (linha_n(&original, 1), cota_n(&original, 1));
    let medida = cota_do(&original, c1).medida;
    // A linha vai para a folha, a cota fica no modelo: a cota não segue (e a ligação aponta para
    // outra lista, que a validação do projeto não aceitaria; aqui a edição é pura).
    let mut d = original.clone();
    let linha = d.modelo.remove(0);
    assert_eq!(linha.id, l);
    d.folhas[0].entidades.push(linha);
    let r = mover_ok(
        &mut d,
        l,
        TipoAlca::Ponta,
        1,
        pt(120.0, 10.0),
        "linha na folha",
    );
    assert_eq!(r.mensagem(), "", "nenhuma cota refeita");
    perto(medida, cota_do(&d, c1).medida, 0.0);
    assert!(!cota_do(&d, c1).desatualizada);
    // Cota e linha na mesma folha: segue.
    let mut d = original.clone();
    let linha = d.modelo.remove(0);
    d.folhas[0].entidades.push(linha);
    let k = d.modelo.iter().position(|e| e.id == c1).unwrap();
    let cota = d.modelo.remove(k);
    d.folhas[0].entidades.push(cota);
    let folha_antes = d.clone();
    let r = mover_ok(
        &mut d,
        l,
        TipoAlca::Ponta,
        1,
        pt(120.0, 10.0),
        "mesma folha",
    );
    assert_eq!(r.mensagem(), "1 cota ligada foi refeita.");
    perto(120.0, cota_do(&d, c1).medida, TOL);
    assert!(
        d.bloco(&cota_do(&d, c1).nome_bloco).is_some(),
        "bloco refeito"
    );
    // O desfazer pelo projeto: volta a medida.
    let mut cena = Cena::nova(folha_antes.clone());
    let r = cena.editar("Mover", |d| {
        mover(d, l, TipoAlca::Ponta, 1, pt(120.0, 10.0))
    });
    assert!(r.mudou);
    assert!(cena.desfazer());
    igual("desfeito", cena.doc(), &folha_antes);
    perto(medida, cota_do(cena.doc(), c1).medida, 0.0);
}

/// Teste.edicao.pas: `CotaVizinhaNaoEArrastada` (regra de pertença). No cad16 a cota c1 é ligada
/// (DIMASSOC) à l1; a linha nova que encosta na ponta da l1 não a arrasta; a ponta da própria l1 a
/// leva. A c6, sem DIMASSOC no cad16, não acompanha a linha nova (documento associativo: a posição
/// não vale; ver `cota_vizinha_sem_dimassoc`).
// Pascal: TTesteEdicao.CotaVizinhaNaoEArrastada
#[test]
fn cota_vizinha_nao_e_arrastada() {
    let original = doc("autocad-2020-cad16-antes-r2018.dxf");
    let mut d = original.clone();
    let nova = nova_linha(&mut d, 100.0, 0.0, 100.0, -50.0);
    let mut esperado = original.clone();
    nova_linha(&mut esperado, 100.0, -20.0, 100.0, -50.0);
    let c1 = cota_n(&d, 1);
    let r = mover_ok(
        &mut d,
        nova,
        TipoAlca::Ponta,
        0,
        pt(100.0, -20.0),
        "vizinha",
    );
    assert_eq!(r.mensagem(), "");
    perto(100.0, cota_do(&d, c1).ponto14.x, 0.0);
    perto(0.0, cota_do(&d, c1).ponto14.y, 0.0);
    assert!(!cota_do(&d, c1).desatualizada);
    assert_eq!(
        gravar_sem_ids(&d),
        gravar_sem_ids(&esperado),
        "igual, fora a linha movida"
    );
    // A ponta da própria l1 (que a linha nova também toca) leva a c1.
    let mut d = original.clone();
    let nova = nova_linha(&mut d, 100.0, 0.0, 100.0, -50.0);
    let l1 = linha_n(&d, 1);
    let r = mover_ok(&mut d, l1, TipoAlca::Ponta, 1, pt(120.0, 10.0), "l1");
    assert_eq!(r.mensagem(), "1 cota ligada foi refeita.");
    perto(120.0, cota_do(&d, c1).ponto14.x, 0.0);
    perto(120.0, cota_do(&d, c1).medida, TOL);
    perto(100.0, linha_de(&d, nova).inicio.x, 0.0);
    // c6: origem 1 em (0,-300) numa linha, origem 2 em (100,-260) em outra. O cad16 tem DIMASSOC e
    // a c6 não é associativa: não acompanha a linha nova.
    let mut d = original.clone();
    let c6 = cota_n(&d, 6);
    let a = nova_linha(&mut d, 0.0, -300.0, -50.0, -300.0);
    nova_linha(&mut d, 100.0, -260.0, 150.0, -260.0);
    let r = mover_ok(&mut d, a, TipoAlca::Ponta, 0, pt(10.0, -300.0), "c6");
    assert_eq!(r.mensagem(), "");
    perto(0.0, cota_do(&d, c6).ponto13.x, 0.0);
    perto(100.0, cota_do(&d, c6).ponto14.x, 0.0);
}

/// Os bytes do DXF sem os `Id` (o DXF não os leva): serve para comparar dois documentos que só
/// diferem nos `Id` sorteados.
fn gravar_sem_ids(d: &Documento2D) -> Vec<u8> {
    gravar(d)
}

/// Teste.edicao.pas: `MedidaZeroAoEditarEntidadeAvisa`. Editar a linha até a cota ligada ficar com
/// medida zero: refaz e avisa; desfazer volta a medida.
// Pascal: TTesteEdicao.MedidaZeroAoEditarEntidadeAvisa
#[test]
fn medida_zero_ao_editar_entidade_avisa() {
    let original = doc("autocad-2020-cad16-antes-r2018.dxf");
    let mut c = Cena::nova(original.clone());
    let (l1, c1) = (linha_n(&original, 1), cota_n(&original, 1));
    let r = c.editar("Zerar", |d| mover(d, l1, TipoAlca::Ponta, 1, pt(0.0, 50.0)));
    assert!(r.mudou, "{}", r.mensagem());
    perto(0.0, cota_do(c.doc(), c1).medida, TOL);
    assert!(
        r.mensagem().starts_with("1 cota ligada foi refeita."),
        "refeita: {}",
        r.mensagem()
    );
    assert!(
        r.mensagem()
            .contains("medida de 1 cota(s) ligada(s) ficou 0"),
        "avisa: {}",
        r.mensagem()
    );
    assert!(c.desfazer());
    perto(100.0, cota_do(c.doc(), c1).medida, TOL);
    igual("desfeito", c.doc(), &original);
}

/// Teste.edicao.pas: `CotaVizinhaSemDimassoc`. Sem associação a regra por posição vale: a c6, com as
/// origens em duas linhas diferentes, acompanha a linha que andou.
// Pascal: TTesteEdicao.CotaVizinhaSemDimassoc
#[test]
fn cota_vizinha_sem_dimassoc() {
    let mut d = cad16_sem_ligacoes();
    let c6 = cota_n(&d, 6);
    let a = nova_linha(&mut d, 0.0, -300.0, -50.0, -300.0);
    nova_linha(&mut d, 100.0, -260.0, 150.0, -260.0);
    let r = mover_ok(&mut d, a, TipoAlca::Ponta, 0, pt(10.0, -300.0), "c6");
    assert_eq!(r.mensagem(), "1 cota ligada foi refeita.", "c6 acompanha");
    perto(10.0, cota_do(&d, c6).ponto13.x, 0.0);
    perto(100.0, cota_do(&d, c6).ponto14.x, 0.0);
    // A linha vizinha encostada na ponta da l1 continua sem levar a c1.
    let mut d = cad16_sem_ligacoes();
    let (c1, vizinha) = (cota_n(&d, 1), nova_linha(&mut d, 100.0, 0.0, 100.0, -50.0));
    let r = mover_ok(
        &mut d,
        vizinha,
        TipoAlca::Ponta,
        0,
        pt(100.0, -20.0),
        "vizinha",
    );
    assert_eq!(r.mensagem(), "");
    perto(100.0, cota_do(&d, c1).ponto14.x, 0.0);
    // A dona (l1) leva a c1 também sem associação.
    let l1 = linha_n(&d, 1);
    let r = mover_ok(&mut d, l1, TipoAlca::Ponta, 1, pt(120.0, 10.0), "l1");
    assert_eq!(r.mensagem(), "1 cota ligada foi refeita.");
    perto(120.0, cota_do(&d, c1).medida, TOL);
}

/// Teste.edicao.pas: `CotaLinearGuardaDistanciaDaOrigemMaisProxima`. Ensaio no AutoCAD 2020 (os casos
/// V e W do relatório do DIMASSOC): na cota linear associativa a linha de cota guarda a distância à
/// origem mais próxima dela. Devolve o X do ponto 10 depois de mover as linhas.
// Pascal: TTesteEdicao.CotaLinearGuardaDistanciaDaOrigemMaisProxima
#[test]
fn cota_linear_guarda_distancia_da_origem_mais_proxima() {
    fn ensaio(x14: f64, x_linha: f64, d13: f64, d14: f64) -> f64 {
        let mut d = Documento2D::novo();
        let la = nova_linha(&mut d, -50.0, 0.0, 0.0, 0.0);
        let lb = nova_linha(&mut d, x14, 100.0, x14 - 50.0, 100.0);
        // Cota linear vertical (rotação 90): origem 1 no fim da la, origem 2 no início da lb.
        let cota = Cota {
            tipo: TipoCota::Linear,
            rotacao: 90.0,
            ponto13: Vetor3D::novo(0.0, 0.0, 0.0),
            ponto14: Vetor3D::novo(x14, 100.0, 0.0),
            ponto_definicao: Vetor3D::novo(x_linha, 50.0, 0.0),
            ponto_texto: Vetor3D::novo(x_linha, 50.0, 0.0),
            ligacoes: [
                cad2d::documento::LigacaoCota {
                    entidade: Some(la),
                    osnap: 1,
                    subentidade: 2,
                    parametro: 1.0,
                    ..Default::default()
                },
                cad2d::documento::LigacaoCota {
                    entidade: Some(lb),
                    osnap: 13,
                    subentidade: 2,
                    ..Default::default()
                },
                Default::default(),
                Default::default(),
            ],
            ..Cota::default()
        };
        let e = Entidade2D::nova(Forma2D::Cota(cota));
        let id = e.id;
        d.modelo.push(e);
        d.tem_associacao = true;
        assert!(GanchosCotas::default().gerar_bloco_cota(&mut d, id));
        if d13 != 0.0 {
            mover_ok(&mut d, la, TipoAlca::Ponta, 1, pt(d13, 0.0), "13");
        }
        if d14 != 0.0 {
            mover_ok(&mut d, lb, TipoAlca::Ponta, 0, pt(x14 + d14, 100.0), "14");
        }
        perto(100.0, cota_do(&d, id).ponto_definicao.y, TOL);
        cota_do(&d, id).ponto_definicao.x
    }
    // Os casos V e W do ensaio (x relativo ao caso).
    perto(50.0, ensaio(0.0, 30.0, 20.0, 0.0), TOL); // V1 13 +20 (perto)
    perto(30.0, ensaio(0.0, 30.0, -20.0, 0.0), TOL); // V2 13 -20 (longe)
    perto(50.0, ensaio(0.0, 30.0, 0.0, 20.0), TOL); // V3 14 +20 (perto)
    perto(30.0, ensaio(0.0, 30.0, 0.0, -20.0), TOL); // V4 14 -20 (longe)
    perto(80.0, ensaio(0.0, 30.0, 50.0, 0.0), TOL); // V5 13 +50 (passa)
    perto(50.0, ensaio(0.0, 30.0, 20.0, 10.0), TOL); // V8 13 +20, 14 +10
    perto(40.0, ensaio(0.0, 30.0, -20.0, 10.0), TOL); // V9 13 -20, 14 +10
    perto(40.0, ensaio(-20.0, 30.0, 0.0, 30.0), TOL); // W1 14 em -20, 14 +30
    perto(20.0, ensaio(-20.0, 30.0, -10.0, 0.0), TOL); // W2 14 em -20, 13 -10
    perto(-50.0, ensaio(0.0, -30.0, -20.0, 0.0), TOL); // W3 à esquerda, 13 -20
    perto(10.0, ensaio(-20.0, 30.0, -30.0, 0.0), TOL); // W4 14 em -20, 13 -30
    perto(-30.0, ensaio(0.0, -30.0, 20.0, 0.0), TOL); // W5 à esquerda, 13 +20
    perto(40.0, ensaio(-20.0, 30.0, 10.0, 0.0), TOL); // W6 14 em -20, 13 +10
}

fn texto_do_bloco(d: &Documento2D, nome: &str) -> String {
    d.bloco(nome)
        .and_then(|b| {
            b.entidades.iter().find_map(|e| match &e.forma {
                Forma2D::TextoMultilinha(t) => Some(t.valor.clone()),
                _ => None,
            })
        })
        .unwrap_or_else(|| "(sem bloco)".to_owned())
}

/// Teste.selecao.pas: `TTesteSelecao.CotasLigadasAMesmaPonta`. N cotas ligadas à mesma linha (pela
/// posição, sem associação): mover a ponta refaz todas. Cada uma fica com o desenho dela (o texto
/// diz de quem é), num bloco só dela, e o desfazer volta igual.
// Pascal: TTesteSelecao.CotasLigadasAMesmaPonta
#[test]
fn cotas_ligadas_a_mesma_ponta() {
    fn caso(nome: &str, n: usize, invertida: bool, dividem: bool) {
        let mut d = Documento2D::novo();
        let l = nova_linha(&mut d, 0.0, 0.0, 100.0, 0.0);
        let mut cotas: Vec<Id<Entidade2D>> = Vec::new();
        for k in 0..n {
            let cota = Cota {
                tipo: TipoCota::Linear,
                ponto13: Vetor3D::novo(0.0, 0.0, 0.0),
                ponto14: Vetor3D::novo(100.0, 0.0, 0.0),
                ponto_definicao: Vetor3D::novo(100.0, 20.0 + 15.0 * k as f64, 0.0),
                texto: format!("COTA{k}"),
                ..Cota::default()
            };
            let e = Entidade2D::nova(Forma2D::Cota(cota));
            cotas.push(e.id);
            d.modelo.push(e);
        }
        let g = GanchosCotas::default();
        for k in 0..n {
            let id = if invertida {
                cotas[n - 1 - k]
            } else {
                cotas[k]
            };
            assert!(g.gerar_bloco_cota(&mut d, id), "{nome}");
        }
        if dividem {
            let primeiro = cota_do(&d, cotas[0]).nome_bloco.clone();
            for &id in &cotas[1..] {
                let nome_k = cota_do(&d, id).nome_bloco.clone();
                d.blocos.retain(|b| !b.nome.eq_ignore_ascii_case(&nome_k));
                if let Forma2D::Cota(c) =
                    &mut d.modelo.iter_mut().find(|e| e.id == id).unwrap().forma
                {
                    c.nome_bloco = primeiro.clone();
                }
            }
        }
        let original = d.clone();
        let mut c = Cena::nova(d);
        let r = c.editar("Mover ponta", |d| {
            mover(d, l, TipoAlca::Ponta, 1, pt(130.0, 0.0))
        });
        assert!(r.mudou, "{nome}: {}", r.mensagem());
        assert_eq!(r.cotas_refeitas, n, "{nome}");
        let esperado = if n == 1 {
            "1 cota ligada foi refeita.".to_owned()
        } else {
            format!("{n} cotas ligadas foram refeitas.")
        };
        assert!(
            r.mensagem().starts_with(&esperado),
            "{nome}: {}",
            r.mensagem()
        );
        let doc = c.doc();
        assert_eq!(doc.blocos.len(), n, "{nome}: um bloco por cota");
        for b in &doc.blocos {
            let primeiro = doc
                .blocos
                .iter()
                .find(|x| x.nome.eq_ignore_ascii_case(&b.nome));
            assert!(primeiro == Some(b), "{nome}: nome único {}", b.nome);
        }
        for (k, &id) in cotas.iter().enumerate() {
            let cota = cota_do(doc, id);
            assert_eq!(
                texto_do_bloco(doc, &cota.nome_bloco),
                format!("COTA{k}"),
                "{nome}: desenho da cota {k}"
            );
            perto(130.0, cota.medida, TOL);
        }
        let nomes: std::collections::HashSet<String> = cotas
            .iter()
            .map(|&id| cota_do(doc, id).nome_bloco.to_ascii_lowercase())
            .collect();
        assert_eq!(nomes.len(), n, "{nome}: cada cota com o seu bloco");
        assert!(c.desfazer());
        igual(&format!("{nome}: desfazer igual"), c.doc(), &original);
    }
    caso("ordem crescente", 2, false, false);
    caso("duas dividem", 2, false, true);
    caso("duas dividem, sobra *D1", 2, true, true);
    caso("três dividem", 3, false, true);
    caso("ordem invertida", 2, true, false);
    caso("três invertidas", 3, true, false);
}

/// Sem os ganchos que redesenham (o padrão da etapa 1) a cota ligada não é refeita: a edição inteira
/// é recusada e o documento fica como estava.
#[test]
fn sem_a_rotina_de_redesenho_a_edicao_com_cota_ligada_e_recusada() {
    let original = doc("autocad-2020-cad16-antes-r2018.dxf");
    let mut d = original.clone();
    let l1 = linha_n(&d, 1);
    let sel = so(l1);
    let n = numero_da_alca(&d, &sel, TipoAlca::Ponta, 1).unwrap();
    let r = mover_alca(&mut d, &sel, n, pt(120.0, 10.0), &GanchosPadrao);
    assert!(!r.mudou);
    assert!(
        matches!(r.recusa, Some(Recusa::CotaLigadaNaoRedesenhada { .. })),
        "{r:?}"
    );
    assert!(
        r.mensagem()
            .contains("Uma cota ligada não pôde ser redesenhada")
    );
    assert!(d == original, "documento igual");
}

/// Mover a entidade para um lugar que daria número não finito na cota recusa e deixa tudo igual.
#[test]
fn destino_que_estoura_a_cota_ligada_e_recusado() {
    let original = doc("autocad-2020-cad16-antes-r2018.dxf");
    let mut d = original.clone();
    let l1 = linha_n(&d, 1);
    let r = mover(&mut d, l1, TipoAlca::Ponta, 1, pt(f64::MAX, f64::MAX));
    assert!(!r.mudou, "{}", r.mensagem());
    assert!(d == original);
    let r = mover(&mut d, l1, TipoAlca::Ponta, 1, pt(f64::NAN, 0.0));
    assert!(r.recusado_por(&Recusa::NumeroNaoFinito));
    assert!(d == original);
}

/// Mover a alça de uma entidade sem cotas ligadas não mexe em cota nenhuma e não avisa.
#[test]
fn entidade_sem_cota_ligada_nao_avisa() {
    let original = doc("autocad-2020-cad16-antes-r2018.dxf");
    let mut d = original.clone();
    let l = nova_linha(&mut d, 5000.0, 5000.0, 5100.0, 5000.0);
    let r = mover_ok(&mut d, l, TipoAlca::Ponta, 1, pt(5200.0, 5000.0), "livre");
    assert_eq!(r.mensagem(), "");
    assert!(r.cotas_a_redesenhar.is_empty());
    for e in &d.modelo {
        if let Forma2D::Cota(c) = &e.forma {
            assert!(!c.desatualizada);
        }
    }
}

/// Teste.edicao.pas: `ExemploCad16EditadoParaOAutoCad`. O cad16 editado pelas alças (as cinco linhas
/// e as cotas, como o `gerar-autocad-cad16.scr`) é gravado em `target/tmp/cad2d-edicao` (para
/// auditar: ezdxf no CI, `AUDIT` no AutoCAD à mão). Conferido aqui, como a 3B fez com o cad15: o
/// arquivo gravado, relido, tem as cotas iguais ao "depois" que o AutoCAD gravou, e as ligações das
/// cotas c1, c2, c3 e c5 continuam nas linhas.
// Pascal: TTesteEdicao.ExemploCad16EditadoParaOAutoCad
#[test]
fn exemplo_cad16_editado_para_o_autocad() {
    use TipoAlca::*;
    const PONTOS_E: [f64; 9] = [12.0, 15.0, 20.0, 30.0, 8.0, 2.5, -7.0, -15.0, -30.0];
    let mut d = doc("autocad-2020-cad16-antes-r2018.dxf");
    let r = doc("autocad-2020-cad16-depois-r2018.dxf");
    for (k, tipo, indice, (x, y)) in [
        (1, Ponta, 1, (120.0, 10.0)),
        (2, Mover, 0, (260.0, 20.0)),
        (3, Ponta, 0, (390.0, -10.0)),
        (4, Ponta, 1, (720.0, 10.0)),
        (5, Mover, 0, (840.0, -5.0)),
    ] {
        let id = linha_n(&d, k);
        mover_ok(&mut d, id, tipo, indice, pt(x, y), &format!("l{k}"));
    }
    let mut passos = vec![
        (6, Origem2, (110.0, -280.0)),
        (7, Origem2, (320.0, -300.0)),
        (8, Origem2, (480.0, -300.0)),
        (9, LinhaCota2, (700.0, -255.0)),
        (10, Texto, (812.0, -260.0)),
        (11, Texto, (1002.0, -262.0)),
    ];
    for (k, p) in PONTOS_E.iter().enumerate() {
        passos.push((12 + k, Texto, (2000.0 + 100.0 * k as f64 + p, -260.0)));
    }
    for (k, tipo, (x, y)) in passos {
        let id = cota_n(&d, k);
        mover_ok(&mut d, id, tipo, 0, pt(x, y), &format!("c{k}"));
    }
    let bytes = gravar_exemplo(&d, "cad16-editado.dxf");
    let v = cad2d::ler_dxf(&bytes).expect("reler o exemplo").documento;
    let mut falhas = Vec::new();
    for k in (1..=3).chain(5..=20) {
        let (nossa, referencia) = (cota_do(&v, cota_n(&v, k)), cota_do(&r, cota_n(&r, k)));
        if let Err(e) = conferir_cota(&format!("cad16 cota {k}"), &v, nossa, &r, referencia) {
            falhas.push(e);
        }
    }
    assert!(falhas.is_empty(), "{}", falhas.join("\n"));
    for k in [1, 2, 3, 5] {
        let c = cota_do(&v, cota_n(&v, k));
        assert!(
            c.ligacoes[0].entidade.is_some() && c.ligacoes[1].entidade.is_some(),
            "c{k}"
        );
    }
    assert!(!cota_do(&v, cota_n(&v, 4)).ligada(), "a c4 continua solta");
}
