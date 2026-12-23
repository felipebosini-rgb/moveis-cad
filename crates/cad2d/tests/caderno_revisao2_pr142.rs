//! Testes da 2ª revisão do PR 142 (D7): S1 a S9 e R10/R13 (ver revisao-pr142-segunda.md).
#[path = "comum/casa_d7.rs"]
mod casa_d7;

use cad2d::caderno::{OpcoesDoCaderno, aplicar, gerar, pendencias, pode_exportar_pdf_final};
use cad2d::prancha::gerar_documentos_da_vista;
use cad2d::vistas::LimitesDaVista;
use modelo::{
    Abertura, Ambiente, Comodo, Fase, Forma2D, Id, LadoReferencia, Nivel, Parede, PontoPlanta,
    Prancha, Projeto, TipoAbertura,
};

fn textos(doc: &modelo::Documento2D) -> Vec<String> {
    doc.modelo
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Texto(t) => Some(t.valor.clone()),
            _ => None,
        })
        .collect()
}

fn prancha(p: &Projeto, nome: &str) -> Id<Prancha> {
    p.pranchas()
        .iter()
        .find(|(_, x)| x.nome == nome)
        .map(|(id, _)| id)
        .expect("prancha")
}

fn editar(p: &mut Projeto, id: Id<Prancha>) {
    p.transacao("editar", |tx| {
        cad2d::caderno::marcar_editada_na_transacao(tx, id)
    })
    .expect("editar");
}

fn textos_da_vista(p: &Projeto, vista: Id<modelo::DefinicaoDeVista>) -> Vec<String> {
    textos(&gerar_documentos_da_vista(p, vista, LimitesDaVista::default()).gerada)
}

fn vista_de(p: &Projeto, nome: &str) -> Id<modelo::DefinicaoDeVista> {
    p.vistas()
        .iter()
        .find(|(_, d)| d.nome == nome)
        .map(|(id, _)| id)
        .expect("vista")
}

/// S1: editar a prancha do caderno (planta ou planta de piso) não muda as etiquetas de cômodo dela,
/// nem logo depois da edição nem depois de regenerar o caderno (a prancha editada fica).
#[test]
fn s1_prancha_editada_mantem_etiquetas_do_caderno() {
    for nome in ["Planta - Térreo", "Planta de piso - Térreo"] {
        let mut casa = casa_d7::montar_casa_d7();
        let plano = gerar(&casa.projeto, &OpcoesDoCaderno::default());
        aplicar(&mut casa.projeto, &plano).expect("aplicar");
        let vista = vista_de(&casa.projeto, nome);
        let antes = textos_da_vista(&casa.projeto, vista);
        let id = prancha(&casa.projeto, nome);
        editar(&mut casa.projeto, id);
        let depois = textos_da_vista(&casa.projeto, vista);
        let plano2 = gerar(&casa.projeto, &OpcoesDoCaderno::default());
        aplicar(&mut casa.projeto, &plano2).expect("aplicar 2");
        let regen = textos_da_vista(&casa.projeto, vista);
        assert_eq!(
            depois, antes,
            "{nome}: a edição trocou as etiquetas de cômodo"
        );
        assert_eq!(
            regen, antes,
            "{nome}: a regeneração trocou as etiquetas da prancha editada"
        );
    }
}

