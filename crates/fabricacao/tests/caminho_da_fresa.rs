//! A cena da janela "Caminho da fresa": o que ela mostra é o que o programa faz, e com erro ela mostra o que
//! deu para montar, sem que saia programa nenhum.

mod comum;

use std::f64::consts::TAU;

use comum::{mm, projeto_com_ferragem, projeto_de_pecas_com_usinagens};
use fabricacao::caminho_da_fresa::{
    CenaDaChapa, CenaDoCaminho, PecaDaCena, TipoDeTraco, cena_do_caminho,
};
use fabricacao::conferidor::{ParaConferir, conferir};
use fabricacao::maquina_no_perfil::perfil_da_maquina;
use fabricacao::perfis_da_empresa::CatalogoDePerfis;
use fabricacao::trajetoria::{Movimento, TipoDeOperacao, trajetorias_do_projeto};
use fabricacao::{
    Nivel, Perfil, UsoDaFresa, gcode_do_projeto, ler_arquivo_de_maquina, perfis_de_fabrica,
    verificar_exportacao,
};
use modelo::{
    CODIGO_A_DEFINIR, Chapa, Face, Material, OrigemUsinagem, Ponto2, Projeto, TipoMaterial,
    Usinagem, Veio,
};

const GENERICA: &[u8] = include_bytes!("dados/maquina-generica.axmaq");

fn importado() -> Perfil {
    let arquivo = ler_arquivo_de_maquina(GENERICA).expect("a máquina genérica é aceita");
    perfil_da_maquina(&arquivo, &CatalogoDePerfis::novo(), "Router").expect("vira perfil")
}

fn furo(x: f64, y: f64, diametro: f64) -> Usinagem {
    Usinagem::Furo {
        face: Face::Principal,
        x: mm(x),
        y: mm(y),
        diametro: mm(diametro),
        profundidade: mm(10.0),
        passante: false,
        escareado: false,
        origem: OrigemUsinagem::Manual,
    }
}

fn recorte(pontos: &[(f64, f64)]) -> Usinagem {
    Usinagem::Recorte {
        contorno: pontos
            .iter()
            .map(|&(x, y)| Ponto2::novo(mm(x), mm(y)))
            .collect(),
        origem: OrigemUsinagem::Manual,
        fita: None,
    }
}

/// Furos de broca e em hélice, rasgo, recorte de dentro e entalhe de canto, em duas peças de 600 x 400, e
/// uma lisa.
fn amostra() -> Projeto {
    let usinada = vec![
        furo(50.0, 60.0, 5.0),
        furo(50.0, 200.0, 8.0),
        furo(300.0, 200.0, 35.0),
        Usinagem::Rasgo {
            face: Face::Principal,
            de: Ponto2::novo(mm(100.0), mm(350.0)),
            ate: Ponto2::novo(mm(500.0), mm(350.0)),
            largura: mm(10.0),
            profundidade: mm(6.0),
            origem: OrigemUsinagem::Manual,
        },
        recorte(&[
            (400.0, 100.0),
            (500.0, 100.0),
            (500.0, 220.0),
            (400.0, 220.0),
        ]),
        recorte(&[(540.0, 0.0), (600.0, 0.0), (600.0, 80.0), (540.0, 80.0)]),
    ];
    projeto_de_pecas_com_usinagens(vec![usinada.clone(), usinada, vec![]], 600.0, 400.0, 18.0)
}

fn mudar_material(projeto: &mut Projeto, novo_refilo: f64, veio: bool) {
    let ids: Vec<_> = projeto.materiais().iter().map(|(id, _)| id).collect();
    projeto
        .transacao("material", |tx| {
            for id in ids {
                tx.alterar(id, |m: &mut Material| {
                    if let TipoMaterial::Chapa {
                        refilo, tem_veio, ..
                    } = &mut m.tipo
                    {
                        *refilo = mm(novo_refilo);
                        *tem_veio = veio;
                    }
                })?;
            }
            Ok(())
        })
        .expect("muda o material");
}

