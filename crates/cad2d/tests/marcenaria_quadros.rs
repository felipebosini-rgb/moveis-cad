//! Quadros da marcenaria (D8, M4a): o quadro de peças e o de ferragens saem com o texto de cada célula
//! conferido à mão, em páginas de 28 linhas, com "A DEFINIR" onde falta dado, e as ferragens do móvel
//! somadas por item e comprimento.

mod comum_vistas;

use std::collections::BTreeMap;

use cad2d::cotas::largura_do_texto;
use cad2d::vistas::{
    CodigoDeAviso, LINHAS_POR_PAGINA_DO_QUADRO, ParametrosVista, Vista, camadas,
    gerar_detalhe_de_marcenaria, paginas_do_quadro_de_ferragens, paginas_do_quadro_de_pecas,
};
use comum_vistas::*;
use modelo::{
    Ambiente, Chapa, ConteudoDaMarcenaria, Entidade2D, FerragemAplicada, Forma2D, Id, ItemFerragem,
    Material, Medida, Movel, Origem, Papel, Projeto, RegraFuracao, Texto, TipoMaterial,
    Transformacao,
};

/// Escala padrão das vistas (1:50): as medidas do quadro saem em mm de papel vezes ela.
const ESCALA: f64 = 50.0;

/// Um ambiente com código 1 (letra A) e um móvel "Armário" de número 3, com as cinco chapas que
/// `movel()` põe (Base, Tampo, laterais e Porta), numeradas de 1 a 5 nessa ordem.
fn movel_a03() -> (Projeto, Id<Movel>) {
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "Cozinha", None);
    p.transacao("código do ambiente", |tx| {
        tx.alterar(amb, |a: &mut Ambiente| a.codigo = 1)
    })
    .expect("código do ambiente");
    let m = movel(
        &mut p,
        amb,
        "Armário",
        Transformacao::translacao(0.0, 0.0, 0.0),
        (900.0, 600.0, 800.0),
    );
    // O número do móvel vem do contador do projeto (que só cresce): o 3 é o terceiro da fila.
    p.transacao("número do móvel", |tx| {
        tx.alterar_meta(|meta| meta.proximo_numero_movel = 4);
        tx.alterar(m, |mv: &mut Movel| mv.numero = 3)
    })
    .expect("número do móvel");
    numerar_pelo_papel(&mut p, m);
    (p, m)
}

/// Numera as chapas do móvel de 1 em diante, na ordem dos papéis de `movel()`.
fn numerar_pelo_papel(p: &mut Projeto, m: Id<Movel>) {
    let ordem = [
        Papel::Base,
        Papel::Tampo,
        Papel::LateralEsquerda,
        Papel::LateralDireita,
        Papel::Porta,
    ];
    let ids: Vec<(Id<Chapa>, Papel)> = p
        .chapas_do_movel(m)
        .map(|(id, ch)| (id, ch.papel.clone()))
        .collect();
    p.transacao("numerar chapas", |tx| {
        for (id, papel) in ids {
            let n = ordem.iter().position(|o| *o == papel).map_or(0, |i| i + 1);
            tx.alterar(id, |ch: &mut Chapa| {
                ch.numero = u32::try_from(n).unwrap_or(0)
            })?;
        }
        Ok(())
    })
    .expect("numerar chapas");
}

/// Acrescenta divisórias numeradas de `de` até `ate` (inclusive) ao móvel, com nome próprio.
fn acrescentar_chapas(p: &mut Projeto, m: Id<Movel>, de: u32, ate: u32) {
    let mat = material(p);
    for n in de..=ate {
        let mut c = chapa(
            m,
            mat,
            Papel::Divisoria,
            300.0,
            500.0,
            Transformacao::translacao(0.0, 0.0, 0.0),
        );
        c.numero = n;
        c.nome = Some(format!("Peça {n}"));
        inserir(p, c);
    }
}

/// Um móvel com `total` chapas numeradas de 1 a `total` (as cinco de `movel()` e as divisórias).
fn movel_com_chapas(total: u32) -> (Projeto, Id<Movel>) {
    let (mut p, m) = movel_a03();
    acrescentar_chapas(&mut p, m, 6, total);
    (p, m)
}

fn quadro_de_pecas(p: &Projeto, m: Id<Movel>, pagina: u16) -> Vista {
    gerar_detalhe_de_marcenaria(
        p,
        m,
        ConteudoDaMarcenaria::QuadroDePecas { pagina },
        &ParametrosVista::default(),
    )
}

fn quadro_de_ferragens(p: &Projeto, m: Id<Movel>, pagina: u16) -> Vista {
    gerar_detalhe_de_marcenaria(
        p,
        m,
        ConteudoDaMarcenaria::QuadroDeFerragens { pagina },
        &ParametrosVista::default(),
    )
}

/// Os textos da `AX-QUADRO`, em linhas (de cima para baixo) e, dentro de cada linha, da esquerda para a
/// direita. A linha 0 é o título, a 1 o cabeçalho, as seguintes são os dados. Uma linha é a faixa entre
/// duas linhas horizontais da grade; uma célula de duas linhas de texto (a fita, D8 decisão 27) sai
/// como um texto só, com as duas linhas juntas por espaço.
fn linhas(v: &Vista) -> Vec<Vec<String>> {
    let mut grade: Vec<f64> = v
        .documento
        .modelo
        .iter()
        .filter(|e| e.comuns.camada == camadas::QUADRO)
        .filter_map(|e| match &e.forma {
            Forma2D::Linha(l) if (l.inicio.y - l.fim.y).abs() < 1e-9 => Some(l.inicio.y),
            _ => None,
        })
        .collect();
    grade.sort_by(|a, b| b.total_cmp(a));
    grade.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    // A faixa do texto: quantas linhas da grade ficam acima dele.
    let faixa = |y: f64| grade.iter().filter(|g| **g > y).count();
    let mut textos: Vec<(usize, f64, f64, String)> = v
        .documento
        .modelo
        .iter()
        .filter(|e| e.comuns.camada == camadas::QUADRO)
        .filter_map(|e| match &e.forma {
            Forma2D::Texto(t) => Some((
                faixa(t.posicao.y),
                t.posicao.x,
                t.posicao.y,
                t.valor.clone(),
            )),
            _ => None,
        })
        .collect();
    textos.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then(a.1.total_cmp(&b.1))
            .then(b.2.total_cmp(&a.2))
    });
    // Células: um texto por faixa e x; o segundo texto da mesma célula junta-se ao primeiro.
    let mut celulas: Vec<(usize, f64, String)> = Vec::new();
    for (faixa, x, _, valor) in textos {
        match celulas.last_mut() {
            Some((f, cx, texto)) if *f == faixa && (*cx - x).abs() < 1e-9 => {
                texto.push(' ');
                texto.push_str(&valor);
            }
            _ => celulas.push((faixa, x, valor)),
        }
    }
    let mut saida: Vec<(usize, Vec<String>)> = Vec::new();
    for (f, _, texto) in celulas {
        match saida.last_mut() {
            Some((lf, linha)) if *lf == f => linha.push(texto),
            _ => saida.push((f, vec![texto])),
        }
    }
    saida.into_iter().map(|(_, linha)| linha).collect()
}

fn titulo_e_cabecalho(v: &Vista) -> (String, Vec<String>) {
    let l = linhas(v);
    (l[0][0].clone(), l[1].clone())
}

