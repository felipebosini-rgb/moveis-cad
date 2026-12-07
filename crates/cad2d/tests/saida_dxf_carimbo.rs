//! Carimbo importado de DXF (etapa 6D) no DXF da prancha: a prancha A3 do aceite com o carimbo da
//! empresa (bloco em mm e arquivo de WBLOCK em polegadas) aplicado e **exportado de volta**: nosso
//! leitor e o ezdxf (auditoria sem erro, INSERT com os ATTRIB preenchidos, blocos e dependências).
//! Também grava os DXF de exemplo (`gravar_amostras`, ignorado: precisa de pasta de destino).

mod comum_dxf;
mod comum_prancha;
mod comum_vistas;

use cad2d::dxf::{gravar_dxf, ler_dxf};
use cad2d::prancha::{
    OpcoesDaImportacao, PacoteDoCarimbo, importar_carimbo_dxf, incorporar_carimbo,
};
use cad2d::saida::dxf::*;
use comum_dxf::*;
use modelo::{
    Bloco, Camada, DefinicaoAtributo, Desenho2D, Documento2D, Entidade2D, Forma2D, Id, Insercao,
    Linha, ModeloDoCarimbo, Prancha, Projeto, Texto, Vetor3D,
};

fn linha(x0: f64, y0: f64, x1: f64, y1: f64) -> Entidade2D {
    let mut e = Entidade2D::nova(Forma2D::Linha(Linha {
        inicio: Vetor3D::novo(x0, y0, 0.0),
        fim: Vetor3D::novo(x1, y1, 0.0),
    }));
    e.comuns.camada = "CARIMBO-EMPRESA".into();
    e
}

fn attdef(etiqueta: &str, valor: &str, x: f64, y: f64, altura: f64) -> Entidade2D {
    let mut e = Entidade2D::nova(Forma2D::DefinicaoAtributo(DefinicaoAtributo {
        texto: Texto {
            posicao: Vetor3D::novo(x, y, 0.0),
            ponto_alinhamento: Vetor3D::novo(x, y, 0.0),
            altura,
            valor: valor.to_owned(),
            ..Texto::default()
        },
        etiqueta: etiqueta.to_owned(),
        opcoes: 0,
        pergunta: etiqueta.to_owned(),
    }));
    e.comuns.camada = "CARIMBO-EMPRESA".into();
    e
}

/// O desenho do carimbo da empresa na unidade `k` (1 para mm, 1/25,4 para polegadas): moldura de
/// 175 x 80 mm, um logo (bloco aninhado) e os campos do escritório, com etiquetas que não são as
/// do programa (`OBRA`, `Proprietário`, `Endereço`...).
fn entidades_do_carimbo(k: f64, com_logo: bool) -> Vec<Entidade2D> {
    let (l, a) = (175.0 * k, 80.0 * k);
    let mut v = vec![
        linha(0.0, 0.0, l, 0.0),
        linha(l, 0.0, l, a),
        linha(l, a, 0.0, a),
        linha(0.0, a, 0.0, 0.0),
        linha(0.0, 55.0 * k, l, 55.0 * k),
        attdef("OBRA", "Nome da obra", 5.0 * k, 65.0 * k, 4.0 * k),
        attdef("Proprietário", "Cliente", 5.0 * k, 45.0 * k, 3.5 * k),
        attdef("Endereço", "Rua", 5.0 * k, 35.0 * k, 3.0 * k),
        attdef("RESP_TECNICO", "Arq.", 5.0 * k, 25.0 * k, 3.0 * k),
        attdef("CONTEUDO", "Planta", 5.0 * k, 15.0 * k, 3.5 * k),
        attdef("ESC", "1:50", 100.0 * k, 15.0 * k, 3.5 * k),
        attdef("DATA", "00/00/00", 100.0 * k, 25.0 * k, 3.0 * k),
        attdef("PRANCHA", "01/01", 150.0 * k, 5.0 * k, 3.5 * k),
        attdef("REV", "R00", 125.0 * k, 5.0 * k, 3.5 * k),
        attdef("DESENHISTA", "", 5.0 * k, 5.0 * k, 3.0 * k),
    ];
    if com_logo {
        v.push(Entidade2D::nova(Forma2D::Insercao(Insercao {
            nome_bloco: "LOGO".into(),
            posicao: Vetor3D::novo(140.0 * k, 60.0 * k, 0.0),
            ..Insercao::default()
        })));
    }
    v
}

fn camada_do_carimbo() -> Camada {
    let mut c = Camada::nova("CARIMBO-EMPRESA");
    c.cor = 3;
    c
}

/// O carimbo da empresa como **bloco nomeado** em mm (o que o AutoCAD grava ao salvar o desenho do
/// carimbo): `CARIMBO-EMPRESA` com o logo aninhado.
pub fn dxf_do_carimbo_em_bloco_mm() -> Vec<u8> {
    let mut doc = Documento2D::novo();
    doc.camadas.push(camada_do_carimbo());
    let mut logo = Bloco::novo("LOGO");
    logo.entidades.push(linha(0.0, 0.0, 20.0, 10.0));
    logo.entidades.push(linha(0.0, 10.0, 20.0, 0.0));
    doc.blocos.push(logo);
    let mut b = Bloco::novo("CARIMBO-EMPRESA");
    b.entidades = entidades_do_carimbo(1.0, true);
    doc.blocos.push(b);
    gravar_dxf(&doc).expect("gravar").bytes
}

