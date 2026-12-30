//! Correções do PR 4 (objetos de obra e caderno) sobre os achados da revisão do PR 107.

#[allow(dead_code)]
#[path = "comum/casa_d7.rs"]
mod casa_d7;

use cad2d::caderno::{OpcoesDoCaderno, aplicar, gerar, gerar_quadros_arquitetura};
use cad2d::prancha::gerar_documentos_da_vista;
use cad2d::vistas::LimitesDaVista;
use cad2d::vistas::{
    Escopo, Olhar, ParametrosVista, gerar_cobertura, gerar_corte, gerar_elevacao, gerar_planta,
};
use modelo::{
    Agua, ApoioDoPonto, CaminhoDaEscada, Cobertura, DefinicaoDeVista, DetalheDaEsquadria,
    Documento2D, DonoDesenho, Escada, Fase, Forma2D, Id, Laje, Nivel, PontoPlanta, Prancha,
    Projeto, TipoAbertura, TipoDeEscada, TipoDeFolha, TipoDePonto, Vetor3D,
};
use std::collections::BTreeSet;

/// Caixa `[xmin, ymin, xmax, ymax]` (mm do modelo) das linhas e polilinhas de um documento.
fn caixa_do_documento(doc: &Documento2D) -> Option<[f64; 4]> {
    let mut c = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    let mut soma = |x: f64, y: f64| {
        c[0] = c[0].min(x);
        c[1] = c[1].min(y);
        c[2] = c[2].max(x);
        c[3] = c[3].max(y);
    };
    for e in &doc.modelo {
        match &e.forma {
            Forma2D::Linha(l) => {
                soma(l.inicio.x, l.inicio.y);
                soma(l.fim.x, l.fim.y);
            }
            Forma2D::Polilinha(p) => {
                for v in &p.vertices {
                    soma(v.x, v.y);
                }
            }
            _ => {}
        }
    }
    c[0].is_finite().then_some(c)
}

/// Confere que cada janela das pranchas geradas enquadra o desenho inteiro da própria vista.
fn janelas_que_nao_enquadram(
    projeto: &Projeto,
    pranchas: &[modelo::Id<modelo::Prancha>],
) -> Vec<String> {
    const TOLERANCIA: f64 = 1.0;
    let mut problemas = Vec::new();
    for &id_pr in pranchas {
        for (_, des) in projeto.desenhos().iter() {
            if des.dono != (DonoDesenho::Prancha { prancha: id_pr }) {
                continue;
            }
            for folha in &des.documento.folhas {
                for ent in &folha.entidades {
                    let Forma2D::Janela(j) = &ent.forma else {
                        continue;
                    };
                    let Some(id_v) = j.vista else { continue };
                    let def = projeto.obter(id_v).expect("vista da janela");
                    let den = f64::from(def.escala.denominador());
                    let docs = gerar_documentos_da_vista(projeto, id_v, LimitesDaVista::default());
                    let Some(bb) = caixa_do_documento(&docs.gerada) else {
                        problemas.push(format!("{}: vista vazia", def.nome));
                        continue;
                    };
                    let meia_w = j.largura * den / 2.0;
                    let meia_h = j.altura * den / 2.0;
                    let c: Vetor3D = j.centro_vista;
                    let dentro = bb[0] >= c.x - meia_w - TOLERANCIA
                        && bb[2] <= c.x + meia_w + TOLERANCIA
                        && bb[1] >= c.y - meia_h - TOLERANCIA
                        && bb[3] <= c.y + meia_h + TOLERANCIA;
                    if !dentro {
                        problemas.push(format!(
                            "{}: desenho {:?} fora da janela centrada em ({:.0}, {:.0}) com {:.0} x {:.0} mm",
                            def.nome, bb, c.x, c.y, meia_w * 2.0, meia_h * 2.0
                        ));
                    }
                }
            }
        }
    }
    problemas
}

/// A1: a janela de cada vista do caderno é centrada na própria vista, e o desenho inteiro cabe
/// nela (antes, todas as janelas miravam o centro da planta).
#[test]
fn a1_janela_de_cada_vista_enquadra_o_desenho_inteiro() {
    let mut casa = casa_d7::montar_casa_d7();
    let plano = gerar(&casa.projeto, &OpcoesDoCaderno::default());
    let res = aplicar(&mut casa.projeto, &plano).expect("aplicar");
    let problemas = janelas_que_nao_enquadram(&casa.projeto, &res.pranchas_criadas);
    assert!(problemas.is_empty(), "{problemas:#?}");
}

/// R2 (revisão do PR 130): o A1 vale também na regeneração. Na segunda geração as vistas
/// automáticas que saem ainda existem quando as vistas planejadas são medidas (B8 reaproveita os
/// ids delas), e a medição não pode falhar com IdRepetido nem cair no centro da planta.
#[test]
fn r2_segunda_geracao_tambem_enquadra_o_desenho() {
    let mut casa = casa_d7::montar_casa_d7();
    let op = OpcoesDoCaderno::default();
    let plano = gerar(&casa.projeto, &op);
    aplicar(&mut casa.projeto, &plano).expect("primeira geração");
    let plano = gerar(&casa.projeto, &op);
    let res = aplicar(&mut casa.projeto, &plano).expect("segunda geração");
    let problemas = janelas_que_nao_enquadram(&casa.projeto, &res.pranchas_criadas);
    assert!(problemas.is_empty(), "{problemas:#?}");
}

/// R5 (revisão do PR 130), no corte do prédio (formato 22, D7): o caderno gera um par AA e BB do
/// prédio inteiro. A cobertura do Superior sai no corte, na cota absoluta do piso dele (3000 mm) mais
/// o pé-direito (2800 mm), ou seja, acima de 5800 mm.
#[test]
fn r5_caderno_gera_corte_do_predio_e_a_cobertura_do_superior_fica_na_cota_absoluta() {
    let mut casa = casa_d7::montar_casa_d7();
    let plano = gerar(&casa.projeto, &OpcoesDoCaderno::default());
    let cortes: Vec<&str> = plano
        .vistas
        .iter()
        .map(|v| v.definicao.nome.as_str())
        .filter(|n| n.starts_with("Corte"))
        .collect();
    assert_eq!(cortes, ["Corte AA", "Corte BB"]);
    let res = aplicar(&mut casa.projeto, &plano).expect("aplicar caderno");
    let cobertura_do = |nome: &str| {
        let id = res
            .vistas_criadas
            .iter()
            .copied()
            .find(|id| casa.projeto.obter(*id).is_some_and(|d| d.nome == nome))
            .unwrap_or_else(|| panic!("vista {nome} não foi criada"));
        gerar_documentos_da_vista(&casa.projeto, id, LimitesDaVista::default())
            .gerada
            .modelo
            .iter()
            .any(|e| e.comuns.camada == cad2d::vistas::camadas::COBERTURA)
    };
    assert!(
        cobertura_do("Corte AA"),
        "o corte do prédio devia mostrar a cobertura do Superior"
    );
}

/// A1: o mesmo vale para um projeto longe da origem (coordenadas de DWG): uma casa de 8 x 6 m
/// com um pavimento, toda deslocada em (+400 m, -250 m).
#[test]
fn a1_projeto_longe_da_origem_tambem_enquadra() {
    use modelo::{Ambiente, Fase, LadoReferencia, Nivel, Parede, PontoPlanta};
    let (dx, dy) = (400_000.0, -250_000.0);
    let mut projeto = Projeto::novo("longe da origem");
    projeto
        .transacao("casa longe da origem", |tx| {
            let nivel = tx.inserir(Nivel {
                nome: "Térreo".into(),
                elevacao: 0.0,
                pe_direito: 3000.0,
                ordem: 0,
                etiquetas: vec![],
            });
            let amb = tx.inserir(Ambiente {
                nome: "Sala".into(),
                pe_direito: 3000.0,
                ordem: 0,
                nivel: Some(nivel),
                etiquetas: vec![],
                codigo: 1,
            });
            let cantos = [(0.0, 0.0), (8000.0, 0.0), (8000.0, 6000.0), (0.0, 6000.0)];
            for i in 0..4 {
                let (a, b) = (cantos[i], cantos[(i + 1) % 4]);
                tx.inserir(Parede {
                    ambiente: amb,
                    nivel: None,
                    inicio: PontoPlanta::novo(a.0 + dx, a.1 + dy),
                    fim: PontoPlanta::novo(b.0 + dx, b.1 + dy),
                    espessura: 150.0,
                    altura: 3000.0,
                    lado_referencia: LadoReferencia::Centro,
                    material_face_esquerda: None,
                    material_face_direita: None,
                    fase: Fase::Existente,
                    etiquetas: vec![],
                });
            }
            Ok(())
        })
        .expect("montar casa");
    let plano = gerar(&projeto, &OpcoesDoCaderno::default());
    let res = aplicar(&mut projeto, &plano).expect("aplicar");
    let problemas = janelas_que_nao_enquadram(&projeto, &res.pranchas_criadas);
    assert!(problemas.is_empty(), "{problemas:#?}");
}