/// Os dados (sem título e cabeçalho), linha a linha.
fn dados(v: &Vista) -> Vec<Vec<String>> {
    linhas(v).into_iter().skip(2).collect()
}

fn avisos_de(v: &Vista, codigo: CodigoDeAviso) -> Vec<String> {
    v.avisos
        .iter()
        .filter(|a| a.codigo == codigo)
        .map(|a| a.mensagem.clone())
        .collect()
}

fn texto(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| (*s).to_owned()).collect()
}

#[test]
fn quadro_de_pecas_de_movel_pequeno_tem_as_celulas_conferidas_a_mao() {
    let (p, m) = movel_a03();
    let v = quadro_de_pecas(&p, m, 0);
    assert!(v.avisos.is_empty(), "{:?}", v.avisos);
    let (titulo, cabecalho) = titulo_e_cabecalho(&v);
    assert_eq!(titulo, "PEÇAS DO MÓVEL A-03 Armário (medida final, em mm)");
    assert_eq!(
        cabecalho,
        texto(&[
            "Nº",
            "Peça",
            "Comprimento",
            "Largura",
            "Espessura",
            "Material",
            "Fita",
            "Veio"
        ])
    );
    // Base 900 x 600, Tampo 900 x 600, laterais 800 x 600, Porta 900 x 800; 18 mm, sem fita, veio
    // indiferente (`movel()` põe o material "MDF 18" e veio indiferente).
    assert_eq!(
        dados(&v),
        vec![
            texto(&[
                "A-03-01",
                "Base",
                "900",
                "600",
                "18",
                "MDF 18",
                "sem fita",
                "indiferente"
            ]),
            texto(&[
                "A-03-02",
                "Tampo",
                "900",
                "600",
                "18",
                "MDF 18",
                "sem fita",
                "indiferente"
            ]),
            texto(&[
                "A-03-03",
                "Lateral esquerda",
                "800",
                "600",
                "18",
                "MDF 18",
                "sem fita",
                "indiferente"
            ]),
            texto(&[
                "A-03-04",
                "Lateral direita",
                "800",
                "600",
                "18",
                "MDF 18",
                "sem fita",
                "indiferente"
            ]),
            texto(&[
                "A-03-05",
                "Porta",
                "900",
                "800",
                "18",
                "MDF 18",
                "sem fita",
                "indiferente"
            ]),
        ]
    );
}

#[test]
fn paginas_de_28_29_e_57_pecas_sao_1_2_e_3() {
    assert_eq!(LINHAS_POR_PAGINA_DO_QUADRO, 28);
    for (total, paginas, linhas_na_ultima) in [(28u32, 1u16, 28usize), (29, 2, 1), (57, 3, 1)] {
        let (p, m) = movel_com_chapas(total);
        assert_eq!(paginas_do_quadro_de_pecas(&p, m), paginas, "{total} peças");
        let ultima = quadro_de_pecas(&p, m, paginas - 1);
        assert!(ultima.avisos.is_empty(), "{total}: {:?}", ultima.avisos);
        assert_eq!(dados(&ultima).len(), linhas_na_ultima, "{total} peças");
        let todas: usize = (0..paginas)
            .map(|pg| dados(&quadro_de_pecas(&p, m, pg)).len())
            .sum();
        assert_eq!(todas, total as usize, "cada peça sai em uma página");
    }
}

#[test]
fn titulo_diz_a_folha_so_quando_ha_mais_de_uma() {
    let (p, m) = movel_com_chapas(29);
    let (t1, _) = titulo_e_cabecalho(&quadro_de_pecas(&p, m, 0));
    let (t2, _) = titulo_e_cabecalho(&quadro_de_pecas(&p, m, 1));
    assert_eq!(
        t1,
        "PEÇAS DO MÓVEL A-03 Armário (medida final, em mm), folha 1 de 2"
    );
    assert_eq!(
        t2,
        "PEÇAS DO MÓVEL A-03 Armário (medida final, em mm), folha 2 de 2"
    );
    let (p28, m28) = movel_com_chapas(28);
    let (t, _) = titulo_e_cabecalho(&quadro_de_pecas(&p28, m28, 0));
    assert_eq!(t, "PEÇAS DO MÓVEL A-03 Armário (medida final, em mm)");
}

#[test]
fn pagina_alem_da_ultima_sai_vazia_com_aviso() {
    let (p, m) = movel_com_chapas(29);
    let v = quadro_de_pecas(&p, m, 2);
    assert!(v.documento.modelo.is_empty());
    assert_eq!(v.avisos.len(), 1, "{:?}", v.avisos);
    assert_eq!(v.avisos[0].codigo, CodigoDeAviso::VistaInvalida);
    assert_eq!(v.avisos[0].mensagem, "O quadro tem 2 folha(s).");
    let vf = quadro_de_ferragens(&p, m, paginas_do_quadro_de_ferragens(&p, m));
    assert_eq!(vf.avisos[0].codigo, CodigoDeAviso::VistaInvalida);
}

/// O projeto como um arquivo antigo o guardou: a chapa de `papel` sem número (`0`). A transação dá
/// número a toda chapa que muda, então só um arquivo antigo traz a chapa assim.
fn com_chapa_sem_numero(p: &Projeto, papel: &str) -> Projeto {
    let mut json = serde_json::to_value(p).expect("serializa");
    assert!(
        zerar_numero_da_chapa(&mut json, papel),
        "a chapa não está no JSON"
    );
    serde_json::from_value(json).expect("o arquivo antigo abre")
}

fn zerar_numero_da_chapa(v: &mut serde_json::Value, papel: &str) -> bool {
    match v {
        serde_json::Value::Object(m) => {
            // `Papel` tem variante com dados, então vai como objeto com a etiqueta `tipo`.
            let do_papel = m
                .get("papel")
                .and_then(|x| x.get("tipo"))
                .and_then(|t| t.as_str())
                == Some(papel);
            if do_papel && m.contains_key("comprimento") {
                m.insert("numero".into(), serde_json::json!(0));
                return true;
            }
            m.values_mut().any(|x| zerar_numero_da_chapa(x, papel))
        }
        serde_json::Value::Array(a) => a.iter_mut().any(|x| zerar_numero_da_chapa(x, papel)),
        _ => false,
    }
}

#[test]
fn peca_sem_numero_vai_por_ultimo_com_a_definir_e_aviso() {
    let (p, m) = movel_a03();
    // A Porta (número 5) vem de um arquivo antigo sem número: sai por último, com "A DEFINIR" no Nº.
    let p = com_chapa_sem_numero(&p, "porta");
    let v = quadro_de_pecas(&p, m, 0);
    let d = dados(&v);
    assert_eq!(d.len(), 5);
    assert_eq!(d[4][0], "A DEFINIR", "a peça sem número vai por último");
    assert_eq!(d[4][1], "Porta");
    assert_eq!(d[0][0], "A-03-01");
    let avisos = avisos_de(&v, CodigoDeAviso::DadoADefinir);
    assert_eq!(avisos.len(), 1, "{:?}", v.avisos);
    assert!(avisos[0].contains("1 peça(s)"), "{}", avisos[0]);
}

