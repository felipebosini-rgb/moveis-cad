//! Escada na planta e no corte pela conta de lances (PR 3, bloco B): o corte de uma reta de 16
//! espelhos, o U com começo e fim alinhados (que tem de ter desenho), a planta de um L com a
//! linha de degraus por lance e a linha de corte a 1500 mm na passagem por essa altura.

use cad2d::vistas::{Escopo, Olhar, ParametrosVista, gerar_corte, gerar_planta};
use modelo::{
    Ambiente, CaminhoDaEscada, Escada, Fase, Forma2D, Id, Nivel, Parede, PontoPlanta, Projeto,
    TipoDeEscada,
};

fn projeto_com_escada(
    caminho: CaminhoDaEscada,
    degraus: u32,
    cota_superior: f64,
) -> (Projeto, Id<Nivel>) {
    let mut projeto = Projeto::novo("Escada de lances");
    let (terreo, _) = projeto
        .transacao("Montar", |tx| {
            let terreo = tx.inserir(Nivel {
                nome: "Térreo".into(),
                elevacao: 0.0,
                pe_direito: 2800.0,
                ordem: 0,
                etiquetas: vec![],
            });
            let superior = tx.inserir(Nivel {
                nome: "Superior".into(),
                elevacao: cota_superior,
                pe_direito: 2600.0,
                ordem: 1,
                etiquetas: vec![],
            });
            tx.inserir(Escada {
                nivel_saida: terreo,
                nivel_chegada: superior,
                caminho,
                largura: 1000.0,
                degraus,
                tipo: TipoDeEscada::Escada,
                fase: Fase::Existente,
                etiquetas: vec![],
            });
            Ok(terreo)
        })
        .expect("montar");
    (projeto, terreo)
}

fn p(x: f64, y: f64) -> PontoPlanta {
    PontoPlanta::novo(x, y)
}

