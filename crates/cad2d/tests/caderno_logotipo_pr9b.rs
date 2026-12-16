//! Logotipo do escritório no carimbo de arquitetura (PR 9b, item B). O logotipo sai na célula
//! reservada do bloco `AX-CARIMBO-ARQ`, com a proporção dele, como imagem embutida (XObject) no PDF.
//! No DXF a célula continua sendo o retângulo (sem entidade de imagem: ver o relatório). Arquivo
//! inexistente ou inválido não é erro: a célula fica vazia e a conta do caderno segue.

#[path = "comum/casa_d7.rs"]
mod casa_d7;

use cad2d::caderno::{
    DadosDoCarimboDoCaderno, OpcoesDoCaderno, aplicar, caixa_do_logotipo_no_papel,
    carregar_logotipo, gerar, gerar_com_dados, imagens_do_logotipo, logotipo_e_do_escritorio,
};
use cad2d::exibicao::{CorExibicao, Exibicao, FormaPrimitiva, Primitiva};
use cad2d::penas::{NOME_ABNT, resolver_tabela};
use cad2d::prancha::ExibicaoDaPrancha;
use cad2d::saida::pdf::{
    ImagemDaPagina, OpcoesDoPdf, PaginaDoPdf, gerar_pdf, gerar_pdf_com_imagens,
};
use modelo::{ModeloDoCarimbo, Ponto2D, Prancha};

/// Uma prancha pequena com uma linha, para o PDF.
fn exibicao_de_teste() -> ExibicaoDaPrancha {
    let mut exibicao = Exibicao::nova();
    exibicao.primitivas.push(Primitiva {
        camada: "AX-PAREDE".into(),
        cor: CorExibicao::de_aci(7),
        espessura: 50,
        origem: None,
        recorte: None,
        forma: FormaPrimitiva::Segmento {
            a: Ponto2D::novo(10.0, 10.0),
            b: Ponto2D::novo(110.0, 10.0),
        },
    });
    ExibicaoDaPrancha {
        exibicao,
        papel: (210.0, 297.0),
        avisos: Vec::new(),
        janelas: Vec::new(),
        vistas_geradas: 0,
        vistas_do_cache: 0,
    }
}

fn contem(bytes: &[u8], procurado: &[u8]) -> bool {
    bytes.windows(procurado.len()).any(|w| w == procurado)
}

/// Um PNG de teste, gravado numa pasta temporária: `largura x altura`, fundo transparente à
/// esquerda e vermelho à direita.
fn png_de_teste(nome: &str, largura: u32, altura: u32) -> std::path::PathBuf {
    let mut img = image::RgbaImage::new(largura, altura);
    for (x, _, px) in img.enumerate_pixels_mut() {
        *px = if x < largura / 2 {
            image::Rgba([0, 0, 0, 0])
        } else {
            image::Rgba([200, 0, 0, 255])
        };
    }
    let pasta = std::env::temp_dir().join(format!("axiordos-logotipo-pr9b-{}", std::process::id()));
    std::fs::create_dir_all(&pasta).unwrap();
    let caminho = pasta.join(format!("{nome}.png"));
    img.save(&caminho).unwrap();
    caminho
}

fn imagem_de_teste() -> ImagemDaPagina {
    ImagemDaPagina {
        caixa: [10.0, 10.0, 50.0, 30.0],
        largura_px: 2,
        altura_px: 1,
        rgb: vec![255, 0, 0, 0, 0, 255],
    }
}

#[test]
fn pdf_com_imagem_traz_o_xobject_de_imagem() {
    let exibicao = exibicao_de_teste();
    let tabela = resolver_tabela(Some(NOME_ABNT), &[]).tabela;
    let paginas = [PaginaDoPdf {
        prancha: &exibicao,
        tabela: &tabela,
    }];
    // Sem compressão, o conteúdo da página é legível: a chamada `Do` da imagem aparece.
    let opcoes = OpcoesDoPdf {
        comprimir: false,
        ..OpcoesDoPdf::default()
    };
    let saida = gerar_pdf_com_imagens(&paginas, &[vec![imagem_de_teste()]], &opcoes)
        .expect("o PDF com imagem sai");
    assert!(
        contem(&saida.bytes, b"/Subtype /Image"),
        "tem o objeto de imagem"
    );
    assert!(
        contem(&saida.bytes, b"/XObject"),
        "a página tem o recurso XObject"
    );
    assert!(
        contem(&saida.bytes, b"cm /Im0 Do"),
        "a página desenha a imagem com a matriz da caixa"
    );
    assert!(saida.avisos.is_empty());
}