#[test]
fn movel_sem_numero_mostra_a_definir_no_titulo_e_nas_pecas() {
    let (mut p, m) = movel_a03();
    p.transacao("tirar número do móvel", |tx| {
        tx.alterar(m, |mv: &mut Movel| mv.numero = 0)
    })
    .expect("tirar número");
    let v = quadro_de_pecas(&p, m, 0);
    let (titulo, _) = titulo_e_cabecalho(&v);
    assert_eq!(
        titulo,
        "PEÇAS DO MÓVEL A DEFINIR Armário (medida final, em mm)"
    );
    assert!(dados(&v).iter().all(|l| l[0] == "A DEFINIR"));
    assert_eq!(avisos_de(&v, CodigoDeAviso::DadoADefinir).len(), 1);
}

#[test]
fn nome_comprido_e_cortado_com_reticencias_sem_invadir_a_coluna() {
    let (mut p, m) = movel_a03();
    let longo =
        "Prateleira regulável de uma descrição muito, muito comprida que não cabe na coluna";
    let base = p
        .chapas_do_movel(m)
        .find(|(_, ch)| ch.papel == Papel::Base)
        .map(|(id, _)| id)
        .expect("base");
    p.transacao("nome comprido", |tx| {
        tx.alterar(base, |ch: &mut Chapa| ch.nome = Some(longo.to_owned()))
    })
    .expect("nome");
    let v = quadro_de_pecas(&p, m, 0);
    let celula = dados(&v)[0][1].clone();
    assert!(celula.ends_with('\u{2026}'), "{celula}");
    assert!(longo.starts_with(celula.trim_end_matches('\u{2026}')));
    // A coluna Peça tem 62 mm de papel; o texto medido na altura do quadro cabe nela com a folga.
    let altura = 2.2 * ESCALA;
    let largura = largura_do_texto(&celula, altura);
    assert!(
        largura <= (62.0 - 3.0) * ESCALA,
        "{largura} passa da coluna ({celula})"
    );
    // O número e as medidas da mesma linha não são cortados.
    assert_eq!(dados(&v)[0][0], "A-03-01");
    assert_eq!(dados(&v)[0][2], "900");
}

#[test]
fn fita_por_borda_agrupa_material_e_mostra_as_bordas_em_ordem() {
    let (mut p, m) = movel_a03();
    let branca = fita(&mut p, "Branca");
    let preta = fita(&mut p, "Preta");
    let base = p
        .chapas_do_movel(m)
        .find(|(_, ch)| ch.papel == Papel::Base)
        .map(|(id, _)| id)
        .expect("base");
    p.transacao("fitas da base", |tx| {
        tx.alterar(base, |ch: &mut Chapa| {
            ch.fitas.definir(modelo::Borda::C1, Some(branca));
            ch.fitas.definir(modelo::Borda::L1, Some(branca));
            ch.fitas.definir(modelo::Borda::L2, Some(preta));
        })
    })
    .expect("fitas");
    let v = quadro_de_pecas(&p, m, 0);
    let d = dados(&v);
    assert_eq!(d[0][6], "C1, L1: Branca; L2: Preta");
    assert_eq!(d[1][6], "sem fita", "a Tampo não tem fita");
    assert!(avisos_de(&v, CodigoDeAviso::DadoADefinir).is_empty());
}

fn fita(p: &mut Projeto, nome: &str) -> Id<Material> {
    inserir(
        p,
        Material {
            nome: nome.into(),
            codigo: format!("FITA-{nome}"),
            revisao: 1,
            codigos_externos: Default::default(),
            tipo: TipoMaterial::Fita {
                largura: mm(22.0),
                espessura: mm(0.45),
                combina_com: None,
            },
            cor: None,
            textura: None,
            aparencia: None,
        },
    )
}

#[test]
fn ids_e_saida_sao_iguais_ao_regerar_e_nao_mudam_com_o_movel_movido() {
    let (mut p, m) = movel_com_chapas(29);
    let a = quadro_de_pecas(&p, m, 1);
    let b = quadro_de_pecas(&p, m, 1);
    assert_eq!(a, b, "mesmo projeto, mesma folha, byte a byte");
    let ids =
        |v: &Vista| -> Vec<Id<Entidade2D>> { v.documento.modelo.iter().map(|e| e.id).collect() };
    mover_movel(&mut p, m, 500.0, 250.0);
    let c = quadro_de_pecas(&p, m, 1);
    assert_eq!(ids(&a), ids(&c), "os Id não mudam quando o móvel anda");
    assert_eq!(a.documento, c.documento, "o quadro não depende da posição");
}

#[test]
fn movel_sem_chapa_sai_com_aviso_e_uma_folha() {
    let (mut p, m) = movel_a03();
    let ids: Vec<Id<Chapa>> = p.chapas_do_movel(m).map(|(id, _)| id).collect();
    p.transacao("tirar as chapas", |tx| {
        for id in ids {
            tx.remover(id)?;
        }
        Ok(())
    })
    .expect("tirar chapas");
    assert_eq!(paginas_do_quadro_de_pecas(&p, m), 1);
    let v = quadro_de_pecas(&p, m, 0);
    assert_eq!(
        avisos_de(&v, CodigoDeAviso::MovelSemChapas).len(),
        1,
        "{:?}",
        v.avisos
    );
    assert!(dados(&v).is_empty());
}

#[test]
fn movel_sem_chapas_e_sem_numero_da_dois_avisos_e_a_definir() {
    let (mut p, m) = movel_a03();
    let ids: Vec<Id<Chapa>> = p.chapas_do_movel(m).map(|(id, _)| id).collect();
    p.transacao("tirar as chapas e o número", |tx| {
        for id in ids {
            tx.remover(id)?;
        }
        tx.alterar(m, |mv: &mut Movel| mv.numero = 0)
    })
    .expect("tirar chapas e número");
    assert_eq!(paginas_do_quadro_de_pecas(&p, m), 1);
    let v = quadro_de_pecas(&p, m, 0);
    let (titulo, _) = titulo_e_cabecalho(&v);
    assert_eq!(
        titulo,
        "PEÇAS DO MÓVEL A DEFINIR Armário (medida final, em mm)"
    );
    assert!(dados(&v).is_empty());
    assert_eq!(v.avisos.len(), 2, "{:?}", v.avisos);
    assert_eq!(avisos_de(&v, CodigoDeAviso::MovelSemChapas).len(), 1);
    assert_eq!(avisos_de(&v, CodigoDeAviso::DadoADefinir).len(), 1);
}

#[test]
fn quadro_de_ferragens_de_movel_sem_ferragem_tem_a_linha_de_aviso_e_uma_pagina() {
    let (p, m) = movel_a03();
    assert_eq!(paginas_do_quadro_de_ferragens(&p, m), 1);
    let v = quadro_de_ferragens(&p, m, 0);
    assert!(v.avisos.is_empty(), "{:?}", v.avisos);
    let (titulo, cabecalho) = titulo_e_cabecalho(&v);
    assert_eq!(
        titulo,
        "FERRAGENS DO MÓVEL A-03 Armário (peças aplicadas neste móvel)"
    );
    assert_eq!(
        cabecalho,
        texto(&["Código", "Ferragem", "Tipo", "Quantidade"])
    );
    assert_eq!(dados(&v), vec![texto(&["Sem ferragem aplicada."])]);
}

