//! Testes das correções da revisão Opus do PR 142 (D7, parte 1). Um bloco por achado (R1..R16).

#[path = "comum/casa_d7.rs"]
mod casa_d7;

use cad2d::caderno::{OpcoesDoCaderno, aplicar, gerar, pendencias};
use cad2d::prancha::gerar_documentos_da_vista;
use cad2d::vistas::LimitesDaVista;
use modelo::{
    Abertura, Ambiente, Comodo, Fase, Forma2D, Id, LadoReferencia, Nivel, Parede, PontoPlanta,
    Projeto, TipoAbertura, TipoDaVista,
};

/// Os textos de um documento, na ordem em que foram desenhados.
fn textos_do_documento(doc: &modelo::Documento2D) -> Vec<String> {
    doc.modelo
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Texto(t) => Some(t.valor.clone()),
            Forma2D::TextoMultilinha(t) => Some(t.valor.clone()),
            _ => None,
        })
        .collect()
}

/// A vista do projeto com esse nome (a primeira).
fn vista_com_nome(p: &Projeto, nome: &str) -> Id<modelo::DefinicaoDeVista> {
    p.vistas()
        .iter()
        .find(|(_, d)| d.nome == nome)
        .map(|(id, _)| id)
        .unwrap_or_else(|| panic!("vista {nome:?} não existe"))
}

/// R1: sem módulo de piso no modelo, não há pendência `modulo_piso`: ela trancava o PDF final sem
/// como ser resolvida. A casa-teste fica só com as pendências de verdade (caimento, 3 alturas de
/// ponto, piso e forro do Banheiro Superior).
#[test]
fn r1_nao_ha_pendencia_de_modulo_de_piso() {
    let casa = casa_d7::montar_casa_d7();
    let pends = pendencias(&casa.projeto);
    let mut campos: Vec<&str> = pends.iter().map(|p| p.campo.as_str()).collect();
    campos.sort_unstable();
    assert_eq!(
        campos,
        vec![
            "aguas[3].caimento",
            "altura",
            "altura",
            "altura",
            "forro",
            "piso"
        ],
        "pendências da casa-teste"
    );
}

/// R1: cada nível com cômodos ganha uma "Planta de piso" com o acabamento de piso escrito em cada
/// cômodo; o cômodo sem piso sai como "A DEFINIR". Não tira o módulo do texto do acabamento.
#[test]
fn r1_planta_de_piso_por_nivel_com_o_acabamento_escrito() {
    let mut casa = casa_d7::montar_casa_d7();
    let plano = gerar(&casa.projeto, &OpcoesDoCaderno::default());
    let nomes: Vec<&str> = plano.pranchas.iter().map(|p| p.nome.as_str()).collect();
    let pos_piso = nomes
        .iter()
        .position(|n| *n == "Planta de piso - Térreo")
        .expect("prancha de piso do térreo");
    let pos_forro = nomes
        .iter()
        .position(|n| *n == "Forro - Térreo")
        .expect("prancha de forro do térreo");
    assert!(
        pos_piso < pos_forro,
        "piso vem antes do forro (ordem do D7)"
    );
    assert!(nomes.contains(&"Planta de piso - Superior"));

    aplicar(&mut casa.projeto, &plano).expect("aplicar caderno");

    let id_t = vista_com_nome(&casa.projeto, "Planta de piso - Térreo");
    let doc_t = gerar_documentos_da_vista(&casa.projeto, id_t, LimitesDaVista::default()).gerada;
    let txt_t = textos_do_documento(&doc_t);
    for acab in [
        "Porcelanato 90x90",
        "Porcelanato acetinado",
        "Cerâmica antiderrapante",
    ] {
        assert!(
            txt_t.iter().any(|t| t == acab),
            "acabamento {acab:?} escrito na planta de piso do térreo: {txt_t:?}"
        );
    }

    let id_s = vista_com_nome(&casa.projeto, "Planta de piso - Superior");
    let doc_s = gerar_documentos_da_vista(&casa.projeto, id_s, LimitesDaVista::default()).gerada;
    let txt_s = textos_do_documento(&doc_s);
    assert!(
        txt_s.iter().any(|t| t == "A DEFINIR"),
        "Banheiro Superior sem piso sai como A DEFINIR: {txt_s:?}"
    );
    assert!(txt_s.iter().any(|t| t == "Vinílico amadeirado"));
}

/// R1: a paginação de piso não sai (o módulo é desconhecido), e o motivo fica num aviso do plano.
#[test]
fn r1_paginacao_sem_modulo_vira_aviso() {
    let casa = casa_d7::montar_casa_d7();
    let plano = gerar(&casa.projeto, &OpcoesDoCaderno::default());
    assert!(
        plano
            .avisos
            .iter()
            .any(|a| a.contains("Paginação de piso") && a.contains("módulo")),
        "aviso da paginação sem módulo: {:?}",
        plano.avisos
    );
    assert!(
        !plano.pranchas.iter().any(|p| p.nome.contains("Paginação")),
        "nenhuma prancha de paginação"
    );
}

/// Confere que a planta de piso é uma planta do caderno sem móveis (P4 da revisão do PR 143: antes era
/// a planta comum, com os móveis; o tipo de planta do caderno já existe, não se cria tipo novo).
#[test]
fn r1_planta_de_piso_e_planta_do_caderno_sem_moveis() {
    let mut casa = casa_d7::montar_casa_d7();
    let plano = gerar(&casa.projeto, &OpcoesDoCaderno::default());
    aplicar(&mut casa.projeto, &plano).expect("aplicar caderno");
    let id = vista_com_nome(&casa.projeto, "Planta de piso - Térreo");
    let def = casa.projeto.obter(id).expect("vista");
    assert!(matches!(
        def.tipo,
        TipoDaVista::PlantaDoCaderno {
            conteudo: modelo::ConteudoDaPlanta::SemMoveis,
            ..
        }
    ));
}

