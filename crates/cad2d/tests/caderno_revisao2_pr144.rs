//! Correções da 2ª revisão Opus do PR 144 (tela do caderno de arquitetura). Cada achado (S1 a S7) tem
//! aqui o seu teste, que falhava antes da correção. As sondas da revisão viraram testes.

#[path = "comum/casa_d7.rs"]
mod casa_d7;

use cad2d::caderno::{
    CAMPO_NAO_CABE, CARIMBO_PENDENCIA, ConfigDaVista, DadosDoCarimboDoCaderno, EscalaPedida,
    FolhaPedida, OpcoesDoCaderno, aplicar, exportar_pdf_caderno, gerar, gerar_com_dados,
    selo_da_prancha_na_exportacao,
};
use cad2d::prancha::{OpcoesDaPrancha, PacoteDoCarimbo};
use cad2d::saida::pdf::OpcoesDoPdf;
use modelo::{
    Agua, Ambiente, Bloco, Cobertura, DefinicaoAtributo, Entidade2D, Fase, Forma2D,
    FormatoDaPrancha, Id, LadoReferencia, Nivel, Parede, PontoPlanta, Prancha, Projeto,
    Propriedades, Texto, Vetor3D,
};

/// FNV-1a de 64 bits, igual ao do caderno (a impressão digital gravada em `ASSINATURA_CADERNO`).
fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

/// Põe as pranchas do caderno como a main as deixava (antes do registro `CAMPOS_DO_CADERNO`): só
/// `ORIGEM_CADERNO`, `MODO_CADERNO` e a `FASE` que o caderno antigo gravava, com a impressão digital dela.
fn como_da_main(p: &mut Projeto, fase_antiga: &str) {
    let ids: Vec<Id<Prancha>> = p.pranchas().iter().map(|(id, _)| id).collect();
    for id in ids {
        let pr = p.obter(id).unwrap().clone();
        let (_, des) = p.vista().desenho_da_prancha(id).unwrap();
        let doc = des.documento.clone();
        let mut carimbo = pr.carimbo.clone();
        carimbo
            .campos
            .retain(|k, _| k == "ORIGEM_CADERNO" || k == "MODO_CADERNO");
        carimbo
            .campos
            .insert("FASE".to_owned(), fase_antiga.to_owned());
        let mut para_hash = carimbo.clone();
        para_hash.campos.remove("ORIGEM_CADERNO");
        para_hash.campos.remove("MODO_CADERNO");
        let texto = serde_json::to_string(&(
            &pr.nome,
            pr.numero,
            &pr.formato,
            &pr.margens,
            &para_hash,
            &doc,
        ))
        .unwrap();
        carimbo.campos.insert(
            "ASSINATURA_CADERNO".to_owned(),
            format!("{:016x}", fnv1a(texto.as_bytes())),
        );
        p.transacao("como da main", |tx| {
            tx.alterar(id, |x: &mut Prancha| x.carimbo = carimbo.clone())
        })
        .unwrap();
    }
}

/// A FASE de cada prancha criada numa geração.
fn fases_das(projeto: &Projeto, ids: &[Id<Prancha>]) -> Vec<String> {
    ids.iter()
        .map(|id| {
            projeto
                .obter(*id)
                .unwrap()
                .carimbo
                .campos
                .get("FASE")
                .cloned()
                .unwrap_or_default()
        })
        .collect()
}