#[test]
fn corredicas_de_dois_comprimentos_saem_em_linhas_separadas_com_a_quantidade_aplicada() {
    let (mut p, m) = movel_a03();
    let item = inserir(
        &mut p,
        ItemFerragem {
            forma: Default::default(),
            nome: "Corrediça telescópica".into(),
            codigo: "COR-TEL".into(),
            revisao: 1,
            tipo: "corrediça".into(),
            unidade: "un".into(),
            pecas_por_unidade: 2,
            codigos_externos: Default::default(),
            regra: RegraFuracao::corredica_telescopica(),
            conferido_em: None,
        },
    );
    let chapas: Vec<Id<Chapa>> = p.chapas_do_movel(m).map(|(id, _)| id).collect();
    for (comprimento, vezes) in [(350.0, 2), (500.0, 1)] {
        for _ in 0..vezes {
            p.transacao("ferragem", |tx| {
                tx.inserir(FerragemAplicada {
                    movel: m,
                    item,
                    origem: Origem::Manual,
                    chapas: chapas.iter().take(2).copied().collect(),
                    posicao: Medida::ZERO,
                    afastamento: None,
                    comprimento_nominal: Some(mm(comprimento)),
                    etiquetas: Vec::new(),
                });
                Ok(())
            })
            .expect("ferragem");
        }
    }
    let v = quadro_de_ferragens(&p, m, 0);
    assert!(v.avisos.is_empty(), "{:?}", v.avisos);
    assert_eq!(
        dados(&v),
        vec![
            texto(&["COR-TEL", "Corrediça telescópica 350", "corrediça", "2"]),
            texto(&["COR-TEL", "Corrediça telescópica 500", "corrediça", "1"]),
        ]
    );
}

#[test]
fn ferragem_quadro_tem_nome_e_quantidade_iguais_as_aplicadas_no_projeto() {
    // O total de peças aplicadas no quadro bate com as ferragens do móvel no modelo.
    let (mut p, m) = movel_a03();
    let item = inserir(
        &mut p,
        ItemFerragem {
            forma: Default::default(),
            nome: "Puxador".into(),
            codigo: "PUX".into(),
            revisao: 1,
            tipo: "puxador".into(),
            unidade: "un".into(),
            pecas_por_unidade: 1,
            codigos_externos: Default::default(),
            regra: RegraFuracao::minifix(),
            conferido_em: None,
        },
    );
    for _ in 0..3 {
        p.transacao("puxador", |tx| {
            tx.inserir(FerragemAplicada {
                movel: m,
                item,
                origem: Origem::Manual,
                chapas: Vec::new(),
                posicao: Medida::ZERO,
                afastamento: None,
                comprimento_nominal: None,
                etiquetas: Vec::new(),
            });
            Ok(())
        })
        .expect("puxador");
    }
    let v = quadro_de_ferragens(&p, m, 0);
    let total: u32 = dados(&v)
        .iter()
        .map(|l| l[3].parse::<u32>().unwrap_or(0))
        .sum();
    assert_eq!(total, p.ferragens_do_movel(m).count() as u32);
    assert_eq!(dados(&v), vec![texto(&["PUX", "Puxador", "puxador", "3"])]);
}

/// Escalas dos quadros nos testes: a de papel (1) e a padrão (1:50), que pede as medidas em mm vezes ela.
const ESCALAS: [f64; 2] = [1.0, ESCALA];
/// As larguras das colunas de cada quadro, em mm de papel (as de `quadro_de_pecas.rs` e de
/// `quadro_de_ferragens.rs`).
const LARGURAS_PECAS: [f64; 8] = [24.0, 62.0, 26.0, 24.0, 22.0, 74.0, 60.0, 28.0];
const LARGURAS_FERRAGENS: [f64; 4] = [60.0, 160.0, 60.0, 40.0];
const RETICENCIAS: &str = "\u{2026}";

fn pecas_em(p: &Projeto, m: Id<Movel>, pagina: u16, escala: f64) -> Vista {
    gerar_detalhe_de_marcenaria(
        p,
        m,
        ConteudoDaMarcenaria::QuadroDePecas { pagina },
        &ParametrosVista {
            escala,
            ..Default::default()
        },
    )
}

fn ferragens_em(p: &Projeto, m: Id<Movel>, pagina: u16, escala: f64) -> Vista {
    gerar_detalhe_de_marcenaria(
        p,
        m,
        ConteudoDaMarcenaria::QuadroDeFerragens { pagina },
        &ParametrosVista {
            escala,
            ..Default::default()
        },
    )
}

/// A largura de um texto simples como o visor a desenha (`\` e `{}` contam), em mm de papel.
fn largura_visor(texto: &str, altura: f64) -> f64 {
    let t = Texto {
        altura,
        valor: texto.to_owned(),
        ..Texto::default()
    };
    cad2d::exibicao::mtexto::trecho_do_texto_simples(&t).largura
}

fn renomear_movel(p: &mut Projeto, m: Id<Movel>, nome: &str) {
    p.transacao("nome do móvel", |tx| {
        tx.alterar(m, |mv: &mut Movel| mv.nome = nome.to_owned())
    })
    .expect("nome do móvel");
}

fn renomear_chapa(p: &mut Projeto, id: Id<Chapa>, nome: &str) {
    p.transacao("nome da peça", |tx| {
        tx.alterar(id, |ch: &mut Chapa| ch.nome = Some(nome.to_owned()))
    })
    .expect("nome da peça");
}

fn renomear_material(p: &mut Projeto, id: Id<Material>, nome: &str) {
    p.transacao("nome do material", |tx| {
        tx.alterar(id, |mt: &mut Material| mt.nome = nome.to_owned())
    })
    .expect("nome do material");
}

fn chapa_do_papel(p: &Projeto, m: Id<Movel>, papel: Papel) -> Id<Chapa> {
    p.chapas_do_movel(m)
        .find(|(_, ch)| ch.papel == papel)
        .map(|(id, _)| id)
        .expect("chapa do papel")
}

/// O projeto com o ambiente de código 0, como um arquivo antigo o guardou (a transação não deixa).
fn com_codigo_do_ambiente_zero(p: &Projeto) -> Projeto {
    let mut json = serde_json::to_value(p).expect("serializa");
    let ambientes = json["ambientes"]
        .as_object_mut()
        .expect("ambientes é um objeto");
    for ambiente in ambientes.values_mut() {
        ambiente["codigo"] = serde_json::json!(0);
    }
    serde_json::from_value(json).expect("o arquivo antigo abre")
}

/// Um puxador do catálogo (sem comprimento) aplicado no móvel.
fn item_ferragem(
    p: &mut Projeto,
    nome: &str,
    codigo: &str,
    tipo: &str,
    regra: RegraFuracao,
) -> Id<ItemFerragem> {
    inserir(
        p,
        ItemFerragem {
            forma: Default::default(),
            nome: nome.into(),
            codigo: codigo.into(),
            revisao: 1,
            tipo: tipo.into(),
            unidade: "un".into(),
            pecas_por_unidade: 1,
            codigos_externos: Default::default(),
            regra,
            conferido_em: None,
        },
    )
}

fn aplicar(p: &mut Projeto, m: Id<Movel>, item: Id<ItemFerragem>, comprimento: Option<f64>) {
    p.transacao("ferragem", |tx| {
        tx.inserir(FerragemAplicada {
            movel: m,
            item,
            origem: Origem::Manual,
            chapas: Vec::new(),
            posicao: Medida::ZERO,
            afastamento: None,
            comprimento_nominal: comprimento.map(mm),
            etiquetas: Vec::new(),
        });
        Ok(())
    })
    .expect("ferragem");
}

