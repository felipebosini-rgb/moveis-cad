//! Carimbo de arquitetura padrão do caderno (PR 9b, item 4). Cada prancha que o caderno gera sai com o
//! bloco `AX-CARIMBO-ARQ` (embutido no programa, na tabela de blocos do desenho da prancha) e com os
//! campos do escritório, do projeto e das áreas calculadas do modelo. O formato fica em 22.

#[path = "comum/casa_d7.rs"]
mod casa_d7;

use cad2d::caderno::{
    OpcoesDoCaderno, aplicar, carregar_opcoes, gerar, normalizar_fase, salvar_opcoes,
};
use modelo::{ModeloDoCarimbo, Projeto};

const NOME_DO_BLOCO: &str = "AX-CARIMBO-ARQ";

/// Os atributos que o bloco de arquitetura precisa ter, na ordem do pedido (PR 9b, item 4).
const ATRIBUTOS: [&str; 16] = [
    "PROJETO",
    "CLIENTE",
    "ENDERECO",
    "TITULO",
    "ESCRITORIO",
    "ARQUITETO",
    "REGISTRO",
    "CONTATO",
    "FASE",
    "DATA",
    "ESCALA",
    "FOLHA",
    "REVISAO",
    "AREA_TERRENO",
    "AREA_CONSTRUIDA",
    // R2 (revisão do PR 144): o selo CONFERIR das pranchas com pendência.
    "OBSERVACOES",
];

/// Gera e aplica o caderno da casa-teste e devolve o projeto com as pranchas criadas.
fn casa_com_caderno() -> (Projeto, Vec<modelo::Id<modelo::Prancha>>) {
    let mut casa = casa_d7::montar_casa_d7();
    let plano = gerar(&casa.projeto, &OpcoesDoCaderno::default());
    let res = aplicar(&mut casa.projeto, &plano).expect("aplicar caderno");
    (casa.projeto, res.pranchas_criadas)
}

#[test]
fn pranchas_do_caderno_saem_com_o_bloco_de_arquitetura() {
    let (projeto, pranchas) = casa_com_caderno();
    assert!(!pranchas.is_empty(), "o caderno gera pranchas");
    for id in pranchas {
        let p = projeto.obter(id).expect("prancha existe");
        assert_eq!(
            p.carimbo.modelo,
            ModeloDoCarimbo::Bloco {
                nome: NOME_DO_BLOCO.to_owned()
            },
            "prancha {} sai com o carimbo de arquitetura",
            p.nome
        );
        let (_, desenho) = projeto
            .vista()
            .desenho_da_prancha(id)
            .expect("a prancha tem desenho");
        assert!(
            desenho.documento.bloco(NOME_DO_BLOCO).is_some(),
            "o bloco entra na tabela de blocos do desenho da prancha {}",
            p.nome
        );
    }
}

#[test]
fn bloco_de_arquitetura_tem_os_atributos_do_pedido() {
    let (projeto, pranchas) = casa_com_caderno();
    let id = pranchas[0];
    let (_, desenho) = projeto.vista().desenho_da_prancha(id).expect("desenho");
    let bloco = desenho
        .documento
        .bloco(NOME_DO_BLOCO)
        .expect("bloco do carimbo");
    let etiquetas: Vec<&str> = bloco
        .entidades
        .iter()
        .filter_map(|e| match &e.forma {
            modelo::Forma2D::DefinicaoAtributo(d) => Some(d.etiqueta.as_str()),
            _ => None,
        })
        .collect();
    for atributo in ATRIBUTOS {
        assert!(
            etiquetas.contains(&atributo),
            "falta o atributo {atributo} no bloco (tem {etiquetas:?})"
        );
    }
    assert_eq!(etiquetas.len(), ATRIBUTOS.len(), "sem atributo sobrando");
}

// ---------------------------------------------------------------------------------------------
// Dados do escritório, áreas, fase, regeneração e carimbo da empresa.
// ---------------------------------------------------------------------------------------------

