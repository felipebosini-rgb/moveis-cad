//! Casos do DXF da prancha (etapa 6D): a mesma vista em duas pranchas (uma cópia no modelo), janela
//! sem vista, vista apagada, janela travada, nomes de layout, pranchas que não saem, tracejado e as
//! entradas hostis.

mod comum_dxf;
mod comum_prancha;
mod comum_vistas;

use cad2d::dxf::ler_dxf;
use cad2d::saida::dxf::*;
use comum_dxf::*;
use comum_prancha::*;
use comum_vistas::*;
use modelo::{
    Camada, Desenho2D, DirecaoCardeal, Entidade2D, EscopoDaVista, Forma2D, FormatoDaPrancha, Id,
    Janela, LadoReferencia, Linha, Prancha, Projeto, TipoDaVista, Vetor3D,
};

fn opcoes() -> OpcoesDoDxf {
    OpcoesDoDxf {
        hoje: "2026-12-07".into(),
        ..OpcoesDoDxf::default()
    }
}

fn mensagens(a: &[AvisoDoDxf]) -> Vec<&str> {
    a.iter().map(|x| x.mensagem.as_str()).collect()
}

/// Quantas entidades do tipo e da camada o espaço do modelo tem.
fn contar(d: &modelo::Documento2D, camada: &str, tipo: &str) -> usize {
    d.modelo
        .iter()
        .filter(|e| e.comuns.camada == camada && e.nome_dxf() == tipo)
        .count()
}

/// Uma parede de 5000 mm, a planta 1:50 e duas pranchas (A3) cada uma com uma janela da planta.
fn duas_pranchas_com_a_mesma_planta() -> (Projeto, Id<Prancha>, Id<Prancha>) {
    let mut p = Projeto::novo("Obra");
    let amb = ambiente(&mut p, "Sala", None);
    parede(
        &mut p,
        amb,
        (0.0, 0.0),
        (5000.0, 0.0),
        150.0,
        LadoReferencia::Centro,
    );
    let planta = vista_nova(
        &mut p,
        "Planta baixa",
        50,
        TipoDaVista::Planta {
            escopo: EscopoDaVista::Nivel { nivel: None },
        },
    );
    let (a, da) = criar_prancha(&mut p, "Primeira", 1);
    let (b, db) = criar_prancha(&mut p, "Segunda", 2);
    for (d, n) in [(da, 2), (db, 2)] {
        pr_na_folha(
            &mut p,
            d,
            janela_de_vista(
                n,
                Some(planta),
                (150.0, 150.0),
                (200.0, 150.0),
                (2500.0, 0.0),
            ),
        );
    }
    (p, a, b)
}

#[test]
fn a_mesma_vista_em_duas_pranchas_e_uma_copia_so_no_modelo() {
    let (p, a, b) = duas_pranchas_com_a_mesma_planta();
    let sozinha = montar_documento_das_pranchas(&p, &[a], &opcoes()).expect("uma");
    let juntas = montar_documento_das_pranchas(&p, &[a, b], &opcoes()).expect("duas");
    assert_eq!(juntas.documento.folhas.len(), 2);
    assert_eq!(juntas.layouts[0].nome, "1 - Primeira");
    assert_eq!(juntas.layouts[1].nome, "2 - Segunda");
    // O modelo é o mesmo de uma prancha só: a vista entrou uma vez.
    assert_eq!(
        juntas.documento.modelo.len(),
        sozinha.documento.modelo.len(),
        "uma cópia só no modelo"
    );
    assert_eq!(
        contar(&juntas.documento, "AX-PAREDE", "LINE"),
        contar(&sozinha.documento, "AX-PAREDE", "LINE")
    );
    // As duas janelas apontam para o mesmo lugar do modelo.
    let ja = janelas(&juntas.documento, 0)
        .into_iter()
        .find(|j| j.numero == 2)
        .unwrap();
    let jb = janelas(&juntas.documento, 1)
        .into_iter()
        .find(|j| j.numero == 2)
        .unwrap();
    assert_eq!(ja.centro_vista, jb.centro_vista);
    assert_eq!(ja.altura_vista, jb.altura_vista);
    // Cada layout tem o carimbo com o número de folha dele.
    for (k, esperado) in ["1 de 2", "2 de 2"].into_iter().enumerate() {
        let valor = juntas.documento.folhas[k]
            .entidades
            .iter()
            .find_map(|e| match &e.forma {
                Forma2D::Insercao(i) => i.atributo("FOLHA").map(|a| a.texto.valor.clone()),
                _ => None,
            });
        assert_eq!(valor.as_deref(), Some(esperado));
    }
    // O DXF das duas passa pelo ezdxf.
    let s = gerar_dxf_das_pranchas(&p, &[a, b], &opcoes()).expect("gerar");
    if let Some(f) = conferir_com_o_ezdxf(&s.bytes, "duas") {
        assert_eq!(f["layouts"].as_array().unwrap().len(), 2);
        assert_eq!(f["erros_do_audit"].as_array().unwrap().len(), 0);
    }
}