/// O que os dois quadros mostram de um móvel sem número: o título com "A DEFINIR" (sem "A-00" nem "?"),
/// as peças com "A DEFINIR" e um aviso com a mensagem exata, e as ferragens com um aviso só.
fn conferir_sem_numero(p: &Projeto, m: Id<Movel>) {
    let pecas = pecas_em(p, m, 0, ESCALA);
    let (titulo, _) = titulo_e_cabecalho(&pecas);
    assert_eq!(
        titulo,
        "PEÇAS DO MÓVEL A DEFINIR Armário (medida final, em mm)"
    );
    assert!(
        !titulo.contains("A-00") && !titulo.contains('?'),
        "{titulo}"
    );
    assert!(dados(&pecas).iter().all(|l| l[0] == "A DEFINIR"));
    assert_eq!(
        avisos_de(&pecas, CodigoDeAviso::DadoADefinir),
        texto(&[
            "O móvel está sem número (falta o código do ambiente ou o número do móvel): o quadro de peças sai com A DEFINIR. Nesta folha, 5 peça(s) com A DEFINIR."
        ]),
        "{:?}",
        pecas.avisos
    );
    let ferragens = ferragens_em(p, m, 0, ESCALA);
    let (titulo, _) = titulo_e_cabecalho(&ferragens);
    assert_eq!(
        titulo,
        "FERRAGENS DO MÓVEL A DEFINIR Armário (peças aplicadas neste móvel)"
    );
    assert_eq!(
        avisos_de(&ferragens, CodigoDeAviso::DadoADefinir),
        texto(&[
            "O móvel está sem número (falta o código do ambiente ou o número do móvel): o quadro de ferragens sai com A DEFINIR."
        ]),
        "{:?}",
        ferragens.avisos
    );
}

#[test]
fn movel_sem_numero_ou_ambiente_sem_codigo_sai_a_definir_nos_dois_quadros() {
    let (mut sem_numero, m) = movel_a03();
    sem_numero
        .transacao("tirar número do móvel", |tx| {
            tx.alterar(m, |mv: &mut Movel| mv.numero = 0)
        })
        .expect("tirar número");
    let (sem_codigo, m2) = movel_a03();
    let sem_codigo = com_codigo_do_ambiente_zero(&sem_codigo);
    for (mut p, m) in [(sem_numero, m), (sem_codigo, m2)] {
        conferir_sem_numero(&p, m);
        // Com um puxador aplicado: a linha sai, e o aviso continua um só, sem linha pendente.
        let puxador = item_ferragem(&mut p, "Puxador", "PUX", "puxador", RegraFuracao::minifix());
        aplicar(&mut p, m, puxador, None);
        conferir_sem_numero(&p, m);
        let ferragens = ferragens_em(&p, m, 0, ESCALA);
        assert_eq!(
            dados(&ferragens),
            vec![texto(&["PUX", "Puxador", "puxador", "1"])]
        );
    }
}

#[test]
fn nenhum_texto_invade_a_coluna_vizinha_com_nome_comprido() {
    let (mut p, m) = movel_a03();
    let comprido = "Móvel {ripado} \\D comprido ".repeat(7);
    let comprido = comprido.trim_end().to_owned();
    renomear_movel(&mut p, m, &comprido);
    let base = chapa_do_papel(&p, m, Papel::Base);
    renomear_chapa(&mut p, base, &comprido);
    let mat = p.chapas_do_movel(m).next().map(|(_, ch)| ch.material);
    renomear_material(&mut p, mat.expect("material"), &comprido);
    let fita_id = fita(&mut p, "Fita");
    renomear_material(&mut p, fita_id, &comprido);
    p.transacao("fita da base", |tx| {
        tx.alterar(base, |ch: &mut Chapa| {
            ch.fitas.definir(modelo::Borda::C1, Some(fita_id));
            ch.fitas.definir(modelo::Borda::C2, Some(fita_id));
            ch.fitas.definir(modelo::Borda::L1, Some(fita_id));
            ch.fitas.definir(modelo::Borda::L2, Some(fita_id));
        })
    })
    .expect("fita");
    let item = item_ferragem(
        &mut p,
        &comprido,
        &comprido,
        &comprido,
        RegraFuracao::minifix(),
    );
    aplicar(&mut p, m, item, None);

    for e in ESCALAS {
        let pecas = pecas_em(&p, m, 0, e);
        conferir_colunas(&pecas, &LARGURAS_PECAS, e);
        assert!(titulo_e_cabecalho(&pecas).0.contains(RETICENCIAS));
        let d = dados(&pecas);
        for coluna in [1usize, 5, 6] {
            assert!(d[0][coluna].ends_with(RETICENCIAS), "{}", d[0][coluna]);
        }
        let ferragens = ferragens_em(&p, m, 0, e);
        conferir_colunas(&ferragens, &LARGURAS_FERRAGENS, e);
        let df = dados(&ferragens);
        for celula in df[0].iter().take(3) {
            assert!(celula.ends_with(RETICENCIAS), "{celula}");
        }
    }
}

/// Confere que nenhum texto da `AX-QUADRO` passa da coluna dele: o título fica na largura do quadro, e o
/// cabeçalho e cada célula ficam dentro da coluna que contém o seu ponto de partida, borda direita
/// incluída (tolerância de 1e-6). O texto é medido como o visor o desenha.
fn conferir_colunas(v: &Vista, larguras: &[f64], escala: f64) {
    const TOL: f64 = 1e-6;
    let mut limites = vec![0.0];
    for l in larguras {
        let ultimo = limites.last().copied().unwrap_or(0.0);
        limites.push(ultimo + l * escala);
    }
    let total = limites.last().copied().unwrap_or(0.0);
    let meia_linha = 6.0 * escala * 0.5;
    let mut conferidos = 0;
    for e in v
        .documento
        .modelo
        .iter()
        .filter(|e| e.comuns.camada == camadas::QUADRO)
    {
        let Forma2D::Texto(texto) = &e.forma else {
            continue;
        };
        let trecho = cad2d::exibicao::mtexto::trecho_do_texto_simples(texto);
        let inicio = trecho.base.x;
        let fim = inicio + trecho.largura;
        conferidos += 1;
        if (texto.posicao.y + meia_linha).abs() < TOL {
            assert!(
                inicio >= -TOL && fim <= total + TOL,
                "título {:?} de {inicio} a {fim}, quadro de {total}",
                texto.valor
            );
            continue;
        }
        let x = texto.posicao.x;
        let coluna = limites
            .windows(2)
            .position(|w| x + TOL >= w[0] && x < w[1])
            .expect("o texto cai numa coluna");
        assert!(
            inicio >= limites[coluna] - TOL && fim <= limites[coluna + 1] + TOL,
            "{:?} de {inicio} a {fim} passa da coluna {coluna} ({} a {})",
            texto.valor,
            limites[coluna],
            limites[coluna + 1]
        );
    }
    assert!(conferidos > 0, "nenhum texto no quadro");
}

