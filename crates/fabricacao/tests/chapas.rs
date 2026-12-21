//! DXF por chapa (arranjo livre): as peças lidas de volta da chapa inteira, com o leitor de testes.
//! A chapa sai do mesmo plano que `planejar` devolve, então cada furo se confere contra o DXF da
//! própria peça (coordenadas de corte) levado para a posição dela na chapa.

mod comum;

use std::collections::BTreeSet;

use comum::leitor_dxf::{Dxf, ler};
use fabricacao::para_testes::dxf_da_peca;
use fabricacao::verificacao::Nivel;
use fabricacao::{
    ConfigNesting, Exportacao, Perfil, chave_do_aviso, exportar, pecas_do_projeto,
    perfis_de_fabrica, planejar, verificar_exportacao,
};
use modelo::{
    Chapa, Face, ItemFerragem, Material, OrigemUsinagem, Projeto, TipoMaterial, Usinagem, Veio,
};

const DATA: &str = "2026-12-04";

/// Folga entre peças do perfil de chapas: fresa de 6 mm mais 0,5 mm de folga.
const ESPACO_ENTRE_PECAS_MM: f64 = 6.5;

fn perfil_de_chapas() -> Perfil {
    let mut p = perfis_de_fabrica().remove(2);
    p.plano.nesting = Some(ConfigNesting {
        diametro_da_fresa: Some(comum::mm(6.0)),
        folga: comum::mm(0.5),
    });
    p.identificacao.saidas.chapas = true;
    p
}

/// Exporta um projeto dando ciência a todos os avisos: o teste mede a saída, não as travas.
fn com_ciencia(projeto: &Projeto, p: &Perfil) -> Exportacao {
    let aceitos: BTreeSet<String> = verificar_exportacao(projeto, p)
        .iter()
        .filter(|v| v.nivel == Nivel::Aviso)
        .map(chave_do_aviso)
        .collect();
    exportar(projeto, p, DATA, &aceitos).expect("exporta")
}

/// Exporta o exemplo dando ciência a todos os avisos: o teste mede a saída, não as travas.
fn exportar_com_ciencia(p: &Perfil) -> Exportacao {
    com_ciencia(&comum::exemplo().projeto, p)
}

/// Perfil de chapas sem o DXF por peça: só o DXF por chapa é de usinagem.
fn perfil_so_chapas() -> Perfil {
    let mut p = perfil_de_chapas();
    p.identificacao.saidas.dxf = false;
    p
}

/// Caixa (x0, y0, x1, y1) de cada contorno do DXF da chapa (polilinha de `CONTORNO`).
fn caixas_dos_contornos(d: &Dxf) -> Vec<(f64, f64, f64, f64)> {
    d.da_camada("CONTORNO")
        .into_iter()
        .filter(|c| c.tipo == "POLYLINE")
        .map(|c| {
            let xs = c.vertices.iter().map(|v| v.0);
            let ys = c.vertices.iter().map(|v| v.1);
            (
                xs.clone().fold(f64::INFINITY, f64::min),
                ys.clone().fold(f64::INFINITY, f64::min),
                xs.fold(f64::NEG_INFINITY, f64::max),
                ys.fold(f64::NEG_INFINITY, f64::max),
            )
        })
        .collect()
}

fn circulos(d: &Dxf) -> Vec<(f64, f64)> {
    d.de_tipo("CIRCLE")
        .into_iter()
        .map(|e| (e.num(10), e.num(20)))
        .collect()
}

fn perto(a: (f64, f64), b: (f64, f64)) -> bool {
    (a.0 - b.0).abs() < 1e-6 && (a.1 - b.1).abs() < 1e-6
}

#[test]
fn um_dxf_por_chapa_do_plano_na_ordem() {
    let p = perfil_de_chapas();
    let x = exportar_com_ciencia(&p);
    assert!(x.geradas.chapas);
    let e = comum::exemplo();
    let plano = planejar(&e.projeto, &p, &pecas_do_projeto(&e.projeto, &p)).expect("plano");
    let chapas: Vec<&String> = x
        .arquivos
        .keys()
        .filter(|k| k.starts_with("chapas/"))
        .collect();
    assert_eq!(chapas.len(), plano.chapas.len(), "{chapas:?}");
    for i in 0..plano.chapas.len() {
        assert!(
            x.arquivos
                .contains_key(&format!("chapas/chapa-{:02}.dxf", i + 1))
        );
    }
}