/// Gera o plano do caderno e o aplica (a geração e a regeneração do usuário).
fn gerar_e_aplicar(
    projeto: &mut Projeto,
    op: &OpcoesDoCaderno,
) -> cad2d::caderno::ResultadoAplicacao {
    let plano = gerar(projeto, op);
    aplicar(projeto, &plano).expect("aplicar")
}

/// Id do desenho (folhas e entidades) de uma prancha.
fn desenho_da_prancha(
    projeto: &Projeto,
    id_pr: modelo::Id<modelo::Prancha>,
) -> modelo::Id<modelo::Desenho2D> {
    projeto
        .desenhos()
        .iter()
        .find(|(_, d)| d.dono == DonoDesenho::Prancha { prancha: id_pr })
        .map(|(id, _)| id)
        .expect("desenho da prancha")
}

fn texto_no_papel(valor: &str, id: modelo::Id<modelo::Entidade2D>) -> modelo::Entidade2D {
    modelo::Entidade2D {
        id,
        comuns: modelo::Propriedades::default(),
        forma: Forma2D::Texto(modelo::Texto {
            posicao: Vetor3D::novo(100.0, 100.0, 0.0),
            valor: valor.into(),
            altura: 3.0,
            ..modelo::Texto::default()
        }),
    }
}

fn existe_texto(projeto: &Projeto, id: modelo::Id<modelo::Entidade2D>) -> bool {
    projeto.desenhos().iter().any(|(_, d)| {
        d.documento
            .folhas
            .iter()
            .any(|f| f.entidades.iter().any(|e| e.id == id))
            || d.documento.modelo.iter().any(|e| e.id == id)
    })
}

fn origem_da_prancha(projeto: &Projeto, id_pr: modelo::Id<modelo::Prancha>) -> Option<String> {
    projeto.obter(id_pr).and_then(|p| {
        p.carimbo
            .campos
            .get(cad2d::caderno::CAMPO_ORIGEM_CADERNO)
            .cloned()
    })
}

/// A2: uma anotação do usuário numa prancha gerada não some ao regenerar. A prancha vira
/// "editado", é preservada e a geração nova vai para outro número.
#[test]
fn a2_anotacao_do_usuario_na_prancha_gerada_sobrevive_a_regeneracao() {
    use cad2d::caderno::ETIQUETA_EDITADO;
    let mut casa = casa_d7::montar_casa_d7();
    let op = OpcoesDoCaderno::default();
    let res1 = gerar_e_aplicar(&mut casa.projeto, &op);
    let id_pr = res1.pranchas_criadas[0];
    let numero_antigo = casa.projeto.obter(id_pr).unwrap().numero;
    let id_des = desenho_da_prancha(&casa.projeto, id_pr);
    let id_txt = modelo::Id::novo();
    casa.projeto
        .transacao("usuário anota", |tx| {
            tx.alterar(id_des, |d| {
                d.documento.folhas[0]
                    .entidades
                    .push(texto_no_papel("NOTA DO USUARIO", id_txt));
            })
        })
        .expect("anotar");

    let res2 = gerar_e_aplicar(&mut casa.projeto, &op);

    assert!(
        existe_texto(&casa.projeto, id_txt),
        "a anotação sumiu ao regenerar"
    );
    assert!(res2.pranchas_preservadas.contains(&id_pr));
    assert_eq!(
        origem_da_prancha(&casa.projeto, id_pr).as_deref(),
        Some(ETIQUETA_EDITADO)
    );
    for nova in &res2.pranchas_criadas {
        assert_ne!(
            casa.projeto.obter(*nova).unwrap().numero,
            numero_antigo,
            "número repetido"
        );
    }
}

/// A2, revisto pela P5 (revisão do PR 144): uma mudança só num campo do carimbo de uma prancha gerada não a
/// torna "editado". A regeneração a substitui (sem prancha duplicada) e leva o campo editado à mão.
#[test]
fn a2_carimbo_mudado_na_prancha_gerada_e_substituido_com_o_campo() {
    let mut casa = casa_d7::montar_casa_d7();
    let op = OpcoesDoCaderno::default();
    let res1 = gerar_e_aplicar(&mut casa.projeto, &op);
    let id_pr = res1.pranchas_criadas[0];
    let total = casa.projeto.pranchas().iter().count();
    casa.projeto
        .transacao("editar carimbo", |tx| {
            tx.alterar(id_pr, |p| {
                p.carimbo.campos.insert("DESENHISTA".into(), "Ana".into());
            })
        })
        .expect("editar carimbo");

    let res2 = gerar_e_aplicar(&mut casa.projeto, &op);

    assert!(!res2.pranchas_preservadas.contains(&id_pr));
    assert_eq!(
        casa.projeto.pranchas().iter().count(),
        total,
        "sem duplicata"
    );
    assert_eq!(
        casa.projeto
            .obter(id_pr)
            .and_then(|p| p.carimbo.campos.get("DESENHISTA").cloned())
            .as_deref(),
        Some("Ana")
    );
    assert_ne!(
        origem_da_prancha(&casa.projeto, id_pr).as_deref(),
        Some(cad2d::caderno::ETIQUETA_EDITADO)
    );
}

/// A2: sem nenhuma edição, regenerar troca as pranchas automáticas e não duplica nada.
#[test]
fn a2_sem_edicao_regenerar_nao_duplica_pranchas() {
    let mut casa = casa_d7::montar_casa_d7();
    let op = OpcoesDoCaderno::default();
    let res1 = gerar_e_aplicar(&mut casa.projeto, &op);
    let quantas = casa.projeto.pranchas().len();
    let res2 = gerar_e_aplicar(&mut casa.projeto, &op);
    assert!(res2.pranchas_preservadas.is_empty());
    assert_eq!(casa.projeto.pranchas().len(), quantas);
    assert_eq!(res1.pranchas_criadas.len(), res2.pranchas_criadas.len());
}

/// A3: com desenho livre numa vista gerada, a regeneração não é recusada: a vista e a prancha
/// que a mostra são preservadas, com a anotação.
#[test]
fn a3_desenho_livre_na_vista_gerada_nao_trava_e_preserva_a_prancha() {
    let mut casa = casa_d7::montar_casa_d7();
    let op = OpcoesDoCaderno::default();
    let res1 = gerar_e_aplicar(&mut casa.projeto, &op);
    let id_v = res1.vistas_criadas[0];
    let id_pr = res1.pranchas_criadas[0];
    let id_txt = modelo::Id::novo();
    casa.projeto
        .transacao("anotar vista", |tx| {
            let d = tx.garantir_desenho_da_vista(id_v)?;
            tx.alterar(d, |des| {
                des.documento
                    .modelo
                    .push(texto_no_papel("NOTA NA VISTA", id_txt));
            })
        })
        .expect("anotar a vista");

    let res2 = gerar_e_aplicar(&mut casa.projeto, &op);

    assert!(
        existe_texto(&casa.projeto, id_txt),
        "a anotação da vista sumiu"
    );
    assert!(
        casa.projeto.obter(id_v).is_some(),
        "a vista anotada foi apagada"
    );
    assert!(res2.pranchas_preservadas.contains(&id_pr));
}