fn parede(amb: Id<Ambiente>, a: (f64, f64), b: (f64, f64)) -> Parede {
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

/// Um trecho de parede: ponto inicial e final, em mm.
type Trecho = ((f64, f64), (f64, f64));

fn projeto_de(trechos: &[Trecho], janela: bool) -> (Projeto, Id<Nivel>) {
    let mut p = Projeto::novo("Teste");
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
                ids.push(tx.inserir(parede(amb, *a, *b)));
            }
            if janela {
                tx.inserir(Abertura {
                    parede: ids[0],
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
        .expect("projeto");
    (p, n)
}

/// S2: a vista que não cabe (prancha marcada NAO_CABE) continua pendência depois de a pessoa editar
/// a prancha: o PDF final segue recusado.
#[test]
fn s2_editar_prancha_que_nao_cabe_nao_libera_pdf_final() {
    let (mut p, _) = projeto_de(&[((0.0, 0.0), (600_000.0, 0.0))], false);
    let plano = gerar(&p, &OpcoesDoCaderno::default());
    aplicar(&mut p, &plano).expect("aplicar");
    assert!(pode_exportar_pdf_final(&p).is_err(), "antes: recusa");
    let marcadas: Vec<Id<Prancha>> = p
        .pranchas()
        .iter()
        .filter(|(_, x)| {
            x.carimbo
                .campos
                .contains_key(cad2d::caderno::CAMPO_NAO_CABE)
        })
        .map(|(id, _)| id)
        .collect();
    assert!(!marcadas.is_empty(), "há pranchas marcadas como não cabe");
    for id in &marcadas {
        editar(&mut p, *id);
    }
    assert!(
        pode_exportar_pdf_final(&p).is_err(),
        "a prancha editada com vista cortada liberou o PDF final: {:?}",
        pendencias(&p)
    );
}

/// R10 e S5: na casa-teste a 1:50, nenhuma etiqueta de cômodo do caderno sobrepõe texto de cota,
/// contra os textos reais dos blocos `*D` depois de `atualizar_cotas`. A única etiqueta sem lugar
/// que pode sobrar é a de abertura (sem versão reduzida), com aviso.
#[test]
fn r10_s5_etiquetas_do_caderno_sem_texto_de_cota_a_1_50() {
    use cad2d::vistas::{CodigoDeAviso, Escopo, EtiquetasDeComodo, ParametrosVista, gerar_planta};
    let casa = casa_d7::montar_casa_d7();
    for n in [casa.nivel_terreo, casa.nivel_superior] {
        let parametros = ParametrosVista {
            escala: 50.0,
            etiquetas: EtiquetasDeComodo::Caderno,
            ..ParametrosVista::default()
        };
        let vista = gerar_planta(&casa.projeto, Escopo::Nivel(Some(n)), &parametros);
        let sem_lugar: Vec<&String> = vista
            .avisos
            .iter()
            .filter(|a| a.codigo == CodigoDeAviso::EtiquetaSemLugar)
            .map(|a| &a.mensagem)
            .collect();
        // A linha de área tem versão reduzida: se ela não cabe, o aviso não pode citar área.
        assert!(
            sem_lugar.iter().all(|m| !m.contains("m²")),
            "linha de área sem lugar mesmo reduzida: {sem_lugar:?}"
        );
        let mut doc = vista.documento;
        cad2d::cotas::atualizar_cotas(&mut doc);
        // Textos reais das cotas (blocos *D) contra os textos de cômodo (nome, área, piso).
        let mut textos_de_cota: Vec<(String, [f64; 4])> = Vec::new();
        for e in &doc.modelo {
            if let Forma2D::Cota(c) = &e.forma
                && let Some(b) = doc.blocos.iter().find(|b| b.nome == c.nome_bloco)
            {
                for be in &b.entidades {
                    if let Forma2D::Texto(t) = &be.forma {
                        let caixa = cad2d::caderno::caixa_texto(
                            (t.posicao.x, t.posicao.y),
                            &t.valor,
                            t.altura,
                            0.0,
                        );
                        textos_de_cota.push((t.valor.clone(), caixa));
                    }
                }
            }
        }
        let sobre =
            |a: [f64; 4], b: [f64; 4]| a[0] < b[2] && a[2] > b[0] && a[1] < b[3] && a[3] > b[1];
        let mut colisoes = Vec::new();
        for e in &doc.modelo {
            if let Forma2D::Texto(t) = &e.forma {
                let caixa = cad2d::caderno::caixa_texto(
                    (t.posicao.x, t.posicao.y),
                    &t.valor,
                    t.altura,
                    0.0,
                );
                for (v, c) in &textos_de_cota {
                    if sobre(caixa, *c) {
                        colisoes.push(format!("{:?} x cota {v:?}", t.valor));
                    }
                }
            }
        }
        assert!(
            colisoes.is_empty(),
            "etiquetas sobre texto de cota a 1:50: {colisoes:?}"
        );
    }
}

fn a0_paisagem() -> modelo::FormatoDaPrancha {
    modelo::FormatoDaPrancha::Normalizado {
        serie: modelo::SerieDePapel::A0,
        orientacao: modelo::Orientacao::Paisagem,
    }
}

/// S4: o automático põe planta, corte, fachada, cobertura e forro entre 1:50 e 1:100, e a situação
/// entre 1:100 e 1:500 (decisão provisória do coordenador). Na casa-teste a situação não obriga mais
/// todas as pranchas a sair em A0.
#[test]
fn s4_faixas_por_tipo_de_vista_na_casa() {
    let casa = casa_d7::montar_casa_d7();
    let plano = gerar(&casa.projeto, &OpcoesDoCaderno::default());
    for v in &plano.vistas {
        let den = v.definicao.escala.denominador();
        let nome = v.definicao.nome.as_str();
        match v.definicao.tipo {
            modelo::TipoDaVista::Situacao => {
                assert!(
                    (100..=500).contains(&den),
                    "{nome}: 1:{den} fora de 1:100 a 1:500"
                )
            }
            modelo::TipoDaVista::Planta { .. }
            | modelo::TipoDaVista::Corte { .. }
            | modelo::TipoDaVista::Fachada { .. }
            | modelo::TipoDaVista::Cobertura
            | modelo::TipoDaVista::PlantaDeForro { .. } => {
                assert!(
                    (50..=100).contains(&den),
                    "{nome}: 1:{den} fora de 1:50 a 1:100"
                )
            }
            _ => {}
        }
    }
    assert_ne!(
        plano.pranchas[0].formato,
        a0_paisagem(),
        "a situação não pode obrigar A0"
    );
}

/// S4: um caderno.json antigo (sem `faixas_de_escala`) lê com as faixas padrão, sem erro.
#[test]
fn s4_caderno_json_antigo_le_as_faixas_padrao() {
    let dir = std::env::temp_dir().join(format!("caderno_s4_{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("pasta");
    let caminho = dir.join("caderno.json");
    std::fs::write(
        &caminho,
        r#"{"automatico": true, "escala_minima_denominador": 500}"#,
    )
    .expect("escrever");
    let opcoes = cad2d::caderno::carregar_opcoes(&caminho).expect("ler");
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(
        opcoes.faixas_de_escala,
        cad2d::caderno::FaixasDeEscala::default(),
        "as faixas padrão"
    );
    assert_eq!(opcoes.faixas_de_escala.planta.teto, 50);
}

fn cotas_da_planta(p: &Projeto, n: Id<Nivel>) -> Vec<modelo::Cota> {
    let v = cad2d::vistas::gerar_planta(
        p,
        cad2d::vistas::Escopo::Nivel(Some(n)),
        &cad2d::vistas::ParametrosVista {
            escala: 50.0,
            ..Default::default()
        },
    );
    v.documento
        .modelo
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Cota(c) => Some(c.clone()),
            _ => None,
        })
        .collect()
}

/// S3: planta em L: as cotas das faces da reentrância saem para o lado de fora do contorno (a linha
/// acima da face y = 5000 e à direita da face x = 5000), e não dentro da casa.
#[test]
fn s3_planta_em_l_cotas_da_reentrancia_saem_por_fora() {
    let (p, n) = projeto_de(
        &[
            ((0.0, 0.0), (20000.0, 0.0)),
            ((20000.0, 0.0), (20000.0, 5000.0)),
            ((20000.0, 5000.0), (5000.0, 5000.0)),
            ((5000.0, 5000.0), (5000.0, 20000.0)),
            ((5000.0, 20000.0), (0.0, 20000.0)),
            ((0.0, 20000.0), (0.0, 0.0)),
        ],
        false,
    );
    let mut conferidas = 0;
    for c in cotas_da_planta(&p, n) {
        let horizontal = (c.ponto13.y - c.ponto14.y).abs() < 1e-6;
        // Face y = 5000 (x de 5000 a 20000): as faces em 4925 e 5075. A linha fica acima (y > 5075).
        let na_face_y = horizontal
            && (4900.0..=5100.0).contains(&c.ponto13.y)
            && c.ponto13.x.min(c.ponto14.x) >= 4900.0;
        if na_face_y {
            conferidas += 1;
            assert!(
                c.ponto_definicao.y > 5075.0,
                "cota da face y=5000 dentro da casa: y={}",
                c.ponto_definicao.y
            );
        }
        // Face x = 5000 (y de 5000 a 20000). A linha fica à direita (x > 5075).
        let na_face_x = !horizontal
            && (4900.0..=5100.0).contains(&c.ponto13.x)
            && c.ponto13.y.min(c.ponto14.y) >= 4900.0;
        if na_face_x {
            conferidas += 1;
            assert!(
                c.ponto_definicao.x > 5075.0,
                "cota da face x=5000 dentro da casa: x={}",
                c.ponto_definicao.x
            );
        }
    }
    assert!(
        conferidas >= 4,
        "cotas das faces da reentrância: {conferidas}"
    );
}

/// S3: planta em U (reentrância aberta para cima): as cotas do fundo da reentrância (face em y = 3000,
/// faces em 2925 e 3075) saem para cima, dentro da reentrância, que é o lado de fora.
#[test]
fn s3_planta_em_u_cotas_da_reentrancia_saem_por_fora() {
    let (p, n) = projeto_de(
        &[
            ((0.0, 0.0), (12000.0, 0.0)),
            ((12000.0, 0.0), (12000.0, 10000.0)),
            ((12000.0, 10000.0), (9000.0, 10000.0)),
            ((9000.0, 10000.0), (9000.0, 3000.0)),
            ((9000.0, 3000.0), (3000.0, 3000.0)),
            ((3000.0, 3000.0), (3000.0, 10000.0)),
            ((3000.0, 10000.0), (0.0, 10000.0)),
            ((0.0, 10000.0), (0.0, 0.0)),
        ],
        false,
    );
    let mut conferidas = 0;
    for c in cotas_da_planta(&p, n) {
        let horizontal = (c.ponto13.y - c.ponto14.y).abs() < 1e-6;
        let no_fundo = horizontal
            && (2900.0..=3100.0).contains(&c.ponto13.y)
            && c.ponto13.x.min(c.ponto14.x) >= 2900.0
            && c.ponto13.x.max(c.ponto14.x) <= 9100.0;
        if no_fundo {
            conferidas += 1;
            assert!(
                c.ponto_definicao.y > 3075.0,
                "cota do fundo da reentrância dentro da casa: y={}",
                c.ponto_definicao.y
            );
        }
    }
    assert!(
        conferidas >= 2,
        "cotas do fundo da reentrância: {conferidas}"
    );
}

/// R9 e S5: os avisos das vistas (a cota de vão livre que não sai, a etiqueta sem lugar a 1:50) chegam
/// ao plano do caderno e ao resultado da aplicação, não só à vista.
#[test]
fn r9_s5_avisos_das_vistas_chegam_ao_plano_e_ao_resultado() {
    let mut casa = casa_d7::montar_casa_d7();
    let plano = gerar(&casa.projeto, &OpcoesDoCaderno::default());
    assert!(
        plano
            .avisos
            .iter()
            .any(|a| a.contains("vão livre não saiu")),
        "cota de vão livre que não saiu, no plano: {:?}",
        plano.avisos
    );
    assert!(
        plano
            .avisos
            .iter()
            .any(|a| a.contains("não coube a até 30 mm")),
        "etiqueta sem lugar, no plano: {:?}",
        plano.avisos
    );
    let res = aplicar(&mut casa.projeto, &plano).expect("aplicar");
    assert!(
        res.avisos.iter().any(|a| a.contains("vão livre não saiu")),
        "o resultado da aplicação leva o aviso de vão livre"
    );
}

/// Textos com a forma de código de abertura (J1, P2): antes do PR a planta da tela não os levava.
fn tem_codigo_de_abertura(textos: &[String]) -> bool {
    textos.iter().any(|x| {
        (x.starts_with('J') || x.starts_with('P'))
            && x.chars().nth(1).is_some_and(|c| c.is_ascii_digit())
    })
}

/// S6: a planta padrão (tela e marcenaria, sem o caderno) não leva código de abertura (J1, P1).
#[test]
fn s6_planta_padrao_sem_codigo_de_abertura() {
    let (p, n) = projeto_de(
        &[
            ((0.0, 0.0), (6000.0, 0.0)),
            ((6000.0, 0.0), (6000.0, 4000.0)),
            ((6000.0, 4000.0), (0.0, 4000.0)),
            ((0.0, 4000.0), (0.0, 0.0)),
        ],
        true,
    );
    let v = cad2d::vistas::gerar_planta(
        &p,
        cad2d::vistas::Escopo::Nivel(Some(n)),
        &cad2d::vistas::ParametrosVista::default(),
    );
    let t = textos(&v.documento);
    assert!(
        !tem_codigo_de_abertura(&t),
        "código de abertura na planta padrão: {t:?}"
    );
}

/// S6: na planta padrão (com a cota de vão livre), nenhum texto do desenho sobrepõe o texto real de
/// uma cota (os textos dos blocos `*D`, depois de `atualizar_cotas`), na casa-teste.
#[test]
fn s6_nome_do_ambiente_nao_sobrepoe_texto_de_cota() {
    let casa = casa_d7::montar_casa_d7();
    for n in [casa.nivel_terreo, casa.nivel_superior] {
        let vista = cad2d::vistas::gerar_planta(
            &casa.projeto,
            cad2d::vistas::Escopo::Nivel(Some(n)),
            &cad2d::vistas::ParametrosVista::default(),
        );
        let avisos: Vec<String> = vista.avisos.iter().map(|a| a.mensagem.clone()).collect();
        let mut doc = vista.documento;
        cad2d::cotas::atualizar_cotas(&mut doc);
        let mut etiquetas: Vec<(String, [f64; 4])> = Vec::new();
        for e in &doc.modelo {
            if let Forma2D::Texto(t) = &e.forma {
                let caixa = cad2d::caderno::caixa_texto(
                    (t.posicao.x, t.posicao.y),
                    &t.valor,
                    t.altura,
                    0.0,
                );
                etiquetas.push((t.valor.clone(), caixa));
            }
        }
        let mut textos_de_cota: Vec<(String, [f64; 4])> = Vec::new();
        for e in &doc.modelo {
            if let Forma2D::Cota(c) = &e.forma
                && let Some(b) = doc.blocos.iter().find(|b| b.nome == c.nome_bloco)
            {
                for be in &b.entidades {
                    match &be.forma {
                        Forma2D::Texto(t) => textos_de_cota.push((
                            t.valor.clone(),
                            cad2d::caderno::caixa_texto(
                                (t.posicao.x, t.posicao.y),
                                &t.valor,
                                t.altura,
                                0.0,
                            ),
                        )),
                        Forma2D::TextoMultilinha(t) => textos_de_cota.push((
                            t.valor.clone(),
                            cad2d::caderno::caixa_texto(
                                (c.ponto_texto.x, c.ponto_texto.y),
                                &t.valor,
                                t.altura,
                                0.0,
                            ),
                        )),
                        _ => {}
                    }
                }
            }
        }
        let sobre =
            |a: [f64; 4], b: [f64; 4]| a[0] < b[2] && a[2] > b[0] && a[1] < b[3] && a[3] > b[1];
        // Sobreposição só é aceita se o próprio plano avisa que a etiqueta não coube (S5).
        let mut colisoes = Vec::new();
        for (nome, e) in &etiquetas {
            let avisada = avisos
                .iter()
                .any(|m| m.contains(&format!("\"{nome}\"")) && m.contains("não coube"));
            for (v, c) in &textos_de_cota {
                if sobre(*e, *c) && !avisada {
                    colisoes.push(format!("{nome:?} x cota {v:?}"));
                }
            }
        }
        assert!(
            colisoes.is_empty(),
            "texto do desenho sobre texto de cota, sem aviso: {colisoes:?}"
        );
    }
}

/// Casa de um cômodo de 400 x 400 mm (o contorno do cômodo, 75 mm dentro das paredes). Com as
/// etiquetas do caderno (área, N.A. e piso numa linha só) não cabem no cômodo: a etiqueta sai por
/// uma chamada, para fora da casa, e aumenta a caixa da vista. Com as da tela (só o nome), não.
fn casa_de_um_comodo() -> (Projeto, Id<Nivel>) {
    let mut p = Projeto::novo("Teste S7");
    let (n, _) = p
        .transacao("casa S7", |tx| {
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
            for (a, b) in [
                ((0.0, 0.0), (400.0, 0.0)),
                ((400.0, 0.0), (400.0, 400.0)),
                ((400.0, 400.0), (0.0, 400.0)),
                ((0.0, 400.0), (0.0, 0.0)),
            ] {
                tx.inserir(parede(amb, a, b));
            }
            tx.inserir(Comodo {
                nome: "Sala".into(),
                nivel: n,
                ambiente: Some(amb),
                contorno: vec![
                    PontoPlanta::novo(75.0, 75.0),
                    PontoPlanta::novo(325.0, 75.0),
                    PontoPlanta::novo(325.0, 325.0),
                    PontoPlanta::novo(75.0, 325.0),
                ],
                pe_direito: None,
                etiquetas: vec![],
                medidas_travadas: Vec::new(),
            });
            Ok(n)
        })
        .expect("projeto");
    (p, n)
}

/// S7: a janela de cada vista do caderno mira o centro da caixa que a prancha desenha (com as
/// etiquetas do caderno). Num cômodo pequeno, a etiqueta do caderno passa do contorno e muda a caixa:
/// a janela antiga, medida com as etiquetas da tela, ficava deslocada.
#[test]
fn s7_janela_mira_a_caixa_com_a_etiqueta_do_caderno() {
    use cad2d::caderno::caixa_do_documento;
    let (mut p, _) = casa_de_um_comodo();
    let plano = gerar(&p, &OpcoesDoCaderno::default());
    aplicar(&mut p, &plano).expect("aplicar");
    let mut conferidas = 0;
    for vp in &plano.vistas {
        let vista = vista_de(&p, &vp.definicao.nome);
        // A caixa que a prancha do caderno desenha: as etiquetas do caderno já estão na prancha.
        let caixa = caixa_do_documento(
            &gerar_documentos_da_vista(&p, vista, LimitesDaVista::default()).gerada,
        )
        .expect("caixa da vista");
        let centro = ((caixa[0] + caixa[2]) / 2.0, (caixa[1] + caixa[3]) / 2.0);
        let mut janelas = Vec::new();
        for (_, d) in p.desenhos().iter() {
            for f in &d.documento.folhas {
                for e in &f.entidades {
                    if let Forma2D::Janela(j) = &e.forma
                        && j.vista == Some(vista)
                    {
                        janelas.push(j.centro_vista);
                    }
                }
            }
        }
        assert_eq!(janelas.len(), 1, "uma janela para {:?}", vp.definicao.nome);
        let j = &janelas[0];
        assert!(
            (j.x - centro.0).abs() < 1e-6 && (j.y - centro.1).abs() < 1e-6,
            "{:?} ({:?}): janela em ({}, {}), caixa centrada em {centro:?}",
            vp.definicao.nome,
            vp.etiquetas,
            j.x,
            j.y
        );
        conferidas += 1;
    }
    assert!(conferidas >= 2, "vistas conferidas: {conferidas}");
}

/// Casa térrea de 6 x 6 m com uma janela de 1200 mm na parede de baixo (no sentido do X), e a escada
/// dada do Térreo ao Superior (um pavimento a mais, sem paredes). Com a janela, o BB é o corte dela e
/// o AA é o que passa pela escada.
fn casa_com_escada(caminho: modelo::CaminhoDaEscada) -> Projeto {
    let (mut p, n) = projeto_de(
        &[
            ((0.0, 0.0), (6000.0, 0.0)),
            ((6000.0, 0.0), (6000.0, 6000.0)),
            ((6000.0, 6000.0), (0.0, 6000.0)),
            ((0.0, 6000.0), (0.0, 0.0)),
        ],
        true,
    );
    p.transacao("escada", |tx| {
        let superior = tx.inserir(Nivel {
            nome: "Superior".into(),
            elevacao: 3000.0,
            pe_direito: 2800.0,
            ordem: 1,
            etiquetas: vec![],
        });
        tx.inserir(modelo::Escada {
            nivel_saida: n,
            nivel_chegada: superior,
            caminho,
            largura: 1000.0,
            degraus: 10,
            tipo: modelo::TipoDeEscada::Escada,
            fase: Fase::Existente,
            etiquetas: vec![],
        });
        Ok(())
    })
    .expect("escada");
    p
}

/// Os extremos (de, ate) do corte AA do Térreo (o caderno põe o nome do nível quando há mais de um).
fn corte_aa(p: &Projeto) -> (PontoPlanta, PontoPlanta) {
    let plano = gerar(p, &OpcoesDoCaderno::default());
    plano
        .vistas
        .iter()
        .find_map(|v| match &v.definicao.tipo {
            modelo::TipoDaVista::Corte { de, ate, .. } if v.definicao.nome == "Corte AA" => {
                Some((*de, *ate))
            }
            _ => None,
        })
        .expect("Corte AA")
}

/// R13: escada reta de 1000 mm de largura, de (1000, 1000) a (1000, 5000): o corte que passa pela
/// escada corre ao longo dela (em Y), pelo meio da largura (x = 1000), e atravessa a escada inteira.
/// Antes, o AA era horizontal, no centro dos vértices (y = 3000), e de través.
#[test]
fn r13_corte_da_escada_reta_corre_ao_longo_do_lance() {
    let p = casa_com_escada(modelo::CaminhoDaEscada::Reta {
        inicio: PontoPlanta::novo(1000.0, 1000.0),
        fim: PontoPlanta::novo(1000.0, 5000.0),
    });
    let (de, ate) = corte_aa(&p);
    assert!(
        (de.x - 1000.0).abs() < 1e-6 && (ate.x - 1000.0).abs() < 1e-6,
        "o AA corre em Y, pelo eixo da escada (x = 1000): {de:?} {ate:?}"
    );
    assert!(
        de.y.min(ate.y) <= 1000.0 && de.y.max(ate.y) >= 5000.0,
        "o AA atravessa a escada inteira: {de:?} {ate:?}"
    );
}

/// R13: escada em L. Os lances são (1000, 1000)-(1000, 4500), de 3500 mm, e (1500, 5000)-(4000, 5000),
/// de 2500 mm. O corte segue o lance mais longo (o de Y, em x = 1000). A média dos vértices, (2000,
/// 3667), cai no vão entre os lances: o corte antigo era horizontal e não pegava degrau nenhum.
#[test]
fn r13_corte_da_escada_em_l_segue_o_lance_mais_longo() {
    let p = casa_com_escada(modelo::CaminhoDaEscada::EmL {
        inicio: PontoPlanta::novo(1000.0, 1000.0),
        canto: PontoPlanta::novo(1000.0, 5000.0),
        fim: PontoPlanta::novo(4000.0, 5000.0),
        patamar: 1000.0,
    });
    let (de, ate) = corte_aa(&p);
    assert!(
        (de.x - 1000.0).abs() < 1e-6 && (ate.x - 1000.0).abs() < 1e-6,
        "o AA segue o lance mais longo (x = 1000), não a média dos vértices: {de:?} {ate:?}"
    );
}