#[test]
fn furos_de_cada_peca_caem_na_posicao_dela_na_chapa() {
    let p = perfil_de_chapas();
    let e = comum::exemplo();
    let pecas = pecas_do_projeto(&e.projeto, &p);
    let plano = planejar(&e.projeto, &p, &pecas).expect("plano");
    let x = exportar_com_ciencia(&p);
    let mut conferidos = 0;
    for (i, chapa) in plano.chapas.iter().enumerate() {
        let na_chapa = ler(&x.arquivos[&format!("chapas/chapa-{:02}.dxf", i + 1)]);
        let furos = circulos(&na_chapa);
        let (r_x, r_y) = (chapa.refilo.mm(), chapa.refilo.mm());
        for pos in &chapa.pecas {
            let peca = &pecas[pos.indice];
            // A peça sozinha, no DXF por peça: furos em coordenadas de corte (a origem é o canto
            // da peça), e a largura de corte pela caixa do contorno.
            let da_peca = ler(&dxf_da_peca(&p, peca).expect("dxf").principal);
            let (_, _, _, larg) = da_peca.caixa("CONTORNO");
            let (px, py) = (pos.x.mm() + r_x, pos.y.mm() + r_y);
            for (cx, cy) in circulos(&da_peca) {
                let esperado = if pos.girada {
                    (larg - cy + px, cx + py)
                } else {
                    (cx + px, cy + py)
                };
                assert!(
                    furos.iter().any(|f| perto(*f, esperado)),
                    "{}: furo {esperado:?} não está na chapa {} ({furos:?})",
                    pos.numero,
                    i + 1
                );
                conferidos += 1;
            }
        }
    }
    assert!(conferidos > 0, "o exemplo tem furos de face");
}

#[test]
fn contornos_dentro_da_chapa_sem_sobreposicao_e_extremos() {
    let p = perfil_de_chapas();
    let e = comum::exemplo();
    let plano = planejar(&e.projeto, &p, &pecas_do_projeto(&e.projeto, &p)).expect("plano");
    let x = exportar_com_ciencia(&p);
    for (i, chapa) in plano.chapas.iter().enumerate() {
        let d = ler(&x.arquivos[&format!("chapas/chapa-{:02}.dxf", i + 1)]);
        let (comp, larg) = (chapa.comprimento.mm(), chapa.largura.mm());
        assert_eq!(d.extmin, (0.0, 0.0));
        assert_eq!(d.extmax, (comp, larg));
        let caixas = caixas_dos_contornos(&d);
        assert_eq!(caixas.len(), chapa.pecas.len(), "um contorno por peça");
        for &(x0, y0, x1, y1) in &caixas {
            assert!(x0 >= -1e-9 && y0 >= -1e-9, "{x0} {y0}");
            assert!(x1 <= comp + 1e-9 && y1 <= larg + 1e-9, "{x1} {y1}");
        }
        for (k, a) in caixas.iter().enumerate() {
            for b in &caixas[k + 1..] {
                let sobrepoe =
                    a.2.min(b.2) - a.0.max(b.0) > 1e-9 && a.3.min(b.3) - a.1.max(b.1) > 1e-9;
                assert!(!sobrepoe, "{a:?} sobrepõe {b:?}");
            }
        }
    }
}