#[test]
fn pdf_sem_imagem_e_igual_ao_de_antes() {
    let exibicao = exibicao_de_teste();
    let tabela = resolver_tabela(Some(NOME_ABNT), &[]).tabela;
    let paginas = [PaginaDoPdf {
        prancha: &exibicao,
        tabela: &tabela,
    }];
    let opcoes = OpcoesDoPdf::default();
    let antes = gerar_pdf(&paginas, &opcoes).expect("o PDF sai");
    let sem_imagens = gerar_pdf_com_imagens(&paginas, &[], &opcoes).expect("o PDF sai");
    let lista_vazia = gerar_pdf_com_imagens(&paginas, &[Vec::new()], &opcoes).expect("o PDF sai");
    assert_eq!(
        antes.bytes, sem_imagens.bytes,
        "sem imagem, os bytes não mudam"
    );
    assert_eq!(antes.bytes, lista_vazia.bytes, "página sem imagem não muda");
    assert!(!contem(&antes.bytes, b"/Image"));
}

#[test]
fn logotipo_fica_na_celula_reservada_com_a_proporcao_da_imagem() {
    let mut casa = casa_d7::montar_casa_d7();
    let plano = gerar(&casa.projeto, &OpcoesDoCaderno::default());
    let res = aplicar(&mut casa.projeto, &plano).expect("aplicar caderno");
    let prancha = casa
        .projeto
        .obter(res.pranchas_criadas[0])
        .expect("prancha");
    assert_eq!(
        prancha.carimbo.modelo,
        ModeloDoCarimbo::Bloco {
            nome: "AX-CARIMBO-ARQ".into()
        }
    );
    let [_, ay0, ax1, _] = prancha.area_util();
    // A célula do logotipo: a primeira da primeira linha do carimbo (40 x 16 mm, no topo de um carimbo
    // de 90 mm, R10), com 2 mm de margem; o carimbo encosta no canto inferior direito da área útil.
    let (cx0, cy0, cx1, cy1) = (
        ax1 - 175.0 + 2.0,
        ay0 + 76.0,
        ax1 - 175.0 + 38.0,
        ay0 + 85.0,
    );
    // Imagem 3:1 numa célula de 36 x 9 mm: a altura manda, a largura é 27 mm.
    let caixa = caixa_do_logotipo_no_papel(prancha, 300, 100).expect("tem caixa");
    let (lw, lh) = (caixa[2] - caixa[0], caixa[3] - caixa[1]);
    assert!(
        (lw / lh - 3.0).abs() < 1e-6,
        "mantém a proporção: {lw} x {lh}"
    );
    assert!(
        caixa[0] >= cx0 - 1e-6 && caixa[2] <= cx1 + 1e-6,
        "dentro da célula (x): {caixa:?}"
    );
    assert!(
        caixa[1] >= cy0 - 1e-6 && caixa[3] <= cy1 + 1e-6,
        "dentro da célula (y): {caixa:?}"
    );
    // Imagem alta e estreita: a largura da célula manda.
    let alta = caixa_do_logotipo_no_papel(prancha, 100, 300).expect("tem caixa");
    assert!(((alta[3] - alta[1]) / (alta[2] - alta[0]) - 3.0).abs() < 1e-6);
}

#[test]
fn logotipo_so_vai_para_a_prancha_com_o_carimbo_de_arquitetura() {
    let mut casa = casa_d7::montar_casa_d7();
    let plano = gerar(&casa.projeto, &OpcoesDoCaderno::default());
    let res = aplicar(&mut casa.projeto, &plano).expect("aplicar caderno");
    // A mesma prancha, com o carimbo padrão antigo: não tem célula de logotipo.
    let mut prancha: Prancha = casa
        .projeto
        .obter(res.pranchas_criadas[0])
        .expect("prancha")
        .clone();
    prancha.carimbo.modelo = ModeloDoCarimbo::AxiordosPadrao;
    assert!(caixa_do_logotipo_no_papel(&prancha, 300, 100).is_none());
}

#[test]
fn carregar_logotipo_reduz_a_600_px_e_compoe_sobre_branco() {
    let caminho = png_de_teste("grande", 1200, 300);
    let logo = carregar_logotipo(&caminho).expect("o PNG carrega");
    assert_eq!(
        (logo.largura_px, logo.altura_px),
        (600, 150),
        "lado maior até 600, proporção mantida"
    );
    assert_eq!(logo.rgb.len(), 600 * 150 * 3);
    // O canto de cima à esquerda é transparente: sai branco; o da direita é vermelho.
    assert_eq!(&logo.rgb[0..3], &[255, 255, 255]);
    let direita = (600 - 1) * 3;
    assert_eq!(&logo.rgb[direita..direita + 3], &[200, 0, 0]);
}