fn codigos(c: &CenaDoCaminho) -> Vec<&str> {
    c.motivos.iter().map(|v| v.codigo).collect()
}

fn com_erro(c: &CenaDaChapa) -> Vec<&str> {
    c.pecas
        .iter()
        .filter(|p| p.com_erro)
        .map(|p| p.numero.as_str())
        .collect()
}

/// Com erro: há o que desenhar, os motivos são os da conferência e nenhum arquivo sai.
fn previa_com_erro(projeto: &Projeto, perfil: &Perfil) -> CenaDoCaminho {
    let cena = cena_do_caminho(projeto, perfil);
    assert!(cena.tem_plano && cena.chapas.iter().any(|c| !c.operacoes.is_empty()));
    assert!(!cena.motivos.is_empty());
    let da_conferencia: Vec<String> = verificar_exportacao(projeto, perfil)
        .into_iter()
        .filter(|v| v.nivel == Nivel::Erro)
        .map(|v| v.mensagem)
        .collect();
    let da_cena: Vec<String> = cena.motivos.iter().map(|v| v.mensagem.clone()).collect();
    assert_eq!(da_cena, da_conferencia);
    assert!(gcode_do_projeto(projeto, perfil).arquivos.is_empty());
    // A trajetória que vale para a máquina vem vazia, menos com a de exemplo: ali quem segura é o G-code.
    assert_eq!(
        trajetorias_do_projeto(projeto, perfil).chapas.is_empty(),
        codigos(&cena) != ["PF005"]
    );
    cena
}

/// O comprimento (µm) e o tempo (ms) de um corte lido do G-code, com a conta escrita aqui.
fn medir(inicio: (i64, i64, i64), m: Movimento) -> (f64, f64) {
    let (x0, y0, z0) = (inicio.0 as f64, inicio.1 as f64, inicio.2 as f64);
    let (plano, z, avanco) = match m {
        Movimento::Corte { x, y, z, avanco } => ((x as f64 - x0).hypot(y as f64 - y0), z, avanco),
        Movimento::Arco {
            x,
            y,
            z,
            cx,
            cy,
            horario,
            avanco,
        } => {
            let (ax, ay) = (x0 - cx as f64, y0 - cy as f64);
            let (bx, by) = ((x - cx) as f64, (y - cy) as f64);
            let mut giro = (ax * by - ay * bx).atan2(ax * bx + ay * by);
            if horario {
                giro = -giro;
            }
            if giro < 0.0 {
                giro += TAU;
            }
            (giro * ax.hypot(ay), z, avanco)
        }
        Movimento::Rapido { .. } => panic!("rápido não é corte"),
    };
    let l = plano.hypot(z as f64 - z0);
    (l, l * 60.0 / f64::from(avanco))
}