#[test]
fn a_ordem_das_pranchas_pedidas_manda_na_ordem_das_vagas_e_na_dos_layouts() {
    let (p, a, b) = duas_pranchas_com_a_mesma_planta();
    let d = montar_documento_das_pranchas(&p, &[b, a], &opcoes()).expect("montar");
    assert_eq!(d.layouts[0].prancha, b);
    assert_eq!(d.documento.folhas[0].ordem, 1);
    assert_eq!(d.documento.folhas[1].ordem, 2);
}

#[test]
fn prancha_repetida_ou_inexistente_e_ignorada_e_sem_nenhuma_e_erro() {
    let (p, a, _) = duas_pranchas_com_a_mesma_planta();
    let d = montar_documento_das_pranchas(&p, &[a, a, Id::novo()], &opcoes()).expect("montar");
    assert_eq!(d.documento.folhas.len(), 1);
    assert_eq!(
        montar_documento_das_pranchas(&p, &[], &opcoes()).unwrap_err(),
        ErroDoDxf::SemPranchas
    );
    assert_eq!(
        gerar_dxf_das_pranchas(&p, &[Id::novo()], &opcoes()).unwrap_err(),
        ErroDoDxf::SemPranchas
    );
}

#[test]
fn nome_do_layout_sem_caracteres_proibidos_e_unico() {
    let mut p = Projeto::novo("Obra");
    let (a, _) = criar_prancha(&mut p, "Planta <1/50>: sala?", 1);
    let (b, _) = criar_prancha(&mut p, "Planta <1/50>: sala?", 1 + 100);
    // Dois nomes que, limpos, dariam o mesmo (números iguais não existem; o texto é que repete).
    let d = montar_documento_das_pranchas(&p, &[a, b], &opcoes()).expect("montar");
    let nomes: Vec<&str> = d.layouts.iter().map(|l| l.nome.as_str()).collect();
    assert_eq!(nomes[0], "1 - Planta -1-50-- sala-");
    assert_eq!(nomes[1], "101 - Planta -1-50-- sala-");
    for n in &nomes {
        assert!(!n.contains(['<', '>', '/', '\\', '"', ':', ';', '?', '*', '|', '=', ',']));
    }
    // O arquivo lido de volta tem os mesmos nomes.
    let s = gerar_dxf_das_pranchas(&p, &[a, b], &opcoes()).expect("gerar");
    let lido = ler_dxf(&s.bytes).expect("ler").documento;
    let lidos: Vec<&str> = lido.folhas.iter().map(|f| f.nome.as_str()).collect();
    assert_eq!(lidos, nomes);
}