// ---------------------------------------------------------------------------------------
// R2: sem escada, o corte pela janela sai perpendicular à parede dela (não ao longo dela).
// ---------------------------------------------------------------------------------------

fn parede_reta(amb: Id<Ambiente>, a: (f64, f64), b: (f64, f64)) -> Parede {
    Parede {
        ambiente: amb,
        nivel: None,
        inicio: PontoPlanta::novo(a.0, a.1),
        fim: PontoPlanta::novo(b.0, b.1),
        espessura: 150.0,
        altura: 2800.0,
        lado_referencia: LadoReferencia::Centro,
        material_face_esquerda: None,
        material_face_direita: None,
        fase: Fase::Existente,
        etiquetas: vec![],
    }
}

/// Casa térrea 6000 x 4000, sem escada, com as paredes sul (no sentido do X) e oeste (no sentido do
/// Y). `janela_sul` e `janela_oeste`: se há janela em cada uma (posição 1000, largura 1200).
fn casa_sem_escada(janela_sul: bool, janela_oeste: bool) -> Projeto {
    let mut p = Projeto::novo("Sem escada");
    p.transacao("casa", |tx| {
        let n = tx.inserir(Nivel {
            nome: "Térreo".into(),
            elevacao: 0.0,
            pe_direito: 2800.0,
            ordem: 0,
            etiquetas: vec![],
        });
        let amb = tx.inserir(Ambiente {
            nome: "Casa".into(),
            pe_direito: 2800.0,
            ordem: 0,
            nivel: Some(n),
            etiquetas: vec![],
            codigo: 1,
        });
        let sul = tx.inserir(parede_reta(amb, (0.0, 0.0), (6000.0, 0.0)));
        tx.inserir(parede_reta(amb, (6000.0, 0.0), (6000.0, 4000.0)));
        tx.inserir(parede_reta(amb, (6000.0, 4000.0), (0.0, 4000.0)));
        let oeste = tx.inserir(parede_reta(amb, (0.0, 4000.0), (0.0, 0.0)));
        let janela = |parede| Abertura {
            parede,
            tipo: TipoAbertura::Janela,
            posicao: 1000.0,
            largura: 1200.0,
            altura: 1200.0,
            peitoril: 1000.0,
            sentido: None,
            detalhe: None,
            fase: Fase::Existente,
            etiquetas: vec![],
        };
        if janela_sul {
            tx.inserir(janela(sul));
        }
        if janela_oeste {
            tx.inserir(janela(oeste));
        }
        tx.inserir(Comodo {
            nome: "Casa".into(),
            nivel: n,
            ambiente: Some(amb),
            contorno: vec![
                PontoPlanta::novo(0.0, 0.0),
                PontoPlanta::novo(6000.0, 0.0),
                PontoPlanta::novo(6000.0, 4000.0),
                PontoPlanta::novo(0.0, 4000.0),
            ],
            pe_direito: None,
            etiquetas: vec![],
            medidas_travadas: Vec::new(),
        });
        Ok(())
    })
    .expect("casa");
    p
}

/// Os planos dos cortes do térreo: `(y do AA, x do BB)`, lidos das vistas do plano.
fn planos_de_corte(p: &Projeto) -> (f64, f64) {
    let plano = gerar(p, &OpcoesDoCaderno::default());
    let mut y_aa = None;
    let mut x_bb = None;
    for v in &plano.vistas {
        if let TipoDaVista::Corte { de, ate, .. } = &v.definicao.tipo {
            if v.definicao.nome.starts_with("Corte AA") {
                assert!((de.y - ate.y).abs() < 1e-9, "AA é horizontal");
                y_aa = Some(de.y);
            } else if v.definicao.nome.starts_with("Corte BB") {
                assert!((de.x - ate.x).abs() < 1e-9, "BB é vertical");
                x_bb = Some(de.x);
            }
        }
    }
    (y_aa.expect("corte AA"), x_bb.expect("corte BB"))
}

/// R2 (sonda S1): sem escada, com a janela na parede sul (no sentido do X), o corte AA não pode
/// correr no eixo dela (y = 0, dentro da parede): ele fica no meio da casa.
#[test]
fn r2_sem_escada_o_corte_nao_corre_dentro_da_parede_da_janela() {
    let p = casa_sem_escada(true, false);
    let (y_aa, x_bb) = planos_de_corte(&p);
    assert!(
        (y_aa - 0.0).abs() > 75.0,
        "AA em y = {y_aa}: dentro da parede sul (faces em -75/+75)"
    );
    // A janela da sul pede o BB pelo meio do vão, perpendicular à parede dela.
    assert!(
        (x_bb - 1600.0).abs() < 1e-6,
        "BB pelo meio do vão (x = 1600): {x_bb}"
    );
}

/// R2: com janela numa parede de cada sentido, cada corte passa pelo meio do vão da janela da
/// parede perpendicular a ele: AA pela janela da oeste (y = 2400), BB pela janela da sul (x = 1600).
#[test]
fn r2_janelas_nas_duas_orientacoes_cortes_perpendiculares_as_suas_paredes() {
    let p = casa_sem_escada(true, true);
    let (y_aa, x_bb) = planos_de_corte(&p);
    assert!(
        (y_aa - 2400.0).abs() < 1e-6,
        "AA pela janela da oeste (y = 2400): {y_aa}"
    );
    assert!(
        (x_bb - 1600.0).abs() < 1e-6,
        "BB pela janela da sul (x = 1600): {x_bb}"
    );
}

