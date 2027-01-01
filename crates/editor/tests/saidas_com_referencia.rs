//! A referência do arquiteto só aparece na vista 3D da tela. As saídas que leem o projeto (quantitativos, IFC,
//! planta, vista 2D do corte, PDF de prancha e cena da imagem final) saem iguais antes e depois de importar e
//! travar a referência, e a decoração comum continua contada.
//!
//! Lista de corte, etiquetas, plano de corte, DXF e orçamento saem do crate `fabricacao`, que não lê as malhas
//! do projeto (o teste da guarda no fim prova isso). Este arquivo não depende de `fabricacao`.
//!
//! Cada teste usa uma sessão só. A decoração comum e a referência são GLB com textura (cada uma com a sua
//! imagem) e se chamam "Caixa Comum" (o nome vem do arquivo), para provar o rótulo dos passes: a referência sai
//! como "Modelo do arquiteto: Caixa Comum" e não empurra a decoração comum para "(2)".
//!
//! Por que a comparação da cena da imagem não é `==` direto: a referência traz as próprias aparências, que
//! entram na tabela da cena. O número de `malha.aparencias` da decoração é só o índice na tabela, e ele muda
//! quando a referência entra antes dela na ordem dos ids sorteados. Por isso os números são zerados, e cada
//! triângulo é comparado pela `Aparencia` que ele usa de fato (com a textura que ela cita, por conteúdo).
//! A ordem dos objetos da cena segue esses mesmos ids, e a referência sai da cena da imagem, então os objetos
//! da imagem ficam na mesma ordem antes e depois: a comparação é na ordem da cena.
//!
//! Os cubos e as imagens PNG são inventados (a imagem só tem a assinatura de PNG e um texto).

use std::collections::{BTreeMap, BTreeSet};

use cad2d::vistas::{Escopo, ParametrosVista, gerar_planta};
use editor::exemplo::projeto_de_exemplo_com_obra;
use editor::pedido_de_corte::PedidoDeVistaDeCorte;
use editor::prancha::saida::Quais;
use editor::prancha::{ComoSai, operacoes};
use editor::{DadosDaRemessa, Ferramenta, Sessao, TipoProjecao, TipoSnap, VistaPronta};
use importador::recursos::SemRecursos;
use modelo::{EscopoDaVista, FormatoDaPrancha, Id, Ponto2D, Remessa, TipoDaVista};
use serde_json::json;
use vista3d::{CenaVista, ReferenciaObjeto};

/// Imagem da decoração comum (inventada: a assinatura de PNG e um texto).
const PNG_DA_DECORACAO: &[u8] = b"\x89PNG\r\n\x1a\ndecoracao comum";
/// Imagem da referência do arquiteto (inventada, diferente da decoração).
const PNG_DA_REFERENCIA: &[u8] = b"\x89PNG\r\n\x1a\nreferencia do arquiteto";
/// Nome do arquivo das duas malhas: dele sai o nome do objeto importado ("Caixa Comum").
const NOME_DO_ARQUIVO: &str = "Caixa Comum.glb";
/// Data fixa das saídas que levam data.
const DATA: &str = "2026-12-31";
/// Instante fixo do IFC (o mesmo cabeçalho nos dois lados).
const INSTANTE: i64 = 1_796_434_386;