/// S1 (2ª revisão, regressão da P5): a prancha gerada pela main não tem o registro dos campos. A FASE que o
/// caderno antigo gravou ("Projeto Executivo" ou "CONFERIR") não é edição à mão: a fase escolhida na
/// regeneração vale, e continua valendo nas gerações seguintes.
#[test]
fn s1_fase_gravada_pelo_caderno_antigo_nao_vira_edicao_a_mao() {
    for fase_antiga in ["Projeto Executivo", "CONFERIR"] {
        let mut casa = casa_d7::montar_casa_d7();
        let plano = gerar(&casa.projeto, &OpcoesDoCaderno::default());
        aplicar(&mut casa.projeto, &plano).unwrap();
        como_da_main(&mut casa.projeto, fase_antiga);
        let total = casa.projeto.pranchas().iter().count();

        let op = OpcoesDoCaderno {
            fase: "Anteprojeto".into(),
            ..OpcoesDoCaderno::default()
        };
        let plano2 = gerar(&casa.projeto, &op);
        let res = aplicar(&mut casa.projeto, &plano2).unwrap();
        let fases = fases_das(&casa.projeto, &res.pranchas_criadas);
        assert_eq!(
            casa.projeto.pranchas().iter().count(),
            total,
            "a regeneração não pode duplicar pranchas (antiga FASE «{fase_antiga}»)"
        );
        assert!(
            fases.iter().all(|f| f == "Anteprojeto"),
            "FASE antiga «{fase_antiga}» levada como edição à mão: {fases:?}"
        );

        let op3 = OpcoesDoCaderno {
            fase: "Projeto legal".into(),
            ..OpcoesDoCaderno::default()
        };
        let plano3 = gerar(&casa.projeto, &op3);
        let res3 = aplicar(&mut casa.projeto, &plano3).unwrap();
        let fases3 = fases_das(&casa.projeto, &res3.pranchas_criadas);
        assert!(
            fases3.iter().all(|f| f == "Projeto legal"),
            "a FASE ficou presa na terceira geração: {fases3:?}"
        );
    }
}

/// S2 (2ª revisão, P5 incompleta): editar só a revisão ou a data do carimbo não preserva a prancha inteira. A
/// regeneração a substitui pela nova, com a revisão e a data editadas. As pranchas que conferem (as
/// gravadas pela versão da P5, sem edição) continuam conferindo: nenhuma é preservada.
#[test]
fn s2_revisao_e_data_editadas_nao_duplicam_a_prancha() {
    let mut casa = casa_d7::montar_casa_d7();
    let plano = gerar(&casa.projeto, &OpcoesDoCaderno::default());
    let res = aplicar(&mut casa.projeto, &plano).unwrap();
    let total = casa.projeto.pranchas().iter().count();
    let id_rev = res.pranchas_criadas[1];
    let id_data = res.pranchas_criadas[2];
    let nome_rev = casa.projeto.obter(id_rev).unwrap().nome.clone();
    let nome_data = casa.projeto.obter(id_data).unwrap().nome.clone();
    casa.projeto
        .transacao("revisão e data", |tx| {
            tx.alterar(id_rev, |p: &mut Prancha| p.carimbo.revisao = "R01".into())?;
            tx.alterar(id_data, |p: &mut Prancha| {
                p.carimbo.data = Some("2026-12-01".into())
            })
        })
        .unwrap();

    let plano2 = gerar(&casa.projeto, &OpcoesDoCaderno::default());
    let res2 = aplicar(&mut casa.projeto, &plano2).unwrap();
    assert!(
        res2.pranchas_preservadas.is_empty(),
        "editar revisão ou data preservou pranchas: {:?}",
        res2.pranchas_preservadas
    );
    assert_eq!(
        casa.projeto.pranchas().iter().count(),
        total,
        "a revisão e a data editadas duplicaram pranchas"
    );
    let com = |nome: &str| {
        casa.projeto
            .pranchas()
            .iter()
            .filter(|(_, p)| p.nome == nome)
            .map(|(_, p)| p.clone())
            .collect::<Vec<_>>()
    };
    let rev = com(&nome_rev);
    assert_eq!(rev.len(), 1);
    assert_eq!(
        rev[0].carimbo.revisao, "R01",
        "a revisão editada não foi levada"
    );
    let dat = com(&nome_data);
    assert_eq!(dat.len(), 1);
    assert_eq!(
        dat[0].carimbo.data.as_deref(),
        Some("2026-12-01"),
        "a data editada não foi levada"
    );
}