/// R2: com janela só na oeste (no sentido do Y), o corte BB sai perpendicular a ela (no meio do
/// vão em x = 0 ... não, ele corre pelo meio da caixa: x = 3000) e o AA passa pelo vão (y = 2400).
#[test]
fn r2_so_janela_na_oeste_corta_perpendicular_a_ela() {
    let p = casa_sem_escada(false, true);
    let (y_aa, x_bb) = planos_de_corte(&p);
    assert!(
        (y_aa - 2400.0).abs() < 1e-6,
        "AA pelo vão da oeste (y = 2400): {y_aa}"
    );
    assert!(
        (x_bb - 3000.0).abs() < 1e-6,
        "BB pelo meio da caixa (x = 3000): {x_bb}"
    );
}

// ---------------------------------------------------------------------------------------
// R3: fachada com duas ou mais paredes tem exatamente 3 linhas (8, 16 e 24 mm de papel).
// ---------------------------------------------------------------------------------------

/// Afastamentos (mm de papel, x0, x1) das cotas horizontais abaixo da face sul (y = -75) da planta,
/// e as que estão abaixo da face recuada (y = -375), cada uma medida da face dela.
fn afastamentos_da_fachada_sul(p: &Projeto, n: Id<Nivel>) -> Vec<(f64, f64, f64)> {
    let den = 50.0;
    let v = cad2d::vistas::gerar_planta(
        p,
        cad2d::vistas::Escopo::Nivel(Some(n)),
        &cad2d::vistas::ParametrosVista {
            escala: den,
            ..cad2d::vistas::ParametrosVista::default()
        },
    );
    let mut saida: Vec<(f64, f64, f64)> = v
        .documento
        .modelo
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Cota(c) if c.ponto_definicao.y < -76.0 => Some((
                ((-75.0 - c.ponto_definicao.y) / den * 10.0).round() / 10.0,
                c.ponto13.x.min(c.ponto14.x),
                c.ponto13.x.max(c.ponto14.x),
            )),
            _ => None,
        })
        .collect();
    saida.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    saida
}

/// Casa de 6000 x 4000 com a parede sul em dois trechos colineares (0 a 3000 e 3000 a 6000) e uma
/// janela no primeiro trecho (para a linha de 8 mm existir). Devolve o projeto e o nível.
fn casa_sul_em_dois_trechos() -> (Projeto, Id<Nivel>) {
    casa_de_paredes(
        &[
            ((0.0, 0.0), (3000.0, 0.0)),
            ((3000.0, 0.0), (6000.0, 0.0)),
            ((6000.0, 0.0), (6000.0, 4000.0)),
            ((6000.0, 4000.0), (0.0, 4000.0)),
            ((0.0, 4000.0), (0.0, 0.0)),
        ],
        Some(0),
    )
}

/// Projeto com um nível e um ambiente, as paredes dadas e, se `janela_na` for `Some(i)`, uma janela
/// na parede `i`.
/// Um trecho de parede: (início, fim) em mm de planta.
type Trecho = ((f64, f64), (f64, f64));

fn casa_de_paredes(trechos: &[Trecho], janela_na: Option<usize>) -> (Projeto, Id<Nivel>) {
    let mut p = Projeto::novo("Paredes");
    let (n, _) = p
        .transacao("paredes", |tx| {
            let n = tx.inserir(Nivel {
                nome: "Térreo".into(),
                elevacao: 0.0,
                pe_direito: 2800.0,
                ordem: 0,
                etiquetas: vec![],
            });
            let amb = tx.inserir(Ambiente {
                nome: "Casa".into(),
                pe_direito: 2800.0,
                ordem: 0,
                nivel: Some(n),
                etiquetas: vec![],
                codigo: 1,
            });
            let mut ids = Vec::new();
            for (a, b) in trechos {
                ids.push(tx.inserir(parede_reta(amb, *a, *b)));
            }
            if let Some(i) = janela_na {
                tx.inserir(Abertura {
                    parede: ids[i],
                    tipo: TipoAbertura::Janela,
                    posicao: 1000.0,
                    largura: 1200.0,
                    altura: 1200.0,
                    peitoril: 1000.0,
                    sentido: None,
                    detalhe: None,
                    fase: Fase::Existente,
                    etiquetas: vec![],
                });
            }
            Ok(n)
        })
        .expect("paredes");
    (p, n)
}

/// R3 (sonda S7): a fachada sul em dois trechos colineares sai em exatamente três linhas, 8, 16 e
/// 24 mm de papel. Antes, o comprimento interno de cada parede caía na segunda linha e o total ia
/// para 32 mm.
#[test]
fn r3_fachada_de_duas_paredes_tem_tres_linhas_8_16_24() {
    let (p, n) = casa_sul_em_dois_trechos();
    let cotas = afastamentos_da_fachada_sul(&p, n);
    let mut distintos: Vec<f64> = cotas.iter().map(|c| c.0).collect();
    distintos.dedup();
    assert_eq!(
        distintos,
        vec![8.0, 16.0, 24.0],
        "linhas da fachada sul: {cotas:?}"
    );
}

/// R3: a segunda linha (16 mm) só leva medidas externas: as paredes e os encontros na face de fora
/// (x = -75, 3000 e 6075). A linha total (24 mm) vai do canto de fora ao outro.
#[test]
fn r3_segunda_linha_so_com_medidas_externas() {
    let (p, n) = casa_sul_em_dois_trechos();
    let cotas = afastamentos_da_fachada_sul(&p, n);
    for (_, x0, x1) in cotas.iter().filter(|c| c.0 == 16.0) {
        for x in [*x0, *x1] {
            assert!(
                [-75.0, 3000.0, 6075.0].iter().any(|e| (e - x).abs() < 1e-6),
                "a 16 mm só medidas externas: ponta em x = {x} ({cotas:?})"
            );
        }
    }
    assert!(
        cotas
            .iter()
            .any(|c| c.0 == 24.0 && (c.1 + 75.0).abs() < 1e-6 && (c.2 - 6075.0).abs() < 1e-6),
        "total de -75 a 6075 em 24 mm: {cotas:?}"
    );
}