/// Um `.glb` de caixa de 300 mm com textura: a imagem PNG embutida no bloco BIN, e UV em cada canto. `dx`
/// desloca a caixa no eixo X (a referência fica longe da decoração comum).
fn glb_caixa_com_textura(dx: f64, png: &[u8]) -> Vec<u8> {
    let (ax, bx, az, bz, h) = (dx - 150.0, dx + 150.0, -150.0, 150.0, 300.0);
    let posicoes: [[f64; 3]; 8] = [
        [ax, 0.0, az],
        [bx, 0.0, az],
        [bx, 0.0, bz],
        [ax, 0.0, bz],
        [ax, h, az],
        [bx, h, az],
        [bx, h, bz],
        [ax, h, bz],
    ];
    let uvs: [[f32; 2]; 8] = [
        [0.0, 0.0],
        [1.0, 0.0],
        [1.0, 1.0],
        [0.0, 1.0],
        [0.0, 0.0],
        [1.0, 0.0],
        [1.0, 1.0],
        [0.0, 1.0],
    ];
    let indices: [u16; 36] = [
        0, 2, 1, 0, 3, 2, // base
        4, 5, 6, 4, 6, 7, // topo
        0, 1, 5, 0, 5, 4, // lados
        1, 2, 6, 1, 6, 5, 2, 3, 7, 2, 7, 6, 3, 0, 4, 3, 4, 7,
    ];
    let mut bin = Vec::new();
    for p in posicoes {
        for v in p {
            bin.extend((v as f32).to_le_bytes());
        }
    }
    for i in indices {
        bin.extend(i.to_le_bytes());
    }
    for uv in uvs {
        for v in uv {
            bin.extend(v.to_le_bytes());
        }
    }
    bin.extend(png);
    while !bin.len().is_multiple_of(4) {
        bin.push(0);
    }
    let raiz = json!({
        "asset": {"version": "2.0"},
        "scene": 0,
        "scenes": [{"nodes": [0]}],
        "nodes": [{"mesh": 0}],
        "meshes": [{"primitives": [{
            "attributes": {"POSITION": 0, "TEXCOORD_0": 2},
            "indices": 1,
            "material": 0
        }]}],
        "materials": [{"pbrMetallicRoughness": {"baseColorTexture": {"index": 0}}}],
        "textures": [{"source": 0}],
        "images": [{"bufferView": 3, "mimeType": "image/png"}],
        "accessors": [
            {"bufferView": 0, "componentType": 5126, "count": 8, "type": "VEC3",
             "min": [ax, 0.0, az], "max": [bx, h, bz]},
            {"bufferView": 1, "componentType": 5123, "count": 36, "type": "SCALAR"},
            {"bufferView": 2, "componentType": 5126, "count": 8, "type": "VEC2"}
        ],
        "bufferViews": [
            {"buffer": 0, "byteOffset": 0, "byteLength": 96},
            {"buffer": 0, "byteOffset": 96, "byteLength": 72},
            {"buffer": 0, "byteOffset": 168, "byteLength": 64},
            {"buffer": 0, "byteOffset": 232, "byteLength": png.len()}
        ],
        "buffers": [{"byteLength": bin.len()}]
    });
    let mut texto = serde_json::to_vec(&raiz).expect("json do glb");
    while !texto.len().is_multiple_of(4) {
        texto.push(b' ');
    }
    let mut blocos = Vec::new();
    blocos.extend((texto.len() as u32).to_le_bytes());
    blocos.extend(0x4E4F_534Au32.to_le_bytes());
    blocos.extend(&texto);
    blocos.extend((bin.len() as u32).to_le_bytes());
    blocos.extend(0x004E_4942u32.to_le_bytes());
    blocos.extend(&bin);
    let mut arquivo = Vec::new();
    arquivo.extend(b"glTF");
    arquivo.extend(2u32.to_le_bytes());
    arquivo.extend(((12 + blocos.len()) as u32).to_le_bytes());
    arquivo.extend(blocos);
    arquivo
}

fn dados() -> DadosDaRemessa {
    DadosDaRemessa {
        data: DATA.into(),
        de_quem: "Escritório Exemplo".into(),
        observacao: String::new(),
    }
}

/// Uma sessão só: o projeto de exemplo com obra, a decoração comum com textura e uma prancha com a planta. O
/// corte 3D liga aqui, uma vez: a vista 2D exige que ele esteja ligado em cada coleta.
fn sessao_com_decoracao_e_prancha() -> Sessao {
    let mut s = Sessao::com_projeto(projeto_de_exemplo_com_obra());
    let mut imp = s
        .preparar_importacao(
            &glb_caixa_com_textura(0.0, PNG_DA_DECORACAO),
            NOME_DO_ARQUIVO,
            &SemRecursos,
        )
        .expect("preparar a decoração comum");
    // O GLB com textura pede uma decisão obrigatória: "Manter assim" (a escala que veio é a da importação).
    for i in 0..imp.decisoes().len() {
        imp.responder_decisao(i, false).expect("manter a decisão");
    }
    s.confirmar_importacao(&imp, editor::ComoEntra::Decoracao)
        .expect("decoração comum com textura");
    s.prancha_com(|e, m| {
        e.criar_prancha(m, "Planta", FormatoDaPrancha::A3_PAISAGEM)
            .expect("prancha");
        let vista = operacoes::criar_vista(
            m,
            "Planta baixa",
            50,
            TipoDaVista::Planta {
                escopo: EscopoDaVista::Nivel { nivel: None },
            },
        )
        .expect("vista");
        e.colocar_vista(m, vista, Some(Ponto2D::novo(95.0, 160.0)))
            .expect("colocar a vista");
    });
    s.alternar_corte_3d();
    s
}

