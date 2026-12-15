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

/// Confere que o tipo de vista da planta de piso é o de planta (o caderno não cria tipo novo).
#[test]
fn r1_planta_de_piso_e_planta_comum() {
    let mut casa = casa_d7::montar_casa_d7();
    let plano = gerar(&casa.projeto, &OpcoesDoCaderno::default());
    aplicar(&mut casa.projeto, &plano).expect("aplicar caderno");
    let id = vista_com_nome(&casa.projeto, "Planta de piso - Térreo");
    let def = casa.projeto.obter(id).expect("vista");
    assert!(matches!(def.tipo, TipoDaVista::Planta { .. }));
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