/// A prova de que o desenho mostra o que a máquina faria: por ferramenta, o comprimento e o tempo da cena são
/// os dos cortes que o conferidor lê do texto pronto, e o fim de cada corte lido está no desenho.
#[test]
fn os_cortes_da_cena_sao_os_do_gcode_pronto() {
    let (projeto, perfil) = (amostra(), importado());
    let cena = cena_do_caminho(&projeto, &perfil);
    assert!(cena.motivos.is_empty(), "{:?}", cena.motivos);
    let saida = gcode_do_projeto(&projeto, &perfil);
    let trajetorias = trajetorias_do_projeto(&projeto, &perfil);
    let maquina = perfil.maquina.as_ref().expect("máquina");
    let dialeto = maquina.gcode.as_ref().expect("dialeto");
    let um = |m: modelo::Medida| i64::from(m.um());
    assert_eq!(saida.arquivos.len(), cena.chapas.len());
    let (mut arcos, mut ferramentas) = (0, 0);
    for ((texto, trajetoria), chapa) in saida
        .arquivos
        .values()
        .zip(&trajetorias.chapas)
        .zip(&cena.chapas)
    {
        let lido = conferir(&ParaConferir {
            texto: std::str::from_utf8(texto).expect("ASCII"),
            operacoes: &trajetoria.operacoes,
            mesa: &maquina.mesa,
            ferramentas: &maquina.ferramentas,
            comprimento: chapa.comprimento,
            largura: chapa.largura,
            espessura: chapa.espessura,
            passar: um(maquina.corte.as_ref().expect("corte").passar_da_chapa),
            altura_de_troca: um(dialeto.altura_de_troca),
            casas: dialeto.casas_decimais,
            troca_so_com_t: dialeto.troca_so_com_t,
        })
        .expect("o conferidor aceita");
        for f in &chapa.ferramentas {
            let (mut comprimento, mut tempo) = (0.0, 0.0);
            for t in lido.trechos.iter().filter(|t| t.ferramenta == f.posicao) {
                let (l, ms) = medir(t.inicio, t.movimento);
                comprimento += l;
                tempo += ms;
                arcos += usize::from(matches!(t.movimento, Movimento::Arco { .. }));
            }
            // Só o arredondamento de cada operação (0,5 µm e 0,5 ms) e o do raio dos arcos separam as contas.
            let operacoes = chapa
                .operacoes
                .iter()
                .filter(|o| o.ferramenta == f.posicao)
                .count() as f64;
            let folga = operacoes + comprimento * 1e-6;
            assert!(
                (comprimento - f.comprimento as f64).abs() <= folga,
                "T{}: {comprimento} no G-code, {} na cena",
                f.posicao,
                f.comprimento
            );
            assert!((tempo - f.tempo_ms as f64).abs() <= operacoes, "{tempo}");
            assert!(f.comprimento > 0 && f.tempo_ms > 0);
            ferramentas += 1;
        }
        // Nenhum corte lido ficou fora do desenho, e o desenho não tem ferramenta a mais.
        assert!(
            lido.trechos
                .iter()
                .all(|t| chapa.ferramentas.iter().any(|f| f.posicao == t.ferramenta))
        );
        let desenhados: std::collections::HashSet<(i64, i64)> = chapa
            .operacoes
            .iter()
            .flat_map(|o| &o.tracos)
            .filter(|t| t.tipo == TipoDeTraco::Corte)
            .flat_map(|t| t.pontos.iter().copied())
            .collect();
        for t in &lido.trechos {
            let fim = match t.movimento {
                Movimento::Corte { x, y, .. } | Movimento::Arco { x, y, .. } => (x, y),
                Movimento::Rapido { .. } => panic!("rápido não é corte"),
            };
            assert!(desenhados.contains(&fim), "linha {}: {fim:?}", t.linha);
        }
    }
    assert!(arcos > 20 && ferramentas >= 5, "{arcos} {ferramentas}");
}

#[test]
fn as_operacoes_estao_na_ordem_da_maquina_e_a_viagem_liga_as_da_mesma_ferramenta() {
    let (projeto, perfil) = (amostra(), importado());
    let cena = cena_do_caminho(&projeto, &perfil);
    let trajetorias = trajetorias_do_projeto(&projeto, &perfil);
    let (mut seguidas, mut trocas) = (0, 0);
    for (chapa, t) in cena.chapas.iter().zip(&trajetorias.chapas) {
        let da_cena: Vec<_> = chapa
            .operacoes
            .iter()
            .map(|o| (o.tipo, o.ferramenta, o.peca.as_str()))
            .collect();
        let da_maquina: Vec<_> = t
            .operacoes
            .iter()
            .map(|o| (o.tipo, o.ferramenta, o.peca.as_str()))
            .collect();
        assert_eq!(da_cena, da_maquina);
        assert!(
            chapa.operacoes[0]
                .tracos
                .iter()
                .all(|t| t.tipo == TipoDeTraco::Corte),
            "de onde a máquina vem ninguém sabe"
        );
        for par in chapa.operacoes.windows(2) {
            let primeiro = &par[1].tracos[0];
            if par[0].ferramenta == par[1].ferramenta {
                assert_eq!(primeiro.tipo, TipoDeTraco::Viagem);
                assert_eq!(primeiro.pontos[0], par[0].fim);
                seguidas += 1;
            } else {
                assert_eq!(primeiro.tipo, TipoDeTraco::Corte, "depois da troca");
                trocas += 1;
            }
        }
    }
    assert!(seguidas > 0 && trocas > 0, "{seguidas} {trocas}");
    let contorno = cena.chapas[0].operacoes.last().expect("há operação");
    assert_eq!(contorno.tipo, TipoDeOperacao::Contorno);
    assert_eq!(contorno.fundo, 18_500);
}