/// Casa D7 com uma edícula de 3 x 3 m (eixo) num ambiente, com nível (o Térreo) ou sem nível.
fn com_edicula(sem_nivel: bool) -> Projeto {
    let mut casa = casa_d7::montar_casa_d7();
    let nivel_t = casa.nivel_terreo;
    casa.projeto
        .transacao("edícula", |tx| {
            let amb = tx.inserir(Ambiente {
                nome: "Edícula".into(),
                pe_direito: 2800.0,
                ordem: 2,
                nivel: if sem_nivel { None } else { Some(nivel_t) },
                etiquetas: vec![],
                codigo: 3,
            });
            let parede = |a: (f64, f64), b: (f64, f64)| Parede {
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
            };
            tx.inserir(parede((12000.0, 0.0), (15000.0, 0.0)));
            tx.inserir(parede((15000.0, 0.0), (15000.0, 3000.0)));
            tx.inserir(parede((15000.0, 3000.0), (12000.0, 3000.0)));
            tx.inserir(parede((12000.0, 3000.0), (12000.0, 0.0)));
            Ok(())
        })
        .unwrap();
    casa.projeto
}

/// A área construída que o carimbo do caderno mostra.
fn area_construida(p: &Projeto) -> String {
    let plano = gerar_com_dados(
        p,
        &OpcoesDoCaderno::default(),
        &DadosDoCarimboDoCaderno::default(),
    );
    plano
        .carimbo
        .campos
        .get("AREA_CONSTRUIDA")
        .cloned()
        .unwrap_or_default()
}

/// S3 (2ª revisão): a parede de um ambiente sem nível, num projeto com níveis, entra na área construída uma só
/// vez (no nível mais baixo, como na planta). Esperado: 100,245 m² do Térreo e do Superior (casa D7) mais a
/// edícula de 3,15 x 3,15 m (9,9225 m²), 110,17 m².
#[test]
fn s3_parede_sem_nivel_conta_uma_vez_na_area_construida() {
    let com_nivel = area_construida(&com_edicula(false));
    let sem_nivel = area_construida(&com_edicula(true));
    assert_eq!(com_nivel, "110,17 m²");
    assert_eq!(
        sem_nivel, com_nivel,
        "a parede de ambiente sem nível contou duas vezes"
    );
}

/// Os fluxos do PDF descompactados (o texto das pranchas fica neles).
fn conteudo_descompactado(pdf: &[u8]) -> Vec<u8> {
    let mut saida = Vec::new();
    let mut i = 0;
    while let Some(pos) = pdf[i..].windows(7).position(|w| w == b"stream\n") {
        let inicio = i + pos + 7;
        let Some(fim_rel) = pdf[inicio..].windows(9).position(|w| w == b"endstream") else {
            break;
        };
        let fim = inicio + fim_rel;
        if let Ok(bytes) = miniz_oxide::inflate::decompress_to_vec_zlib(&pdf[inicio..fim]) {
            saida.extend_from_slice(&bytes);
            saida.push(b'\n');
        }
        i = fim + 9;
    }
    saida
}