/// Importa a referência do arquiteto (GLB com textura, 1000 mm ao lado) e a trava na posição atual. Devolve a
/// remessa.
fn importar_e_travar_referencia(s: &mut Sessao) -> Id<Remessa> {
    let mut imp = s
        .preparar_importacao(
            &glb_caixa_com_textura(1000.0, PNG_DA_REFERENCIA),
            NOME_DO_ARQUIVO,
            &SemRecursos,
        )
        .expect("preparar a referência");
    // A mesma decisão da decoração: "Manter assim".
    for i in 0..imp.decisoes().len() {
        imp.responder_decisao(i, false).expect("manter a decisão");
    }
    let remessa = s
        .confirmar_importacao_do_arquiteto(&imp, &dados())
        .expect("importar a referência")
        .remessa
        .expect("remessa criada");
    s.travar_do_arquiteto(remessa).expect("travar a referência");
    remessa
}

/// Os objetos da cena com o número de aparência zerado (o número é só o índice na tabela).
fn objetos_sem_indices(c: &CenaVista) -> Vec<vista3d::ObjetoVista> {
    c.objetos
        .iter()
        .map(|o| {
            let mut o = o.clone();
            o.malha.aparencias.iter_mut().for_each(|a| *a = 0);
            o
        })
        .collect()
}

/// As malhas-base com o número de aparência zerado.
fn malhas_base_sem_indices(c: &CenaVista) -> Vec<String> {
    c.malhas_base
        .iter()
        .map(|m| {
            let mut m = m.clone();
            m.aparencias.iter_mut().for_each(|a| *a = 0);
            format!("{m:?}")
        })
        .collect()
}

/// A `Aparencia` que cada triângulo (dos objetos e das malhas-base) usa de fato, na ordem. A textura que ela cita
/// entra por conteúdo, e o índice dela sai, porque o índice muda com a tabela.
fn aparencias_resolvidas(c: &CenaVista) -> Vec<String> {
    let resolver = |id: u32| -> String {
        match id.checked_sub(1).and_then(|i| c.aparencias.get(i as usize)) {
            None => "sem aparência".to_owned(),
            Some(aparencia) => {
                let textura = aparencia
                    .textura_cor
                    .and_then(|t| c.texturas.get(t as usize));
                let mut sem_indice = aparencia.clone();
                sem_indice.textura_cor = None;
                format!("{sem_indice:?} textura={textura:?}")
            }
        }
    };
    let mut saida = Vec::new();
    for objeto in &c.objetos {
        saida.extend(objeto.malha.aparencias.iter().map(|&id| resolver(id)));
    }
    for base in &c.malhas_base {
        saida.extend(base.aparencias.iter().map(|&id| resolver(id)));
    }
    saida
}

/// Os campos da cena da imagem que diferem entre duas coletas. Vazio quer dizer que a imagem é a mesma.
fn campos_diferentes(a: &CenaVista, b: &CenaVista) -> Vec<&'static str> {
    let mut campos = Vec::new();
    if objetos_sem_indices(a) != objetos_sem_indices(b) {
        campos.push("objetos");
    }
    if malhas_base_sem_indices(a) != malhas_base_sem_indices(b) {
        campos.push("malhas_base");
    }
    if aparencias_resolvidas(a) != aparencias_resolvidas(b) {
        campos.push("aparencias resolvidas por triângulo");
    }
    if format!("{:?}", a.texturas) != format!("{:?}", b.texturas) {
        campos.push("texturas");
    }
    if a.dimensoes_dos_grupos != b.dimensoes_dos_grupos {
        campos.push("dimensoes_dos_grupos");
    }
    campos
}