#[test]
fn corte_mede_o_texto_como_o_visor_desenha_com_barra_e_chaves() {
    let (mut p, m) = movel_a03();
    let base = chapa_do_papel(&p, m, Papel::Base);
    renomear_chapa(
        &mut p,
        base,
        "Porta {ripada} \\Dupla {com friso} \\Direita e puxador embutido no topo",
    );
    let v = pecas_em(&p, m, 0, 1.0);
    let celula = dados(&v)[0][1].clone();
    assert_eq!(celula, "Porta {ripada} \\Dupla {com friso} \\Direita…");
    assert!(
        (largura_visor("Porta {ripada} \\Dupla", 2.2) - 28.28).abs() < 0.01,
        "a medida do visor"
    );
    // A coluna Peça tem 62 mm, e 3 mm de folga: o texto cortado cabe em 59; com mais uma palavra, não.
    assert!(largura_visor(&celula, 2.2) <= 59.0);
    assert!(largura_visor("Porta {ripada} \\Dupla {com friso} \\Direita e…", 2.2) > 59.0);
}

#[test]
fn titulo_longo_corta_so_o_nome_do_movel_e_mantem_a_folha() {
    let (mut p, m) = movel_com_chapas(57);
    let nome = "Armário de cozinha ".repeat(10);
    renomear_movel(&mut p, m, nome.trim_end());
    let v = pecas_em(&p, m, 1, ESCALA);
    let (titulo, _) = titulo_e_cabecalho(&v);
    assert_eq!(
        titulo,
        format!(
            "PEÇAS DO MÓVEL A-03 {}Armário de cozin… (medida final, em mm), folha 2 de 3",
            "Armário de cozinha ".repeat(6)
        )
    );
}

#[test]
fn material_ou_fita_cortado_avisa_uma_vez_por_folha_com_a_peca() {
    let comprido_material =
        "Material de chapa muito, muito comprido que não cabe na coluna do quadro";
    // Mais comprida que duas linhas da coluna (decisão 27): só assim a fita sai cortada.
    let comprida_fita = "Fita de borda muito, muito comprida que não cabe na coluna nem em duas linhas, porque o nome dela continua e continua até o fim";
    let (mut p, m) = movel_a03();
    let base = chapa_do_papel(&p, m, Papel::Base);
    let direita = chapa_do_papel(&p, m, Papel::LateralDireita);
    let mat_propria = material(&mut p);
    renomear_material(&mut p, mat_propria, comprido_material);
    let fita_id = fita(&mut p, "Fita");
    renomear_material(&mut p, fita_id, comprida_fita);
    p.transacao("material e fitas", |tx| {
        tx.alterar(base, |ch: &mut Chapa| {
            ch.material = mat_propria;
            ch.fitas.definir(modelo::Borda::C1, Some(fita_id));
        })?;
        tx.alterar(direita, |ch: &mut Chapa| {
            ch.fitas.definir(modelo::Borda::L1, Some(fita_id));
        })?;
        Ok(())
    })
    .expect("material e fitas");
    let v = pecas_em(&p, m, 0, ESCALA);
    // A Base (peça 1) sai cortada nas duas colunas e aparece uma vez; a lateral direita (peça 4), só na fita.
    assert_eq!(
        avisos_de(&v, CodigoDeAviso::TextoCortado),
        texto(&[
            "Material ou fita não coube na coluna e saiu cortado nesta folha: A-03-01, A-03-04."
        ]),
        "{:?}",
        v.avisos
    );

    // Peça sem número: a lista usa "A DEFINIR (Porta)", com o nome dela.
    let (mut sem_numero, m2) = movel_a03();
    let porta = chapa_do_papel(&sem_numero, m2, Papel::Porta);
    let fita_da_porta = fita(&mut sem_numero, "Fita");
    renomear_material(&mut sem_numero, fita_da_porta, comprida_fita);
    sem_numero
        .transacao("fita da porta", |tx| {
            tx.alterar(porta, |ch: &mut Chapa| {
                ch.fitas.definir(modelo::Borda::L1, Some(fita_da_porta));
            })?;
            Ok(())
        })
        .expect("fita da porta");
    let sem_numero = com_chapa_sem_numero(&sem_numero, "porta");
    let v = pecas_em(&sem_numero, m2, 0, ESCALA);
    assert_eq!(
        avisos_de(&v, CodigoDeAviso::TextoCortado),
        texto(&[
            "Material ou fita não coube na coluna e saiu cortado nesta folha: A DEFINIR (Porta)."
        ]),
        "{:?}",
        v.avisos
    );
}

#[test]
fn nome_comprido_da_peca_nao_avisa_corte() {
    let (mut p, m) = movel_a03();
    let base = chapa_do_papel(&p, m, Papel::Base);
    renomear_chapa(
        &mut p,
        base,
        "Prateleira regulável de uma descrição muito, muito comprida que não cabe na coluna",
    );
    let v = pecas_em(&p, m, 0, ESCALA);
    assert!(dados(&v)[0][1].ends_with(RETICENCIAS));
    assert!(
        avisos_de(&v, CodigoDeAviso::TextoCortado).is_empty(),
        "{:?}",
        v.avisos
    );
}

#[test]
fn numeros_das_pecas_saem_em_ordem_nas_tres_folhas_sem_pular_nem_repetir() {
    let (p, m) = movel_com_chapas(57);
    let numeros: Vec<String> = (0..3)
        .flat_map(|pagina| dados(&pecas_em(&p, m, pagina, ESCALA)))
        .map(|l| l[0].clone())
        .collect();
    let esperado: Vec<String> = (1..=57).map(|n| format!("A-03-{n:02}")).collect();
    assert_eq!(numeros, esperado);
}

#[test]
fn vinte_e_nove_ferragens_saem_em_duas_folhas_na_ordem_dos_nomes() {
    let (mut p, m) = movel_a03();
    for n in 1..=29 {
        let item = item_ferragem(
            &mut p,
            &format!("Item {n:02}"),
            &format!("COD-{n:02}"),
            "puxador",
            RegraFuracao::minifix(),
        );
        aplicar(&mut p, m, item, None);
    }
    assert_eq!(paginas_do_quadro_de_ferragens(&p, m), 2);
    let folha1 = ferragens_em(&p, m, 0, ESCALA);
    let folha2 = ferragens_em(&p, m, 1, ESCALA);
    assert!(folha1.avisos.is_empty() && folha2.avisos.is_empty());
    assert_eq!(dados(&folha1).len(), 28);
    assert_eq!(dados(&folha2).len(), 1);
    let nomes: Vec<String> = dados(&folha1)
        .into_iter()
        .chain(dados(&folha2))
        .map(|l| l[1].clone())
        .collect();
    let esperado: Vec<String> = (1..=29).map(|n| format!("Item {n:02}")).collect();
    assert_eq!(nomes, esperado);
    assert_eq!(
        titulo_e_cabecalho(&folha1).0,
        "FERRAGENS DO MÓVEL A-03 Armário (peças aplicadas neste móvel), folha 1 de 2"
    );
    assert_eq!(
        titulo_e_cabecalho(&folha2).0,
        "FERRAGENS DO MÓVEL A-03 Armário (peças aplicadas neste móvel), folha 2 de 2"
    );
    let fora = ferragens_em(&p, m, 2, ESCALA);
    assert_eq!(fora.avisos.len(), 1, "{:?}", fora.avisos);
    assert_eq!(fora.avisos[0].codigo, CodigoDeAviso::VistaInvalida);
    assert_eq!(fora.avisos[0].mensagem, "O quadro tem 2 folha(s).");
}