/// Um projeto com uma pendência (cobertura sem caimento): o caderno gera o selo CONFERIR.
fn projeto_com_pendencia() -> Projeto {
    let mut projeto = Projeto::novo("S4");
    projeto
        .transacao("nível e cobertura sem caimento", |tx| {
            let nivel = tx.inserir(Nivel {
                nome: "Térreo".into(),
                elevacao: 0.0,
                pe_direito: 2800.0,
                ordem: 0,
                etiquetas: vec![],
            });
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
        .unwrap();
    projeto
}

/// Um bloco de carimbo da empresa com os atributos dados (um por etiqueta, na linha de baixo).
fn bloco_da_empresa(etiquetas: &[&str]) -> Bloco {
    let attdef = |etiqueta: &str, x: f64| Entidade2D {
        id: Id::novo(),
        comuns: Propriedades::default(),
        forma: Forma2D::DefinicaoAtributo(DefinicaoAtributo {
            texto: Texto {
                posicao: Vetor3D::novo(x, 5.0, 0.0),
                ponto_alinhamento: Vetor3D::novo(x, 5.0, 0.0),
                altura: 3.0,
                ..Texto::default()
            },
            etiqueta: etiqueta.to_owned(),
            opcoes: 0,
            pergunta: String::new(),
        }),
    };
    let mut b = Bloco::novo("CARIMBO_DA_EMPRESA");
    b.entidades = etiquetas
        .iter()
        .enumerate()
        .map(|(i, e)| attdef(e, 10.0 + 40.0 * i as f64))
        .collect();
    b
}

fn pacote_da_empresa(bloco: Bloco) -> PacoteDoCarimbo {
    PacoteDoCarimbo {
        bloco,
        dependencias: vec![],
        camadas: vec![],
        tipos_linha: vec![],
        estilos_texto: vec![],
    }
}

/// S4 (2ª revisão, regressão do R2): com pendência, o carimbo da empresa sem OBSERVACOES leva o selo CONFERIR na
/// FASE, qualquer que seja a fase (como na main). Antes, só a fase padrão tinha o selo; nas outras ele
/// sumia do PDF rascunho.
#[test]
fn s4_selo_conferir_no_carimbo_da_empresa_sem_observacoes() {
    let bloco = bloco_da_empresa(&["FOLHA", "FASE"]);
    for fase in ["Projeto Executivo", "Anteprojeto"] {
        let mut projeto = projeto_com_pendencia();
        let opcoes = OpcoesDoCaderno {
            fase: fase.to_owned(),
            ..OpcoesDoCaderno::default()
        };
        let dados = DadosDoCarimboDoCaderno {
            carimbo_da_empresa: Some(pacote_da_empresa(bloco.clone())),
            ..DadosDoCarimboDoCaderno::default()
        };
        let plano = gerar_com_dados(&projeto, &opcoes, &dados);
        assert!(
            !plano.avisos.iter().any(|a| a.contains("não tem campo")),
            "bloco com FASE não deve avisar: {:?}",
            plano.avisos
        );
        let res = aplicar(&mut projeto, &plano).expect("aplicar");
        let id = res.pranchas_criadas[0];
        let selo = selo_da_prancha_na_exportacao(&projeto, id).expect("selo");
        assert_eq!(
            selo.campos.get("FASE").map(String::as_str),
            Some(CARIMBO_PENDENCIA),
            "fase «{fase}»: o selo CONFERIR não foi para a FASE"
        );
        let pdf = exportar_pdf_caderno(
            &projeto,
            &[id],
            &OpcoesDaPrancha::default(),
            &OpcoesDoPdf::default(),
            true,
        )
        .expect("pdf rascunho");
        assert!(
            conteudo_descompactado(&pdf.bytes)
                .windows(8)
                .any(|w| w == b"CONFERIR"),
            "fase «{fase}»: o PDF rascunho sai sem CONFERIR"
        );
    }
}

/// S4: o carimbo da empresa sem FASE nem OBSERVACOES não tem onde pôr o selo: o caderno avisa.
#[test]
fn s4_carimbo_da_empresa_sem_campo_para_o_selo_avisa() {
    let projeto = projeto_com_pendencia();
    let dados = DadosDoCarimboDoCaderno {
        carimbo_da_empresa: Some(pacote_da_empresa(bloco_da_empresa(&["FOLHA"]))),
        ..DadosDoCarimboDoCaderno::default()
    };
    let plano = gerar_com_dados(&projeto, &OpcoesDoCaderno::default(), &dados);
    assert!(
        plano
            .avisos
            .iter()
            .any(|a| a.contains("carimbo da empresa não tem campo para o selo CONFERIR")),
        "avisos: {:?}",
        plano.avisos
    );
}

/// Os avisos do plano do caderno (sem a área construída, que é de `area_construida`).
fn avisos_do_caderno(p: &Projeto) -> Vec<String> {
    gerar_com_dados(
        p,
        &OpcoesDoCaderno::default(),
        &DadosDoCarimboDoCaderno::default(),
    )
    .avisos
}

/// S5 (2ª revisão): um contorno externo aberto (folga entre paredes) não reduz a área em silêncio. A casa D7 com a
/// parede leste do Térreo encurtada 200 mm (folga no canto) cai, no Térreo, para a soma dos cômodos (48,00 m²),
/// com aviso: 50,1225 do Superior mais 48,00, 98,12 m². Antes: 92,34 m², sem aviso.
#[test]
fn s5_contorno_aberto_cai_para_os_comodos_com_aviso() {
    let mut casa = casa_d7::montar_casa_d7();
    let amb_t = casa
        .projeto
        .ambientes()
        .iter()
        .find(|(_, a)| a.nome == "Pavimento Térreo")
        .map(|(id, _)| id)
        .unwrap();
    let leste = casa
        .projeto
        .paredes()
        .iter()
        .find(|(_, p)| {
            p.ambiente == amb_t && p.inicio.x == 8000.0 && p.fim.x == 8000.0 && p.inicio.y == 0.0
        })
        .map(|(id, _)| id)
        .unwrap();
    casa.projeto
        .transacao("encurtar", |tx| {
            tx.alterar(leste, |p: &mut Parede| {
                p.fim = PontoPlanta::novo(8000.0, 5800.0)
            })
        })
        .unwrap();
    assert_eq!(area_construida(&casa.projeto), "98,12 m²");
    let avisos = avisos_do_caderno(&casa.projeto);
    assert!(
        avisos
            .iter()
            .any(|a| a.starts_with("O nível Térreo") && a.contains("não fecha")),
        "o contorno aberto saiu sem aviso: {avisos:?}"
    );
}

/// S5: a parede da fase Demolir não conta na área construída: a edícula demolida sai da conta.
#[test]
fn s5_parede_demolir_nao_conta_na_area() {
    let base = area_construida(&casa_d7::montar_casa_d7().projeto);
    let mut p = com_edicula(false);
    let edicula = p
        .ambientes()
        .iter()
        .find(|(_, a)| a.nome == "Edícula")
        .map(|(id, _)| id)
        .unwrap();
    let paredes: Vec<Id<Parede>> = p
        .paredes()
        .iter()
        .filter(|(_, w)| w.ambiente == edicula)
        .map(|(id, _)| id)
        .collect();
    p.transacao("demolir a edícula", |tx| {
        for id in &paredes {
            tx.alterar(*id, |w: &mut Parede| w.fase = Fase::Demolir)?;
        }
        Ok(())
    })
    .unwrap();
    assert_eq!(area_construida(&p), base, "a parede demolida ainda conta");
}

/// S6 (2ª revisão): o que os comentários dizem sobre o 1:50 na A3 é verdade. A planta da casa D7 em 1:50, com a
/// escala fixa, cabe na A3 paisagem sem folga; com a folga de 10% da escala automática, não cabe, e a
/// automática escolhe outra escala.
#[test]
fn s6_1_50_cabe_a3_sem_folga_e_nao_com_a_folga_da_automatica() {
    let a3 = FormatoDaPrancha::A3_PAISAGEM;
    let mut casa = casa_d7::montar_casa_d7();
    let mut op = OpcoesDoCaderno::default();
    op.vistas.planta = ConfigDaVista {
        escala: EscalaPedida::Fixa(50),
        folha: FolhaPedida::Fixa(a3),
    };
    let plano = gerar(&casa.projeto, &op);
    let res = aplicar(&mut casa.projeto, &plano).unwrap();
    let planta = res
        .pranchas_criadas
        .iter()
        .find(|id| casa.projeto.obter(**id).unwrap().nome == "Planta - Térreo")
        .copied()
        .expect("prancha da planta do Térreo");
    assert!(
        !casa
            .projeto
            .obter(planta)
            .unwrap()
            .carimbo
            .campos
            .contains_key(CAMPO_NAO_CABE),
        "o 1:50 fixo não cabe na A3 sem folga"
    );

    op.vistas.planta.escala = EscalaPedida::Automatica;
    let plano2 = gerar(&casa.projeto, &op);
    let escala = plano2
        .vistas
        .iter()
        .find(|v| v.definicao.nome == "Planta - Térreo")
        .map(|v| v.definicao.escala.denominador())
        .expect("vista da planta do Térreo");
    assert_ne!(
        escala, 50,
        "a escala automática pôs 1:50 com a folga de 10%"
    );
}

/// CRC-32 (IEEE) de um trecho, para montar o cabeçalho de um PNG de teste.
fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for b in bytes {
        crc ^= u32::from(*b);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xedb8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

/// Um trecho de PNG (tipo e dados) com o seu tamanho e CRC.
fn trecho_png(tipo: &[u8; 4], dados: &[u8]) -> Vec<u8> {
    let mut td = tipo.to_vec();
    td.extend_from_slice(dados);
    let mut saida = u32::try_from(dados.len()).unwrap().to_be_bytes().to_vec();
    saida.extend_from_slice(&td);
    saida.extend_from_slice(&crc32(&td).to_be_bytes());
    saida
}

/// Um PNG só com o IHDR (largura, altura, 16 bits, RGBA) e um IDAT de mentira: o cabeçalho diz o tamanho e o
/// formato, e o leitor chega até o IDAT sem decodificar. Basta para a conta de memória do logotipo.
fn png_so_cabecalho_16_bits(largura: u32, altura: u32) -> Vec<u8> {
    let mut ihdr = largura.to_be_bytes().to_vec();
    ihdr.extend_from_slice(&altura.to_be_bytes());
    ihdr.extend_from_slice(&[16, 6, 0, 0, 0]);
    let mut png = vec![137, 80, 78, 71, 13, 10, 26, 10];
    png.extend(trecho_png(b"IHDR", &ihdr));
    png.extend(trecho_png(
        b"IDAT",
        &[0x78, 0x9c, 0x03, 0x00, 0x00, 0x00, 0x00, 0x01],
    ));
    png.extend(trecho_png(b"IEND", &[]));
    png
}

/// S7 (2ª revisão): um PNG de 16 bits por canal grande demais recebe a frase que diz o formato e o que fazer.
/// Antes, a conta usava 4 bytes por pixel e o erro era "não é um PNG ou JPEG legível: Memory limit exceeded".
#[test]
fn s7_png_de_16_bits_grande_demais_tem_mensagem_propria() {
    let pasta = std::env::temp_dir().join(format!("axiordos-rev2-s7-{}", std::process::id()));
    std::fs::create_dir_all(&pasta).unwrap();
    let caminho = pasta.join("rgba16_grande.png");
    std::fs::write(&caminho, png_so_cabecalho_16_bits(3000, 3000)).unwrap();
    let erro = cad2d::caderno::carregar_logotipo(&caminho).expect_err("16 bits grande não é lido");
    assert!(
        erro.contains("formato de imagem não suportado: PNG de 16 bits; salve em 8 bits"),
        "mensagem: {erro}"
    );
}

/// S7: um PNG de 16 bits pequeno continua sendo lido (o crate o reduz a 8 bits).
#[test]
fn s7_png_de_16_bits_pequeno_continua_lido() {
    let pasta = std::env::temp_dir().join(format!("axiordos-rev2-s7-ok-{}", std::process::id()));
    std::fs::create_dir_all(&pasta).unwrap();
    let caminho = pasta.join("rgba16_pequeno.png");
    let img: image::ImageBuffer<image::Rgba<u16>, Vec<u16>> =
        image::ImageBuffer::from_pixel(8, 8, image::Rgba([60000u16, 0, 0, 65535]));
    image::DynamicImage::ImageRgba16(img)
        .save(&caminho)
        .unwrap();
    let logo = cad2d::caderno::carregar_logotipo(&caminho).expect("16 bits pequeno é lido");
    assert_eq!((logo.largura_px, logo.altura_px), (8, 8));
}