/// A fresa de contorno que também fura trabalha no começo e volta no fim da chapa: a volta é depois de uma
/// troca, e de onde a máquina vem não se sabe, mesmo que a ferramenta já tenha trabalhado ali.
#[test]
fn a_ferramenta_que_volta_mais_tarde_nao_tem_viagem_na_volta() {
    let mut perfil = importado();
    let maquina = perfil.maquina.as_mut().expect("máquina");
    maquina.ferramentas[0].usos.push(UsoDaFresa::Furo);
    let projeto = amostra();
    let cena = cena_do_caminho(&projeto, &perfil);
    assert!(cena.motivos.is_empty(), "{:?}", cena.motivos);
    assert!(!gcode_do_projeto(&projeto, &perfil).arquivos.is_empty());
    let mut voltas = 0;
    for chapa in &cena.chapas {
        for (i, op) in chapa.operacoes.iter().enumerate().skip(1) {
            let antes = &chapa.operacoes[..i];
            let troca = antes[i - 1].ferramenta != op.ferramenta;
            if troca && antes.iter().any(|o| o.ferramenta == op.ferramenta) {
                let primeiro = &op.tracos[0];
                assert_eq!(primeiro.tipo, TipoDeTraco::Corte, "T{}", op.ferramenta);
                voltas += 1;
            }
        }
        // A tabela continua com uma linha por ferramenta.
        let mut posicoes: Vec<u32> = chapa.ferramentas.iter().map(|f| f.posicao).collect();
        posicoes.sort_unstable();
        posicoes.dedup();
        assert_eq!(posicoes.len(), chapa.ferramentas.len());
    }
    assert!(voltas > 0, "nenhuma ferramenta voltou");
}

/// Os deslocamentos rápidos de um programa, vistos de cima, em micrômetros. Só entende o que o perfil deste
/// arquivo escreve: X e Y em milímetros absolutos, com o zero no canto da chapa.
fn rapidos_do_texto(texto: &str) -> Vec<((i64, i64), (i64, i64))> {
    let mut onde: Option<(i64, i64)> = None;
    let mut rapidos = Vec::new();
    for linha in texto.lines().filter(|l| l.starts_with('G')) {
        let eixo = |letra: char| {
            linha
                .split_whitespace()
                .find_map(|p| p.strip_prefix(letra))
                .and_then(|v| v.parse::<f64>().ok())
                .map(|mm| (mm * 1e3).round() as i64)
        };
        let fim = match (eixo('X'), eixo('Y'), onde) {
            (None, None, _) => continue,
            (Some(x), Some(y), _) => (x, y),
            (x, y, Some(antes)) => (x.unwrap_or(antes.0), y.unwrap_or(antes.1)),
            (_, _, None) => panic!("um eixo só, sem posição: {linha}"),
        };
        if let (Some(antes), true) = (onde, linha.starts_with("G0 "))
            && antes != fim
        {
            rapidos.push((antes, fim));
        }
        onde = Some(fim);
    }
    rapidos
}