#[test]
fn vista_apagada_deixa_a_janela_desligada_com_aviso_e_nao_cria_vaga() {
    let (mut p, a, _) = duas_pranchas_com_a_mesma_planta();
    let vista = p
        .vista()
        .vistas()
        .iter()
        .map(|(id, _)| id)
        .next()
        .expect("a vista");
    p.transacao("apagar vista", |tx| tx.remover_vista_em_cascata(vista))
        .expect("apagar");
    let d = montar_documento_das_pranchas(&p, &[a], &opcoes()).expect("montar");
    assert!(
        d.documento.modelo.is_empty(),
        "nenhuma vaga para vista apagada"
    );
    let j = janelas(&d.documento, 0)
        .into_iter()
        .find(|j| j.numero == 2)
        .unwrap();
    assert_eq!(j.estado, 0, "janela desligada");
    assert!(j.altura_vista > 0.0);
    assert!(
        mensagens(&d.avisos)
            .iter()
            .any(|m| m.contains("janela 2") && m.contains("desligada")),
        "{:?}",
        mensagens(&d.avisos)
    );
    // E o arquivo ainda abre no ezdxf.
    let s = gerar_dxf_das_pranchas(&p, &[a], &opcoes()).expect("gerar");
    if let Some(f) = conferir_com_o_ezdxf(&s.bytes, "vista-apagada") {
        assert_eq!(f["erros_do_audit"].as_array().unwrap().len(), 0, "{f}");
    }
}

#[test]
fn alvo_da_vista_apagado_tambem_deixa_a_janela_desligada() {
    let mut p = Projeto::novo("Obra");
    let amb = ambiente(&mut p, "Sala", None);
    let w = parede(
        &mut p,
        amb,
        (0.0, 0.0),
        (5000.0, 0.0),
        150.0,
        LadoReferencia::Centro,
    );
    let elev = vista_nova(
        &mut p,
        "Elevação",
        25,
        TipoDaVista::Elevacao {
            parede: w,
            olhando_para: DirecaoCardeal::Norte,
        },
    );
    let (a, d) = criar_prancha(&mut p, "A", 1);
    pr_na_folha(
        &mut p,
        d,
        janela_de_vista(
            2,
            Some(elev),
            (200.0, 150.0),
            (240.0, 130.0),
            (2500.0, 1350.0),
        ),
    );
    p.transacao("apagar parede", |tx| tx.remover(w).map(|_| ()))
        .expect("apagar");
    let m = montar_documento_das_pranchas(&p, &[a], &opcoes()).expect("montar");
    let j = janelas(&m.documento, 0)
        .into_iter()
        .find(|j| j.numero == 2)
        .unwrap();
    assert_eq!(j.estado, 0);
    assert!(!m.avisos.is_empty());
    assert!(gerar_dxf_das_pranchas(&p, &[a], &opcoes()).is_ok());
}

#[test]
fn janela_travada_vai_com_o_bit_16384_e_volta_travada() {
    let (mut p, a, _) = duas_pranchas_com_a_mesma_planta();
    let (_, desenho) = p
        .vista()
        .desenho_da_prancha(a)
        .map(|(i, d)| (d, i))
        .unwrap();
    p.transacao("travar", |tx| {
        tx.alterar(desenho, |d: &mut Desenho2D| {
            for e in &mut d.documento.folhas[0].entidades {
                if let Forma2D::Janela(j) = &mut e.forma {
                    j.travada = true;
                }
            }
        })
    })
    .expect("travar");
    let s = gerar_dxf_das_pranchas(&p, &[a], &opcoes()).expect("gerar");
    let lido = ler_dxf(&s.bytes).expect("ler").documento;
    let js = janelas(&lido, 0);
    assert!(js.iter().find(|j| j.numero == 2).unwrap().travada);
    assert!(
        !js.iter().find(|j| j.numero == 1).unwrap().travada,
        "a da folha não"
    );
    if let Some(f) = conferir_com_o_ezdxf(&s.bytes, "travada") {
        let js = f["layouts"][0]["janelas"].as_array().unwrap();
        let dois = js.iter().find(|j| j["id"].as_i64() == Some(2)).unwrap();
        assert_eq!(dois["travada"], true);
        let um = js.iter().find(|j| j["id"].as_i64() == Some(1)).unwrap();
        assert_eq!(um["travada"], false);
    }
}