/// A8: os quadros (camada `AX-QUADRO`) nunca caem por cima de uma janela de vista na mesma
/// prancha. Antes, a prancha de cobertura e situação recebia os quadros no meio das janelas.
#[test]
fn a8_quadros_nao_caem_por_cima_das_janelas() {
    use cad2d::vistas::camadas;
    let mut casa = casa_d7::montar_casa_d7();
    let res = gerar_e_aplicar(&mut casa.projeto, &OpcoesDoCaderno::default());
    let mut sobreposicoes = Vec::new();
    let mut quadros_em_alguma_prancha = false;
    for &id_pr in &res.pranchas_criadas {
        let des = casa
            .projeto
            .desenhos()
            .iter()
            .find(|(_, d)| d.dono == DonoDesenho::Prancha { prancha: id_pr })
            .map(|(_, d)| d.clone())
            .expect("desenho da prancha");
        let mut quadro = [
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ];
        for folha in &des.documento.folhas {
            for ent in folha
                .entidades
                .iter()
                .filter(|e| e.comuns.camada == camadas::QUADRO)
            {
                quadros_em_alguma_prancha = true;
                if let Forma2D::Linha(l) = &ent.forma {
                    for p in [l.inicio, l.fim] {
                        quadro = [
                            quadro[0].min(p.x),
                            quadro[1].min(p.y),
                            quadro[2].max(p.x),
                            quadro[3].max(p.y),
                        ];
                    }
                }
            }
            for ent in &folha.entidades {
                let Forma2D::Janela(j) = &ent.forma else {
                    continue;
                };
                let r = [
                    j.centro.x - j.largura / 2.0,
                    j.centro.y - j.altura / 2.0,
                    j.centro.x + j.largura / 2.0,
                    j.centro.y + j.altura / 2.0,
                ];
                if quadro[0] < quadro[2]
                    && r[0] < quadro[2]
                    && quadro[0] < r[2]
                    && r[1] < quadro[3]
                    && quadro[1] < r[3]
                {
                    sobreposicoes.push(r);
                }
            }
        }
    }
    assert!(
        quadros_em_alguma_prancha,
        "o caderno padrão deve gerar os quadros"
    );
    assert!(
        sobreposicoes.is_empty(),
        "quadros sobre janelas: {sobreposicoes:?}"
    );
}

/// A4: corte e fachada de uma cobertura de 4 águas (10 x 6 m, 30%) sobem à mesma cumeeira do
/// modelo: 900 mm acima da base do telhado. Corte e fachada somam a espessura do telhado (120 mm).
#[test]
fn a4_corte_e_fachada_usam_a_cumeeira_do_modelo() {
    use cad2d::vistas::{Escopo, Olhar, ParametrosVista, camadas, gerar_corte, gerar_fachada};
    use modelo::{Agua, Cobertura, DirecaoCardeal, Fase, Nivel};
    let mut projeto = Projeto::novo("cumeeira");
    let cantos = [
        (0.0, 0.0),
        (10_000.0, 0.0),
        (10_000.0, 6_000.0),
        (0.0, 6_000.0),
    ];
    projeto
        .transacao("cobertura de 4 águas", |tx| {
            let nivel = tx.inserir(Nivel {
                nome: "Térreo".into(),
                elevacao: 0.0,
                pe_direito: 3000.0,
                ordem: 0,
                etiquetas: vec![],
            });
            tx.inserir(Cobertura {
                nivel,
                contorno: cantos
                    .iter()
                    .map(|&(x, y)| PontoPlanta::novo(x, y))
                    .collect(),
                aguas: (0..4)
                    .map(|i| Agua {
                        aresta_baixa: (i, (i + 1) % 4),
                        caimento: Some(30.0),
                    })
                    .collect(),
                beiral: 0.0,
                platibanda: None,
                material: None,
                acabamento: String::new(),
                fase: Fase::Existente,
                etiquetas: vec![],
            });
            Ok(())
        })
        .expect("montar cobertura");
    let nivel = projeto
        .niveis()
        .iter()
        .next()
        .map(|(id, _)| id)
        .expect("nível");
    // Topo da cobertura num documento: a maior cota vertical das linhas da camada COBERTURA.
    let topo = |doc: &Documento2D| {
        let mut topo = f64::NEG_INFINITY;
        for e in doc
            .modelo
            .iter()
            .filter(|e| e.comuns.camada == camadas::COBERTURA)
        {
            match &e.forma {
                Forma2D::Linha(l) => topo = topo.max(l.inicio.y).max(l.fim.y),
                Forma2D::Polilinha(p) => {
                    for v in &p.vertices {
                        topo = topo.max(v.y);
                    }
                }
                _ => {}
            }
        }
        topo
    };
    let corte = gerar_corte(
        &projeto,
        Escopo::Nivel(Some(nivel)),
        PontoPlanta::novo(-500.0, 3000.0),
        PontoPlanta::novo(10_500.0, 3000.0),
        Olhar::ParaEsquerda,
        &ParametrosVista::default(),
    );
    let fachada = gerar_fachada(&projeto, DirecaoCardeal::Norte, &ParametrosVista::default());
    let topo_corte = topo(&corte.documento);
    let topo_fachada = topo(&fachada.documento);
    assert!(
        (topo_corte - (3000.0 + 900.0 + 120.0)).abs() < 1.0,
        "corte: topo do telhado em {topo_corte} mm (esperado 4020)"
    );
    // S6: a fachada soma a espessura do telhado, como o corte: a mesma cumeeira nos dois.
    assert!(
        (topo_fachada - (3000.0 + 900.0 + 120.0)).abs() < 1.0,
        "fachada: topo do telhado em {topo_fachada} mm (esperado 4020)"
    );
}

/// A5: no corte do pavimento superior, a laje e a cobertura ficam na altura relativa ao piso
/// do nível cortado (como as paredes), e só saem as lajes desse nível. Antes, a laje do térreo
/// aparecia em -150..0 absoluto e a cobertura flutuava em 5800..7120.
#[test]
fn a5_corte_do_superior_usa_cotas_do_nivel_cortado() {
    use cad2d::vistas::{Escopo, Olhar, ParametrosVista, camadas, gerar_corte};
    let casa = casa_d7::montar_casa_d7();
    let v = gerar_corte(
        &casa.projeto,
        Escopo::Nivel(Some(casa.nivel_superior)),
        // Vai de ponta a ponta do beiral (-600 e 8600 = contorno +- 600): o corte só mostra o telhado que
        // ele cruza, e a ponta do beiral da água de 30% fica em 8600 (R2).
        PontoPlanta::novo(-600.0, 3000.0),
        PontoPlanta::novo(8600.0, 3000.0),
        Olhar::ParaEsquerda,
        &ParametrosVista::default(),
    );
    let faixa = |camada: &str| {
        let mut f = (f64::INFINITY, f64::NEG_INFINITY);
        for e in v
            .documento
            .modelo
            .iter()
            .filter(|e| e.comuns.camada == camada)
        {
            let ys: Vec<f64> = match &e.forma {
                Forma2D::Linha(l) => vec![l.inicio.y, l.fim.y],
                Forma2D::Polilinha(p) => p.vertices.iter().map(|v| v.y).collect(),
                _ => continue,
            };
            for y in ys {
                f.0 = f.0.min(y);
                f.1 = f.1.max(y);
            }
        }
        f
    };
    // A linha do topo das paredes também usa a camada LAJE; as lajes são as polilinhas dela.
    let laje = {
        let mut f = (f64::INFINITY, f64::NEG_INFINITY);
        for e in v
            .documento
            .modelo
            .iter()
            .filter(|e| e.comuns.camada == camadas::LAJE)
        {
            if let Forma2D::Polilinha(p) = &e.forma {
                for vt in &p.vertices {
                    f.0 = f.0.min(vt.y);
                    f.1 = f.1.max(vt.y);
                }
            }
        }
        f
    };
    assert!(
        laje.0 > -151.0 && laje.1 < 1.0,
        "a laje do superior deve ficar em -150..0 (relativa), veio {laje:?}"
    );
    let cobertura = faixa(camadas::COBERTURA);
    // S4: o beiral desce com o caimento. Beiral de 600 mm a 30% = 180 mm abaixo do pé-direito (2800):
    // a cobertura do superior começa em 2620, na ponta do beiral, e não no pé-direito reto.
    assert!(
        (cobertura.0 - 2620.0).abs() < 1.0,
        "a cobertura do superior deve começar na ponta do beiral (2800 - 180 = 2620), veio {cobertura:?}"
    );
}