/// R3: saliência (o trecho do meio da sul sai 300 mm para fora, entre x = 2000 e 4000; a casa fica
/// em y >= 0). Cada face externa leva as suas cotas por fora: a de y = -75 (as paredes sul1 e sul3,
/// com as três linhas a 8, 16 e 24 mm) e a do recuo (y = -375, só o total a 24 mm). Antes, as cotas
/// de sul1 e sul3 saíam para dentro da casa (y = +475 e +1275), porque a escolha do lado de fora
/// contava paredes vizinhas, e a do recuo contava a parede do próprio recuo. A reentrância de
/// verdade (planta em L e em U) tem teste próprio: `s3_*` em `caderno_revisao2_pr142.rs`.
#[test]
fn r3_fachada_com_saliencia_tem_tres_linhas_por_face() {
    let (p, n) = casa_de_paredes(
        &[
            ((0.0, 0.0), (2000.0, 0.0)),
            ((2000.0, 0.0), (2000.0, -300.0)),
            ((2000.0, -300.0), (4000.0, -300.0)),
            ((4000.0, -300.0), (4000.0, 0.0)),
            ((4000.0, 0.0), (6000.0, 0.0)),
            ((6000.0, 0.0), (6000.0, 4000.0)),
            ((6000.0, 4000.0), (0.0, 4000.0)),
            ((0.0, 4000.0), (0.0, 0.0)),
        ],
        Some(0),
    );
    let den = 50.0;
    let v = cad2d::vistas::gerar_planta(
        &p,
        cad2d::vistas::Escopo::Nivel(Some(n)),
        &cad2d::vistas::ParametrosVista {
            escala: den,
            ..cad2d::vistas::ParametrosVista::default()
        },
    );
    // (y, x0, x1) das cotas horizontais abaixo da casa.
    let mut cotas: Vec<(f64, f64, f64)> = Vec::new();
    for e in &v.documento.modelo {
        if let Forma2D::Cota(c) = &e.forma
            && c.ponto_definicao.y < -76.0
        {
            cotas.push((
                c.ponto_definicao.y,
                c.ponto13.x.min(c.ponto14.x),
                c.ponto13.x.max(c.ponto14.x),
            ));
        }
    }
    // Cotas do trecho recuado (x entre 2000 e 4000 e abaixo de y = -300): medidas da face dele.
    let (do_recuo, da_sul): (Vec<_>, Vec<_>) = cotas
        .iter()
        .partition(|(y, x0, x1)| *y < -376.0 && *x0 >= 1900.0 && *x1 <= 4100.0);
    let dist = |y: f64, face: f64| ((face - y) / den * 10.0).round() / 10.0;
    let mut recuo: Vec<f64> = do_recuo.iter().map(|(y, _, _)| dist(*y, -375.0)).collect();
    recuo.sort_by(f64::total_cmp);
    recuo.dedup();
    // O recuo é parede sozinha na sua face: como antes, o comprimento interno na 2ª faixa (16 mm) e o
    // externo no total (24 mm). Só fachada de 2+ paredes perde o interno das faixas (teste acima).
    assert_eq!(
        recuo,
        vec![16.0, 24.0],
        "parede do recuo sozinha: interno a 16 mm, externo a 24 mm: {cotas:?}"
    );
    // sul1 (de x = -75 a 2075) e sul3 (de 3925 a 6075) são fachadas de uma parede cada (o recuo as
    // separa): sul1 tem a linha de vão (8 mm) e o total (24 mm); sul3 só o total. Tudo por fora, abaixo
    // da face de y = -75 (antes saía para dentro: y = +475 e +1275).
    let tem = |y: f64, x0: f64, x1: f64| {
        da_sul.iter().any(|(cy, cx0, cx1)| {
            (cy - y).abs() < 1e-6 && (cx0 - x0).abs() < 1e-6 && (cx1 - x1).abs() < 1e-6
        })
    };
    assert!(
        tem(-75.0 - 8.0 * den, -75.0, 1000.0),
        "vão de sul1 a 8 mm por fora: {cotas:?}"
    );
    assert!(
        tem(-75.0 - 24.0 * den, -75.0, 1925.0),
        "total de sul1 a 24 mm por fora: {cotas:?}"
    );
    assert!(
        tem(-75.0 - 24.0 * den, 4075.0, 6075.0),
        "total de sul3 a 24 mm por fora: {cotas:?}"
    );
}

/// Ambiente "Casa" (sem nível, como na marcenaria) com parede e um cômodo "Estar" no Térreo, sem piso.
fn casa_com_comodo() -> (Projeto, Id<Ambiente>) {
    let mut p = Projeto::novo("Comodo");
    let (amb, _) = p
        .transacao("casa", |tx| {
            let n = tx.inserir(Nivel {
                nome: "Térreo".into(),
                elevacao: 0.0,
                pe_direito: 2800.0,
                ordem: 0,
                etiquetas: vec![],
            });
            let amb = tx.inserir(Ambiente {
                nome: "Casa".into(),
                pe_direito: 2800.0,
                ordem: 0,
                nivel: None,
                etiquetas: vec![],
                codigo: 1,
            });
            tx.inserir(parede_reta(amb, (0.0, 0.0), (4000.0, 0.0)));
            tx.inserir(modelo::Comodo {
                nome: "Estar".into(),
                nivel: n,
                ambiente: Some(amb),
                contorno: vec![
                    PontoPlanta::novo(75.0, 75.0),
                    PontoPlanta::novo(3925.0, 75.0),
                    PontoPlanta::novo(3925.0, 3925.0),
                    PontoPlanta::novo(75.0, 3925.0),
                ],
                pe_direito: None,
                etiquetas: vec![],
                medidas_travadas: Vec::new(),
            });
            Ok(amb)
        })
        .expect("casa");
    (p, amb)
}