/// Uma linha de 4000 mm numa camada tracejada no modelo do próprio desenho da prancha e uma janela
/// SEM vista (1:20) que a mostra.
fn prancha_com_modelo_proprio(ltscale: f64, escala_da_linha: f64) -> (Projeto, Id<Prancha>) {
    let mut p = Projeto::novo("Obra");
    let (a, d) = criar_prancha(&mut p, "Modelo", 1);
    p.transacao("desenho", |tx| {
        tx.alterar(d, |d: &mut Desenho2D| {
            let doc = &mut d.documento;
            doc.escala_tipos_linha = ltscale;
            let mut t = modelo::TipoLinha::novo("TRACO");
            t.elementos = vec![5.0, -2.0];
            doc.tipos_linha.push(t);
            let mut c = Camada::nova("TRACEJADA");
            c.tipo_linha = "TRACO".into();
            doc.camadas.push(c);
            let mut e = Entidade2D::nova(Forma2D::Linha(Linha {
                inicio: Vetor3D::novo(0.0, 0.0, 0.0),
                fim: Vetor3D::novo(4000.0, 0.0, 0.0),
            }));
            e.comuns.camada = "TRACEJADA".into();
            e.comuns.escala_tipo = escala_da_linha;
            doc.modelo.push(e);
            // Janela sem vista: 1:20 (altura 100 mm mostra 2000 mm).
            let j = Janela {
                centro: Vetor3D::novo(150.0, 150.0, 0.0),
                largura: 200.0,
                altura: 100.0,
                numero: 2,
                centro_vista: Vetor3D::novo(2000.0, 0.0, 0.0),
                altura_vista: 2000.0,
                ..Janela::default()
            };
            doc.folhas[0]
                .entidades
                .push(Entidade2D::nova(Forma2D::Janela(j)));
        })
    })
    .expect("desenho");
    (p, a)
}

#[test]
fn janela_sem_vista_mostra_o_modelo_do_desenho_da_prancha_numa_vaga_propria() {
    let (p, a) = prancha_com_modelo_proprio(1.0, 1.0);
    let m = montar_documento_das_pranchas(&p, &[a], &opcoes()).expect("montar");
    assert_eq!(m.documento.modelo.len(), 1, "a linha do desenho da prancha");
    let j = janelas(&m.documento, 0)
        .into_iter()
        .find(|j| j.numero == 2)
        .unwrap();
    // Sem vista a altura_vista e a escala da janela ficam como estavam.
    assert_eq!(j.altura_vista, 2000.0);
    assert!((j.escala() - 0.05).abs() < 1e-12);
    // Pela regra da janela (a que o AutoCAD usa), o 4000 mm do modelo mede 200 mm no papel.
    let x0 = match &m.documento.modelo[0].forma {
        Forma2D::Linha(l) => l.inicio.x,
        _ => panic!(),
    };
    let s = j.escala();
    let papel_x = |x: f64| j.centro.x + s * (x - j.centro_vista.x);
    assert!((papel_x(x0 + 4000.0) - papel_x(x0) - 200.0).abs() < 1e-9);
    // O meio da janela mostra o meio da linha: (x0 + 2000) cai no centro da janela.
    assert!((papel_x(x0 + 2000.0) - 150.0).abs() < 1e-9);
    // O tracejado: o padrão (5 mm), `$LTSCALE` 1 do desenho e a escala da janela 1/20: com
    // `$PSLTSCALE` 1 o composto usa o `$LTSCALE` 1 e a escala de tipo da entidade leva o 1/20.
    assert_eq!(m.documento.escala_tipos_linha, 1.0);
    assert!((m.documento.modelo[0].comuns.escala_tipo - 0.05).abs() < 1e-12);
}