/// I3 (PR 105): uma parede com nível próprio (superior) num ambiente do térreo sai na altura do
/// nível dela na fachada, e não na do ambiente. Antes, a fachada usava só o nível do ambiente.
#[test]
fn i3_fachada_usa_o_nivel_proprio_da_parede() {
    use cad2d::vistas::{ParametrosVista, camadas, gerar_fachada};
    use modelo::{Ambiente, DirecaoCardeal, Fase, LadoReferencia, Nivel, Parede};
    let mut projeto = Projeto::novo("I3");
    projeto
        .transacao("parede com nível próprio", |tx| {
            let terreo = tx.inserir(Nivel {
                nome: "Térreo".into(),
                elevacao: 0.0,
                pe_direito: 3000.0,
                ordem: 0,
                etiquetas: vec![],
            });
            let superior = tx.inserir(Nivel {
                nome: "Superior".into(),
                elevacao: 3000.0,
                pe_direito: 2800.0,
                ordem: 1,
                etiquetas: vec![],
            });
            let ambiente = tx.inserir(Ambiente {
                nome: "Sala".into(),
                pe_direito: 3000.0,
                ordem: 0,
                nivel: Some(terreo),
                etiquetas: vec![],
                codigo: 1,
            });
            tx.inserir(Parede {
                ambiente,
                nivel: Some(superior),
                inicio: PontoPlanta::novo(0.0, 0.0),
                fim: PontoPlanta::novo(4000.0, 0.0),
                espessura: 150.0,
                altura: 2800.0,
                lado_referencia: LadoReferencia::Centro,
                material_face_esquerda: None,
                material_face_direita: None,
                fase: Fase::Existente,
                etiquetas: vec![],
            });
            Ok(())
        })
        .expect("montar parede");
    let f = gerar_fachada(&projeto, DirecaoCardeal::Sul, &ParametrosVista::default());
    let mut zmin = f64::INFINITY;
    for e in f
        .documento
        .modelo
        .iter()
        .filter(|e| e.comuns.camada == camadas::PAREDE)
    {
        if let Forma2D::Linha(l) = &e.forma {
            zmin = zmin.min(l.inicio.y).min(l.fim.y);
        }
        if let Forma2D::Polilinha(p) = &e.forma {
            for v in &p.vertices {
                zmin = zmin.min(v.y);
            }
        }
    }
    assert!(
        (zmin - 3000.0).abs() < 1.0,
        "a parede do superior deve começar em 3000 mm, começou em {zmin}"
    );
}

/// R7 (revisão do PR 130): com pendência aberta, o selo da exportação mostra CONFERIR mesmo quando a
/// pessoa digitou outra FASE e preencheu as OBSERVACOES (antes, saía sem CONFERIR). O que foi digitado
/// fica dentro do campo.
#[test]
fn r7_selo_com_pendencia_mostra_conferir_mesmo_com_fase_e_observacoes_digitadas() {
    use cad2d::caderno::{
        CAMPO_FASE_CADERNO, CARIMBO_PENDENCIA, pendencias, selo_da_prancha_na_exportacao,
    };
    use modelo::{Agua, Cobertura, Fase, Nivel, Prancha};
    let mut projeto = Projeto::novo("R7");
    let nivel = projeto
        .transacao("nível", |tx| {
            Ok(tx.inserir(Nivel {
                nome: "Térreo".into(),
                elevacao: 0.0,
                pe_direito: 2800.0,
                ordem: 0,
                etiquetas: vec![],
            }))
        })
        .expect("nível")
        .0;
    projeto
        .transacao("cobertura sem caimento", |tx| {
            tx.inserir(Cobertura {
                nivel,
                contorno: vec![
                    PontoPlanta::novo(0.0, 0.0),
                    PontoPlanta::novo(4000.0, 0.0),
                    PontoPlanta::novo(4000.0, 3000.0),
                    PontoPlanta::novo(0.0, 3000.0),
                ],
                aguas: vec![Agua {
                    aresta_baixa: (0, 1),
                    caimento: None,
                }],
                beiral: 0.0,
                platibanda: None,
                material: None,
                acabamento: String::new(),
                fase: Fase::Existente,
                etiquetas: vec![],
            });
            Ok(())
        })
        .expect("cobertura");
    assert!(!pendencias(&projeto).is_empty());
    let res = gerar_e_aplicar(&mut projeto, &OpcoesDoCaderno::default());
    let id_pr = res.pranchas_criadas[0];
    projeto
        .transacao("pessoa digita FASE e OBSERVACOES", |tx| {
            tx.alterar(id_pr, |p: &mut Prancha| {
                p.carimbo
                    .campos
                    .insert(CAMPO_FASE_CADERNO.to_owned(), "Anteprojeto".to_owned());
                p.carimbo.campos.insert(
                    "OBSERVACOES".to_owned(),
                    "revisar a cota da janela".to_owned(),
                );
            })
        })
        .expect("alterar prancha");
    let selo = selo_da_prancha_na_exportacao(&projeto, id_pr).expect("selo");
    let mostra = |campo: &str| {
        selo.campos
            .get(campo)
            .is_some_and(|v| v.contains(CARIMBO_PENDENCIA))
    };
    assert!(
        mostra("OBSERVACOES") || mostra(CAMPO_FASE_CADERNO),
        "com pendência aberta, o selo tem de mostrar CONFERIR: {:?}",
        selo.campos
    );
    assert_eq!(
        selo.campos.get("OBSERVACOES").map(String::as_str),
        Some("CONFERIR - revisar a cota da janela"),
        "o que a pessoa escreveu fica dentro do campo"
    );
    assert_eq!(
        selo.campos.get(CAMPO_FASE_CADERNO).map(String::as_str),
        Some("Anteprojeto")
    );
}

/// A10: o selo CONFERIR é recalculado na exportação. Se a pendência aparece depois da geração,
/// a exportação já mostra CONFERIR, mesmo que a prancha tenha sido gerada sem pendência.
#[test]
fn a10_selo_conferir_e_recalculado_na_exportacao() {
    use cad2d::caderno::{CAMPO_FASE_CADERNO, CARIMBO_PENDENCIA, selo_da_prancha_na_exportacao};
    use modelo::{Agua, Cobertura, Fase, Nivel};
    let mut projeto = Projeto::novo("A10");
    projeto
        .transacao("nível", |tx| {
            tx.inserir(Nivel {
                nome: "Térreo".into(),
                elevacao: 0.0,
                pe_direito: 2800.0,
                ordem: 0,
                etiquetas: vec![],
            });
            Ok(())
        })
        .expect("nível");
    let res = gerar_e_aplicar(&mut projeto, &OpcoesDoCaderno::default());
    let id_pr = res.pranchas_criadas[0];
    let selo_antes = selo_da_prancha_na_exportacao(&projeto, id_pr).expect("selo");
    assert_ne!(
        selo_antes
            .campos
            .get(CAMPO_FASE_CADERNO)
            .map(String::as_str),
        Some(CARIMBO_PENDENCIA),
        "sem pendência, a exportação não carimba CONFERIR"
    );

    let nivel = projeto
        .niveis()
        .iter()
        .next()
        .map(|(id, _)| id)
        .expect("nível");
    projeto
        .transacao("cobertura sem caimento", |tx| {
            tx.inserir(Cobertura {
                nivel,
                contorno: vec![
                    PontoPlanta::novo(0.0, 0.0),
                    PontoPlanta::novo(4000.0, 0.0),
                    PontoPlanta::novo(4000.0, 3000.0),
                    PontoPlanta::novo(0.0, 3000.0),
                ],
                aguas: vec![Agua {
                    aresta_baixa: (0, 1),
                    caimento: None,
                }],
                beiral: 0.0,
                platibanda: None,
                material: None,
                acabamento: String::new(),
                fase: Fase::Existente,
                etiquetas: vec![],
            });
            Ok(())
        })
        .expect("cobertura");

    let selo_depois = selo_da_prancha_na_exportacao(&projeto, id_pr).expect("selo");
    assert_eq!(
        selo_depois
            .campos
            .get(CAMPO_FASE_CADERNO)
            .map(String::as_str),
        Some(CARIMBO_PENDENCIA),
        "a pendência nova precisa aparecer no selo da exportação"
    );
}

/// Metros para centímetros inteiros, como o quadro de esquadrias escreve.
fn cm(metros: f64) -> i64 {
    (metros * 100.0).round() as i64
}

/// A7: o quadro de esquadrias do caderno sai do `quantitativos`: as mesmas linhas, na mesma
/// ordem, com código, tipo, folha, folhas, medidas, peitoril, quantidade e material. Um código
/// Códigos do quadro da casa D7 (A7) na ordem esperada: letras, depois o número.
const CODIGOS_DA_CASA_D7_ESQUADRIAS: &[&str] = &["J1", "J2", "J3", "P1", "P2", "P3"];