#[test]
fn geometria_do_quadro_de_pecas_bate_com_a_grade_em_escala_1_e_50() {
    let (p, m) = movel_a03();
    for e in ESCALAS {
        let v = pecas_em(&p, m, 0, e);
        assert!(v.avisos.is_empty(), "{:?}", v.avisos);
        assert_eq!(v.documento.modelo.len(), 63, "escala {e}");
        assert!(
            v.documento
                .modelo
                .iter()
                .all(|x| x.comuns.camada == camadas::QUADRO),
            "escala {e}"
        );
        let perto = |a: f64, b: f64| (a - b).abs() < 1e-6;
        let mut contornos: Vec<Vec<(f64, f64)>> = Vec::new();
        let mut horizontais: Vec<(f64, f64, f64)> = Vec::new();
        let mut verticais: Vec<(f64, f64, f64)> = Vec::new();
        for ent in &v.documento.modelo {
            match &ent.forma {
                Forma2D::Polilinha(pl) => {
                    assert!(pl.fechada);
                    contornos.push(pl.vertices.iter().map(|vt| (vt.x, vt.y)).collect());
                }
                Forma2D::Linha(l) if perto(l.inicio.y, l.fim.y) => {
                    horizontais.push((l.inicio.y, l.inicio.x, l.fim.x));
                }
                Forma2D::Linha(l) if perto(l.inicio.x, l.fim.x) => {
                    verticais.push((l.inicio.x, l.inicio.y, l.fim.y));
                }
                _ => {}
            }
        }
        // Contorno: 320 de largura por 42 de altura (7 linhas de 6 mm).
        let esperado = [
            (0.0, 0.0),
            (320.0 * e, 0.0),
            (320.0 * e, -42.0 * e),
            (0.0, -42.0 * e),
        ];
        assert_eq!(contornos.len(), 1, "escala {e}");
        assert_eq!(contornos[0].len(), 4, "escala {e}");
        for (got, want) in contornos[0].iter().zip(esperado) {
            assert!(
                perto(got.0, want.0) && perto(got.1, want.1),
                "escala {e}: {got:?} != {want:?}"
            );
        }
        // Seis horizontais, de 0 a 320, nas linhas de 6 mm abaixo do cabeçalho.
        assert_eq!(horizontais.len(), 6, "escala {e}");
        for r in 1..=6 {
            let y = -6.0 * f64::from(r) * e;
            assert!(
                horizontais
                    .iter()
                    .any(|(hy, x0, x1)| perto(*hy, y) && perto(*x0, 0.0) && perto(*x1, 320.0 * e)),
                "escala {e}: falta a linha em y={y}"
            );
        }
        // Sete verticais, de 6 a 42 de altura, nas divisas das colunas.
        assert_eq!(verticais.len(), 7, "escala {e}");
        for x in [24.0, 86.0, 112.0, 136.0, 158.0, 232.0, 292.0] {
            assert!(
                verticais.iter().any(|(vx, y0, y1)| perto(*vx, x * e)
                    && perto(*y0, -6.0 * e)
                    && perto(*y1, -42.0 * e)),
                "escala {e}: falta a divisa em x={x}"
            );
        }
        // Título centrado em (160, -3).
        let titulos: Vec<f64> = v
            .documento
            .modelo
            .iter()
            .filter_map(|x| match &x.forma {
                Forma2D::Texto(t) if perto(t.posicao.y, -3.0 * e) => Some(t.posicao.x),
                _ => None,
            })
            .collect();
        assert_eq!(titulos.len(), 1, "escala {e}");
        assert!(perto(titulos[0], 160.0 * e), "escala {e}");
    }
}

/// O `Id` de cada texto de dado do quadro, por (texto da coluna `chave` da linha, coluna). Título e
/// cabeçalho ficam de fora.
fn ids_das_celulas(
    v: &Vista,
    chave: usize,
    escala: f64,
) -> BTreeMap<(String, usize), Id<Entidade2D>> {
    let mut textos: Vec<(f64, f64, String, Id<Entidade2D>)> = v
        .documento
        .modelo
        .iter()
        .filter(|e| e.comuns.camada == camadas::QUADRO)
        .filter_map(|e| match &e.forma {
            Forma2D::Texto(t) if t.posicao.y < -10.5 * escala => {
                Some((t.posicao.y, t.posicao.x, t.valor.clone(), e.id))
            }
            _ => None,
        })
        .collect();
    textos.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.total_cmp(&b.1)));
    let mut linhas: Vec<Vec<(String, Id<Entidade2D>)>> = Vec::new();
    let mut ultimo_y: Option<f64> = None;
    for (y, _, valor, id) in textos {
        if ultimo_y == Some(y) {
            if let Some(l) = linhas.last_mut() {
                l.push((valor, id));
            }
        } else {
            linhas.push(vec![(valor, id)]);
            ultimo_y = Some(y);
        }
    }
    let mut mapa = BTreeMap::new();
    for linha in linhas {
        let Some(nome) = linha.get(chave).map(|(v, _)| v.clone()) else {
            continue;
        };
        for (coluna, (_, id)) in linha.into_iter().enumerate() {
            mapa.insert((nome.clone(), coluna), id);
        }
    }
    mapa
}

#[test]
fn ids_das_celulas_ficam_quando_a_linha_vizinha_entra_ou_sai() {
    // Peças: a chapa 6 entra no fim; a Base (peça 1) sai e as de baixo sobem uma linha.
    let (mut p, m) = movel_a03();
    let antes = ids_das_celulas(&pecas_em(&p, m, 0, ESCALA), 0, ESCALA);
    acrescentar_chapas(&mut p, m, 6, 6);
    let depois = ids_das_celulas(&pecas_em(&p, m, 0, ESCALA), 0, ESCALA);
    assert_eq!(depois.len(), antes.len() + 8);
    for (chave, id) in &antes {
        assert_eq!(
            depois.get(chave),
            Some(id),
            "peça {chave:?} com a chapa 6 nova"
        );
    }

    let (mut p, m) = movel_a03();
    let base = chapa_do_papel(&p, m, Papel::Base);
    let antes = ids_das_celulas(&pecas_em(&p, m, 0, ESCALA), 0, ESCALA);
    p.transacao("tirar a base", |tx| {
        tx.remover(base)?;
        Ok(())
    })
    .expect("tirar a base");
    let depois = ids_das_celulas(&pecas_em(&p, m, 0, ESCALA), 0, ESCALA);
    for (chave, id) in antes.iter().filter(|(chave, _)| chave.0 != "A-03-01") {
        assert_eq!(depois.get(chave), Some(id), "peça {chave:?} sem a base");
    }

    // Ferragens: a cavilha entra e vai para a primeira linha; as corrediças mantêm o `Id`.
    let (mut p, m) = movel_a03();
    let corredica = item_ferragem(
        &mut p,
        "Corrediça telescópica",
        "COR-TEL",
        "corrediça",
        RegraFuracao::corredica_telescopica(),
    );
    aplicar(&mut p, m, corredica, Some(350.0));
    aplicar(&mut p, m, corredica, Some(500.0));
    let antes = ids_das_celulas(&ferragens_em(&p, m, 0, ESCALA), 1, ESCALA);
    let cavilha = item_ferragem(
        &mut p,
        "Cavilha",
        "CAV-01",
        "cavilha",
        RegraFuracao::minifix(),
    );
    aplicar(&mut p, m, cavilha, None);
    let depois = ids_das_celulas(&ferragens_em(&p, m, 0, ESCALA), 1, ESCALA);
    assert_eq!(depois.len(), antes.len() + 4);
    for (chave, id) in &antes {
        assert_eq!(
            depois.get(chave),
            Some(id),
            "ferragem {chave:?} com a cavilha nova"
        );
    }
}