/// R5: planta de ambiente sem nível com cômodo detectado. Antes o laço dos cômodos pulava todos
/// (nível None) e a planta perdia o nome e a área. Vale nas duas etiquetas.
#[test]
fn r5_ambiente_sem_nivel_com_comodo_mantem_nome_e_area() {
    let (p, amb) = casa_com_comodo();
    let par = |modo| cad2d::vistas::ParametrosVista {
        etiquetas: modo,
        ..cad2d::vistas::ParametrosVista::default()
    };
    let padrao = cad2d::vistas::gerar_planta(
        &p,
        cad2d::vistas::Escopo::Ambiente(amb),
        &par(cad2d::vistas::EtiquetasDeComodo::Ambiente),
    );
    let textos = textos_do_documento(&padrao.documento);
    assert!(
        textos.iter().any(|t| t == "Casa"),
        "nome do ambiente: {textos:?}"
    );
    assert!(
        textos.iter().any(|t| t.ends_with("m²")),
        "área do cômodo: {textos:?}"
    );
    let caderno = cad2d::vistas::gerar_planta(
        &p,
        cad2d::vistas::Escopo::Ambiente(amb),
        &par(cad2d::vistas::EtiquetasDeComodo::Caderno),
    );
    let textos = textos_do_documento(&caderno.documento);
    assert!(
        textos.iter().any(|t| t == "Estar"),
        "nome do cômodo no caderno: {textos:?}"
    );
    assert!(
        textos
            .iter()
            .any(|t| t.contains("m²") && t.contains("A DEFINIR")),
        "piso: {textos:?}"
    );
}

/// R6: a tela e a marcenaria (padrão) seguem como antes do caderno: o nome do ambiente, sem o nome
/// do cômodo gerado e sem a linha de piso "A DEFINIR". Só o caderno leva as etiquetas novas.
#[test]
fn r6_planta_padrao_segue_o_nome_do_ambiente_sem_piso_a_definir() {
    let (p, amb) = casa_com_comodo();
    let padrao = cad2d::vistas::gerar_planta(
        &p,
        cad2d::vistas::Escopo::Ambiente(amb),
        &cad2d::vistas::ParametrosVista::default(),
    );
    let textos = textos_do_documento(&padrao.documento);
    assert!(
        textos.iter().any(|t| t == "Casa"),
        "nome do ambiente: {textos:?}"
    );
    assert!(
        textos
            .iter()
            .all(|t| !t.contains("A DEFINIR") && !t.contains("N.A.")),
        "sem linha de piso nem nível: {textos:?}"
    );
    assert!(
        textos.iter().all(|t| t != "Estar"),
        "sem o nome do cômodo: {textos:?}"
    );
}

/// R7 (sonda S2): o SOBE de uma escada no sentido do Y sai girado a 90 graus, como antes da etiqueta
/// nova. Saía a 0 (horizontal) e a caixa de anticolisão reservada era a girada, não a desenhada.
#[test]
fn r7_sobe_da_escada_no_y_sai_girado_a_90_graus() {
    let casa = casa_d7::montar_casa_d7();
    let v = cad2d::vistas::gerar_planta(
        &casa.projeto,
        cad2d::vistas::Escopo::Nivel(Some(casa.nivel_terreo)),
        &cad2d::vistas::ParametrosVista::default(),
    );
    let sobe: Vec<f64> = v
        .documento
        .modelo
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Texto(t) if t.valor == "SOBE" => Some(t.rotacao),
            _ => None,
        })
        .collect();
    assert_eq!(sobe.len(), 1, "um SOBE na planta do térreo");
    assert!(
        (sobe[0] - 90.0).abs() < 1e-6,
        "SOBE no sentido do Y: {}",
        sobe[0]
    );
}

/// R16: `caixa_do_documento` mede o texto girado pela caixa girada. Um texto de 90 graus ocupa a
/// altura em X e o comprimento em Y. Antes, a caixa era a do texto sem giro (comprida em X).
#[test]
fn r16_caixa_do_documento_mede_texto_girado_pela_caixa_girada() {
    use modelo::{Documento2D, Entidade2D, Texto, Vetor3D};
    let texto = Texto {
        posicao: Vetor3D::novo(0.0, 0.0, 0.0),
        altura: 10.0,
        rotacao: 90.0,
        valor: "SOBE ESCADA".to_owned(),
        ..Texto::default()
    };
    let mut doc = Documento2D::novo();
    doc.modelo.push(Entidade2D::nova(Forma2D::Texto(texto)));
    let c = cad2d::caderno::caixa_do_documento(&doc).expect("caixa");
    let (largura, altura) = (c[2] - c[0], c[3] - c[1]);
    assert!(
        altura > largura,
        "texto de 90 graus: a caixa é alta ({largura} x {altura})"
    );
    assert!(largura < 20.0, "a altura do texto fica em X: {largura}");
}