use cad2d::caderno::{
    CAMPO_DO_CADERNO, DadosDoCarimboDoCaderno, exportar_pdf_caderno, gerar_com_dados, pendencias,
};
use cad2d::prancha::{OpcoesDaPrancha, PacoteDoCarimbo};
use cad2d::saida::pdf::OpcoesDoPdf;
use modelo::{
    Bloco, DefinicaoAtributo, Entidade2D, Forma2D, Id, Prancha, Propriedades, Texto, Uuid, Vetor3D,
};

fn dados_do_escritorio(escritorio: &str, registro: &str) -> DadosDoCarimboDoCaderno {
    DadosDoCarimboDoCaderno {
        escritorio: escritorio.to_owned(),
        arquiteto: "Ana Souza".to_owned(),
        registro: registro.to_owned(),
        telefone: "(11) 3333-4444".to_owned(),
        email: "ola@atelier.example".to_owned(),
        site: String::new(),
        carimbo_da_empresa: None,
    }
}

/// Gera e aplica o caderno com os dados dados; devolve o projeto e as pranchas criadas.
fn aplicar_com(
    projeto: &mut Projeto,
    opcoes: &OpcoesDoCaderno,
    dados: &DadosDoCarimboDoCaderno,
) -> Vec<Id<Prancha>> {
    let plano = gerar_com_dados(projeto, opcoes, dados);
    aplicar(projeto, &plano)
        .expect("aplicar caderno")
        .pranchas_criadas
}

fn campo(projeto: &Projeto, id: Id<Prancha>, etiqueta: &str) -> Option<String> {
    projeto
        .obter(id)
        .and_then(|p| p.carimbo.campos.get(etiqueta).cloned())
}

#[test]
fn dados_do_escritorio_e_das_areas_vao_para_o_carimbo_de_cada_prancha() {
    let mut casa = casa_d7::montar_casa_d7();
    let pranchas = aplicar_com(
        &mut casa.projeto,
        &OpcoesDoCaderno::default(),
        &dados_do_escritorio("Atelier Um", "CAU A12345"),
    );
    let id = pranchas[0];
    assert_eq!(
        campo(&casa.projeto, id, "ESCRITORIO").as_deref(),
        Some("Atelier Um")
    );
    assert_eq!(
        campo(&casa.projeto, id, "REGISTRO").as_deref(),
        Some("CAU A12345")
    );
    // Sem responsável técnico no projeto, o arquiteto é o do escritório.
    assert_eq!(
        campo(&casa.projeto, id, "ARQUITETO").as_deref(),
        Some("Ana Souza")
    );
    assert_eq!(
        campo(&casa.projeto, id, "CONTATO").as_deref(),
        Some("(11) 3333-4444 · ola@atelier.example"),
        "telefone · e-mail · site (o site vazio não entra)"
    );
    assert_eq!(
        campo(&casa.projeto, id, "FASE").as_deref(),
        Some("Projeto Executivo")
    );
    // Terreno de 14 m x 12 m da casa-teste.
    assert_eq!(
        campo(&casa.projeto, id, "AREA_TERRENO").as_deref(),
        Some("168,00 m²")
    );
    // R6 (revisão do PR 144): a área construída é a projeção das paredes por nível, não a soma dos
    // cômodos (96,00 m²). Dois pavimentos de 8150 x 6150 mm de contorno externo: 2 x 50,1225 m².
    assert_eq!(
        campo(&casa.projeto, id, "AREA_CONSTRUIDA"),
        Some("100,25 m²".to_owned()),
    );
}