// ---- Fita em duas linhas e paginação por unidades (D8, M5b, decisão 27) ----------------------

/// Uma fita que não cabe numa linha da coluna de 57 mm, mas cabe em duas.
const FITA_DE_DUAS: &str = "Fita de borda muito, muito comprida que não cabe na coluna";

/// Põe a fita de duas linhas na borda C1 das chapas cujo número passa em `escolhida`.
fn com_fita_de_duas_linhas(p: &mut Projeto, m: Id<Movel>, escolhida: impl Fn(u32) -> bool) {
    let fita_id = fita(p, FITA_DE_DUAS);
    let ids: Vec<Id<Chapa>> = p
        .chapas_do_movel(m)
        .filter(|(_, ch)| escolhida(ch.numero))
        .map(|(id, _)| id)
        .collect();
    p.transacao("fita de duas linhas", |tx| {
        for id in &ids {
            tx.alterar(*id, |ch: &mut Chapa| {
                ch.fitas.definir(modelo::Borda::C1, Some(fita_id));
            })?;
        }
        Ok(())
    })
    .expect("fita de duas linhas");
}

#[test]
fn fita_de_duas_linhas_conta_duas_unidades_na_pagina() {
    // Vinte e oito de uma linha: uma página.
    let (p, m) = movel_com_chapas(28);
    assert_eq!(paginas_do_quadro_de_pecas(&p, m), 1);

    // A de número 28 com fita de duas linhas: 27 + 2 = 29 unidades, então a 28ª vai para a página 2.
    let (mut p, m) = movel_com_chapas(28);
    com_fita_de_duas_linhas(&mut p, m, |n| n == 28);
    assert_eq!(paginas_do_quadro_de_pecas(&p, m), 2);
    let pagina1 = dados(&quadro_de_pecas(&p, m, 0));
    let pagina2 = dados(&quadro_de_pecas(&p, m, 1));
    assert_eq!(pagina1.len(), 27);
    assert_eq!(pagina1.last().map(|l| l[0].as_str()), Some("A-03-27"));
    assert_eq!(pagina2.len(), 1);
    assert_eq!(pagina2[0][0], "A-03-28");
    assert!(
        avisos_de(&quadro_de_pecas(&p, m, 1), CodigoDeAviso::TextoCortado).is_empty(),
        "a fita cabe em duas linhas: sem corte"
    );
}

#[test]
fn quatorze_de_duas_linhas_cabem_numa_folha_e_quinze_nao() {
    let (mut p, m) = movel_com_chapas(14);
    com_fita_de_duas_linhas(&mut p, m, |_| true);
    assert_eq!(paginas_do_quadro_de_pecas(&p, m), 1);
    assert_eq!(dados(&quadro_de_pecas(&p, m, 0)).len(), 14);

    let (mut p, m) = movel_com_chapas(15);
    com_fita_de_duas_linhas(&mut p, m, |_| true);
    assert_eq!(paginas_do_quadro_de_pecas(&p, m), 2);
    assert_eq!(dados(&quadro_de_pecas(&p, m, 0)).len(), 14);
    assert_eq!(dados(&quadro_de_pecas(&p, m, 1)).len(), 1);
}

#[test]
fn fita_de_duas_linhas_tem_altura_dupla_e_os_textos_a_dois_mm_do_centro() {
    for e in ESCALAS {
        // Seis chapas; a de número 1 (Base) com fita de duas linhas: 2 + (2 + 5) = 9 unidades de 6 mm.
        let (mut p, m) = movel_com_chapas(6);
        com_fita_de_duas_linhas(&mut p, m, |n| n == 1);
        let v = pecas_em(&p, m, 0, e);
        assert!(v.avisos.is_empty(), "escala {e}: {:?}", v.avisos);

        let fundo = v
            .documento
            .modelo
            .iter()
            .filter_map(|x| match &x.forma {
                Forma2D::Polilinha(pl) => pl.vertices.iter().map(|vt| vt.y).reduce(f64::min),
                _ => None,
            })
            .fold(0.0_f64, f64::min);
        assert!((fundo + 54.0 * e).abs() < 1e-6, "escala {e}: fundo {fundo}");

        // Coluna da fita (depois de 232 mm de colunas, mais a margem de 1,5 mm): duas linhas de texto
        // a 2 mm do centro da linha; o Nº da mesma linha fica no centro.
        let x_fita = (232.0 + 1.5) * e;
        let y_fita: Vec<f64> = v
            .documento
            .modelo
            .iter()
            .filter_map(|x| match &x.forma {
                Forma2D::Texto(t) if (t.posicao.x - x_fita).abs() < 1e-6 => Some(t.posicao.y),
                _ => None,
            })
            // A 1ª linha de dados ocupa de -12 a -24 mm (duas unidades): o centro é -18 mm.
            .filter(|y| *y < -12.0 * e && *y > -24.0 * e)
            .collect();
        assert_eq!(y_fita.len(), 2, "escala {e}: {y_fita:?}");
        let (alto, baixo) = (y_fita[0].max(y_fita[1]), y_fita[0].min(y_fita[1]));
        assert!((alto - baixo - 4.0 * e).abs() < 1e-6, "escala {e}");
        let centro = (alto + baixo) / 2.0;
        assert!(
            (centro + 18.0 * e).abs() < 1e-6,
            "escala {e}: centro {centro}"
        );

        // Nenhum `Id` de entidade repetido na folha, com a segunda linha da fita.
        let ids: std::collections::HashSet<_> = v.documento.modelo.iter().map(|x| x.id).collect();
        assert_eq!(ids.len(), v.documento.modelo.len(), "escala {e}");
    }
}

#[test]
fn a_quebra_da_fita_nao_muda_com_a_escala() {
    // A mesma peça a 1:1 e a 1:10: as mesmas páginas, os mesmos textos e os mesmos avisos.
    let (mut p, m) = movel_com_chapas(15);
    com_fita_de_duas_linhas(&mut p, m, |_| true);
    let paginas = paginas_do_quadro_de_pecas(&p, m);
    assert_eq!(paginas, 2);
    // Altura do quadro, em mm de papel: o contorno de baixo, dividido pela escala.
    let altura = |v: &Vista| {
        -v.documento
            .modelo
            .iter()
            .filter_map(|x| match &x.forma {
                Forma2D::Polilinha(pl) => pl.vertices.iter().map(|vt| vt.y).reduce(f64::min),
                _ => None,
            })
            .fold(0.0_f64, f64::min)
    };
    for pagina in 0..paginas {
        let um = pecas_em(&p, m, pagina, 1.0);
        let dez = pecas_em(&p, m, pagina, 10.0);
        assert_eq!(dados(&um), dados(&dez), "página {pagina}");
        assert_eq!(um.avisos.len(), dez.avisos.len(), "página {pagina}");
        // Os textos saem na mesma quantidade (a fita tem duas linhas nas duas escalas, ou uma nas duas)
        // e o quadro tem a mesma altura em mm de papel.
        assert_eq!(
            um.documento.modelo.len(),
            dez.documento.modelo.len(),
            "página {pagina}"
        );
        assert!(
            (altura(&um) - altura(&dez) / 10.0).abs() < 1e-6,
            "página {pagina}: {} e {}",
            altura(&um),
            altura(&dez) / 10.0
        );
    }
}