#[test]
fn espaco_entre_contornos_e_pelo_menos_fresa_mais_folga() {
    // As peças são retângulos, então a caixa do contorno é a peça: duas peças têm de estar
    // separadas por pelo menos 6,5 mm em x ou em y (a fresa mais a folga).
    let p = perfil_de_chapas();
    let e = comum::exemplo();
    let plano = planejar(&e.projeto, &p, &pecas_do_projeto(&e.projeto, &p)).expect("plano");
    let x = exportar_com_ciencia(&p);
    let mut pares = 0;
    for i in 0..plano.chapas.len() {
        let d = ler(&x.arquivos[&format!("chapas/chapa-{:02}.dxf", i + 1)]);
        let caixas = caixas_dos_contornos(&d);
        for (k, a) in caixas.iter().enumerate() {
            for b in &caixas[k + 1..] {
                pares += 1;
                let s = ESPACO_ENTRE_PECAS_MM - 1e-6;
                let separadas =
                    a.2 + s <= b.0 || b.2 + s <= a.0 || a.3 + s <= b.1 || b.3 + s <= a.1;
                assert!(
                    separadas,
                    "{a:?} a menos de {ESPACO_ENTRE_PECAS_MM} mm de {b:?}"
                );
            }
        }
    }
    assert!(pares > 0, "o exemplo tem mais de uma peça numa chapa");
}

#[test]
fn chapa_com_veio_poe_a_peca_girada_ou_nao_conforme_o_veio() {
    // Material com veio: a peça com veio na largura entra girada, a com veio no comprimento não.
    // Confere também o contorno na medida de corte (com a sobra de 3 mm dividida, o perfil com
    // `sobra_esquadrejar`) e no lugar que o plano dá, girada ou não.
    for (veio, girada) in [(Veio::Largura, true), (Veio::Comprimento, false)] {
        let mut e = comum::exemplo();
        let mdf18 = e.mdf18;
        let ids: Vec<_> = e
            .projeto
            .chapas()
            .iter()
            .filter(|(_, c)| c.material == mdf18)
            .map(|(id, _)| id)
            .collect();
        assert!(!ids.is_empty());
        e.projeto
            .transacao("veio", |tx| {
                tx.alterar(mdf18, |m: &mut Material| {
                    if let TipoMaterial::Chapa { tem_veio, .. } = &mut m.tipo {
                        *tem_veio = true;
                    }
                })?;
                for id in ids {
                    tx.alterar(id, |c: &mut Chapa| c.veio = veio)?;
                }
                Ok(())
            })
            .expect("veio");
        let mut p = perfil_de_chapas();
        p.medidas.sobra_esquadrejar = comum::mm(3.0);
        p.medidas.sobra_sai_em = fabricacao::perfil::SobraSaiEm::Dividida;
        let pecas = pecas_do_projeto(&e.projeto, &p);
        let plano = planejar(&e.projeto, &p, &pecas).expect("plano");
        let x = com_ciencia(&e.projeto, &p);
        let mut conferidas = 0;
        for (i, chapa) in plano.chapas.iter().enumerate() {
            let d = ler(&x.arquivos[&format!("chapas/chapa-{:02}.dxf", i + 1)]);
            let caixas = caixas_dos_contornos(&d);
            for pos in &chapa.pecas {
                let peca = &pecas[pos.indice];
                if peca.material != mdf18 {
                    continue;
                }
                conferidas += 1;
                assert_eq!(pos.girada, girada, "{}", pos.numero);
                let (w, h) = if girada {
                    (peca.largura_corte.mm(), peca.comprimento_corte.mm())
                } else {
                    (peca.comprimento_corte.mm(), peca.largura_corte.mm())
                };
                let (px, py) = (
                    pos.x.mm() + chapa.refilo.mm(),
                    pos.y.mm() + chapa.refilo.mm(),
                );
                let achada = caixas.iter().any(|c| {
                    igual_mm(c.0, px)
                        && igual_mm(c.1, py)
                        && igual_mm(c.2 - c.0, w)
                        && igual_mm(c.3 - c.1, h)
                });
                assert!(
                    achada,
                    "{}: contorno {w} x {h} em ({px}, {py}) não achado",
                    pos.numero
                );
            }
        }
        assert!(conferidas > 0, "o exemplo tem peças de MDF 18");
    }
}