#[test]
fn tracejado_do_modelo_do_desenho_leva_o_ltscale_do_desenho_e_a_escala_da_linha() {
    let (p, a) = prancha_com_modelo_proprio(4.0, 2.0);
    let m = montar_documento_das_pranchas(&p, &[a], &opcoes()).expect("montar");
    // 4 (LTSCALE) x 2 (escala da linha) x 1/20 (janela) = 0,4.
    assert!((m.documento.modelo[0].comuns.escala_tipo - 0.4).abs() < 1e-12);
    assert_eq!(m.documento.escala_tipos_linha, 1.0);
}

#[test]
fn tracejado_das_vistas_sai_com_o_mesmo_tamanho_no_papel_que_no_pdf() {
    // Na vista: `$LTSCALE` = denominador (50), tracejado de 3 mm: 150 mm no modelo, 3 mm no papel a
    // 1:50. No composto: `$LTSCALE` 1 e `$PSLTSCALE` 1 (3 mm de papel, qualquer escala de janela).
    let (p, a, _) = duas_pranchas_com_a_mesma_planta();
    let m = montar_documento_das_pranchas(&p, &[a], &opcoes()).expect("montar");
    let d = &m.documento;
    assert_eq!(d.escala_tipos_linha, 1.0);
    let tracejado = d
        .tipos_linha
        .iter()
        .find(|t| t.nome == "DASHED")
        .expect("DASHED");
    assert_eq!(tracejado.elementos, vec![3.0, -1.5], "em mm de papel");
    // Nenhuma entidade das vistas mudou a escala de tipo (a dos dois lados multiplica igual).
    assert!(d.modelo.iter().all(|e| e.comuns.escala_tipo == 1.0));
    let s = gerar_dxf_das_pranchas(&p, &[a], &opcoes()).expect("gerar");
    let texto = String::from_utf8_lossy(&s.bytes);
    let linhas: Vec<&str> = texto.lines().map(str::trim).collect();
    let i = linhas.iter().position(|l| *l == "$PSLTSCALE").unwrap();
    assert_eq!(linhas[i + 2], "1");
}

#[test]
fn prancha_sem_desenho_sai_so_com_moldura_e_carimbo_e_com_aviso() {
    let mut p = Projeto::novo("Obra");
    let id = p
        .transacao("prancha", |tx| {
            Ok(tx.inserir(Prancha::nova(
                "Sem desenho",
                1,
                FormatoDaPrancha::A3_PAISAGEM,
            )))
        })
        .unwrap()
        .0;
    let m = montar_documento_das_pranchas(&p, &[id], &opcoes()).expect("montar");
    assert!(
        mensagens(&m.avisos)
            .iter()
            .any(|x| x.contains("não tem desenho"))
    );
    assert!(m.documento.modelo.is_empty());
    assert!(gerar_dxf_das_pranchas(&p, &[id], &opcoes()).is_ok());
}

#[test]
fn desenho_da_prancha_em_polegadas_nao_e_exportado() {
    let mut p = Projeto::novo("Obra");
    let (a, d) = criar_prancha(&mut p, "Polegadas", 1);
    let (b, _) = criar_prancha(&mut p, "Milímetros", 2);
    p.transacao("unidade", |tx| {
        tx.alterar(d, |d: &mut Desenho2D| d.documento.unidade = 1)
    })
    .unwrap();
    let m = montar_documento_das_pranchas(&p, &[a, b], &opcoes()).expect("montar");
    assert_eq!(m.documento.folhas.len(), 1);
    assert_eq!(m.layouts[0].prancha, b);
    assert!(
        mensagens(&m.avisos)
            .iter()
            .any(|x| x.contains("não está em milímetros"))
    );
    // Só ela: nada a exportar.
    assert_eq!(
        montar_documento_das_pranchas(&p, &[a], &opcoes()).unwrap_err(),
        ErroDoDxf::SemPranchas
    );
}