/// Tudo o que as saídas geram, tirado da sessão de uma vez.
struct Saidas {
    quantitativos: BTreeMap<String, Vec<u8>>,
    ifc: BTreeMap<String, Vec<u8>>,
    /// Quantos objetos de malha o IFC deixou de fora (a decoração comum conta, a referência não).
    ifc_malhas_omitidas: usize,
    planta: String,
    corte: PedidoDeVistaDeCorte,
    pdf_da_prancha: Vec<Vec<u8>>,
    /// Quantos objetos a cena da tela tem.
    cena_da_tela: usize,
    /// Os grupos (rótulos dos passes) que a cena da tela tem.
    grupos_da_tela: BTreeSet<String>,
    /// A cena da imagem final.
    cena_da_imagem: CenaVista,
    /// O aviso de `preparar_cena_para_exportacao` (o que ele acusa sobre a imagem final).
    aviso_da_imagem: Option<String>,
}

fn saidas(s: &mut Sessao) -> Saidas {
    let perfil_quant = quantitativos::perfil::perfis_de_fabrica().remove(0);
    let quantitativos = quantitativos::exportar::exportar(s.projeto(), &perfil_quant)
        .expect("quantitativos")
        .arquivos;
    let perfil_ifc = ifc::perfis_de_fabrica().remove(0);
    let exp_ifc = ifc::exportar(s.projeto(), &perfil_ifc, INSTANTE).expect("IFC");
    let amb = s
        .projeto()
        .ambientes()
        .iter()
        .next()
        .expect("ambiente do exemplo")
        .0;
    let planta = format!(
        "{:?}",
        gerar_planta(
            s.projeto(),
            Escopo::Ambiente(amb),
            &ParametrosVista::default()
        )
        .documento
    );
    let corte = s
        .preparar_vista_de_corte(50, false, "31/12/2026 10:00")
        .expect("pedido da vista 2D");
    let pdf_da_prancha = s
        .prancha_com(|e, m| {
            e.definir_hoje(DATA);
            e.exportar(m, Quais::Todas, ComoSai::UmPdf)
        })
        .expect("PDF da prancha")
        .arquivos
        .into_iter()
        .map(|a| a.bytes)
        .collect();
    let cena = s.cena();
    let (exportada, aviso) = s.preparar_cena_para_exportacao(&cena);
    Saidas {
        quantitativos,
        ifc: exp_ifc.arquivos,
        ifc_malhas_omitidas: exp_ifc.contagens.malhas_omitidas,
        planta,
        corte,
        pdf_da_prancha,
        cena_da_tela: cena.objetos.len(),
        grupos_da_tela: cena
            .objetos
            .iter()
            .filter_map(|o| o.papel.as_ref().map(|p| p.grupo.clone()))
            .collect(),
        cena_da_imagem: exportada,
        aviso_da_imagem: aviso,
    }
}

/// Confere as saídas que não são a cena: quantitativos, IFC, planta, corte, PDF e o aviso da imagem final.
fn conferir_saidas_sem_cena(antes: &Saidas, depois: &Saidas) {
    assert!(antes.quantitativos == depois.quantitativos, "quantitativos");
    assert!(antes.ifc == depois.ifc, "IFC");
    assert!(antes.planta == depois.planta, "planta");
    assert!(antes.corte == depois.corte, "pedido da vista 2D do corte");
    assert!(
        antes.pdf_da_prancha == depois.pdf_da_prancha,
        "PDF da prancha"
    );
    assert!(
        antes.aviso_da_imagem == depois.aviso_da_imagem,
        "aviso da imagem final: {:?} e {:?}",
        antes.aviso_da_imagem,
        depois.aviso_da_imagem
    );
}

#[test]
fn saidas_saem_iguais_antes_e_depois_da_referencia_travada() {
    let mut s = sessao_com_decoracao_e_prancha();
    let antes = saidas(&mut s);
    importar_e_travar_referencia(&mut s);
    let depois = saidas(&mut s);

    conferir_saidas_sem_cena(&antes, &depois);
    assert!(
        campos_diferentes(&antes.cena_da_imagem, &depois.cena_da_imagem).is_empty(),
        "cena da imagem final: campos diferentes {:?}",
        campos_diferentes(&antes.cena_da_imagem, &depois.cena_da_imagem)
    );
}