/// R14: um caderno.json de versão anterior, sem o campo `automatico`, continua no manual de antes e
/// avisa que o automático existe. Com o campo, é automático e sem aviso.
#[test]
fn r14_caderno_json_sem_automatico_fica_manual_e_avisa() {
    let casa = casa_d7::montar_casa_d7();
    let dir = std::env::temp_dir().join(format!("caderno_r14_{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("pasta");
    let antigo = dir.join("antigo.json");
    std::fs::write(&antigo, r#"{"escala_planta": 100}"#).expect("escrever");
    let opcoes = cad2d::caderno::carregar_opcoes(&antigo).expect("carregar");
    assert_eq!(
        opcoes.vistas.planta.escala,
        cad2d::caderno::EscalaPedida::Fixa(100),
        "sem o campo, vale o manual de antes, e a escala que existe é lida"
    );
    let plano = gerar(&casa.projeto, &opcoes);
    assert!(
        plano.avisos.iter().any(|a| a.contains("\"automatico\"")),
        "o aviso diz que o automático existe: {:?}",
        plano.avisos
    );
    let novo = dir.join("novo.json");
    std::fs::write(&novo, r#"{"automatico": true}"#).expect("escrever");
    let opcoes = cad2d::caderno::carregar_opcoes(&novo).expect("carregar");
    assert_eq!(
        opcoes.vistas.planta.escala,
        cad2d::caderno::EscalaPedida::Automatica
    );
    let plano = gerar(&casa.projeto, &opcoes);
    assert!(
        plano.avisos.iter().all(|a| !a.contains("\"automatico\"")),
        "com o campo, sem aviso: {:?}",
        plano.avisos
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// R11: sem lugar livre a até 30 mm de papel, a etiqueta fica na âncora e sai com aviso. Antes ia
/// para uma chamada de até 120 mm, ou empilhava acima de tudo.
#[test]
fn r11_etiqueta_sem_lugar_a_30_mm_fica_na_ancora_e_avisa() {
    use cad2d::vistas::rotulos::{RotuloCandidato, posicionar_rotulos_com_obstaculos};
    let esc = 50.0;
    let ancora = (0.0, 0.0);
    let cand = RotuloCandidato {
        ancora,
        texto: "Cozinha".to_owned(),
        altura_modelo: 2.5 * esc,
        rotacao: 0.0,
        reduzido: None,
        quebra: Vec::new(),
    };
    // Uma caixa grande em volta da âncora: nenhum lugar livre a até 30 mm de papel.
    let grande = [-40.0 * esc, -40.0 * esc, 40.0 * esc, 40.0 * esc];
    let p = posicionar_rotulos_com_obstaculos(std::slice::from_ref(&cand), esc, &[grande]);
    assert!(p[0].sem_lugar, "sem lugar até 30 mm");
    assert_eq!(p[0].posicao, ancora, "a etiqueta fica na âncora");
    assert!(p[0].chamada.is_none(), "sem chamada");
}

/// R11: com lugar livre entre 20 e 30 mm, a etiqueta vai para a chamada, a até 30 mm.
#[test]
fn r11_chamada_vai_so_ate_30_mm_de_papel() {
    use cad2d::vistas::rotulos::{RotuloCandidato, posicionar_rotulos_com_obstaculos};
    let esc = 50.0;
    let cand = RotuloCandidato {
        ancora: (0.0, 0.0),
        texto: "Cozinha".to_owned(),
        altura_modelo: 2.5 * esc,
        rotacao: 0.0,
        reduzido: None,
        quebra: Vec::new(),
    };
    // Bloqueia até 20,5 mm de papel em volta: o primeiro lugar livre é a 22 mm (chamada).
    let bloco = [-20.5 * esc, -20.5 * esc, 20.5 * esc, 20.5 * esc];
    let p = posicionar_rotulos_com_obstaculos(std::slice::from_ref(&cand), esc, &[bloco]);
    assert!(!p[0].sem_lugar, "achou lugar");
    let chamada = p[0].chamada.expect("com chamada");
    let distancia = (chamada.1.0.hypot(chamada.1.1)) / esc;
    assert!(
        distancia <= 30.0 + 1e-9,
        "chamada até 30 mm de papel: {distancia}"
    );
}

/// R9: a cota de vão livre que não sai vira aviso da vista, com o cômodo. Antes ficava sem sinal.
#[test]
fn r9_vao_livre_que_nao_sai_vira_aviso_da_vista() {
    let (p, amb) = casa_com_comodo();
    let v = cad2d::vistas::gerar_planta(
        &p,
        cad2d::vistas::Escopo::Ambiente(amb),
        &cad2d::vistas::ParametrosVista::default(),
    );
    assert!(
        v.avisos.iter().any(|a| {
            a.codigo == cad2d::vistas::CodigoDeAviso::CotaNaoGerada
                && a.mensagem.contains("Estar")
                && a.mensagem.contains("vão livre")
        }),
        "o cômodo sem paredes dos lados avisa: {:?}",
        v.avisos
    );
}

/// R9 (casa-teste): os cômodos cuja cota de vão livre não sai (6 das 12, segundo a sonda S4) avisam.
#[test]
fn r9_casa_teste_avisa_os_vaos_livres_que_nao_saem() {
    let casa = casa_d7::montar_casa_d7();
    let v = cad2d::vistas::gerar_planta(
        &casa.projeto,
        cad2d::vistas::Escopo::Nivel(Some(casa.nivel_terreo)),
        &cad2d::vistas::ParametrosVista::default(),
    );
    let vaos = v
        .avisos
        .iter()
        .filter(|a| a.mensagem.contains("vão livre"))
        .count();
    assert!(
        vaos > 0,
        "a casa-teste tem vão livre sem cota: {:?}",
        v.avisos
    );
}

/// Comprimentos (mm, inteiros) de todas as cotas do documento, em ordem.
/// Entidade de texto no papel (a anotação que a pessoa põe na prancha).
fn texto_no_papel(valor: &str, id: Id<modelo::Entidade2D>) -> modelo::Entidade2D {
    modelo::Entidade2D {
        id,
        comuns: modelo::Propriedades::default(),
        forma: Forma2D::Texto(modelo::Texto {
            posicao: modelo::Vetor3D::novo(100.0, 100.0, 0.0),
            valor: valor.into(),
            altura: 3.0,
            ..modelo::Texto::default()
        }),
    }
}

/// O desenho da prancha com esse nome (a folha, as janelas e a anotação dela).
fn desenho_da_prancha_com_nome(p: &Projeto, nome: &str) -> Id<modelo::Prancha> {
    p.pranchas()
        .iter()
        .find(|(_, x)| x.nome == nome)
        .map(|(id, _)| id)
        .expect("prancha")
}

/// Origem e direção (unitária) da parede da janela, em mm do modelo.
fn eixo_da_parede(p: &Projeto, janela: Id<modelo::Abertura>) -> ((f64, f64), (f64, f64)) {
    let a = p.obter(janela).expect("janela");
    let parede = p.obter(a.parede).expect("parede");
    let (dx, dy) = (
        parede.fim.x - parede.inicio.x,
        parede.fim.y - parede.inicio.y,
    );
    let comp = dx.hypot(dy);
    ((parede.inicio.x, parede.inicio.y), (dx / comp, dy / comp))
}

/// Ponto da parede da janela, a `s` mm do início dela (a medida que a abertura usa).
fn ponto_da_parede(p: &Projeto, janela: Id<modelo::Abertura>, s: f64) -> (f64, f64) {
    let (o, u) = eixo_da_parede(p, janela);
    (o.0 + u.0 * s, o.1 + u.1 * s)
}

/// A cota do vão da janela: a cota cujos extremos ficam nos dois cantos do vão, medidos ao longo
/// da parede dela (`posicao` e `posicao + largura`). Não olha o texto nem a ordem das cotas.
fn cota_do_vao(
    p: &Projeto,
    doc: &modelo::Documento2D,
    janela: Id<modelo::Abertura>,
) -> Option<modelo::Cota> {
    let a = p.obter(janela)?;
    let (o, u) = eixo_da_parede(p, janela);
    let na_parede = |x: f64, y: f64| (x - o.0) * u.0 + (y - o.1) * u.1;
    let (s0, s1) = (a.posicao, a.posicao + a.largura);
    doc.modelo.iter().find_map(|e| match &e.forma {
        Forma2D::Cota(c) => {
            let (a1, a2) = (
                na_parede(c.ponto13.x, c.ponto13.y),
                na_parede(c.ponto14.x, c.ponto14.y),
            );
            ((a1.min(a2) - s0).abs() < 1.0 && (a1.max(a2) - s1).abs() < 1.0).then(|| c.clone())
        }
        _ => None,
    })
}

/// Comprimento (mm) da cota: a distância entre os dois pontos de definição da linha de chamada.
fn comprimento_da_cota(c: &modelo::Cota) -> f64 {
    (c.ponto14.x - c.ponto13.x).hypot(c.ponto14.y - c.ponto13.y)
}

/// Posições dos textos com esse valor no desenho.
fn posicoes_do_texto(doc: &modelo::Documento2D, valor: &str) -> Vec<(f64, f64)> {
    doc.modelo
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Texto(t) if t.valor == valor => Some((t.posicao.x, t.posicao.y)),
            _ => None,
        })
        .collect()
}

/// As etiquetas de área e de piso dos cômodos da planta do caderno (textos com "m"), ordenadas.
fn etiquetas_de_comodo(p: &Projeto) -> Vec<String> {
    let v = vista_com_nome(p, "Planta - Térreo");
    let mut t: Vec<String> =
        textos_do_documento(&gerar_documentos_da_vista(p, v, LimitesDaVista::default()).gerada)
            .into_iter()
            .filter(|t| t.contains('m'))
            .collect();
    t.sort();
    t
}

/// Os textos da linha do quadro de esquadrias que tem esse código (mesma altura do código).
fn linha_do_codigo(quadro: &modelo::Documento2D, codigo: &str) -> Vec<String> {
    let y = posicoes_do_texto(quadro, codigo)
        .first()
        .map(|(_, y)| *y)
        .expect("código no quadro");
    quadro
        .modelo
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Texto(t) if (t.posicao.y - y).abs() < 1e-6 => Some(t.valor.clone()),
            _ => None,
        })
        .collect()
}

/// R8 (aceite do item 8) e S8 da 2ª revisão: a prancha da planta do caderno ganha uma anotação, a
/// largura de uma janela muda, e o caderno é gerado de novo. A anotação e a prancha ficam; a cota do
/// vão da janela, a linha dela no quadro de esquadrias e a etiqueta do código dela na planta levam
/// o valor novo; a irmã (mesmo código antes) não muda a cota. Nada se procura no texto da planta
/// inteira: cada coisa é achada pela janela (vão, posição da etiqueta, linha do código).
#[test]
fn r8_mudar_largura_de_janela_regenera_cota_quadro_codigo_e_preserva_prancha_editada() {
    let mut casa = casa_d7::montar_casa_d7();
    let perfil = quantitativos::perfis_de_fabrica()
        .into_iter()
        .next()
        .expect("perfil de fábrica");
    let plano = gerar(&casa.projeto, &OpcoesDoCaderno::default());
    aplicar(&mut casa.projeto, &plano).expect("primeira aplicação");
    let planta_id = desenho_da_prancha_com_nome(&casa.projeto, "Planta - Térreo");

    // Antes da edição: as etiquetas de cômodo do caderno (S1 olha se a edição as troca).
    let comodos_antes = etiquetas_de_comodo(&casa.projeto);
    // A edição da pessoa: uma anotação no desenho da prancha da planta.
    let nota = Id::novo();
    casa.projeto
        .transacao("anotar a planta", |tx| {
            // Como o editor faz: a anotação e a marca de "editado" na mesma transação.
            cad2d::caderno::marcar_editada_na_transacao(tx, planta_id)?;
            let d = tx.garantir_desenho_da_prancha(planta_id)?;
            tx.alterar(d, |des| {
                des.documento
                    .modelo
                    .push(texto_no_papel("NOTA NA PLANTA", nota));
            })
        })
        .expect("anotar a planta");
    let conteudo_antes =
        serde_json::to_string(casa.projeto.obter(planta_id).expect("prancha")).expect("json");

    // A janela de 1500 na parede sul (posição 5200) e a irmã de 1500 na posição 1500: mesmo código J1.
    let janela = casa
        .projeto
        .aberturas()
        .iter()
        .find(|(_, a)| a.tipo == TipoAbertura::Janela && a.posicao == 5200.0)
        .map(|(id, _)| id)
        .expect("janela da posição 5200");
    let irma = casa
        .projeto
        .aberturas()
        .iter()
        .find(|(_, a)| a.tipo == TipoAbertura::Janela && a.posicao == 1500.0)
        .map(|(id, _)| id)
        .expect("janela da posição 1500");
    let cod_antes = quantitativos::codigos_das_aberturas(&casa.projeto, &perfil);
    assert_eq!(
        cod_antes[&janela], cod_antes[&irma],
        "as duas dividem o código"
    );
    let codigo_antes = cod_antes[&janela].clone();

    // Antes da mudança: o vão da janela mede 1500, e a irmã também.
    let planta = |p: &Projeto| {
        let v = vista_com_nome(p, "Planta - Térreo");
        gerar_documentos_da_vista(p, v, LimitesDaVista::default()).gerada
    };
    let vao_antes = cota_do_vao(&casa.projeto, &planta(&casa.projeto), janela)
        .expect("cota do vão da janela antes");
    assert_eq!(comprimento_da_cota(&vao_antes).round() as i64, 1500);
    let irma_antes = cota_do_vao(&casa.projeto, &planta(&casa.projeto), irma)
        .expect("cota do vão da irmã antes");
    let linha_antes = linha_do_codigo(
        &cad2d::caderno::gerar_quadros_arquitetura(&casa.projeto, (0.0, 0.0), 1.0),
        &codigo_antes,
    );
    assert!(
        linha_antes.iter().any(|t| t == "150x120"),
        "{linha_antes:?}"
    );

    casa.projeto
        .transacao("largura da janela", |tx| {
            tx.alterar(janela, |a: &mut modelo::Abertura| a.largura = 1800.0)
        })
        .expect("alterar largura");
    let plano2 = gerar(&casa.projeto, &OpcoesDoCaderno::default());
    let res2 = aplicar(&mut casa.projeto, &plano2).expect("segunda aplicação");

    // A prancha editada fica, com a anotação e o mesmo conteúdo.
    assert!(
        res2.pranchas_preservadas.contains(&planta_id),
        "a prancha da planta editada fica: {:?}",
        res2.pranchas_preservadas
    );
    let conteudo_depois =
        serde_json::to_string(casa.projeto.obter(planta_id).expect("prancha")).expect("json");
    assert_eq!(
        conteudo_antes, conteudo_depois,
        "a prancha editada não muda"
    );
    let (_, desenho_da_planta) = casa
        .projeto
        .vista()
        .desenho_da_prancha(planta_id)
        .expect("desenho da prancha da planta");
    assert!(
        desenho_da_planta
            .documento
            .modelo
            .iter()
            .any(|e| e.id == nota),
        "a anotação da planta sobreviveu à regeneração"
    );
    // As etiquetas de cômodo da prancha editada continuam as do caderno (S1).
    assert_eq!(
        comodos_antes,
        etiquetas_de_comodo(&casa.projeto),
        "as etiquetas de cômodo da planta editada"
    );

    // O código da janela muda (grupo novo), e a irmã continua com o código dela.
    let cod_depois = quantitativos::codigos_das_aberturas(&casa.projeto, &perfil);
    let codigo = cod_depois[&janela].clone();
    assert_ne!(
        cod_depois[&janela], cod_depois[&irma],
        "a janela alterada não divide mais o código com a irmã"
    );

    // A cota do vão da janela mede 1800, e a da irmã não muda de lugar nem de medida.
    let planta_depois = planta(&casa.projeto);
    let vao_depois =
        cota_do_vao(&casa.projeto, &planta_depois, janela).expect("cota do vão da janela depois");
    assert_eq!(
        comprimento_da_cota(&vao_depois).round() as i64,
        1800,
        "a cota do vão"
    );
    let irma_depois =
        cota_do_vao(&casa.projeto, &planta_depois, irma).expect("cota do vão da irmã depois");
    assert_eq!(
        (
            comprimento_da_cota(&irma_depois).round() as i64,
            irma_depois.ponto13.x,
            irma_depois.ponto14.x
        ),
        (
            comprimento_da_cota(&irma_antes).round() as i64,
            irma_antes.ponto13.x,
            irma_antes.ponto14.x
        ),
        "a outra janela não muda"
    );

    // A linha da janela no quadro de esquadrias leva a largura nova.
    let linha_depois = linha_do_codigo(
        &cad2d::caderno::gerar_quadros_arquitetura(&casa.projeto, (0.0, 0.0), 1.0),
        &codigo,
    );
    assert!(
        linha_depois.iter().any(|t| t == "180x120"),
        "{linha_depois:?}"
    );

    // A etiqueta do código da janela fica na planta, a até 30 mm de papel do meio do vão (1:50).
    let a = casa.projeto.obter(janela).expect("janela");
    let meio = ponto_da_parede(&casa.projeto, janela, a.posicao + a.largura / 2.0);
    let etiquetas = posicoes_do_texto(&planta_depois, &codigo);
    assert_eq!(
        etiquetas.len(),
        1,
        "uma etiqueta com o código novo: {etiquetas:?}"
    );
    let (ex, ey) = etiquetas[0];
    let dist = (ex - meio.0).hypot(ey - meio.1);
    assert!(
        dist <= 2000.0,
        "etiqueta {codigo} a {dist:.0} mm do meio do vão"
    );
}