#[test]
fn folha_gigante_e_janela_fora_da_folha_so_avisam() {
    let mut p = Projeto::novo("Obra");
    let id = p
        .transacao("prancha", |tx| {
            let id = tx.criar_prancha(Prancha::nova(
                "Gigante",
                1,
                FormatoDaPrancha::Personalizado {
                    largura: 5000.0,
                    altura: 5000.0,
                },
            ))?;
            Ok(id)
        })
        .unwrap()
        .0;
    let d = p.vista().desenho_da_prancha(id).unwrap().0;
    pr_na_folha(
        &mut p,
        d,
        janela_de_vista(2, None, (6000.0, 100.0), (200.0, 150.0), (0.0, 0.0)),
    );
    let m = montar_documento_das_pranchas(&p, &[id], &opcoes()).expect("montar");
    assert!(
        mensagens(&m.avisos)
            .iter()
            .any(|x| x.contains("passa da borda"))
    );
    let s = gerar_dxf_das_pranchas(&p, &[id], &opcoes()).expect("gerar");
    let lido = ler_dxf(&s.bytes).expect("ler").documento;
    assert_eq!(lido.folhas.len(), 1);
}

#[test]
fn a_janela_maior_que_a_vista_nao_enxerga_a_vizinha_no_modelo() {
    use cad2d::documento::envolver_entidade;
    // Planta pequena (parede de 1000 mm) numa janela larga (200 mm a 1:50 = 10 000 mm de modelo) e,
    // depois dela, a elevação de outra parede de 5000 mm: a folga mínima de 2000 mm não bastaria.
    let mut p = Projeto::novo("Obra");
    let amb = ambiente(&mut p, "Sala", None);
    let w = parede(
        &mut p,
        amb,
        (0.0, 0.0),
        (1000.0, 0.0),
        150.0,
        LadoReferencia::Centro,
    );
    let planta = vista_nova(
        &mut p,
        "Planta",
        50,
        TipoDaVista::Planta {
            escopo: EscopoDaVista::Nivel { nivel: None },
        },
    );
    let elev = vista_nova(
        &mut p,
        "Elevação",
        25,
        TipoDaVista::Elevacao {
            parede: w,
            olhando_para: DirecaoCardeal::Norte,
        },
    );
    let (a, d) = criar_prancha(&mut p, "A", 1);
    pr_na_folha(
        &mut p,
        d,
        janela_de_vista(
            2,
            Some(planta),
            (110.0, 150.0),
            (200.0, 150.0),
            (500.0, 0.0),
        ),
    );
    pr_na_folha(
        &mut p,
        d,
        janela_de_vista(
            3,
            Some(elev),
            (320.0, 150.0),
            (150.0, 150.0),
            (500.0, 1000.0),
        ),
    );
    // Só a planta, e depois as duas vistas.
    let (so_planta, _) = {
        let (q, b) = {
            let mut q = p.clone();
            let (b, db) = criar_prancha(&mut q, "B", 2);
            pr_na_folha(
                &mut q,
                db,
                janela_de_vista(
                    2,
                    Some(planta),
                    (110.0, 150.0),
                    (200.0, 150.0),
                    (500.0, 0.0),
                ),
            );
            (q, b)
        };
        (
            montar_documento_das_pranchas(&q, &[b], &opcoes()).expect("planta"),
            (),
        )
    };
    let juntas = montar_documento_das_pranchas(&p, &[a], &opcoes()).expect("duas");
    let regiao = |doc: &modelo::Documento2D| {
        let j = janelas(doc, 0).into_iter().find(|j| j.numero == 2).unwrap();
        let r = (j.largura / 2.0 * 50.0).hypot(j.altura / 2.0 * 50.0);
        (j.centro_vista.x - r, j.centro_vista.x + r)
    };
    let (x0, x1) = regiao(&juntas.documento);
    assert_eq!(
        regiao(&so_planta.documento),
        (x0, x1),
        "mesma vaga, mesma região"
    );
    let dentro = |doc: &modelo::Documento2D| {
        doc.modelo
            .iter()
            .filter(|e| envolver_entidade(e).is_some_and(|c| c.max.x >= x0 && c.min.x <= x1))
            .count()
    };
    assert_eq!(
        dentro(&juntas.documento),
        dentro(&so_planta.documento),
        "nada da elevação cai na região da janela da planta"
    );
}
