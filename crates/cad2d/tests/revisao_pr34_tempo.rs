//! Revisão do PR 34 (I1, I2, I3, M7): o custo da regra por posição, do apagar e da gravação de um
//! desenho com muitas cotas **não pode ser quadrático**, nem quando as origens das cotas dividem o
//! mesmo X (uma coluna de cotas, o caso comum de planta).
//!
//! Cada teste mede N e 16N e exige que o tempo cresça menos que 112x: linear dá 16x, a busca na
//! coluna (N·raiz(N)) dá 64x, quadrático dá 256x. Não se usa 4N: na issue 470 o código linear foi
//! medido em 2,7 ms e 28,1 ms, provavelmente porque cada cota custa mais quando os dados não cabem no
//! cache; por isso o 4N ficava perto do limite sem ser quadrático. Há também um teto absoluto
//! folgado. A razão é entre as **melhores de três** medidas (o ruído só aumenta o tempo), com N e
//! 16N medidos intercalados. Só os testes `i2_*` têm o bloco `*D` de cada cota, como no desenho real
//! (sem ele o custo do bloco não aparece); os `i1_*` não têm bloco, e os `i3_*` usam um só bloco
//! vazio compartilhado.
//!
//! Medido antes das correções (release, a máquina da revisão): mover uma alça com 20 000 cotas no
//! mesmo X, 2,6 s; apagar 20 000 cotas com blocos `*D`, 10 s; gravar 8 000 cotas sem `DIMASSOC`,
//! 10 s (a `main` gravava em 2 s).

mod comum;

use std::time::Instant;

use cad2d::GanchosCotas;
use cad2d::cotas::nova_cota_linear;
use cad2d::documento::{
    Cota, Documento2D, Entidade2D, Forma2D, Id, LigacaoCota, Linha, TipoCota, Vetor3D,
};
use cad2d::edicao::{TipoAlca, alcas_da_selecao, apagar_entidades, mover_alca};
use cad2d::selecao::Selecao;
use modelo::Ponto2D;

fn v3(x: f64, y: f64) -> Vetor3D {
    Vetor3D::novo(x, y, 0.0)
}

/// `n` linhas horizontais de 100 de comprimento, cada uma com uma cota linear nas pontas. Com
/// `blocos`, cada cota tem o seu `*D` (copiado de uma cota de verdade); sem, a cota não tem
/// desenho. `espalhado`: cada linha num X diferente (as origens não dividem o X). `ligado`: a
/// cota leva as ligações do `DIMASSOC` às linhas (documento associativo).
fn desenho(
    n: usize,
    blocos: bool,
    espalhado: bool,
    ligado: bool,
) -> (Documento2D, Vec<Id<Entidade2D>>) {
    desenho_com(n, blocos, espalhado, ligado, false)
}

/// Como [`desenho`]; `bloco_unico` põe todas as cotas num só `*D`, sem desenho: a leitura e a
/// conferência do arquivo gastam menos (elas procuram blocos pelo nome), e o que sobra é o custo da
/// regra por posição.
fn desenho_com(
    n: usize,
    blocos: bool,
    espalhado: bool,
    ligado: bool,
    bloco_unico: bool,
) -> (Documento2D, Vec<Id<Entidade2D>>) {
    let mut d = Documento2D::novo();
    let mut base = Documento2D::novo();
    let modelo = nova_cota_linear(
        &mut base,
        (0.0, 0.0),
        (100.0, 0.0),
        (50.0, 20.0),
        0.0,
        "Standard",
    )
    .expect("cota de modelo");
    let cota_modelo = base.modelo[0].clone();
    let bloco_modelo = base.bloco(&modelo.bloco.nome).expect("o bloco").clone();
    d.estilos_cota = base.estilos_cota.clone();
    d.camadas = base.camadas.clone();
    d.blocos = base
        .blocos
        .iter()
        .filter(|b| !b.nome.starts_with("*D"))
        .cloned()
        .collect();
    d.tem_associacao = ligado;
    let mut linhas = Vec::with_capacity(n);
    for k in 0..n {
        let y = k as f64 * 50.0;
        let x = if espalhado { k as f64 * 1000.0 } else { 0.0 };
        let l = Entidade2D::nova(Forma2D::Linha(Linha {
            inicio: v3(x, y),
            fim: v3(x + 100.0, y),
        }));
        let id_linha = l.id;
        d.modelo.push(l);
        linhas.push(id_linha);
        let mut c = cota_modelo.clone();
        c.id = Id::novo();
        if let Forma2D::Cota(cc) = &mut c.forma {
            cc.ponto13 = v3(x, y);
            cc.ponto14 = v3(x + 100.0, y);
            cc.ponto_definicao = v3(x + 100.0, y + 20.0);
            cc.ponto_texto = v3(x + 50.0, y + 20.0);
            if blocos {
                let mut b = bloco_modelo.clone();
                b.nome = format!("*D{}", if bloco_unico { 1 } else { k + 1 });
                if bloco_unico {
                    b.entidades.clear();
                }
                cc.nome_bloco = b.nome.clone();
                if !bloco_unico || k == 0 {
                    d.blocos.push(b);
                }
            } else {
                cc.nome_bloco = String::new();
            }
            if ligado {
                for (ponta, (osnap, ponto)) in
                    [(13, cc.ponto13), (1, cc.ponto14)].into_iter().enumerate()
                {
                    cc.ligacoes[ponta] = LigacaoCota {
                        entidade: Some(id_linha),
                        osnap,
                        subentidade: 2,
                        ponto,
                        ..LigacaoCota::default()
                    };
                }
            }
        }
        d.modelo.push(c);
    }
    (d, linhas)
}