/// `fim_da_ferramenta` pode levar a máquina a qualquer lugar antes da troca: toda viagem desenhada está no
/// programa, e as que o programa faz a mais são só as da troca.
#[test]
fn a_viagem_desenhada_e_a_do_programa_mesmo_quando_a_troca_leva_a_maquina() {
    let mut perfil = importado();
    let gcode = perfil.maquina.as_mut().and_then(|m| m.gcode.as_mut());
    gcode.expect("dialeto").fim_da_ferramenta = vec!["M5".to_owned(), "G0 X0 Y0".to_owned()];
    let projeto = amostra();
    let cena = cena_do_caminho(&projeto, &perfil);
    assert!(cena.motivos.is_empty(), "{:?}", cena.motivos);
    let saida = gcode_do_projeto(&projeto, &perfil);
    assert_eq!(saida.arquivos.len(), cena.chapas.len());
    for (texto, chapa) in saida.arquivos.values().zip(&cena.chapas) {
        let mut do_texto = rapidos_do_texto(std::str::from_utf8(texto).expect("ASCII"));
        let da_cena: Vec<_> = chapa
            .operacoes
            .iter()
            .flat_map(|o| &o.tracos)
            .filter(|t| t.tipo == TipoDeTraco::Viagem)
            .flat_map(|t| t.pontos.windows(2).map(|p| (p[0], p[1])))
            .collect();
        assert!(chapa.ferramentas.len() > 1 && !da_cena.is_empty());
        do_texto.retain(|(de, ate)| *de != (0, 0) && *ate != (0, 0));
        assert_eq!(da_cena, do_texto);
    }
}

/// Os pontos do contorno a partir do canto da peça, em mm, em ordem de x e y.
fn cantos(peca: &PecaDaCena) -> Vec<(f64, f64)> {
    let x0 = peca.contorno.iter().map(|p| p.0).min().expect("pontos");
    let y0 = peca.contorno.iter().map(|p| p.1).min().expect("pontos");
    let mut p: Vec<(f64, f64)> = peca
        .contorno
        .iter()
        .map(|p| ((p.0 - x0) as f64 / 1e3, (p.1 - y0) as f64 / 1e3))
        .collect();
    p.sort_by(|a, b| a.partial_cmp(b).expect("número"));
    p.dedup();
    p
}

#[test]
fn a_peca_aparece_como_cortada_com_giro_e_recortes() {
    let com_veio = |veio: Veio| {
        let mut projeto = amostra();
        mudar_material(&mut projeto, 10.0, true);
        let ids: Vec<_> = projeto.chapas().iter().map(|(id, _)| id).collect();
        projeto
            .transacao("veio", |tx| {
                for id in ids {
                    tx.alterar(id, |c: &mut Chapa| c.veio = veio)?;
                }
                Ok(())
            })
            .expect("muda o veio");
        let cena = cena_do_caminho(&projeto, &importado());
        assert_eq!(cena.chapas.len(), 1);
        let recortada = cena.chapas[0]
            .pecas
            .iter()
            .find(|p| p.contorno.len() > 4)
            .expect("a peça do entalhe")
            .clone();
        assert_eq!(recortada.recortes.len(), 1, "o recorte de dentro");
        (cantos(&recortada), recortada)
    };
    // O entalhe de 60 x 80 fica embaixo, no fim do comprimento.
    let (deitada, _) = com_veio(Veio::Comprimento);
    assert_eq!(
        deitada,
        [
            (0.0, 0.0),
            (0.0, 400.0),
            (540.0, 0.0),
            (540.0, 80.0),
            (600.0, 80.0),
            (600.0, 400.0)
        ]
    );
    // Girada 90 graus no anti-horário: o ponto (x, y) vai para (400 - y, x), sem espelhar.
    let (girada, peca) = com_veio(Veio::Largura);
    assert_eq!(
        girada,
        [
            (0.0, 0.0),
            (0.0, 600.0),
            (320.0, 540.0),
            (320.0, 600.0),
            (400.0, 0.0),
            (400.0, 540.0)
        ]
    );
    // O recorte de dentro girou junto: 100 x 120 vira 120 x 100.
    let r = &peca.recortes[0];
    let lado = |v: fn(&(i64, i64)) -> i64| {
        r.iter().map(v).max().expect("pontos") - r.iter().map(v).min().expect("pontos")
    };
    assert_eq!((lado(|p| p.0), lado(|p| p.1)), (120_000, 100_000));
}