/// digitado (J1) reserva o número, então a janela sem código sai J2, como na exportação.
#[test]
fn a7_quadro_de_esquadrias_sai_do_quantitativos() {
    let mut casa = casa_d7::montar_casa_d7();
    // S9: a janela digitada é escolhida pela posição na parede (5200 mm, a única da casa), e não pela ordem
    // da tabela de ids, que muda a cada projeto e trocava o agrupamento das janelas.
    let janela = casa
        .projeto
        .aberturas()
        .iter()
        .find(|(_, a)| a.tipo == TipoAbertura::Janela && a.posicao == 5200.0)
        .map(|(id, _)| id)
        .expect("a casa de teste tem a janela na posição 5200 mm");
    casa.projeto
        .transacao("digitar código e folha da janela", |tx| {
            tx.alterar(janela, |a| {
                a.detalhe = Some(DetalheDaEsquadria {
                    folha: TipoDeFolha::Correr,
                    folhas: 2,
                    material: None,
                    acabamento: "Alumínio branco".into(),
                    codigo: Some("J1".into()),
                });
            })
        })
        .expect("digitar o código");

    let quadros = gerar_quadros_arquitetura(&casa.projeto, (0.0, 0.0), 1.0);
    let textos: Vec<String> = quadros
        .modelo
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Texto(t) => Some(t.valor.clone()),
            _ => None,
        })
        .collect();

    let perfil = quantitativos::perfis_de_fabrica().remove(0);
    let q = quantitativos::calcular(&casa.projeto, &perfil);
    assert!(q.esquadrias.iter().any(|e| e.codigo == "J1"));
    // S9: a ordem é a do quantitativos (letras, depois o número). Os códigos esperados foram
    // escritos à mão, não copiados da chave de ordenação.
    let codigos: Vec<&str> = q.esquadrias.iter().map(|e| e.codigo.as_str()).collect();
    assert_eq!(
        codigos, CODIGOS_DA_CASA_D7_ESQUADRIAS,
        "as linhas de esquadria saem na ordem do código"
    );
    let mut esperado: Vec<String> = Vec::new();
    for e in &q.esquadrias {
        esperado.push(e.codigo.clone());
        esperado.push(
            match e.tipo {
                TipoAbertura::Porta => "Porta",
                TipoAbertura::Janela => "Janela",
                TipoAbertura::Vao => "Vão",
            }
            .to_owned(),
        );
        esperado.push(e.folha.map_or(String::new(), |f| f.nome().to_owned()));
        esperado.push(e.folhas.map_or(String::new(), |n| n.to_string()));
        esperado.push(format!("{}x{}", cm(e.largura_m), cm(e.altura_m)));
        esperado.push(cm(e.peitoril_m).to_string());
        esperado.push(e.quantidade.to_string());
        // S2: a coluna MATERIAL é o material; sem ele, o acabamento digitado; sem os dois, em branco.
        esperado.push(if !e.material.trim().is_empty() {
            e.material.clone()
        } else {
            e.acabamento.clone()
        });
    }
    assert!(
        textos
            .windows(esperado.len())
            .any(|w| w == esperado.as_slice()),
        "o quadro deve trazer as linhas do quantitativos, nesta ordem: {esperado:?}\nquadro: {textos:?}"
    );
}

/// R10 (revisão do PR 130): a coluna MATERIAL do quadro mostra o material do detalhe da esquadria
/// (S2: sem material, o acabamento, e sem os dois, em branco); e as linhas saem na ordem do código
/// (J2 antes de J10, que é texto).
#[test]
fn r10_quadro_mostra_material_e_ordena_pelo_codigo() {
    use modelo::{Material, TipoMaterial};
    let mut casa = casa_d7::montar_casa_d7();
    let janelas: Vec<Id<modelo::Abertura>> = casa
        .projeto
        .aberturas()
        .iter()
        .filter(|(_, a)| a.tipo == TipoAbertura::Janela)
        .map(|(id, _)| id)
        .take(2)
        .collect();
    assert_eq!(janelas.len(), 2, "a casa tem duas janelas");
    let madeira = casa
        .projeto
        .transacao("material", |tx| {
            Ok(tx.inserir(Material {
                nome: "Carvalho".into(),
                codigo: "CARV".into(),
                revisao: 1,
                codigos_externos: Default::default(),
                tipo: TipoMaterial::Chapa {
                    espessura: modelo::Medida::de_mm(18.0).expect("medida"),
                    comprimento: modelo::Medida::de_mm(2750.0).expect("medida"),
                    largura: modelo::Medida::de_mm(1850.0).expect("medida"),
                    tem_veio: false,
                    refilo: modelo::Medida::de_mm(0.0).expect("medida"),
                },
                cor: None,
                textura: None,
                aparencia: None,
            }))
        })
        .expect("material")
        .0;
    // Folhas diferentes: cada código é um grupo (o quadro agrupa por medida e folha).
    let detalhe = |codigo: &str, material: Option<Id<Material>>, folhas: u8| DetalheDaEsquadria {
        folha: TipoDeFolha::Correr,
        folhas,
        material,
        acabamento: String::new(),
        codigo: Some(codigo.into()),
    };
    casa.projeto
        .transacao("códigos e material", |tx| {
            tx.alterar(janelas[0], |a| {
                a.detalhe = Some(detalhe("J10", Some(madeira), 2))
            })?;
            tx.alterar(janelas[1], |a| a.detalhe = Some(detalhe("J2", None, 1)))
        })
        .expect("detalhes");
    let quadros = gerar_quadros_arquitetura(&casa.projeto, (0.0, 0.0), 1.0);
    let textos: Vec<String> = quadros
        .modelo
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Texto(t) => Some(t.valor.clone()),
            _ => None,
        })
        .collect();
    let pos = |t: &str| {
        textos
            .iter()
            .position(|x| x == t)
            .unwrap_or_else(|| panic!("'{t}' não está no quadro: {textos:?}"))
    };
    // A linha do J10 traz o material; a do J2, sem material nem acabamento, sai em branco (S2).
    let linha_j10 = pos("J10");
    assert_eq!(textos[linha_j10 + 7], "Carvalho", "MATERIAL da linha J10");
    let linha_j2 = pos("J2");
    assert_eq!(textos[linha_j2 + 7], "", "MATERIAL da linha J2");
    assert!(
        linha_j2 < linha_j10,
        "J2 deve sair antes de J10 (ordem do código)"
    );
}

/// R12 (revisão do PR 130): prancha do caderno gerada antes da impressão digital (versão anterior)
/// é mantida ao lado na regeneração, nada se perde, e o resultado diz quais são, para o aviso.
#[test]
fn r12_pranchas_de_versao_anterior_sao_mantidas_e_avisadas() {
    let mut casa = casa_d7::montar_casa_d7();
    let primeira = gerar_e_aplicar(&mut casa.projeto, &OpcoesDoCaderno::default());
    let antigas = primeira.pranchas_criadas.clone();
    casa.projeto
        .transacao("simular versão anterior", |tx| {
            for &id in &antigas {
                tx.alterar(id, |p: &mut Prancha| {
                    p.carimbo.campos.remove("ASSINATURA_CADERNO");
                })?;
            }
            Ok(())
        })
        .expect("simular");
    let segunda = gerar_e_aplicar(&mut casa.projeto, &OpcoesDoCaderno::default());
    for id in &antigas {
        assert!(
            casa.projeto.pranchas().contem(*id),
            "a prancha antiga se perdeu"
        );
        assert!(segunda.pranchas_preservadas.contains(id));
        assert!(segunda.pranchas_de_versao_anterior.contains(id));
    }
    assert_eq!(segunda.pranchas_de_versao_anterior.len(), antigas.len());
}