/// O mesmo carimbo como arquivo de **WBLOCK em polegadas** (ATTDEFs soltos no espaço do modelo,
/// `$INSUNITS = 1`), sem o logo.
pub fn dxf_do_carimbo_wblock_polegadas() -> Vec<u8> {
    let mut doc = Documento2D::novo();
    doc.unidade = 1;
    doc.camadas.push(camada_do_carimbo());
    doc.modelo = entidades_do_carimbo(1.0 / 25.4, false);
    gravar_dxf(&doc).expect("gravar").bytes
}

fn importar(bytes: &[u8], nome: Option<&str>) -> PacoteDoCarimbo {
    let o = OpcoesDaImportacao {
        nome_do_arquivo: nome.map(str::to_owned),
        ..OpcoesDaImportacao::default()
    };
    let r = importar_carimbo_dxf(bytes, &o).expect("importar");
    let c = r.candidatos.into_iter().next().expect("um candidato");
    // Todas as etiquetas do escritório têm de casar (menos DESENHISTA, que é à mão).
    let a_mao: Vec<&str> = c
        .campos
        .iter()
        .filter(|f| f.sugestao == cad2d::prancha::DestinoDoCampo::AMao)
        .map(|f| f.etiqueta.as_str())
        .collect();
    assert_eq!(a_mao, ["DESENHISTA"], "{:?}", c.campos);
    c.pacote
        .com_destinos(&c.destinos_sugeridos())
        .expect("destinos")
}

/// O projeto A3 do aceite com o carimbo aplicado (o que `editor::aplicar_carimbo_importado` faz,
/// sem o editor).
fn projeto_com(pacote: &PacoteDoCarimbo) -> (Projeto, Id<Prancha>) {
    let (mut p, prancha) = projeto_a3();
    let desenho: Id<Desenho2D> = p.vista().desenho_da_prancha(prancha).expect("desenho").0;
    let nome = p
        .transacao("aplicar carimbo", |tx| {
            let r = tx.alterar(desenho, |d: &mut Desenho2D| {
                incorporar_carimbo(&mut d.documento, pacote)
            })?;
            let nome = r.nome_do_bloco.clone();
            tx.alterar(prancha, |pr: &mut Prancha| {
                pr.carimbo.modelo = ModeloDoCarimbo::Bloco {
                    nome: r.nome_do_bloco,
                };
                pr.carimbo
                    .campos
                    .insert("DESENHISTA".into(), "Fulano".into());
            })?;
            Ok(nome)
        })
        .expect("aplicar")
        .0;
    assert_eq!(nome, pacote.nome());
    (p, prancha)
}

fn opcoes() -> OpcoesDoDxf {
    OpcoesDoDxf {
        hoje: "2026-12-07".into(),
        ..OpcoesDoDxf::default()
    }
}

fn conferir_atributos_lidos(bytes: &[u8], bloco: &str) {
    let lido = ler_dxf(bytes).expect("ler de volta");
    assert!(lido.avisos.is_empty(), "{:?}", lido.avisos);
    let d = lido.documento;
    assert!(d.bloco(bloco).is_some_and(Bloco::tem_atributos));
    let insercao = d.folhas[0]
        .entidades
        .iter()
        .find_map(|e| match &e.forma {
            Forma2D::Insercao(i) if i.nome_bloco == bloco => Some(i.clone()),
            _ => None,
        })
        .expect("INSERT do carimbo na folha");
    let v = |t: &str| insercao.atributo(t).map(|a| a.texto.valor.clone());
    assert_eq!(
        v("PROJETO").as_deref(),
        Some("Casa dos testes"),
        "OBRA vira PROJETO"
    );
    assert_eq!(v("DATA").as_deref(), Some("2026-12-07"));
    assert_eq!(v("FOLHA").as_deref(), Some("1 de 1"), "PRANCHA vira FOLHA");
    assert_eq!(v("REVISAO").as_deref(), Some("R00"), "REV vira REVISAO");
    assert_eq!(
        v("TITULO").as_deref(),
        Some("Planta e elevação"),
        "CONTEUDO vira TITULO"
    );
    assert_eq!(
        v("ESCALA").as_deref(),
        Some("Indicadas"),
        "ESC vira ESCALA (duas escalas)"
    );
    assert_eq!(v("DESENHISTA").as_deref(), Some("Fulano"));
    // O que o projeto não tem fica vazio (e não o valor padrão do ATTDEF).
    assert_eq!(v("CLIENTE").as_deref(), Some(""));
}