#[test]
fn responsavel_do_projeto_vence_o_arquiteto_do_escritorio() {
    let mut casa = casa_d7::montar_casa_d7();
    casa.projeto
        .transacao("responsável", |tx| {
            tx.alterar_meta(|m| m.responsavel = Some("Bia Lima".to_owned()));
            Ok(())
        })
        .expect("responsável");
    let pranchas = aplicar_com(
        &mut casa.projeto,
        &OpcoesDoCaderno::default(),
        &dados_do_escritorio("Atelier Um", "CAU A12345"),
    );
    assert_eq!(
        campo(&casa.projeto, pranchas[0], "ARQUITETO").as_deref(),
        Some("Bia Lima")
    );
    // R5: o CAU do escritório não vai para o carimbo de outra pessoa: o registro sai em branco.
    assert_eq!(
        campo(&casa.projeto, pranchas[0], "REGISTRO").as_deref(),
        Some(""),
        "o registro do escritório não acompanha um responsável de outra pessoa"
    );
}

/// R5: o registro é do escritório quando o arquiteto da prancha é o dele: sem o responsável, ou com o
/// responsável igual ao arquiteto do escritório (sem diferença de caixa nem de espaços).
#[test]
fn registro_e_do_escritorio_so_quando_o_arquiteto_e_o_mesmo() {
    let mut casa = casa_d7::montar_casa_d7();
    let pranchas = aplicar_com(
        &mut casa.projeto,
        &OpcoesDoCaderno::default(),
        &dados_do_escritorio("Atelier Um", "CAU A12345"),
    );
    assert_eq!(
        campo(&casa.projeto, pranchas[0], "REGISTRO").as_deref(),
        Some("CAU A12345"),
        "sem responsável, o arquiteto é o do escritório"
    );
    casa.projeto
        .transacao("responsável igual", |tx| {
            tx.alterar_meta(|m| m.responsavel = Some("  ana  SOUZA ".to_owned()));
            Ok(())
        })
        .expect("responsável");
    let pranchas = aplicar_com(
        &mut casa.projeto,
        &OpcoesDoCaderno::default(),
        &DadosDoCarimboDoCaderno {
            arquiteto: "Ana Souza".into(),
            ..dados_do_escritorio("Atelier Um", "CAU A12345")
        },
    );
    assert_eq!(
        campo(&casa.projeto, pranchas[0], "REGISTRO").as_deref(),
        Some("CAU A12345"),
        "o mesmo arquiteto, com caixa e espaços diferentes, leva o registro"
    );
}

#[test]
fn fase_escolhida_vai_para_o_carimbo_e_cliente_vazio_e_aviso_nao_pendencia() {
    let mut casa = casa_d7::montar_casa_d7();
    casa.projeto
        .transacao("sem cliente", |tx| {
            tx.alterar_meta(|m| m.cliente = None);
            Ok(())
        })
        .expect("sem cliente");
    let opcoes = OpcoesDoCaderno {
        fase: "Anteprojeto".to_owned(),
        ..OpcoesDoCaderno::default()
    };
    let plano = gerar_com_dados(
        &casa.projeto,
        &opcoes,
        &dados_do_escritorio("Atelier", "CAU 1"),
    );
    assert!(
        plano.avisos.iter().any(|a| a.contains("cliente")),
        "cliente vazio vira aviso: {:?}",
        plano.avisos
    );
    // Campo vazio do projeto não vira pendência: a lista de pendências é a mesma de com cliente.
    let mut com_cliente = casa_d7::montar_casa_d7();
    com_cliente
        .projeto
        .transacao("com cliente", |tx| {
            tx.alterar_meta(|m| m.cliente = Some("Cliente X".to_owned()));
            Ok(())
        })
        .expect("com cliente");
    assert_eq!(
        pendencias(&casa.projeto).len(),
        pendencias(&com_cliente.projeto).len()
    );
    let pranchas = aplicar(&mut casa.projeto, &plano)
        .expect("aplicar")
        .pranchas_criadas;
    for id in pranchas {
        assert_eq!(
            campo(&casa.projeto, id, "FASE").as_deref(),
            Some("Anteprojeto")
        );
    }
}