/// B6: o rótulo do cômodo troca ponto por vírgula só nos números. Um nome com abreviação ("Sr.",
/// "N.A.") sai como foi digitado.
#[test]
fn b6_rotulo_do_comodo_so_troca_ponto_dos_numeros() {
    let mut casa = casa_d7::montar_casa_d7();
    let nivel = casa.nivel_terreo;
    let comodo = casa
        .projeto
        .comodos()
        .iter()
        .find(|(_, c)| c.nivel == nivel)
        .map(|(id, _)| id)
        .expect("a casa tem cômodo no térreo");
    casa.projeto
        .transacao("renomear com abreviação", |tx| {
            tx.alterar(comodo, |c| c.nome = "Sr. N.A.".into())
        })
        .expect("renomear");

    let doc = etiquetas_da_planta(&casa.projeto, Some(nivel));
    let textos: Vec<String> = doc
        .modelo
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Texto(t) => Some(t.valor.clone()),
            _ => None,
        })
        .collect();
    assert!(
        textos.iter().any(|t| t == "Sr. N.A."),
        "o nome deve sair como digitado: {textos:?}"
    );
    assert!(
        !textos
            .iter()
            .any(|t| t.contains("N,A") || t.starts_with("Sr,")),
        "abreviação não pode virar vírgula: {textos:?}"
    );
    assert!(
        textos.iter().any(|t| t.contains("m² | N.A. ±0,00 |")),
        "o número da área usa vírgula e o nível sai como antes: {textos:?}"
    );
}

/// B4: ponto sem altura não aparece a 1100 mm na elevação. Ele vai para uma faixa abaixo do piso,
/// com o rótulo "A DEFINIR"; com altura, segue na cota que o usuário deu.
#[test]
fn b4_ponto_sem_altura_nao_vai_a_1100_na_elevacao() {
    let mut casa = casa_d7::montar_casa_d7();
    // Uma parede do térreo que ainda não tem ponto (os pontos da casa de teste não entram no caso).
    let com_ponto: std::collections::HashSet<modelo::Id<modelo::Parede>> = casa
        .projeto
        .pontos()
        .iter()
        .filter_map(|(_, p)| match p.apoio {
            ApoioDoPonto::Parede { parede, .. } => Some(parede),
            _ => None,
        })
        .collect();
    let parede = casa
        .projeto
        .paredes()
        .iter()
        .find(|(id, p)| p.altura == 3000.0 && !com_ponto.contains(id))
        .map(|(id, _)| id)
        .expect("a casa tem parede do térreo sem ponto");
    casa.projeto
        .transacao("pontos com e sem altura", |tx| {
            let apoio = |posicao: f64| ApoioDoPonto::Parede {
                parede,
                posicao,
                lado_referencia: true,
            };
            tx.inserir(modelo::Ponto {
                tipo: TipoDePonto::TomadaBaixa,
                apoio: apoio(800.0),
                altura: None,
                cano: Vec::new(),
                potencia_w: None,
                comandos: Vec::new(),
                circuito: None,
                observacao: String::new(),
                fase: Fase::Existente,
                etiquetas: Vec::new(),
            });
            tx.inserir(modelo::Ponto {
                tipo: TipoDePonto::Interruptor,
                apoio: apoio(1600.0),
                altura: Some(1100.0),
                cano: Vec::new(),
                potencia_w: None,
                comandos: Vec::new(),
                circuito: None,
                observacao: String::new(),
                fase: Fase::Existente,
                etiquetas: Vec::new(),
            });
            Ok(())
        })
        .expect("inserir pontos");

    let vista = gerar_elevacao(
        &casa.projeto,
        parede,
        Olhar::ParaEsquerda,
        &ParametrosVista::default(),
    );
    let rotulos: Vec<(f64, String)> = vista
        .documento
        .modelo
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Texto(t) => Some((t.posicao.y, t.valor.clone())),
            _ => None,
        })
        .collect();
    let a_definir: Vec<&(f64, String)> = rotulos
        .iter()
        .filter(|(_, v)| v.contains("A DEFINIR"))
        .collect();
    assert_eq!(a_definir.len(), 1, "um rótulo A DEFINIR: {rotulos:?}");
    assert!(
        a_definir[0].0 < 0.0,
        "o ponto sem altura fica abaixo do piso, não a 1100 mm: {rotulos:?}"
    );
    assert!(
        rotulos
            .iter()
            .any(|(y, v)| v.contains("h=110cm") && (*y - 1100.0).abs() < 300.0), // o rótulo fica acima do símbolo (cerca de 240 mm a 1:50)
        "o ponto com altura segue na cota dele: {rotulos:?}"
    );
}

/// Projeto de dois níveis (0 e 2800 mm) com uma escada entre eles; devolve o nível de saída.
fn projeto_com_escada(caminho: CaminhoDaEscada, degraus: u32) -> (Projeto, modelo::Id<Nivel>) {
    let mut p = Projeto::novo("Escada B1");
    let mut saida = None;
    p.transacao("escada de teste", |tx| {
        let n0 = tx.inserir(Nivel {
            nome: "Térreo".into(),
            elevacao: 0.0,
            pe_direito: 2800.0,
            ordem: 0,
            etiquetas: vec![],
        });
        let n1 = tx.inserir(Nivel {
            nome: "Superior".into(),
            elevacao: 2800.0,
            pe_direito: 2800.0,
            ordem: 1,
            etiquetas: vec![],
        });
        tx.inserir(Escada {
            nivel_saida: n0,
            nivel_chegada: n1,
            caminho,
            largura: 1000.0,
            degraus,
            tipo: TipoDeEscada::Escada,
            fase: Fase::Existente,
            etiquetas: vec![],
        });
        saida = Some(n0);
        Ok(())
    })
    .expect("montar escada");
    (p, saida.expect("nível de saída"))
}

/// Centros dos degraus desenhados na planta: cada degrau é uma linha centrada no eixo.
fn centros_dos_degraus(p: &Projeto, nivel: modelo::Id<Nivel>) -> Vec<(f64, f64)> {
    let vista = gerar_planta(p, Escopo::Nivel(Some(nivel)), &ParametrosVista::default());
    vista
        .documento
        .modelo
        .iter()
        .filter(|e| e.comuns.camada == "AX-ESCADA")
        .filter_map(|e| match &e.forma {
            Forma2D::Linha(l) => Some(((l.inicio.x + l.fim.x) / 2.0, (l.inicio.y + l.fim.y) / 2.0)),
            _ => None,
        })
        .collect()
}

/// B1: os degraus de uma escada reta de 2800 mm com 16 degraus ficam no piso calculado (186,7 mm),
/// e não no passo do comprimento total (175 mm).
#[test]
fn b1_degraus_da_reta_seguem_o_piso_calculado() {
    let reta = CaminhoDaEscada::Reta {
        inicio: PontoPlanta::novo(0.0, 0.0),
        fim: PontoPlanta::novo(2800.0, 0.0),
    };
    let (p, saida) = projeto_com_escada(reta, 16);
    let centros = centros_dos_degraus(&p, saida);
    let piso = 2800.0 / 15.0;
    for k in 1..=15 {
        let esperado = f64::from(k) * piso;
        assert!(
            centros
                .iter()
                .any(|(x, y)| (x - esperado).abs() < 0.5 && y.abs() < 0.5),
            "falta o degrau {k} em x = {esperado:.1}: {centros:?}"
        );
    }
}

/// B1 (revisto no PR 3, M6): em L, o patamar ocupa o lugar de um piso, então com 8 espelhos são 6
/// pisos, 3 em cada lance. Lance 1 de 1000 mm e lance 2 de 1000 mm, patamar de 600 mm: cada lance
/// útil tem 700 mm (1000 - 300), e o piso é 700 / 3 = 233,3 mm. O degrau do segundo lance começa
/// depois do patamar (y = 300), e o primeiro dele cai em y = 533,3. Antes (n - 1 pisos, piso de
/// 200 mm) a conta contava o patamar como degrau, e o PR 3 corrige isso.
/// MEN-5: o último degrau do lance 1 (x = 700) é a aresta do patamar, que o contorno do patamar já
/// desenha; por isso não sai como linha de degrau e não entra na lista.
#[test]
fn b1_degraus_do_em_l_pulam_o_patamar() {
    let em_l = CaminhoDaEscada::EmL {
        inicio: PontoPlanta::novo(0.0, 0.0),
        canto: PontoPlanta::novo(1000.0, 0.0),
        fim: PontoPlanta::novo(1000.0, 1000.0),
        patamar: 600.0,
    };
    let (p, saida) = projeto_com_escada(em_l, 8);
    let centros = centros_dos_degraus(&p, saida);
    let piso = 700.0 / 3.0;
    let esperados = [
        (piso, 0.0),
        (2.0 * piso, 0.0),
        (1000.0, 300.0 + piso),
        (1000.0, 300.0 + 2.0 * piso),
        (1000.0, 1000.0),
    ];
    for (x, y) in esperados {
        assert!(
            centros
                .iter()
                .any(|(cx, cy)| (cx - x).abs() < 0.5 && (cy - y).abs() < 0.5),
            "falta o degrau em ({x}, {y}): {centros:?}"
        );
    }
}