#[test]
fn a_referencia_aparece_na_tela_e_nao_na_imagem_final() {
    let mut s = sessao_com_decoracao_e_prancha();
    let antes = saidas(&mut s);
    importar_e_travar_referencia(&mut s);
    let depois = saidas(&mut s);
    assert_eq!(
        depois.cena_da_tela,
        antes.cena_da_tela + 1,
        "a referência aparece na vista 3D da tela"
    );
    assert!(
        campos_diferentes(&antes.cena_da_imagem, &depois.cena_da_imagem).is_empty(),
        "a referência não aparece na cena da imagem final: campos diferentes {:?}",
        campos_diferentes(&antes.cena_da_imagem, &depois.cena_da_imagem)
    );
    // Rótulo dos passes: a referência não empurra a decoração comum para "(2)".
    assert!(
        depois.grupos_da_tela.contains("Caixa Comum")
            && depois
                .grupos_da_tela
                .contains("Modelo do arquiteto: Caixa Comum")
            && !depois.grupos_da_tela.contains("Caixa Comum (2)"),
        "grupos da tela: {:?}",
        depois.grupos_da_tela
    );
}

#[test]
fn a_decoracao_comum_continua_contada_nas_saidas() {
    let mut s = sessao_com_decoracao_e_prancha();
    let antes = saidas(&mut s);
    importar_e_travar_referencia(&mut s);
    let depois = saidas(&mut s);
    assert_eq!(
        antes.ifc_malhas_omitidas, 1,
        "antes: a decoração comum conta no IFC"
    );
    assert_eq!(
        depois.ifc_malhas_omitidas, 1,
        "depois: a decoração comum conta no IFC, a referência não"
    );
    // A decoração comum sai na imagem final com o próprio nome, e só ela: a referência não tem esse nome.
    let caixas_comuns = depois
        .cena_da_imagem
        .objetos
        .iter()
        .filter(|o| o.nome == "Caixa Comum")
        .count();
    assert_eq!(
        caixas_comuns, 1,
        "a imagem final tem exatamente um objeto \"Caixa Comum\" (a decoração comum)"
    );
    assert_eq!(
        depois.corte.malhas.len(),
        antes.corte.malhas.len(),
        "o corte leva as mesmas peças, com a decoração comum e sem a referência"
    );
}

/// Controle: o corte sem a decoração comum tem exatamente uma malha a menos que com ela.
#[test]
fn corte_sem_a_decoracao_tem_uma_malha_a_menos() {
    let mut sem = Sessao::com_projeto(projeto_de_exemplo_com_obra());
    sem.alternar_corte_3d();
    let mut com = sessao_com_decoracao_e_prancha();
    let sem_decoracao = sem
        .preparar_vista_de_corte(50, false, "31/12/2026 10:00")
        .expect("corte sem a decoração");
    let com_decoracao = com
        .preparar_vista_de_corte(50, false, "31/12/2026 10:00")
        .expect("corte com a decoração");
    assert_eq!(
        com_decoracao.malhas.len(),
        sem_decoracao.malhas.len() + 1,
        "a decoração comum é uma malha a mais no corte"
    );
}