#[test]
fn regenerar_atualiza_o_escritorio_e_guarda_o_campo_editado_a_mao() {
    let mut casa = casa_d7::montar_casa_d7();
    let pranchas = aplicar_com(
        &mut casa.projeto,
        &OpcoesDoCaderno::default(),
        &dados_do_escritorio("Atelier Um", "CAU A12345"),
    );
    let editada = pranchas[0];
    // A pessoa troca o registro desta prancha à mão.
    casa.projeto
        .transacao("editar registro", |tx| {
            tx.alterar(editada, |p: &mut Prancha| {
                p.carimbo
                    .campos
                    .insert("REGISTRO".to_owned(), "CAU MANUAL".to_owned());
            })
        })
        .expect("editar");
    let novas = aplicar_com(
        &mut casa.projeto,
        &OpcoesDoCaderno::default(),
        &dados_do_escritorio("Atelier Dois", "CAU B999"),
    );
    assert!(!novas.is_empty());
    // A prancha editada fica (com o registro da pessoa) e ganha o escritório novo, que ela não mudou.
    assert_eq!(
        campo(&casa.projeto, editada, "REGISTRO").as_deref(),
        Some("CAU MANUAL"),
        "o campo editado à mão não se perde"
    );
    assert_eq!(
        campo(&casa.projeto, editada, "ESCRITORIO").as_deref(),
        Some("Atelier Dois"),
        "o campo que a pessoa não mexeu é atualizado"
    );
    // As pranchas geradas de novo saem com os dados novos. P5 (revisão do PR 144): a prancha que tinha
    // só o campo editado à mão é substituída, e a nova leva o REGISTRO da pessoa (o campo não é apagado).
    for id in novas {
        let esperado = if id == editada {
            "CAU MANUAL"
        } else {
            "CAU B999"
        };
        assert_eq!(
            campo(&casa.projeto, id, "REGISTRO").as_deref(),
            Some(esperado)
        );
    }
    assert!(
        casa.projeto
            .obter(editada)
            .is_some_and(|p| p.carimbo.campos.contains_key(CAMPO_DO_CADERNO)),
        "a prancha editada guarda o registro do caderno"
    );
}

#[test]
fn carimbo_da_empresa_substitui_o_de_arquitetura() {
    let mut casa = casa_d7::montar_casa_d7();
    let mut bloco = Bloco::novo("CARIMBO-EMPRESA");
    bloco.entidades.push(Entidade2D {
        id: Id::de_uuid(Uuid::from_u128(7)),
        comuns: Propriedades::default(),
        forma: Forma2D::DefinicaoAtributo(DefinicaoAtributo {
            texto: Texto {
                posicao: Vetor3D::novo(1.0, 1.0, 0.0),
                ponto_alinhamento: Vetor3D::novo(1.0, 1.0, 0.0),
                altura: 3.0,
                valor: String::new(),
                ..Texto::default()
            },
            etiqueta: "ESCRITORIO".to_owned(),
            opcoes: 0,
            pergunta: "Escritório".to_owned(),
        }),
    });
    let pacote = PacoteDoCarimbo {
        bloco,
        dependencias: Vec::new(),
        camadas: Vec::new(),
        tipos_linha: Vec::new(),
        estilos_texto: Vec::new(),
    };
    let dados = DadosDoCarimboDoCaderno {
        carimbo_da_empresa: Some(pacote),
        ..dados_do_escritorio("Atelier Um", "CAU 1")
    };
    let pranchas = aplicar_com(&mut casa.projeto, &OpcoesDoCaderno::default(), &dados);
    let id = pranchas[0];
    assert_eq!(
        casa.projeto.obter(id).map(|p| p.carimbo.modelo.clone()),
        Some(ModeloDoCarimbo::Bloco {
            nome: "CARIMBO-EMPRESA".to_owned()
        }),
    );
    let (_, desenho) = casa
        .projeto
        .vista()
        .desenho_da_prancha(id)
        .expect("desenho");
    assert!(desenho.documento.bloco("CARIMBO-EMPRESA").is_some());
    assert!(
        desenho.documento.bloco(NOME_DO_BLOCO).is_none(),
        "com carimbo da empresa, o de arquitetura não entra"
    );
}