#[test]
fn logotipo_inexistente_ou_invalido_da_erro_sem_panico() {
    let inexistente = std::env::temp_dir().join("axiordos-logotipo-que-nao-existe.png");
    assert!(carregar_logotipo(&inexistente).is_err());
    let pasta =
        std::env::temp_dir().join(format!("axiordos-logotipo-invalido-{}", std::process::id()));
    std::fs::create_dir_all(&pasta).unwrap();
    let lixo = pasta.join("lixo.png");
    std::fs::write(&lixo, b"isto nao e uma imagem").unwrap();
    assert!(carregar_logotipo(&lixo).is_err());
}

/// O caderno da casa D7 gravado com o escritório `escritorio` (o `ESCRITORIO` das pranchas).
fn caderno_com_escritorio(
    casa: &mut casa_d7::CasaD7,
    escritorio: &str,
) -> Vec<modelo::Id<Prancha>> {
    let dados = DadosDoCarimboDoCaderno {
        escritorio: escritorio.into(),
        arquiteto: "Ana".into(),
        registro: "CAU A1".into(),
        telefone: String::new(),
        email: String::new(),
        site: String::new(),
        carimbo_da_empresa: None,
    };
    let plano = gerar_com_dados(&casa.projeto, &OpcoesDoCaderno::default(), &dados);
    aplicar(&mut casa.projeto, &plano)
        .expect("aplicar caderno")
        .pranchas_criadas
}

#[test]
fn imagens_do_logotipo_so_nas_pranchas_de_arquitetura_e_na_ordem_dada() {
    let mut casa = casa_d7::montar_casa_d7();
    let pranchas = caderno_com_escritorio(&mut casa, "Atelier Exemplo");
    let caminho = png_de_teste("logo-ordem", 300, 100);
    let logo = carregar_logotipo(&caminho).expect("o PNG carrega");
    let por_prancha = imagens_do_logotipo(&casa.projeto, &pranchas, &logo, "Atelier Exemplo");
    assert_eq!(por_prancha.len(), pranchas.len());
    for lista in &por_prancha {
        assert_eq!(
            lista.len(),
            1,
            "cada prancha de arquitetura leva o logotipo"
        );
        assert_eq!((lista[0].largura_px, lista[0].altura_px), (300, 100));
    }
}

/// R8: o logotipo de um escritório não sai nas pranchas gravadas com outro: a célula fica vazia, e o
/// nome do escritório é comparado sem os espaços repetidos.
#[test]
fn logotipo_so_sai_nas_pranchas_do_escritorio_da_configuracao() {
    let mut casa = casa_d7::montar_casa_d7();
    let pranchas = caderno_com_escritorio(&mut casa, "Atelier  Exemplo ");
    let caminho = png_de_teste("logo-escritorio", 300, 100);
    let logo = carregar_logotipo(&caminho).expect("o PNG carrega");
    let do_outro = imagens_do_logotipo(&casa.projeto, &pranchas, &logo, "Outro Escritório");
    assert!(
        do_outro.iter().all(|l| l.is_empty()),
        "nenhuma prancha de outro escritório leva o logotipo"
    );
    let do_mesmo = imagens_do_logotipo(&casa.projeto, &pranchas, &logo, "Atelier Exemplo");
    assert!(
        do_mesmo.iter().all(|l| l.len() == 1),
        "o nome igual, com espaços diferentes, leva o logotipo"
    );
    let prancha = casa.projeto.obter(pranchas[0]).expect("prancha");
    assert!(logotipo_e_do_escritorio(prancha, "  Atelier Exemplo "));
    assert!(!logotipo_e_do_escritorio(prancha, ""), "sem nome, não sai");
}

/// R9: um logotipo com lado maior que 4096 px é recusado com aviso, sem decodificar (as dimensões vêm do
/// cabeçalho do arquivo).
#[test]
fn logotipo_acima_do_limite_e_recusado_com_aviso() {
    let caminho = png_de_teste("lado-demais", 4097, 1);
    let erro = carregar_logotipo(&caminho).expect_err("recusado");
    assert!(erro.contains("4096 px"), "{erro}");
    assert!(erro.contains("4097 x 1"), "{erro}");
}