#[test]
fn carimbo_em_bloco_mm_aplicado_e_exportado_volta_certo_pelo_nosso_leitor() {
    let pacote = importar(&dxf_do_carimbo_em_bloco_mm(), None);
    assert_eq!(pacote.nome(), "CARIMBO-EMPRESA");
    assert_eq!(pacote.dependencias.len(), 1);
    let (p, prancha) = projeto_com(&pacote);
    let s = gerar_dxf_das_pranchas(&p, &[prancha], &opcoes()).expect("gerar");
    assert!(
        s.avisos.is_empty(),
        "{:?}",
        s.avisos.iter().map(|a| &a.mensagem).collect::<Vec<_>>()
    );
    conferir_atributos_lidos(&s.bytes, "CARIMBO-EMPRESA");
    let d = ler_dxf(&s.bytes).unwrap().documento;
    assert!(d.bloco("LOGO").is_some(), "a dependência vai junto");
    // O padrão não vai quando o carimbo é o da empresa.
    assert!(d.bloco("AX-CARIMBO-PADRAO").is_none());
}

#[test]
fn carimbo_wblock_em_polegadas_vem_em_mm_e_exporta_igual() {
    let pacote = importar(
        &dxf_do_carimbo_wblock_polegadas(),
        Some("Carimbo Empresa (pol).dxf"),
    );
    assert_eq!(pacote.nome(), "Carimbo Empresa (pol)");
    // O desenho foi feito em polegadas (175 mm = 6,89 pol): depois da conversão a base mede 175 mm.
    let moldura = pacote
        .bloco
        .entidades
        .iter()
        .find_map(|e| match &e.forma {
            Forma2D::Linha(l) if (l.fim.x - 175.0).abs() < 1e-6 && l.inicio.y == 0.0 => {
                Some(l.clone())
            }
            _ => None,
        })
        .expect("a base da moldura mede 175 mm depois da conversão");
    assert!((moldura.fim.x - 175.0).abs() < 1e-6);
    let (p, prancha) = projeto_com(&pacote);
    let s = gerar_dxf_das_pranchas(&p, &[prancha], &opcoes()).expect("gerar");
    conferir_atributos_lidos(&s.bytes, "Carimbo Empresa (pol)");
}

#[test]
fn o_ezdxf_audita_o_dxf_com_o_carimbo_importado_e_le_os_atributos() {
    for (nome, bytes, bloco) in [
        ("bloco", dxf_do_carimbo_em_bloco_mm(), "CARIMBO-EMPRESA"),
        (
            "wblock",
            dxf_do_carimbo_wblock_polegadas(),
            "Carimbo Empresa (pol)",
        ),
    ] {
        let pacote = importar(&bytes, Some("Carimbo Empresa (pol).dxf"));
        let (p, prancha) = projeto_com(&pacote);
        let s = gerar_dxf_das_pranchas(&p, &[prancha], &opcoes()).expect("gerar");
        let Some(f) = conferir_com_o_ezdxf(&s.bytes, &format!("carimbo-{nome}")) else {
            return;
        };
        assert_eq!(f["erros_do_audit"].as_array().unwrap().len(), 0, "{f}");
        let at = f["layouts"][0]["atributos"]
            .as_array()
            .unwrap()
            .iter()
            .find(|a| a["bloco"] == bloco)
            .expect("o INSERT do carimbo no layout");
        let v = &at["valores"];
        assert_eq!(v["PROJETO"], "Casa dos testes");
        assert_eq!(v["DATA"], "2026-12-07");
        assert_eq!(v["FOLHA"], "1 de 1");
        assert_eq!(v["REVISAO"], "R00");
        assert_eq!(v["DESENHISTA"], "Fulano");
    }
}

/// Grava os DXF de exemplo na pasta de `CAD2D_AMOSTRAS_DXF`:
/// `CAD2D_AMOSTRAS_DXF=/pasta cargo test -p cad2d --test saida_dxf_carimbo -- --ignored gravar_amostras`.
#[test]
#[ignore = "grava arquivos de exemplo; precisa de CAD2D_AMOSTRAS_DXF"]
fn gravar_amostras() {
    let Some(pasta) = std::env::var_os("CAD2D_AMOSTRAS_DXF") else {
        panic!("defina CAD2D_AMOSTRAS_DXF com a pasta de destino");
    };
    let pasta = std::path::PathBuf::from(pasta);
    std::fs::create_dir_all(&pasta).expect("pasta");
    let escrever = |nome: &str, bytes: &[u8]| {
        std::fs::write(pasta.join(nome), bytes).expect("gravar");
    };
    let (p, prancha) = projeto_a3();
    escrever(
        "a3-planta-elevacao-carimbo-padrao.dxf",
        &gerar_dxf_das_pranchas(&p, &[prancha], &opcoes())
            .expect("gerar")
            .bytes,
    );
    let em_bloco = dxf_do_carimbo_em_bloco_mm();
    escrever("carimbo-empresa-bloco-mm.dxf", &em_bloco);
    escrever(
        "carimbo-empresa-wblock-polegadas.dxf",
        &dxf_do_carimbo_wblock_polegadas(),
    );
    let (p, prancha) = projeto_com(&importar(&em_bloco, None));
    escrever(
        "a3-planta-elevacao-carimbo-importado.dxf",
        &gerar_dxf_das_pranchas(&p, &[prancha], &opcoes())
            .expect("gerar")
            .bytes,
    );
}