fn perto(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

/// Os vértices de cada polilinha da camada de escada, com a flag de fechada.
fn polilinhas_da_escada(doc: &modelo::Documento2D) -> Vec<(Vec<(f64, f64)>, bool)> {
    doc.modelo
        .iter()
        .filter(|e| e.comuns.camada == "AX-ESCADA")
        .filter_map(|e| match &e.forma {
            Forma2D::Polilinha(pl) => {
                Some((pl.vertices.iter().map(|v| (v.x, v.y)).collect(), pl.fechada))
            }
            _ => None,
        })
        .collect()
}

/// Reta de 4200 mm com 16 espelhos e 2800 de desnível: 15 pisos de 280 mm. O último espelho chega
/// em 2800, e não há piso depois dele. Corte sobre o eixo da escada, então ela corre ao longo do corte.
#[test]
fn corte_da_reta_de_16_espelhos_tem_pisos_de_280_e_ultimo_espelho_sem_piso_depois() {
    let (projeto, terreo) = projeto_com_escada(
        CaminhoDaEscada::Reta {
            inicio: p(0.0, 0.0),
            fim: p(4200.0, 0.0),
        },
        16,
        2800.0,
    );
    let corte = gerar_corte(
        &projeto,
        Escopo::Nivel(Some(terreo)),
        p(-200.0, 0.0),
        p(4400.0, 0.0),
        Olhar::ParaEsquerda,
        &ParametrosVista::default(),
    );
    let perfis = polilinhas_da_escada(&corte.documento);
    let (pts, aberta) = perfis
        .iter()
        .find(|(pts, _)| pts.len() == 32)
        .expect("o perfil em degraus da escada (32 vértices)");
    assert!(!aberta);
    // Primeiro piso: do espelho 1 (z 175) até o piso do espelho 1, com 280 de comprimento.
    assert!(perto(pts[1].1, 175.0));
    assert!(
        perto((pts[2].0 - pts[1].0).abs(), 280.0),
        "piso: {:?}",
        pts[2].0 - pts[1].0
    );
    // Último piso em 2625 e último espelho chegando em 2800 sem piso depois.
    let n = pts.len();
    assert!(perto(pts[n - 2].1, 2625.0));
    assert!(perto(pts[n - 1].1, 2800.0));
    assert!(
        perto(pts[n - 2].0, pts[n - 1].0),
        "o último espelho sobe no mesmo x"
    );
}

/// U de 1000 mm de vão com começo e fim alinhados, 18 espelhos e patamar de 1000: o corte em y 1500
/// (no meio dos lances) tem de desenhar os lances e o patamar, com a espessura de 150 mm.
#[test]
fn corte_de_u_com_comeco_e_fim_alinhados_tem_desenho_e_patamar() {
    let (projeto, terreo) = projeto_com_escada(
        CaminhoDaEscada::EmU {
            inicio: p(0.0, 0.0),
            canto1: p(0.0, 3000.0),
            canto2: p(1000.0, 3000.0),
            fim: p(1000.0, 0.0),
            patamar: 1000.0,
        },
        18,
        2880.0,
    );
    let corte = gerar_corte(
        &projeto,
        Escopo::Nivel(Some(terreo)),
        p(-500.0, 1500.0),
        p(1500.0, 1500.0),
        Olhar::ParaEsquerda,
        &ParametrosVista::default(),
    );
    let perfis = polilinhas_da_escada(&corte.documento);
    assert!(perfis.len() >= 3, "lances e patamar: {}", perfis.len());
    // O patamar: retângulo de 1290 a 1440 (o patamar fica no 9.º espelho, 1440 mm).
    let patamar = perfis.iter().find(|(pts, fechada)| {
        *fechada && pts.iter().any(|v| perto(v.1, 1440.0)) && pts.iter().any(|v| perto(v.1, 1290.0))
    });
    assert!(
        patamar.is_some(),
        "falta o retângulo do patamar no corte: {perfis:?}"
    );
}

/// L de 3000 + 3000 com patamar de 1000 e 18 espelhos. A planta tem o contorno de cada lance útil (aberto
/// do lado do patamar) e o do patamar (fechado), uma linha por piso: 7 no lance 1, que acaba no patamar
/// (o último degrau é a aresta do patamar), e 8 no lance 2. Mais as 2 linhas da seta.
#[test]
fn planta_do_l_tem_contorno_do_patamar_e_uma_linha_por_piso() {
    let (projeto, terreo) = projeto_com_escada(
        CaminhoDaEscada::EmL {
            inicio: p(0.0, 0.0),
            canto: p(3000.0, 0.0),
            fim: p(3000.0, 3000.0),
            patamar: 1000.0,
        },
        18,
        2880.0,
    );
    let planta = gerar_planta(
        &projeto,
        Escopo::Nivel(Some(terreo)),
        &ParametrosVista::default(),
    );
    let linhas = planta
        .documento
        .modelo
        .iter()
        .filter(|e| e.comuns.camada == "AX-ESCADA" && matches!(e.forma, Forma2D::Linha(_)))
        .count();
    assert_eq!(linhas, 17, "7 + 8 degraus e 2 linhas da seta");
    let poligonos = polilinhas_da_escada(&planta.documento);
    // Só o patamar é fechado. Os dois lances são polilinhas abertas (sem a aresta do patamar).
    assert_eq!(
        poligonos.iter().filter(|(_, f)| *f).count(),
        1,
        "{poligonos:?}"
    );
    assert_eq!(
        poligonos.iter().filter(|(_, f)| !*f).count(),
        2,
        "{poligonos:?}"
    );
}

/// MEN-5: no limite do patamar do L, a aresta aparece uma vez só. Antes, o contorno do lance, o último
/// degrau e o contorno do patamar saíam sobrepostos (3 linhas iguais no fim do lance 1, 2 no começo do 2).
#[test]
fn planta_do_l_nao_repete_as_arestas_do_limite_do_patamar() {
    let (projeto, terreo) = projeto_com_escada(
        CaminhoDaEscada::EmL {
            inicio: p(0.0, 0.0),
            canto: p(3000.0, 0.0),
            fim: p(3000.0, 3000.0),
            patamar: 1000.0,
        },
        18,
        2880.0,
    );
    let planta = gerar_planta(
        &projeto,
        Escopo::Nivel(Some(terreo)),
        &ParametrosVista::default(),
    );
    // Todos os segmentos da escada: as linhas e as arestas de cada polilinha (fechada ou não).
    let mut segmentos: Vec<((f64, f64), (f64, f64))> = Vec::new();
    for e in planta
        .documento
        .modelo
        .iter()
        .filter(|e| e.comuns.camada == "AX-ESCADA")
    {
        match &e.forma {
            Forma2D::Linha(l) => segmentos.push(((l.inicio.x, l.inicio.y), (l.fim.x, l.fim.y))),
            Forma2D::Polilinha(pl) => {
                let v: Vec<(f64, f64)> = pl.vertices.iter().map(|q| (q.x, q.y)).collect();
                for i in 0..v.len().saturating_sub(1) {
                    segmentos.push((v[i], v[i + 1]));
                }
                if pl.fechada && v.len() > 2 {
                    segmentos.push((v[v.len() - 1], v[0]));
                }
            }
            _ => {}
        }
    }
    let igual = |a: ((f64, f64), (f64, f64)), b: ((f64, f64), (f64, f64))| {
        let perto =
            |u: (f64, f64), w: (f64, f64)| (u.0 - w.0).abs() < 1e-6 && (u.1 - w.1).abs() < 1e-6;
        (perto(a.0, b.0) && perto(a.1, b.1)) || (perto(a.0, b.1) && perto(a.1, b.0))
    };
    // As duas arestas do limite do patamar (x = 2500 no fim do lance 1, y = 500 no começo do lance 2).
    for limite in [
        ((2500.0, -500.0), (2500.0, 500.0)),
        ((2500.0, 500.0), (3500.0, 500.0)),
    ] {
        let vezes = segmentos.iter().filter(|s| igual(**s, limite)).count();
        assert_eq!(vezes, 1, "a aresta {limite:?} aparece {vezes} vezes");
    }
}

/// A linha de corte a 1500 mm sai onde a escada passa dessa altura: no L de 18 espelhos (1440 no
/// patamar), a altura 1500 cai no segundo lance, 60 de 1440 mm dele, 104,2 mm depois do início.
#[test]
fn linha_de_corte_a_1500_sai_onde_o_lance_passa_dessa_altura() {
    let (projeto, terreo) = projeto_com_escada(
        CaminhoDaEscada::EmL {
            inicio: p(0.0, 0.0),
            canto: p(3000.0, 0.0),
            fim: p(3000.0, 3000.0),
            patamar: 1000.0,
        },
        18,
        2880.0,
    );
    let planta = gerar_planta(
        &projeto,
        Escopo::Nivel(Some(terreo)),
        &ParametrosVista::default(),
    );
    let esperado = (3000.0, 500.0 + 60.0 / 1440.0 * 2500.0);
    let achou = planta.documento.modelo.iter().any(|e| {
        e.comuns.camada == "AX-EIXO"
            && match &e.forma {
                Forma2D::Linha(l) => {
                    let mx = (l.inicio.x + l.fim.x) / 2.0;
                    let my = (l.inicio.y + l.fim.y) / 2.0;
                    (mx - esperado.0).abs() < 1e-3 && (my - esperado.1).abs() < 1e-3
                }
                _ => false,
            }
    });
    assert!(achou, "falta a linha de corte em {esperado:?}");
}

/// U com começo e fim alinhados (x = 0 e x = 1000), 3000 de lance e patamar de 1000.
fn u_alinhado() -> CaminhoDaEscada {
    CaminhoDaEscada::EmU {
        inicio: p(0.0, 0.0),
        canto1: p(0.0, 3000.0),
        canto2: p(1000.0, 3000.0),
        fim: p(1000.0, 0.0),
        patamar: 1000.0,
    }
}

/// BLOQ-1: o U alinhado cortado ao longo dos lances (no eixo do lance de x = 0). Começo e fim caem no
/// mesmo x do corte, e a guarda antiga pulava a escada inteira. Tem de sair desenho no corte de prédio
/// e no de nível: os dois lances e o patamar.
#[test]
fn u_alinhado_cortado_ao_longo_dos_lances_tem_desenho_no_predio_e_no_nivel() {
    let (projeto, terreo) = projeto_com_escada(u_alinhado(), 18, 2880.0);
    let predio = gerar_corte(
        &projeto,
        Escopo::Predio,
        p(0.0, -500.0),
        p(0.0, 3500.0),
        Olhar::ParaEsquerda,
        &ParametrosVista::default(),
    );
    let perfis = polilinhas_da_escada(&predio.documento);
    assert!(perfis.len() >= 3, "corte de prédio: {}", perfis.len());

    let nivel = gerar_corte(
        &projeto,
        Escopo::Nivel(Some(terreo)),
        p(0.0, -500.0),
        p(0.0, 3500.0),
        Olhar::ParaEsquerda,
        &ParametrosVista::default(),
    );
    let perfis = polilinhas_da_escada(&nivel.documento);
    assert!(perfis.len() >= 3, "corte de nível: {}", perfis.len());
}

/// BLOQ-1 no caderno: o corte AA segue o lance mais longo da escada. Num U alinhado (lances de 3000 em
/// x = 1000 e x = 2000) ele tem de sair com o desenho da escada, e não em branco.
#[test]
fn corte_aa_do_caderno_com_u_alinhado_tem_desenho_de_escada() {
    let mut projeto = Projeto::novo("Casa com U");
    let (terreo, _) = projeto
        .transacao("casa", |tx| {
            let terreo = tx.inserir(Nivel {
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
                nivel: Some(terreo),
                etiquetas: vec![],
                codigo: 1,
            });
            for (a, b) in [
                ((0.0, 0.0), (6000.0, 0.0)),
                ((6000.0, 0.0), (6000.0, 6000.0)),
                ((6000.0, 6000.0), (0.0, 6000.0)),
                ((0.0, 6000.0), (0.0, 0.0)),
            ] {
                tx.inserir(Parede {
                    ambiente: amb,
                    nivel: None,
                    inicio: PontoPlanta::novo(a.0, a.1),
                    fim: PontoPlanta::novo(b.0, b.1),
                    espessura: 150.0,
                    altura: 2800.0,
                    lado_referencia: modelo::LadoReferencia::Centro,
                    material_face_esquerda: None,
                    material_face_direita: None,
                    fase: Fase::Existente,
                    etiquetas: vec![],
                });
            }
            Ok(terreo)
        })
        .expect("casa");
    projeto
        .transacao("escada", |tx| {
            let superior = tx.inserir(Nivel {
                nome: "Superior".into(),
                elevacao: 2880.0,
                pe_direito: 2600.0,
                ordem: 1,
                etiquetas: vec![],
            });
            tx.inserir(Escada {
                nivel_saida: terreo,
                nivel_chegada: superior,
                caminho: CaminhoDaEscada::EmU {
                    inicio: p(1000.0, 1000.0),
                    canto1: p(1000.0, 4000.0),
                    canto2: p(2000.0, 4000.0),
                    fim: p(2000.0, 1000.0),
                    patamar: 1000.0,
                },
                largura: 1000.0,
                degraus: 18,
                tipo: TipoDeEscada::Escada,
                fase: Fase::Existente,
                etiquetas: vec![],
            });
            Ok(())
        })
        .expect("escada");

    let plano = cad2d::caderno::gerar(&projeto, &cad2d::caderno::OpcoesDoCaderno::default());
    let (de, ate, lado) = plano
        .vistas
        .iter()
        .find_map(|v| match &v.definicao.tipo {
            modelo::TipoDaVista::Corte { de, ate, olhar, .. } if v.definicao.nome == "Corte AA" => {
                Some((*de, *ate, *olhar))
            }
            _ => None,
        })
        .expect("Corte AA");
    let olhar = match lado {
        modelo::LadoDoOlhar::ParaEsquerda => Olhar::ParaEsquerda,
        modelo::LadoDoOlhar::ParaDireita => Olhar::ParaDireita,
    };
    let aa = gerar_corte(
        &projeto,
        Escopo::Predio,
        de,
        ate,
        olhar,
        &ParametrosVista::default(),
    );
    let perfis = polilinhas_da_escada(&aa.documento);
    assert!(
        perfis.len() >= 3,
        "o AA do caderno sai sem a escada: {} polilinhas",
        perfis.len()
    );
}

/// BLOQ-1: reta cortada de través (o plano corta o lance perpendicularmente, em x = 2100). Sai a vista
/// de frente: a largura da escada (1000) e o desenho de z 0 a 2800. A guarda antiga também a apagava.
#[test]
fn reta_cortada_de_traves_sai_de_frente_com_a_largura_da_escada() {
    let (projeto, terreo) = projeto_com_escada(
        CaminhoDaEscada::Reta {
            inicio: p(0.0, 0.0),
            fim: p(4200.0, 0.0),
        },
        16,
        2800.0,
    );
    let corte = gerar_corte(
        &projeto,
        Escopo::Nivel(Some(terreo)),
        p(2100.0, -500.0),
        p(2100.0, 500.0),
        Olhar::ParaEsquerda,
        &ParametrosVista::default(),
    );
    let perfis = polilinhas_da_escada(&corte.documento);
    let (pts, fechada) = perfis
        .iter()
        .find(|(pts, fechada)| *fechada && pts.len() == 4)
        .expect("a vista de frente da reta (4 vértices)");
    assert!(*fechada);
    let x0 = pts.iter().map(|v| v.0).fold(f64::INFINITY, f64::min);
    let x1 = pts.iter().map(|v| v.0).fold(f64::NEG_INFINITY, f64::max);
    let z0 = pts.iter().map(|v| v.1).fold(f64::INFINITY, f64::min);
    let z1 = pts.iter().map(|v| v.1).fold(f64::NEG_INFINITY, f64::max);
    assert!(
        perto(x1 - x0, 1000.0),
        "largura da vista de frente: {}",
        x1 - x0
    );
    assert!(perto(z0, 0.0) && perto(z1, 2800.0), "z: {z0} a {z1}");
}

/// Largura em x de tudo o que a escada desenha no corte (camada AX-ESCADA).
fn largura_no_corte(doc: &modelo::Documento2D) -> f64 {
    let mut xs: Vec<f64> = Vec::new();
    for e in doc.modelo.iter().filter(|e| e.comuns.camada == "AX-ESCADA") {
        match &e.forma {
            Forma2D::Polilinha(pl) => xs.extend(pl.vertices.iter().map(|v| v.x)),
            Forma2D::Linha(l) => xs.extend([l.inicio.x, l.fim.x]),
            _ => {}
        }
    }
    if xs.is_empty() {
        return 0.0;
    }
    let min = xs.iter().copied().fold(f64::INFINITY, f64::min);
    let max = xs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    max - min
}

/// Reta de 3000 mm com o centro na origem, girada `graus` em relação ao eixo do corte (o eixo X).
fn reta_girada(graus: f64, comp: f64) -> CaminhoDaEscada {
    let (sin, cos) = graus.to_radians().sin_cos();
    let meia = comp / 2.0;
    CaminhoDaEscada::Reta {
        inicio: p(-cos * meia, -sin * meia),
        fim: p(cos * meia, sin * meia),
    }
}

/// IMP-1: a largura que o corte desenha para um lance de 3000 e 1000 de largura, com o ângulo de 0 a
/// 90 graus em relação ao plano. Abaixo de 1/4 de avanço por piso (|cos| < 1/4) é a vista de frente,
/// com `largura * |sen| + comprimento * |cos|`. Acima, o perfil, com o avanço `comprimento * |cos|`.
/// No limiar (75 para 76 graus) a largura desenhada salta de cerca de 920 mm: o perfil não tem a largura
/// da escada. É a troca de representação que a regra de 1/4 pede; fica registrado no relatório.
#[test]
fn lance_de_0_a_90_graus_desenha_perfil_ou_vista_de_frente_pela_projecao() {
    let comp = 3000.0;
    let largura = 1000.0;
    let mut erros = Vec::new();
    for graus in 0..=90 {
        let graus = f64::from(graus);
        let (projeto, terreo) = projeto_com_escada(reta_girada(graus, comp), 16, 2800.0);
        let corte = gerar_corte(
            &projeto,
            Escopo::Nivel(Some(terreo)),
            p(-5000.0, 0.0),
            p(5000.0, 0.0),
            Olhar::ParaEsquerda,
            &ParametrosVista::default(),
        );
        let obtida = largura_no_corte(&corte.documento);
        let c = graus.to_radians().cos().abs();
        let s = graus.to_radians().sin().abs();
        let esperada = if c < 0.25 {
            largura * s + comp * c
        } else {
            comp * c
        };
        if (obtida - esperada).abs() > 1e-3 {
            erros.push(format!(
                "{graus} graus: {obtida:.4} em vez de {esperada:.4}"
            ));
        }
    }
    assert!(erros.is_empty(), "{}", erros.join("\n"));
}

/// IMP-1: lance quase perpendicular ao corte, com a ponta desviada 0,1, 1 e 10 mm (a linha de corte
/// de 7 m marcada à mão). A largura desenhada tem de ser a da vista de frente, quase 1000 mm, e não
/// pode sumir (o caso do relatório: 1 mm dava 0,36 mm).
#[test]
fn lance_quase_perpendicular_com_desvio_de_decimos_e_milimetros_mantem_a_largura() {
    let largura = 1000.0;
    for desvio in [0.1, 1.0, 10.0] {
        let comp = (desvio * desvio + 3000.0 * 3000.0_f64).sqrt();
        let caminho = CaminhoDaEscada::Reta {
            inicio: p(0.0, -1500.0),
            fim: p(desvio, 1500.0),
        };
        let (projeto, terreo) = projeto_com_escada(caminho, 16, 2800.0);
        let corte = gerar_corte(
            &projeto,
            Escopo::Nivel(Some(terreo)),
            p(-5000.0, 0.0),
            p(5000.0, 0.0),
            Olhar::ParaEsquerda,
            &ParametrosVista::default(),
        );
        let obtida = largura_no_corte(&corte.documento);
        let s = 3000.0 / comp;
        let c = desvio / comp;
        let esperada = largura * s + comp * c;
        assert!(
            (obtida - esperada).abs() < 1e-6,
            "desvio {desvio} mm: {obtida} em vez de {esperada}"
        );
        assert!(
            (obtida - largura).abs() <= desvio * 1.01 + 1e-6,
            "desvio {desvio} mm: a largura saiu {obtida}, longe de {largura}"
        );
    }
}

/// Um segmento da planta, com as pontas em (x, y).
type Segmento = ((f64, f64), (f64, f64));

/// Todos os segmentos da camada da escada: as linhas e as arestas de cada polilinha (fechada ou não).
fn segmentos_da_escada(doc: &modelo::Documento2D) -> Vec<Segmento> {
    let mut segmentos = Vec::new();
    for e in doc.modelo.iter().filter(|e| e.comuns.camada == "AX-ESCADA") {
        match &e.forma {
            Forma2D::Linha(l) => segmentos.push(((l.inicio.x, l.inicio.y), (l.fim.x, l.fim.y))),
            Forma2D::Polilinha(pl) => {
                let v: Vec<(f64, f64)> = pl.vertices.iter().map(|q| (q.x, q.y)).collect();
                for i in 0..v.len().saturating_sub(1) {
                    segmentos.push((v[i], v[i + 1]));
                }
                if pl.fechada && v.len() > 2 {
                    segmentos.push((v[v.len() - 1], v[0]));
                }
            }
            _ => {}
        }
    }
    segmentos
}

/// Se os segmentos colineares com `a`-`b` (a menos de 1e-3 mm da reta) cobrem o trecho inteiro, de `a` a `b`.
fn cobre_trecho(segmentos: &[Segmento], a: (f64, f64), b: (f64, f64)) -> bool {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let comp = dx.hypot(dy);
    let (ux, uy) = (dx / comp, dy / comp);
    let fora_da_reta = |q: (f64, f64)| ((q.0 - a.0) * uy - (q.1 - a.1) * ux).abs();
    let posicao = |q: (f64, f64)| ((q.0 - a.0) * ux + (q.1 - a.1) * uy) / comp;
    let mut intervalos: Vec<(f64, f64)> = segmentos
        .iter()
        .filter(|(p, q)| fora_da_reta(*p) < 1e-3 && fora_da_reta(*q) < 1e-3)
        .map(|(p, q)| {
            let (tp, tq) = (posicao(*p), posicao(*q));
            (tp.min(tq), tp.max(tq))
        })
        .collect();
    intervalos.sort_by(|x, y| x.0.total_cmp(&y.0));
    let mut alcance = 0.0f64;
    for (t0, t1) in intervalos {
        if t0 > alcance + 1e-6 {
            break;
        }
        alcance = alcance.max(t1);
    }
    alcance >= 1.0 - 1e-6
}

fn girar_ponto(q: PontoPlanta, graus: f64) -> PontoPlanta {
    let (seno, cosseno) = graus.to_radians().sin_cos();
    PontoPlanta::novo(q.x * cosseno - q.y * seno, q.x * seno + q.y * cosseno)
}

/// MEN-B: as quatro arestas de cada lance (os dois lados, o começo e o fim) saem inteiras na planta,
/// com a união das linhas da escada. Vale com o patamar menor que a largura (800 e 600 num L de 1000),
/// com o L de 120 graus de canto e com o U de cantos desencontrados (50 e 400 mm), inteiros e girados.
/// Antes a aresta de começo ou de fim sumia por inteiro quando o patamar não cobria a largura.
#[test]
fn borda_de_cada_lance_sai_inteira_com_patamar_menor_ou_canto_obliquo() {
    let em_l = |patamar: f64, canto_oblicuo: bool| {
        let fim = if canto_oblicuo {
            p(4500.0, 3000.0 * 3f64.sqrt() / 2.0)
        } else {
            p(3000.0, 3000.0)
        };
        CaminhoDaEscada::EmL {
            inicio: p(0.0, 0.0),
            canto: p(3000.0, 0.0),
            fim,
            patamar,
        }
    };
    let em_u = |desencontro: f64| CaminhoDaEscada::EmU {
        inicio: p(0.0, 0.0),
        canto1: p(0.0, 3000.0),
        canto2: p(1000.0, 3000.0 + desencontro),
        fim: p(1000.0, 0.0),
        patamar: 1000.0,
    };
    let casos: Vec<(String, CaminhoDaEscada)> = vec![
        ("L de 1000, patamar 800".into(), em_l(800.0, false)),
        ("L de 1000, patamar 600".into(), em_l(600.0, false)),
        ("L de 120 graus, patamar 1000".into(), em_l(1000.0, true)),
        ("U desencontrado 50".into(), em_u(50.0)),
        ("U desencontrado 400".into(), em_u(400.0)),
    ];
    for (nome, caminho) in casos {
        for graus in [0.0, 120.0] {
            let girado = match caminho {
                CaminhoDaEscada::EmL {
                    inicio,
                    canto,
                    fim,
                    patamar,
                } => CaminhoDaEscada::EmL {
                    inicio: girar_ponto(inicio, graus),
                    canto: girar_ponto(canto, graus),
                    fim: girar_ponto(fim, graus),
                    patamar,
                },
                CaminhoDaEscada::EmU {
                    inicio,
                    canto1,
                    canto2,
                    fim,
                    patamar,
                } => CaminhoDaEscada::EmU {
                    inicio: girar_ponto(inicio, graus),
                    canto1: girar_ponto(canto1, graus),
                    canto2: girar_ponto(canto2, graus),
                    fim: girar_ponto(fim, graus),
                    patamar,
                },
                _ => unreachable!("só L e U"),
            };
            let (projeto, terreo) = projeto_com_escada(girado.clone(), 18, 2880.0);
            let planta = gerar_planta(
                &projeto,
                Escopo::Nivel(Some(terreo)),
                &ParametrosVista::default(),
            );
            let segmentos = segmentos_da_escada(&planta.documento);
            let escada = modelo::Escada {
                nivel_saida: terreo,
                nivel_chegada: terreo,
                caminho: girado,
                largura: 1000.0,
                degraus: 18,
                tipo: TipoDeEscada::Escada,
                fase: Fase::Existente,
                etiquetas: vec![],
            };
            let resolvida = modelo::resolver_escada(&escada, 0.0, 2880.0);
            assert!(
                resolvida.patamar.is_some(),
                "{nome}, {graus} graus: sem patamar"
            );
            for (i, lance) in resolvida.lances.iter().enumerate() {
                let (a, b) = ((lance.inicio.x, lance.inicio.y), (lance.fim.x, lance.fim.y));
                let comp = (b.0 - a.0).hypot(b.1 - a.1);
                let n = (-(b.1 - a.1) / comp * 500.0, (b.0 - a.0) / comp * 500.0);
                let cantos = [
                    ((a.0 + n.0, a.1 + n.1), (b.0 + n.0, b.1 + n.1)),
                    ((b.0 + n.0, b.1 + n.1), (b.0 - n.0, b.1 - n.1)),
                    ((b.0 - n.0, b.1 - n.1), (a.0 - n.0, a.1 - n.1)),
                    ((a.0 - n.0, a.1 - n.1), (a.0 + n.0, a.1 + n.1)),
                ];
                for (lado, (u, v)) in cantos.iter().enumerate() {
                    assert!(
                        cobre_trecho(&segmentos, *u, *v),
                        "{nome}, {graus} graus, lance {i}, aresta {lado} ({u:?}-{v:?}) não sai inteira"
                    );
                }
            }
        }
    }
}