#[test]
fn fb009_mostra_o_caminho_e_marca_a_peca_da_ferragem() {
    let cena = previa_com_erro(&projeto_com_ferragem(false), &importado());
    assert_eq!(codigos(&cena), ["FB009"]);
    assert_eq!(com_erro(&cena.chapas[0]).len(), 1);
    // Os furos estão no desenho: é o que se quer conferir.
    let tipos: Vec<_> = cena.chapas[0].operacoes.iter().map(|o| o.tipo).collect();
    assert_eq!(tipos, [TipoDeOperacao::Furo, TipoDeOperacao::Contorno]);
}

#[test]
fn fb026_marca_todas_as_pecas_a_definir_e_so_elas() {
    let mut projeto = projeto_de_pecas_com_usinagens(vec![vec![]; 3], 600.0, 400.0, 18.0);
    let normal = projeto
        .materiais()
        .iter()
        .next()
        .map(|(id, _)| id)
        .expect("o material do projeto");
    let copia = projeto.materiais().obter(normal).expect("material").clone();
    let pecas: Vec<_> = projeto
        .chapas()
        .iter()
        .map(|(id, c)| (id, c.nome.clone()))
        .collect();
    let id_da_peca = |nome: &str| {
        pecas
            .iter()
            .find(|(_, n)| n.as_deref() == Some(nome))
            .expect("peça")
            .0
    };
    let (zero, um) = (id_da_peca("Peça 0"), id_da_peca("Peça 1"));
    projeto
        .transacao("peças a definir", |tx| {
            let a_definir = tx.inserir(Material {
                nome: "A definir 18 mm".into(),
                codigo: CODIGO_A_DEFINIR.into(),
                ..copia.clone()
            });
            for peca in [zero, um] {
                tx.alterar(peca, |c: &mut Chapa| c.material = a_definir)?;
            }
            Ok(())
        })
        .expect("pôr as peças 0 e 1 no material a definir");

    let cena = previa_com_erro(&projeto, &importado());
    assert_eq!(codigos(&cena), ["FB026"]);
    let total: usize = cena.chapas.iter().map(|c| c.pecas.len()).sum();
    assert_eq!(total, 3);
    let com_erro_total: usize = cena.chapas.iter().map(|c| com_erro(c).len()).sum();
    assert_eq!(com_erro_total, 2);
    let marcada = cena
        .chapas
        .iter()
        .find(|c| c.material == "A definir 18 mm")
        .expect("a chapa do material a definir");
    assert_eq!(com_erro(marcada).len(), 2);
    let normal_da_cena = cena
        .chapas
        .iter()
        .find(|c| c.material == "MDF Branco 18")
        .expect("a chapa do material normal");
    assert!(com_erro(normal_da_cena).is_empty());
}

#[test]
fn fb023_por_refilo_zero_marca_so_as_pecas_da_beira() {
    // Peças de 1000 x 600 na chapa de 2750 x 1850: a do meio não encosta na beira da mesa. Com uma mesa
    // maior que a chapa no X, só o zero (embaixo e à esquerda) fica apertado.
    let mut projeto = projeto_de_pecas_com_usinagens(vec![vec![]; 4], 1_000.0, 600.0, 18.0);
    mudar_material(&mut projeto, 0.0, false);
    let mut perfil = importado();
    let mesa = &mut perfil.maquina.as_mut().expect("máquina").mesa;
    (mesa.tamanho_x, mesa.tamanho_y) = (mm(3_000.0), mm(3_000.0));
    let cena = previa_com_erro(&projeto, &perfil);
    assert_eq!(codigos(&cena), ["FB023"]);
    assert_eq!(cena.chapas.len(), 1);
    let chapa = &cena.chapas[0];
    assert_eq!(chapa.operacoes.len(), 4, "todas aparecem cortadas");
    let na_beira: Vec<&str> = chapa
        .pecas
        .iter()
        .filter(|p| p.contorno.iter().any(|q| q.0 == 0 || q.1 == 0))
        .map(|p| p.numero.as_str())
        .collect();
    assert_eq!(com_erro(chapa), na_beira);
    assert!(na_beira.len() > 1 && na_beira.len() < 4, "{na_beira:?}");
}