fn selecao_de(ids: &[Id<Entidade2D>]) -> Selecao {
    let mut s = Selecao::nova();
    s.somar_varias(ids);
    s
}

fn ids_cotas(d: &Documento2D) -> Vec<Id<Entidade2D>> {
    d.modelo
        .iter()
        .filter(|e| matches!(e.forma, Forma2D::Cota(_)))
        .map(|e| e.id)
        .collect()
}

/// Mede N e 16N e confere a razão `< 112x`. Em três voltas, cada volta mede N e depois 16N; cada
/// tamanho guarda a sua melhor (menor) medida, em milissegundos, e assim um período lento da máquina
/// atinge os dois. Cada medida de 16N confere o teto absoluto na hora: acima dele, falha na primeira
/// volta, sem esperar as três.
fn conferir(nome: &str, n: usize, teto_ms: f64, mut medida: impl FnMut(usize) -> f64) {
    let n_grande = 16 * n;
    let mut pequeno = f64::INFINITY;
    let mut grande = f64::INFINITY;
    for _ in 0..3 {
        pequeno = f64::min(pequeno, medida(n));
        let ms = medida(n_grande);
        assert!(ms < teto_ms, "{nome}: N={n_grande} levou {ms:.0} ms");
        grande = f64::min(grande, ms);
    }
    eprintln!("{nome}: N={n} {pequeno:.1} ms, N={n_grande} {grande:.1} ms");
    assert!(
        grande < 112.0 * pequeno.max(1.0),
        "{nome}: N={n} {pequeno:.1} ms, N={n_grande} {grande:.1} ms: cresceu perto do quadrático",
    );
}

/// I1: mover UMA alça de uma entidade num desenho com uma coluna de cotas (as origens no mesmo X).
#[test]
fn i1_mover_uma_alca_com_coluna_de_cotas_nao_e_quadratico() {
    for ligado in [false, true] {
        conferir(
            &format!("mover uma alça (ligado={ligado})"),
            2500,
            20_000.0,
            |n| {
                let (mut d, linhas) = desenho(n, false, false, ligado);
                let alvo = linhas[n / 2];
                let sel = selecao_de(&[alvo]);
                let alca = alcas_da_selecao(&d, &sel)
                    .iter()
                    .position(|a| a.alca.tipo == TipoAlca::Ponta && a.alca.indice == 1)
                    .expect("a ponta final");
                let t = Instant::now();
                let r = mover_alca(
                    &mut d,
                    &sel,
                    alca,
                    Ponto2D::novo(110.0, (n / 2) as f64 * 50.0),
                    &GanchosCotas::default(),
                );
                let ms = t.elapsed().as_secs_f64() * 1000.0;
                assert!(r.mudou, "{}", r.mensagem());
                assert_eq!(r.cotas_refeitas, 1, "{}", r.mensagem());
                ms
            },
        );
    }
}