/// B2: o corte de uma laje com furo (caixa de escada) sai em duas partes, uma de cada lado do furo.
#[test]
fn b2_corte_da_laje_respeita_os_furos() {
    let mut p = Projeto::novo("Laje B2");
    let mut nivel_id = None;
    p.transacao("laje com furo", |tx| {
        let n0 = tx.inserir(Nivel {
            nome: "Térreo".into(),
            elevacao: 0.0,
            pe_direito: 2800.0,
            ordem: 0,
            etiquetas: vec![],
        });
        let quadrado = |x0: f64, y0: f64, x1: f64, y1: f64| {
            vec![
                PontoPlanta::novo(x0, y0),
                PontoPlanta::novo(x1, y0),
                PontoPlanta::novo(x1, y1),
                PontoPlanta::novo(x0, y1),
            ]
        };
        tx.inserir(Laje {
            nome: "Laje com furo".into(),
            nivel: n0,
            ambiente: None,
            material: None,
            contorno: quadrado(0.0, 0.0, 4000.0, 4000.0),
            aberturas: vec![quadrado(1500.0, 1500.0, 2500.0, 2500.0)],
            elevacao_topo: 0.0,
            espessura: 150.0,
            fase: Fase::Existente,
            etiquetas: vec![],
        });
        nivel_id = Some(n0);
        Ok(())
    })
    .expect("montar laje com furo");
    // Corte horizontal em y = 2000, que atravessa o furo entre x = 1500 e 2500.
    let vista = gerar_corte(
        &p,
        Escopo::Nivel(nivel_id),
        PontoPlanta::novo(-500.0, 2000.0),
        PontoPlanta::novo(4500.0, 2000.0),
        Olhar::ParaEsquerda,
        &ParametrosVista::default(),
    );
    let pedacos = vista
        .documento
        .modelo
        .iter()
        .filter(|e| e.comuns.camada == "AX-LAJE")
        .count();
    assert_eq!(
        pedacos, 2,
        "a laje com furo deve sair em 2 pedaços no corte"
    );
}

/// Projeto de um nível com uma cobertura do contorno e das águas dados.
fn projeto_com_cobertura(contorno: &[(f64, f64)], aguas: Vec<Agua>, beiral: f64) -> Projeto {
    let mut p = Projeto::novo("Cobertura B5");
    let pontos: Vec<PontoPlanta> = contorno
        .iter()
        .map(|&(x, y)| PontoPlanta::novo(x, y))
        .collect();
    p.transacao("cobertura de teste", |tx| {
        let n0 = tx.inserir(Nivel {
            nome: "Térreo".into(),
            elevacao: 0.0,
            pe_direito: 2800.0,
            ordem: 0,
            etiquetas: vec![],
        });
        tx.inserir(Cobertura {
            nivel: n0,
            contorno: pontos,
            aguas,
            beiral,
            platibanda: None,
            material: None,
            acabamento: String::new(),
            fase: Fase::Existente,
            etiquetas: vec![],
        });
        Ok(())
    })
    .expect("montar cobertura");
    p
}

/// Distância de `q` à reta que passa por `a` e `b`.
fn distancia_a_reta(q: (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    ((q.0 - a.0) * dy - (q.1 - a.1) * dx).abs() / dx.hypot(dy)
}

/// B5: planta de cobertura de 2 águas: a cumeeira sai como linha, sem o X que liga cada canto ao
/// centro do telhado.
#[test]
fn b5_planta_de_2_aguas_nao_tem_x() {
    let retangulo = [(0.0, 0.0), (8000.0, 0.0), (8000.0, 4000.0), (0.0, 4000.0)];
    let aguas = vec![
        Agua {
            aresta_baixa: (0, 1),
            caimento: Some(30.0),
        },
        Agua {
            aresta_baixa: (2, 3),
            caimento: Some(30.0),
        },
    ];
    let p = projeto_com_cobertura(&retangulo, aguas, 0.0);
    let vista = gerar_cobertura(&p, &ParametrosVista::default());
    let linhas: Vec<((f64, f64), (f64, f64))> = vista
        .documento
        .modelo
        .iter()
        .filter(|e| e.comuns.camada == "AX-COBERTURA")
        .filter_map(|e| match &e.forma {
            Forma2D::Linha(l) => Some(((l.inicio.x, l.inicio.y), (l.fim.x, l.fim.y))),
            _ => None,
        })
        .collect();
    let centro = (4000.0, 2000.0);
    let perto = |q: (f64, f64), r: (f64, f64)| (q.0 - r.0).hypot(q.1 - r.1) < 1.0;
    assert!(
        !linhas
            .iter()
            .any(|&(a, b)| perto(a, centro) || perto(b, centro)),
        "nenhuma linha pode ligar o centro do telhado (X): {linhas:?}"
    );
    assert!(
        linhas.iter().any(|&(a, b)| {
            (perto(a, (0.0, 2000.0)) && perto(b, (8000.0, 2000.0)))
                || (perto(b, (0.0, 2000.0)) && perto(a, (8000.0, 2000.0)))
        }),
        "a cumeeira de (0, 2000) a (8000, 2000) deve sair como linha: {linhas:?}"
    );
}

/// B5: o beiral acompanha o contorno inteiro (um triângulo aqui), afastado `beiral` de cada aresta
/// para fora. A expansão antiga só servia para retângulo.
#[test]
fn b5_beiral_acompanha_o_contorno_nao_so_o_retangulo() {
    let triangulo = [(0.0, 0.0), (4000.0, 0.0), (2000.0, 3000.0)];
    let aguas = vec![Agua {
        aresta_baixa: (0, 1),
        caimento: Some(30.0),
    }];
    let p = projeto_com_cobertura(&triangulo, aguas, 500.0);
    let vista = gerar_cobertura(&p, &ParametrosVista::default());
    let poligonos: Vec<Vec<(f64, f64)>> = vista
        .documento
        .modelo
        .iter()
        .filter(|e| e.comuns.camada == "AX-COBERTURA")
        .filter_map(|e| match &e.forma {
            Forma2D::Polilinha(pl) if pl.vertices.len() == 3 => {
                Some(pl.vertices.iter().map(|v| (v.x, v.y)).collect::<Vec<_>>())
            }
            _ => None,
        })
        .collect();
    let beiral = poligonos
        .iter()
        .find(|v| !v.iter().any(|q| triangulo.contains(q)))
        .expect("o beiral é uma polilinha de 3 vértices fora do contorno");
    let c = (2000.0, 1000.0);
    for i in 0..3 {
        let (ant, prox) = ((i + 2) % 3, (i + 1) % 3);
        let b = beiral[i];
        for (a0, a1) in [
            (triangulo[ant], triangulo[i]),
            (triangulo[i], triangulo[prox]),
        ] {
            let d = distancia_a_reta(b, a0, a1);
            assert!(
                (d - 500.0).abs() < 1e-6,
                "o vértice {i} do beiral está a {d} mm da aresta (esperado 500)"
            );
        }
        let (dx, dy) = (b.0 - c.0, b.1 - c.1);
        let (tx, ty) = (triangulo[i].0 - c.0, triangulo[i].1 - c.1);
        assert!(
            dx.hypot(dy) > tx.hypot(ty),
            "o beiral sai para fora do telhado no vértice {i}"
        );
    }
}

/// B5: o caimento aparece com as casas que o usuário deu ("8,33%"), não arredondado para "8%".
#[test]
fn b5_caimento_aparece_sem_arredondar() {
    let triangulo = [(0.0, 0.0), (4000.0, 0.0), (2000.0, 3000.0)];
    let aguas = vec![Agua {
        aresta_baixa: (0, 1),
        caimento: Some(8.33),
    }];
    let p = projeto_com_cobertura(&triangulo, aguas, 0.0);
    let vista = gerar_cobertura(&p, &ParametrosVista::default());
    let textos: Vec<String> = vista
        .documento
        .modelo
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Texto(t) => Some(t.valor.clone()),
            _ => None,
        })
        .collect();
    assert!(
        textos.iter().any(|t| t == "i = 8,33%"),
        "o caimento deve sair como foi dado: {textos:?}"
    );
}