#[test]
fn fb023_no_meio_do_arco_tambem_marca_a_peca() {
    // Refilo de 2,5 mm e fresa de 6: nas pontas do hexágono só o meio do arco passa da mesa, e quem acha é o
    // gerador do G-code.
    let ponta = |p: [(f64, f64); 3]| recorte(&p);
    let hexagono = vec![
        ponta([(0.0, 75.0), (0.0, 0.0), (100.0, 0.0)]),
        ponta([(100.0, 0.0), (200.0, 0.0), (200.0, 75.0)]),
        ponta([(200.0, 75.0), (200.0, 150.0), (100.0, 150.0)]),
        ponta([(100.0, 150.0), (0.0, 150.0), (0.0, 75.0)]),
    ];
    let mut projeto = projeto_de_pecas_com_usinagens(vec![hexagono], 200.0, 150.0, 18.0);
    mudar_material(&mut projeto, 2.5, false);
    let cena = cena_do_caminho(&projeto, &importado());
    assert_eq!(codigos(&cena), ["FB023"], "{:?}", cena.motivos);
    assert_eq!(com_erro(&cena.chapas[0]).len(), 1);
    assert!(!cena.chapas[0].operacoes.is_empty());
}

#[test]
fn fb020_numa_peca_so_deixa_o_caminho_das_outras() {
    // Furo de 3 mm: nenhuma ferramenta serve. Três peças de 2000 x 1500, uma por chapa.
    let projeto = projeto_de_pecas_com_usinagens(
        vec![
            vec![furo(50.0, 60.0, 3.0)],
            vec![furo(50.0, 60.0, 8.0)],
            vec![],
        ],
        2_000.0,
        1_500.0,
        18.0,
    );
    let cena = previa_com_erro(&projeto, &importado());
    assert_eq!(codigos(&cena), ["FB020"]);
    let por_chapa: Vec<_> = cena
        .chapas
        .iter()
        .map(|c| (com_erro(c).len(), c.operacoes.len()))
        .collect();
    assert_eq!(por_chapa, [(1, 0), (0, 2), (0, 1)]);
}

#[test]
fn chapa_que_nao_cabe_na_mesa_mostra_as_pecas_sem_caminho() {
    let mut perfil = importado();
    perfil.maquina.as_mut().expect("máquina").mesa.tamanho_x = mm(2_000.0);
    let cena = cena_do_caminho(&amostra(), &perfil);
    assert_eq!(codigos(&cena), ["FB023"]);
    assert_eq!(cena.chapas.len(), 1);
    assert_eq!(cena.chapas[0].pecas.len(), 3);
    assert!(cena.chapas[0].operacoes.is_empty() && cena.chapas[0].ferramentas.is_empty());
}

#[test]
fn sem_plano_so_ha_motivos() {
    // A peça é maior que a chapa.
    let projeto = projeto_de_pecas_com_usinagens(vec![vec![]], 3_000.0, 400.0, 18.0);
    let cena = cena_do_caminho(&projeto, &importado());
    assert!(!cena.tem_plano && cena.chapas.is_empty());
    assert_eq!(codigos(&cena), ["CH001", "FB002", "PF002"]);
}

#[test]
fn a_maquina_de_exemplo_mostra_o_caminho_e_diz_que_nao_grava() {
    let exemplo = perfis_de_fabrica()
        .into_iter()
        .find(|p| p.identificacao.nome == fabricacao::perfil::NOME_DO_EXEMPLO_DE_CNC)
        .expect("o de exemplo de CNC");
    assert!(exemplo.maquina.as_ref().is_some_and(|m| m.de_exemplo));
    let cena = previa_com_erro(&amostra(), &exemplo);
    assert_eq!(codigos(&cena), ["PF005"]);
    assert!(cena.chapas.iter().all(|c| com_erro(c).is_empty()));
}