/// I1: apagar todas as linhas de um desenho com uma coluna de cotas (sem blocos `*D`, que isolam o
/// mapa das origens).
#[test]
fn i1_apagar_linhas_com_coluna_de_cotas_nao_e_quadratico() {
    for ligado in [false, true] {
        conferir(
            &format!("apagar as linhas (ligado={ligado})"),
            2500,
            20_000.0,
            |n| {
                let (mut d, linhas) = desenho(n, false, false, ligado);
                let sel = selecao_de(&linhas);
                let t = Instant::now();
                let r = apagar_entidades(&mut d, &sel);
                let ms = t.elapsed().as_secs_f64() * 1000.0;
                assert!(r.mudou, "{}", r.mensagem());
                assert!(
                    r.mensagem()
                        .contains(&format!("{n} cota(s) perderam a ligação")),
                    "{}",
                    r.mensagem()
                );
                ms
            },
        );
    }
}

/// I2 e M7: apagar todas as cotas de um desenho com o bloco `*D` de cada uma e as origens no
/// mesmo X.
#[test]
fn i2_apagar_cotas_com_blocos_d_nao_e_quadratico() {
    conferir("apagar as cotas com blocos *D", 2500, 20_000.0, |n| {
        let (mut d, _) = desenho(n, true, false, false);
        let ids = ids_cotas(&d);
        let sel = selecao_de(&ids);
        let t = Instant::now();
        let r = apagar_entidades(&mut d, &sel);
        let ms = t.elapsed().as_secs_f64() * 1000.0;
        assert!(r.mudou, "{}", r.mensagem());
        assert_eq!(d.modelo.len(), n);
        assert!(
            d.blocos.iter().all(|b| !b.nome.starts_with("*D")),
            "os blocos *D das cotas apagadas saem junto"
        );
        ms
    });
}

/// I2 e M7: apagar todas as linhas de um desenho com blocos `*D` e origens no mesmo X.
#[test]
fn i2_apagar_linhas_com_blocos_d_e_mesmo_x_nao_e_quadratico() {
    for ligado in [false, true] {
        conferir(
            &format!("apagar as linhas com blocos *D (ligado={ligado})"),
            2500,
            20_000.0,
            |n| {
                let (mut d, linhas) = desenho(n, true, false, ligado);
                let sel = selecao_de(&linhas);
                let t = Instant::now();
                let r = apagar_entidades(&mut d, &sel);
                let ms = t.elapsed().as_secs_f64() * 1000.0;
                assert!(r.mudou, "{}", r.mensagem());
                assert_eq!(d.modelo.len(), n);
                ms
            },
        );
    }
}

/// I3: gravar um desenho de outro programa (sem `DIMASSOC`; a regra por posição escreve as
/// ligações) com os blocos `*D` e as cotas na mesma coluna.
#[test]
fn i3_gravar_sem_dimassoc_nao_e_quadratico() {
    conferir("gravar sem DIMASSOC", 1000, 120_000.0, |n| {
        let (d, _) = desenho_com(n, true, false, false, true);
        let t = Instant::now();
        let g = cad2d::gravar_dxf_com_cotas(&d).expect("gravar");
        let ms = t.elapsed().as_secs_f64() * 1000.0;
        let texto = String::from_utf8_lossy(&g.bytes).replace("\r\n", "\n");
        assert_eq!(
            texto.matches("\n  0\nDIMASSOC\n").count(),
            n,
            "uma cota associativa por cota"
        );
        ms
    });
}

/// I3: a mesma gravação, com as cotas espalhadas no X (outra forma do mesmo custo).
#[test]
fn i3_gravar_com_x_espalhado_nao_e_quadratico() {
    conferir("gravar com X espalhado", 1000, 120_000.0, |n| {
        let (d, _) = desenho_com(n, true, true, false, true);
        let t = Instant::now();
        let g = cad2d::gravar_dxf_com_cotas(&d).expect("gravar");
        let ms = t.elapsed().as_secs_f64() * 1000.0;
        assert!(!g.bytes.is_empty());
        ms
    });
}

/// A cota solta sobra no desenho: confere só que o auxiliar monta o que o nome diz.
#[test]
fn o_desenho_de_prova_tem_n_linhas_e_n_cotas() {
    let (d, linhas) = desenho(10, true, false, true);
    assert_eq!(linhas.len(), 10);
    assert_eq!(ids_cotas(&d).len(), 10);
    assert_eq!(d.modelo.len(), 20);
    assert!(
        d.modelo
            .iter()
            .filter_map(|e| match &e.forma {
                Forma2D::Cota(c) => Some(c),
                _ => None,
            })
            .all(|c: &Cota| c.tipo == TipoCota::Linear && c.ligada())
    );
}