#[test]
fn o_pdf_da_prancha_traz_os_dados_do_escritorio() {
    let mut casa = casa_d7::montar_casa_d7();
    let pranchas = aplicar_com(
        &mut casa.projeto,
        &OpcoesDoCaderno::default(),
        &dados_do_escritorio("Atelier Dois", "CAU B999"),
    );
    let saida = exportar_pdf_caderno(
        &casa.projeto,
        &pranchas[..1],
        &OpcoesDaPrancha::default(),
        &OpcoesDoPdf::default(),
        true,
    )
    .expect("pdf do caderno");
    let texto = conteudo_descompactado(&saida.bytes);
    assert!(
        texto
            .windows("Atelier Dois".len())
            .any(|w| w == b"Atelier Dois"),
        "o nome do escritório sai no carimbo do PDF"
    );
}

/// Procura o texto do PDF: descompacta cada fluxo zlib e junta tudo (como nos testes do selo).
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

#[test]
fn fase_do_caderno_vai_para_o_arquivo_e_volta_igual() {
    let caminho =
        std::env::temp_dir().join(format!("caderno_fase_pr9b_{}.json", std::process::id()));
    let opcoes = OpcoesDoCaderno {
        fase: "Estudo preliminar".to_owned(),
        ..OpcoesDoCaderno::default()
    };
    salvar_opcoes(&caminho, &opcoes).expect("gravar");
    let lidas = carregar_opcoes(&caminho).expect("ler");
    let _ = std::fs::remove_file(&caminho);
    assert_eq!(lidas.fase, "Estudo preliminar");
    assert!(lidas.avisos_de_carga.is_empty());
}

#[test]
fn fase_vazia_ou_grande_demais_no_arquivo_volta_ao_padrao_com_aviso() {
    let caminho = std::env::temp_dir().join(format!(
        "caderno_fase_vazia_pr9b_{}.json",
        std::process::id()
    ));
    let grande = "x".repeat(500);
    std::fs::write(&caminho, format!("{{\"fase\": \"{grande}\"}}")).expect("escrever");
    let lidas = carregar_opcoes(&caminho).expect("ler");
    let _ = std::fs::remove_file(&caminho);
    assert_eq!(lidas.fase, "Projeto Executivo");
    assert!(lidas.avisos_de_carga.iter().any(|a| a.contains("fase")));
}

#[test]
fn valor_longo_do_escritorio_nao_passa_do_teto_do_carimbo() {
    let mut casa = casa_d7::montar_casa_d7();
    let longo = "Escritório ".repeat(60);
    let dados = DadosDoCarimboDoCaderno {
        escritorio: longo.clone(),
        ..dados_do_escritorio("", "")
    };
    let pranchas = aplicar_com(&mut casa.projeto, &OpcoesDoCaderno::default(), &dados);
    let texto = campo(&casa.projeto, pranchas[0], "ESCRITORIO").expect("ESCRITORIO");
    assert!(
        texto.chars().count() <= 100,
        "cortado no teto: {} caracteres",
        texto.chars().count()
    );
    // O projeto continua válido (o validador recusa valor acima de 2000 caracteres).
    casa.projeto.validar().expect("o projeto continua válido");
}

#[test]
fn normalizar_fase_tira_espacos_e_controle_e_vazia_vale_a_padrao() {
    assert_eq!(normalizar_fase("  Anteprojeto \n"), "Anteprojeto");
    assert_eq!(normalizar_fase("   "), "Projeto Executivo");
    assert_eq!(normalizar_fase(&"f".repeat(500)).chars().count(), 100);
}