/// A fita métrica prende no canto de um triângulo da referência travada: o ponto que ela devolve é o canto.
#[test]
fn fita_prende_num_canto_da_referencia_travada() {
    let mut s = sessao_com_decoracao_e_prancha();
    let remessa = importar_e_travar_referencia(&mut s);
    let malha = s
        .projeto()
        .remessas()
        .obter(remessa)
        .expect("remessa")
        .malha
        .expect("malha da referência");
    s.definir_viewport(1200.0, 800.0);
    s.definir_projecao(TipoProjecao::Paralela);
    s.definir_vista(VistaPronta::Topo);
    s.enquadrar_tudo();
    let cena = s.cena();
    let canto = cena
        .objetos
        .iter()
        .find(|o| matches!(o.referencia, ReferenciaObjeto::Decoracao { malha: m } if m == malha))
        .expect("a referência está na cena da tela")
        .malha
        .posicoes[0];
    s.definir_ferramenta(Ferramenta::FitaMetrica);
    let (w, h) = s.viewport();
    let (x, y, _) = s
        .camera_vista()
        .projetar(canto, w, h)
        .expect("canto visível na câmera");
    let snap = s.fita_mover(x, y).expect("a fita acha um ponto");
    let distancia: f64 = (0..3)
        .map(|i| (snap.ponto[i] - canto[i]).powi(2))
        .sum::<f64>()
        .sqrt();
    assert!(
        matches!(snap.tipo, TipoSnap::PontoFinal),
        "a fita prende no ponto final do canto: {:?}",
        snap.tipo
    );
    assert!(
        distancia < 1.0,
        "a fita prende no canto, a {distancia} mm dele"
    );
}

/// Depois de importada e travada, a referência do arquiteto não vai para quarentena: a sessão recusa, e as saídas
/// continuam iguais. Um arquivo com defeito pode entrar já em quarentena, antes de importar: os filtros do `ifc` e
/// da `cad2d` cobrem isso, e os testes deles montam a malha em quarentena à mão.
#[test]
fn referencia_nao_vai_para_quarentena_e_as_saidas_nao_mudam() {
    let mut s = sessao_com_decoracao_e_prancha();
    let antes = saidas(&mut s);
    let remessa = importar_e_travar_referencia(&mut s);
    let antes_da_recusa = saidas(&mut s);
    let malha = s
        .projeto()
        .remessas()
        .obter(remessa)
        .expect("remessa")
        .malha
        .expect("malha da referência");
    assert!(
        s.por_em_quarentena(malha, vec!["B19".into()]).is_err(),
        "a referência travada não vai para quarentena"
    );
    let depois = saidas(&mut s);
    conferir_saidas_sem_cena(&antes_da_recusa, &depois);
    assert!(
        campos_diferentes(&antes_da_recusa.cena_da_imagem, &depois.cena_da_imagem).is_empty(),
        "a recusa não muda a imagem final"
    );
    conferir_saidas_sem_cena(&antes, &depois);
}

/// Guarda: só as saídas listadas leem as malhas do projeto. Uma saída nova que lê `.malhas()` ou
/// `.malhas_ativas()` tem de tirar as malhas do arquiteto e entrar aqui.
#[test]
fn so_ifc_e_planta_leem_as_malhas_do_projeto() {
    let crates = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut achados: BTreeSet<String> = BTreeSet::new();
    for pacote in [
        "ifc",
        "cad2d",
        "fabricacao",
        "quantitativos",
        "croqui_movel",
    ] {
        let mut pilha = vec![crates.join(pacote).join("src")];
        while let Some(pasta) = pilha.pop() {
            let entradas = std::fs::read_dir(&pasta)
                .unwrap_or_else(|e| panic!("ler {}: {e}", pasta.display()));
            for entrada in entradas {
                let caminho = entrada.expect("entrada da pasta").path();
                if caminho.is_dir() {
                    pilha.push(caminho);
                } else if caminho.extension().is_some_and(|x| x == "rs") {
                    let texto = std::fs::read_to_string(&caminho).expect("ler o .rs");
                    // Sem espaços: uma chamada quebrada em linhas continua achada.
                    let junto: String = texto.chars().filter(|c| !c.is_whitespace()).collect();
                    if junto.contains(".malhas()") || junto.contains(".malhas_ativas()") {
                        let rel = caminho
                            .strip_prefix(&crates)
                            .unwrap_or(&caminho)
                            .to_string_lossy()
                            .replace('\\', "/");
                        achados.insert(rel);
                    }
                }
            }
        }
    }
    let esperado: BTreeSet<String> = ["ifc/src/exportar.rs", "cad2d/src/vistas/planta.rs"]
        .into_iter()
        .map(String::from)
        .collect();
    assert!(
        achados == esperado,
        "saída nova que lê as malhas: tire `malhas_do_arquiteto()` e acrescente o arquivo aqui. Achados: {achados:?}"
    );
}