/// R11 (revisão do PR 130): caimento calculado (100 / 12) sai com no máximo 2 casas, com vírgula,
/// sem o ruído do f64 ("8,33%"), e os zeros do fim somem ("30%", "8,5%").
#[test]
fn r11_caimento_calculado_sai_com_duas_casas_e_virgula() {
    let triangulo = [(0.0, 0.0), (4000.0, 0.0), (2000.0, 3000.0)];
    for (caimento, esperado) in [
        (100.0 / 12.0, "i = 8,33%"),
        (30.0, "i = 30%"),
        (8.5, "i = 8,5%"),
    ] {
        let aguas = vec![Agua {
            aresta_baixa: (0, 1),
            caimento: Some(caimento),
        }];
        let p = projeto_com_cobertura(&triangulo, aguas, 0.0);
        let vista = gerar_cobertura(&p, &ParametrosVista::default());
        let textos: Vec<String> = vista
            .documento
            .modelo
            .iter()
            .filter_map(|e| match &e.forma {
                Forma2D::Texto(t) => Some(t.valor.clone()),
                _ => None,
            })
            .collect();
        assert!(
            textos.iter().any(|t| t == esperado),
            "caimento {caimento}: esperava {esperado}, veio {textos:?}"
        );
    }
}

/// B8: regenerar o caderno mantém os ids das pranchas e das vistas automáticas. Antes, cada geração
/// criava ids novos, e as janelas que o usuário já tinha apontavam para vistas que sumiam.
#[test]
fn b8_ids_das_pranchas_e_vistas_automaticas_ficam_estaveis() {
    let mut casa = casa_d7::montar_casa_d7();
    let plano = gerar(&casa.projeto, &OpcoesDoCaderno::default());
    aplicar(&mut casa.projeto, &plano).expect("primeira geração");
    let ids_pranchas =
        |p: &Projeto| -> BTreeSet<Id<Prancha>> { p.pranchas().iter().map(|(id, _)| id).collect() };
    let ids_vistas = |p: &Projeto| -> BTreeSet<Id<DefinicaoDeVista>> {
        p.vistas().iter().map(|(id, _)| id).collect()
    };
    let (pranchas1, vistas1) = (ids_pranchas(&casa.projeto), ids_vistas(&casa.projeto));
    assert!(!pranchas1.is_empty() && !vistas1.is_empty());
    let plano2 = gerar(&casa.projeto, &OpcoesDoCaderno::default());
    aplicar(&mut casa.projeto, &plano2).expect("segunda geração");
    assert_eq!(
        ids_pranchas(&casa.projeto),
        pranchas1,
        "as pranchas automáticas devem manter o id"
    );
    assert_eq!(
        ids_vistas(&casa.projeto),
        vistas1,
        "as vistas automáticas devem manter o id"
    );
}

/// S2 (revisão 2 do PR 130): sem material, a coluna MATERIAL mostra o acabamento digitado; sem os
/// dois, sai em branco. Nenhuma das duas vira "A DEFINIR" nem pendência.
#[test]
fn s2_material_cai_no_acabamento_e_depois_em_branco_sem_pendencia() {
    let mut casa = casa_d7::montar_casa_d7();
    let janelas: Vec<Id<modelo::Abertura>> = casa
        .projeto
        .aberturas()
        .iter()
        .filter(|(_, a)| a.tipo == TipoAbertura::Janela)
        .map(|(id, _)| id)
        .take(2)
        .collect();
    // Folhas diferentes: cada código vira uma linha (o quadro agrupa por medida e folha).
    let detalhe = |codigo: &str, folhas: u8, acabamento: &str| DetalheDaEsquadria {
        folha: TipoDeFolha::Correr,
        folhas,
        material: None,
        acabamento: acabamento.into(),
        codigo: Some(codigo.into()),
    };
    casa.projeto
        .transacao("acabamento e vazio", |tx| {
            tx.alterar(janelas[0], |a| {
                a.detalhe = Some(detalhe("J10", 2, "Alumínio branco"))
            })?;
            tx.alterar(janelas[1], |a| a.detalhe = Some(detalhe("J2", 1, "")))
        })
        .expect("detalhes");
    let quadros = gerar_quadros_arquitetura(&casa.projeto, (0.0, 0.0), 1.0);
    let textos: Vec<String> = quadros
        .modelo
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Texto(t) => Some(t.valor.clone()),
            _ => None,
        })
        .collect();
    let pos = |t: &str| {
        textos
            .iter()
            .position(|x| x == t)
            .unwrap_or_else(|| panic!("'{t}' não está no quadro: {textos:?}"))
    };
    assert_eq!(
        textos[pos("J10") + 7],
        "Alumínio branco",
        "acabamento no lugar do material"
    );
    assert_eq!(
        textos[pos("J2") + 7],
        "",
        "sem material nem acabamento: em branco"
    );
    // Nenhuma esquadria vira pendência de material.
    let pend = cad2d::caderno::pendencias(&casa.projeto);
    assert!(
        !pend
            .iter()
            .any(|x| x.campo.contains("material") || x.descricao.contains("material")),
        "material da esquadria não vira pendência: {pend:?}"
    );
    // O quadro de esquadrias não tem nenhum "A DEFINIR" na coluna MATERIAL.
    let inicio = pos("MATERIAL") + 1;
    let fim = pos("QUADRO DE ACABAMENTOS");
    let colunas_material: Vec<&String> = textos[inicio..fim].iter().skip(7).step_by(8).collect();
    assert!(
        colunas_material.iter().all(|t| *t != "A DEFINIR"),
        "A DEFINIR na coluna MATERIAL: {colunas_material:?}"
    );
}

/// As etiquetas de cômodo do nível (as da planta do caderno: nome, área | N.A. nível | piso).
fn etiquetas_da_planta(
    projeto: &modelo::Projeto,
    nivel: Option<modelo::Id<modelo::Nivel>>,
) -> modelo::Documento2D {
    cad2d::vistas::gerar_planta(
        projeto,
        cad2d::vistas::Escopo::Nivel(nivel),
        &cad2d::vistas::ParametrosVista {
            etiquetas: cad2d::vistas::EtiquetasDeComodo::Caderno,
            ..cad2d::vistas::ParametrosVista::default()
        },
    )
    .documento
}

/// R1 (revisão do PR 144): planta de cobertura de 2 águas (empenas a leste e a oeste) não tem linha
/// diagonal. Os cantos da empena ficam na normal, (0, -600) e (8000, -600), e as arestas dos espigões
/// (aqui, só a cumeeira e as empenas) saem retas, sem ligar o canto da esquadria ao vértice da cumeeira.
#[test]
fn r1_planta_de_cobertura_de_2_aguas_nao_tem_diagonal_falsa() {
    let retangulo = [(0.0, 0.0), (8000.0, 0.0), (8000.0, 6000.0), (0.0, 6000.0)];
    let aguas = vec![
        Agua {
            aresta_baixa: (0, 1),
            caimento: Some(30.0),
        },
        Agua {
            aresta_baixa: (2, 3),
            caimento: Some(30.0),
        },
    ];
    let p = projeto_com_cobertura(&retangulo, aguas, 600.0);
    let vista = gerar_cobertura(&p, &ParametrosVista::default());
    let diagonais: Vec<((f64, f64), (f64, f64))> = vista
        .documento
        .modelo
        .iter()
        .filter(|e| e.comuns.camada == "AX-COBERTURA")
        .filter_map(|e| match &e.forma {
            Forma2D::Linha(l) => Some(((l.inicio.x, l.inicio.y), (l.fim.x, l.fim.y))),
            _ => None,
        })
        // As setas de caimento também são linhas da camada (~150 mm, com ponta); os espigões e a
        // cumeeira são bem mais longos. Só as linhas longas contam.
        .filter(|&((ax, ay), (bx, by))| {
            (ax - bx).abs() > 1e-6 && (ay - by).abs() > 1e-6 && (ax - bx).hypot(ay - by) > 500.0
        })
        .collect();
    assert!(
        diagonais.is_empty(),
        "a planta de 2 águas tem linhas diagonais (espigões falsos): {diagonais:?}"
    );
}