fn igual_mm(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

#[test]
fn ferragem_nao_conferida_segura_so_as_chapas_e_o_plano_sai() {
    // FB009 é de usinagem: com o DXF por peça desligado, as chapas caem, e o plano e o resto saem.
    // O exemplo não traz furos de ferragem na chapa: põe um, da ferragem aplicada, e desconfere o
    // item dela.
    let mut e = comum::exemplo();
    let (ferragem, chapa) = {
        let (id, aplicada) = e.projeto.ferragens().iter().next().expect("há ferragem");
        (id, aplicada.chapas[0])
    };
    let item_de_la = e
        .projeto
        .ferragens()
        .obter(ferragem)
        .expect("ferragem")
        .item;
    let itens: Vec<_> = e.projeto.itens_ferragem().ids().collect();
    e.projeto
        .transacao("ferragem sem conferir", |tx| {
            for id in itens {
                tx.alterar(id, |i: &mut ItemFerragem| i.conferido_em = None)?;
            }
            tx.alterar(chapa, |c: &mut Chapa| {
                c.usinagens.push(Usinagem::Furo {
                    face: Face::Principal,
                    x: comum::mm(100.0),
                    y: comum::mm(100.0),
                    diametro: comum::mm(8.0),
                    profundidade: comum::mm(10.0),
                    passante: false,
                    escareado: false,
                    origem: OrigemUsinagem::Ferragem(ferragem),
                })
            })?;
            Ok(())
        })
        .expect("ferragem sem conferir");
    let p = perfil_so_chapas();
    let r = fabricacao::verificar_exportacao(&e.projeto, &p);
    let fb009 = r.iter().find(|v| v.codigo == "FB009").expect("FB009");
    assert_eq!(fb009.ferragem, Some(item_de_la), "{fb009:?}");
    let x = com_ciencia(&e.projeto, &p);
    assert!(!x.geradas.chapas, "{:?}", x.geradas);
    assert!(x.geradas.plano && x.arquivos.contains_key("plano.pdf"));
    assert!(x.arquivos.keys().all(|k| !k.starts_with("chapas/")));
    assert!(x.erro_chapas.is_none());
    // Conferida, a mesma exportação sai com as chapas: o teste não passa por vazio.
    let conferido = comum::exemplo();
    assert!(com_ciencia(&conferido.projeto, &p).geradas.chapas);
}

#[test]
fn furo_de_broca_fora_do_perfil_segura_so_as_chapas() {
    // FB004: a broca de 8 mm não está no perfil. Com o DXF por peça desligado, só as chapas caem.
    let mut p = perfil_so_chapas();
    p.usinagem.brocas = vec![comum::mm(5.0)];
    let e = comum::exemplo();
    let x = com_ciencia(&e.projeto, &p);
    assert!(!x.geradas.chapas, "{:?}", x.geradas);
    assert!(x.geradas.plano && x.arquivos.contains_key("plano.pdf"));
    assert!(x.arquivos.keys().all(|k| !k.starts_with("chapas/")));
}

#[test]
fn profundidade_de_usinagem_acima_da_maquina_segura_so_as_chapas() {
    // FB005: a máquina vai até 5 mm; os furos do exemplo vão a 12 mm. Só as chapas caem.
    let mut p = perfil_so_chapas();
    p.usinagem.profundidade_maxima = Some(comum::mm(5.0));
    let e = comum::exemplo();
    let x = com_ciencia(&e.projeto, &p);
    assert!(!x.geradas.chapas, "{:?}", x.geradas);
    assert!(x.geradas.plano && x.arquivos.contains_key("plano.pdf"));
    assert!(x.arquivos.keys().all(|k| !k.starts_with("chapas/")));
}

#[test]
fn furo_fora_do_contorno_segura_as_chapas_sem_dxf_por_peca() {
    // FB014 só com o DXF por chapa ligado: o furo que sai do contorno não pode ir à chapa
    // arranjada (furaria a peça vizinha).
    let mut e = comum::exemplo();
    // Lateral esquerda com fita nas quatro bordas: o contorno de corte começa 1 mm para dentro.
    // O furo de Ø8 com o centro a 4,5 mm da borda fica dentro da peça, mas sai do contorno.
    let chapa = e
        .projeto
        .chapas()
        .iter()
        .find(|(_, c)| c.nome.as_deref() == Some("Lateral esquerda"))
        .map(|(id, _)| id)
        .expect("há a lateral esquerda");
    let fita = e.fita1;
    let furo_fora = Usinagem::Furo {
        face: Face::Principal,
        x: comum::mm(4.5),
        y: comum::mm(100.0),
        diametro: comum::mm(8.0),
        profundidade: comum::mm(10.0),
        passante: false,
        escareado: false,
        origem: OrigemUsinagem::Manual,
    };
    e.projeto
        .transacao("furo fora do contorno", |tx| {
            tx.alterar(chapa, |c: &mut Chapa| {
                c.fitas = modelo::Fitas::todas(Some(fita));
                c.usinagens.push(furo_fora)
            })
        })
        .expect("furo");
    // Sem etiquetas: o FB014 só pode vir do DXF por chapa.
    let mut p = perfil_so_chapas();
    p.identificacao.saidas.etiquetas = false;
    let x = com_ciencia(&e.projeto, &p);
    assert!(!x.geradas.chapas, "{:?}", x.geradas);
    assert!(x.arquivos.keys().all(|k| !k.starts_with("chapas/")));
    assert!(x.geradas.plano);
}

#[test]
fn resumo_com_nesting_diz_fresa_e_espaco_e_sem_nesting_diz_a_serra() {
    let x = exportar_com_ciencia(&perfil_de_chapas());
    let resumo = String::from_utf8(x.arquivos["resumo.txt"].clone()).expect("texto");
    let linha = resumo
        .lines()
        .find(|l| l.starts_with("- aproveitamento geral"))
        .expect("linha do plano");
    assert!(
        linha.ends_with("fresa de 6 mm, espaço de 6,5 mm entre peças"),
        "{linha}"
    );
    assert!(!resumo.contains("serra"), "{resumo}");
    // Sem nesting, o resumo segue dizendo a serra, como hoje.
    let mut serra = perfis_de_fabrica().remove(2);
    serra.plano.nesting = None;
    let x = exportar_com_ciencia(&serra);
    let resumo = String::from_utf8(x.arquivos["resumo.txt"].clone()).expect("texto");
    assert!(
        resumo
            .lines()
            .any(|l| l.starts_with("- aproveitamento geral") && l.ends_with("serra de 4 mm")),
        "{resumo}"
    );
}

#[test]
fn rasgo_de_serra_com_chapas_e_recusado_na_validacao() {
    // Perfil de chapas com `usinagem.rasgo = serra`: recusado na validação, no campo do rasgo.
    let mut p = perfil_de_chapas();
    p.usinagem.rasgo = fabricacao::perfil::FerramentaRasgo::Serra;
    let e = comum::exemplo();
    let erros = p.validar();
    assert_eq!(
        erros.iter().map(|x| x.campo.as_str()).collect::<Vec<_>>(),
        ["usinagem.rasgo"]
    );
    assert!(exportar(&e.projeto, &p, DATA, &BTreeSet::new()).is_err());
}

#[test]
fn chapa_sai_sozinha_sem_o_dxf_por_peca() {
    let mut p = perfil_de_chapas();
    p.identificacao.saidas.dxf = false;
    let x = exportar_com_ciencia(&p);
    assert!(x.arquivos.keys().all(|k| !k.starts_with("dxf/")));
    assert!(x.arquivos.keys().any(|k| k.starts_with("chapas/")));
    assert!(x.geradas.chapas);
    assert!(x.erro_chapas.is_none());
}

#[test]
fn chapas_sem_nesting_nao_passam_na_validacao() {
    let mut p = perfil_de_chapas();
    p.plano.nesting = None;
    let e = comum::exemplo();
    assert!(exportar(&e.projeto, &p, DATA, &BTreeSet::new()).is_err());
}

#[test]
fn resumo_lista_cada_chapa_com_arquivo_material_e_pecas() {
    let p = perfil_de_chapas();
    let x = exportar_com_ciencia(&p);
    let resumo = String::from_utf8(x.arquivos["resumo.txt"].clone()).expect("texto");
    assert!(resumo.contains("arquivo(s) em chapas/"), "{resumo}");
    assert!(
        resumo.contains("- chapas/chapa-01.dxf: material "),
        "{resumo}"
    );
    assert!(x.arquivos.contains_key("plano.pdf"));
}
