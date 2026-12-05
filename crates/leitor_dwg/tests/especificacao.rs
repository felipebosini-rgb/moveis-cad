//! Casos de uma especificação de comportamento (seção 12), adaptados para o DWG lido pelo nosso
//! `ler_bytes`: o desenho é criado com a API da `acadrust`, gravado (DWG 2018, DWG 2000 e, quando
//! faz sentido, DXF), lido de volta e comparado campo a campo.
//!
//! Regras destes testes:
//!
//! - Nenhum arquivo de pessoa: tudo é montado aqui.
//! - Diferença que é bug da `acadrust` faz o teste **falhar** (nada é escondido); o achado vai
//!   para `docs/leitor-dwg-achados.md`.
//! - Diferença que é limite conhecido (do formato, ou da API da `acadrust`) fica numa lista fixa
//!   **dentro do teste**, com o motivo. O teste falha se aparecer diferença nova **ou** se uma
//!   conhecida sumir (nesse caso: atualize a lista).
//!
//! # Unidades de ângulo na `acadrust` 0.6.9
//!
//! Os campos de ângulo dos modelos (`TextStyle::oblique_angle`, `Text::oblique_angle`,
//! `AttributeDefinition::oblique_angle`, `rotation`...) guardam **radianos**, no DWG e no
//! modelo. O DXF guarda **graus** (código 51); a leitura e a gravação de DXF da `acadrust`
//! convertem. Aqui, 15° é sempre `15.0_f64.to_radians()`.

mod comum;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Debug;

use acadrust::entities::dimension::{
    DimensionAligned, DimensionAngular2Ln, DimensionAngular3Pt, DimensionDiameter, DimensionLinear,
    DimensionOrdinate, DimensionRadius,
};
use acadrust::entities::hatch::{
    BoundaryEdge, BoundaryPath, BoundaryPathFlags, LineEdge, PolylineEdge,
};
use acadrust::entities::mesh::Mesh;
use acadrust::entities::mline::MLine;
use acadrust::entities::multileader::MultiLeader;
use acadrust::entities::polyface_mesh::PolyfaceMesh;
use acadrust::entities::*;
use acadrust::tables::{DimStyle, TextStyle};
use acadrust::types::{DxfVersion, Vector2, Vector3};
use acadrust::{BlockRecord, CadDocument, TableEntry};
use comum::{documento_grande, gravar_dwg, gravar_dxf, ler_dxf, opcoes_de_teste};
use leitor_dwg::comparacao::comparar;
use leitor_dwg::relatorio::{Relatorio, TipoAviso};
use leitor_dwg::{Erro, Opcoes, ler_bytes};

// ---------------------------------------------------------------------------------------------
// Formatos de ida e volta
// ---------------------------------------------------------------------------------------------

/// Por onde o desenho passa antes de ser lido de volta.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Formato {
    Dwg2018,
    Dwg2000,
    Dxf,
}

impl Formato {
    const TODOS: [Formato; 3] = [Formato::Dwg2018, Formato::Dwg2000, Formato::Dxf];

    fn nome(self) -> &'static str {
        match self {
            Formato::Dwg2018 => "DWG 2018",
            Formato::Dwg2000 => "DWG 2000",
            Formato::Dxf => "DXF",
        }
    }

    /// Versão com que o desenho de origem é criado.
    fn versao(self) -> DxfVersion {
        match self {
            Formato::Dwg2000 => DxfVersion::AC1015,
            _ => DxfVersion::AC1032,
        }
    }
}

/// Grava no formato, lê de volta (os DWG pelo nosso `ler_bytes`) e devolve o desenho lido e o
/// relatório (só nos DWG).
fn ida_e_volta(origem: &CadDocument, formato: Formato) -> (CadDocument, Option<Relatorio>) {
    match formato {
        Formato::Dwg2018 | Formato::Dwg2000 => {
            let bytes = gravar_dwg(origem).unwrap_or_else(|e| panic!("{}: {e}", formato.nome()));
            let leitura = ler_bytes(bytes, &opcoes_de_teste()).unwrap_or_else(|e| {
                panic!(
                    "{}: o desenho gravado não abre: {e} / {:?}",
                    formato.nome(),
                    e.detalhe_tecnico()
                )
            });
            (leitura.documento, Some(leitura.relatorio))
        }
        Formato::Dxf => {
            let bytes = gravar_dxf(origem).unwrap_or_else(|e| panic!("DXF: {e}"));
            (ler_dxf(bytes).unwrap_or_else(|e| panic!("DXF: {e}")), None)
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Comparação campo a campo
// ---------------------------------------------------------------------------------------------

/// Diferença máxima aceita entre dois números (relativa a valores grandes).
const TOLERANCIA: f64 = 1e-9;

fn numeros_proximos(a: f64, b: f64) -> bool {
    (a.is_nan() && b.is_nan()) || (a - b).abs() <= TOLERANCIA * a.abs().max(b.abs()).max(1.0)
}

/// Diferenças encontradas, no formato "campo: esperado x obtido".
#[derive(Default)]
struct Diferencas(Vec<String>);

impl Diferencas {
    fn numero(&mut self, campo: &str, esperado: f64, obtido: f64) {
        if !numeros_proximos(esperado, obtido) {
            self.0.push(format!("{campo}: {esperado} x {obtido}"));
        }
    }

    fn igual<T: PartialEq + Debug>(&mut self, campo: &str, esperado: T, obtido: T) {
        if esperado != obtido {
            self.0.push(format!("{campo}: {esperado:?} x {obtido:?}"));
        }
    }

    fn ponto(&mut self, campo: &str, esperado: Vector3, obtido: Vector3) {
        self.numero(&format!("{campo}.x"), esperado.x, obtido.x);
        self.numero(&format!("{campo}.y"), esperado.y, obtido.y);
        self.numero(&format!("{campo}.z"), esperado.z, obtido.z);
    }

    fn falta(&mut self, texto: impl Into<String>) {
        self.0.push(texto.into());
    }
}

/// Confere as diferenças de cada formato contra a lista conhecida (vazia quando não há limite
/// conhecido). `conhecidas` devolve, por formato, os textos esperados (só o início de cada
/// diferença conta: tudo antes do primeiro `:` com o valor, ver `resumo_da_diferenca`).
fn conferir(
    caso: &str,
    por_formato: BTreeMap<&'static str, Vec<String>>,
    conhecidas: &[(&str, &str)],
) {
    let mut esperado: BTreeMap<&str, BTreeSet<String>> = BTreeMap::new();
    for (formato, campo) in conhecidas {
        esperado
            .entry(formato)
            .or_default()
            .insert((*campo).to_string());
    }
    let mut problemas = Vec::new();
    for (formato, diferencas) in &por_formato {
        let obtidas: BTreeSet<String> = diferencas.iter().map(|d| resumo_da_diferenca(d)).collect();
        let conhecidas_aqui = esperado.remove(formato).unwrap_or_default();
        for nova in obtidas.difference(&conhecidas_aqui) {
            let completa = diferencas
                .iter()
                .find(|d| resumo_da_diferenca(d) == *nova)
                .cloned()
                .unwrap_or_default();
            problemas.push(format!("{caso} / {formato}: diferença NOVA: {completa}"));
        }
        for sumida in conhecidas_aqui.difference(&obtidas) {
            problemas.push(format!(
                "{caso} / {formato}: a diferença conhecida `{sumida}` sumiu; atualize a lista do teste"
            ));
        }
    }
    for (formato, _) in esperado {
        problemas.push(format!(
            "{caso}: formato `{formato}` da lista conhecida não foi testado"
        ));
    }
    assert!(problemas.is_empty(), "\n{}", problemas.join("\n"));
}

/// O campo da diferença, sem os valores: "campo.x: 1 x 2" vira "campo.x".
fn resumo_da_diferenca(diferenca: &str) -> String {
    match diferenca.split_once(": ") {
        Some((campo, _)) => campo.to_string(),
        None => diferenca.to_string(),
    }
}

fn mapa(por_formato: Vec<(Formato, Diferencas)>) -> BTreeMap<&'static str, Vec<String>> {
    por_formato
        .into_iter()
        .map(|(f, d)| (f.nome(), d.0))
        .collect()
}

// ---------------------------------------------------------------------------------------------
// Desenhos de origem
// ---------------------------------------------------------------------------------------------

/// Registro de bloco novo, com os handles que o gravador exige, já dentro do desenho. Devolve
/// o handle do dono (para as entidades do bloco).
fn novo_bloco(doc: &mut CadDocument, nome: &str, descricao: &str) -> acadrust::Handle {
    let mut registro = BlockRecord::new(nome);
    let dono = doc.allocate_handle();
    registro.set_handle(dono);
    registro.block_entity_handle = doc.allocate_handle();
    registro.block_end_handle = doc.allocate_handle();
    registro.description = descricao.to_string();
    doc.block_records.add(registro).expect("registro do bloco");
    dono
}

fn no_bloco(mut entidade: EntityType, dono: acadrust::Handle) -> EntityType {
    entidade.common_mut().owner_handle = dono;
    entidade
}

fn quinze_graus() -> f64 {
    15.0_f64.to_radians()
}

// ---------------------------------------------------------------------------------------------
// A1: polilinha 2D antiga (POLYLINE com VERTEX), com curvatura, aberta e fechada
// ---------------------------------------------------------------------------------------------

fn polilinha_antiga(fechada: bool) -> Polyline2D {
    let mut p = Polyline2D::new();
    p.add_vertex(Vertex2D::new(Vector3::new(0.0, 0.0, 0.0)));
    p.add_vertex(Vertex2D::new(Vector3::new(100.0, 0.0, 0.0)).with_bulge(0.5));
    p.add_vertex(Vertex2D::new(Vector3::new(100.0, 60.0, 0.0)));
    p.add_vertex(Vertex2D::new(Vector3::new(0.0, 60.0, 0.0)));
    if fechada {
        p.close();
    }
    p
}

/// A polilinha lida, de qualquer um dos dois tipos que a `acadrust` usa para ela.
struct PolilinhaLida {
    /// `true` quando voltou como LWPOLYLINE (o DXF da `acadrust` regrava a POLYLINE 2D simples assim).
    leve: bool,
    fechada: bool,
    /// x, y e curvatura (bulge) de cada vértice.
    vertices: Vec<(f64, f64, f64)>,
}

fn polilinhas_lidas(doc: &CadDocument) -> Vec<PolilinhaLida> {
    doc.entities()
        .filter_map(|e| match e {
            EntityType::Polyline2D(p) => Some(PolilinhaLida {
                leve: false,
                fechada: p.is_closed(),
                vertices: p
                    .vertices
                    .iter()
                    .map(|v| (v.location.x, v.location.y, v.bulge))
                    .collect(),
            }),
            EntityType::LwPolyline(p) => Some(PolilinhaLida {
                leve: true,
                fechada: p.is_closed,
                vertices: p
                    .vertices
                    .iter()
                    .map(|v| (v.location.x, v.location.y, v.bulge))
                    .collect(),
            }),
            _ => None,
        })
        .collect()
}

#[test]
fn a1_polilinha_2d_antiga_volta_com_vertices_curvatura_e_fechamento() {
    let mut resultado = Vec::new();
    for formato in Formato::TODOS {
        let mut origem = CadDocument::with_version(formato.versao());
        origem
            .add_entity(EntityType::Polyline2D(polilinha_antiga(false)))
            .unwrap();
        origem
            .add_entity(EntityType::Polyline2D(polilinha_antiga(true)))
            .unwrap();
        let (lido, _) = ida_e_volta(&origem, formato);
        let lidas = polilinhas_lidas(&lido);
        let mut d = Diferencas::default();
        d.igual("polilinhas lidas", 2, lidas.len());
        for (i, (esperada, obtida)) in [polilinha_antiga(false), polilinha_antiga(true)]
            .iter()
            .zip(&lidas)
            .enumerate()
        {
            d.igual(&format!("p{i}.tipo leve"), false, obtida.leve);
            d.igual(
                &format!("p{i}.vértices"),
                esperada.vertices.len(),
                obtida.vertices.len(),
            );
            d.igual(
                &format!("p{i}.fechada"),
                esperada.is_closed(),
                obtida.fechada,
            );
            for (k, (e, o)) in esperada.vertices.iter().zip(&obtida.vertices).enumerate() {
                d.numero(&format!("p{i}.v{k}.x"), e.location.x, o.0);
                d.numero(&format!("p{i}.v{k}.y"), e.location.y, o.1);
                d.numero(&format!("p{i}.v{k}.bulge"), e.bulge, o.2);
            }
        }
        resultado.push((formato, d));
    }
    // Limite conhecido do DXF da `acadrust` (`polyline2d_downsaves_to_lwpolyline`, em
    // `io/dxf/writer/section_writer.rs`): ao gravar DXF R2000 ou mais novo, a POLYLINE 2D simples
    // (sem ajuste de curva e sem bandeira nos vértices) é regravada de propósito como
    // LWPOLYLINE. Vértices, curvatura e fechamento voltam iguais; só o tipo muda, e o DWG
    // não passa por isso.
    conferir(
        "A1",
        mapa(resultado),
        &[("DXF", "p0.tipo leve"), ("DXF", "p1.tipo leve")],
    );
}

// ---------------------------------------------------------------------------------------------
// A3: estilo de texto com inclinação de 15 graus
// ---------------------------------------------------------------------------------------------

fn estilo_inclinado(doc: &mut CadDocument) {
    let mut estilo = TextStyle::new("INCLINADO");
    estilo.handle = doc.allocate_handle();
    estilo.oblique_angle = quinze_graus();
    estilo.width_factor = 0.8;
    estilo.font_file = "romans.shx".to_string();
    doc.text_styles.add(estilo).unwrap();
}

#[test]
fn a3_estilo_de_texto_volta_com_15_graus() {
    // Unidade: a `acadrust` guarda radianos (0,2618), no DWG e no modelo; o DXF guarda graus (15)
    // e a biblioteca converte nas duas pontas. O teste confere o valor em radianos e em graus.
    let mut resultado = Vec::new();
    for formato in Formato::TODOS {
        let mut origem = CadDocument::with_version(formato.versao());
        estilo_inclinado(&mut origem);
        let (lido, _) = ida_e_volta(&origem, formato);
        let mut d = Diferencas::default();
        match lido.text_styles.get("INCLINADO") {
            None => d.falta("estilo INCLINADO ausente"),
            Some(e) => {
                d.numero("inclinação (rad)", quinze_graus(), e.oblique_angle);
                d.numero("inclinação (graus)", 15.0, e.oblique_angle.to_degrees());
                d.numero("fator de largura", 0.8, e.width_factor);
                d.igual("fonte", "romans.shx".to_string(), e.font_file.clone());
            }
        }
        resultado.push((formato, d));
    }
    conferir("A3", mapa(resultado), &[]);
}

// ---------------------------------------------------------------------------------------------
// A5: LEADER com direção horizontal, deslocamentos e ligação ao texto (anotação)
// ---------------------------------------------------------------------------------------------

fn chamada_com_texto(doc: &mut CadDocument) -> acadrust::Handle {
    let texto = doc
        .add_entity(EntityType::Text(Text::with_value(
            "nota",
            Vector3::new(40.0, 40.0, 0.0),
        )))
        .unwrap();
    let mut chamada = Leader::from_vertices(vec![
        Vector3::new(0.0, 0.0, 0.0),
        Vector3::new(20.0, 20.0, 0.0),
        Vector3::new(35.0, 20.0, 0.0),
    ]);
    chamada.annotation_handle = texto;
    chamada.horizontal_direction = Vector3::new(1.0, 0.0, 0.0);
    chamada.block_offset = Vector3::new(1.5, 2.5, 0.0);
    chamada.annotation_offset = Vector3::new(3.5, 4.5, 0.0);
    chamada.text_height = 3.0;
    chamada.text_width = 12.0;
    doc.add_entity(EntityType::Leader(chamada)).unwrap();
    texto
}

#[test]
fn a5_leader_volta_com_direcao_deslocamentos_e_ligacao_ao_texto() {
    let mut resultado = Vec::new();
    for formato in Formato::TODOS {
        let mut origem = CadDocument::with_version(formato.versao());
        let texto_origem = chamada_com_texto(&mut origem);
        let esperada = origem
            .entities()
            .find_map(|e| match e {
                EntityType::Leader(l) => Some(l.clone()),
                _ => None,
            })
            .unwrap();
        let (lido, _) = ida_e_volta(&origem, formato);
        let mut d = Diferencas::default();
        let obtida = lido.entities().find_map(|e| match e {
            EntityType::Leader(l) => Some(l),
            _ => None,
        });
        match obtida {
            None => d.falta("LEADER ausente"),
            Some(o) => {
                d.igual("vértices", esperada.vertices.len(), o.vertices.len());
                for (k, (e, v)) in esperada.vertices.iter().zip(&o.vertices).enumerate() {
                    d.ponto(&format!("vértice {k}"), *e, *v);
                }
                d.ponto(
                    "direção horizontal",
                    esperada.horizontal_direction,
                    o.horizontal_direction,
                );
                d.ponto(
                    "deslocamento do bloco",
                    esperada.block_offset,
                    o.block_offset,
                );
                d.ponto(
                    "deslocamento da anotação",
                    esperada.annotation_offset,
                    o.annotation_offset,
                );
                d.ponto("normal", esperada.normal, o.normal);
                d.igual("tipo de caminho", esperada.path_type, o.path_type);
                d.igual("tipo de criação", esperada.creation_type, o.creation_type);
                d.igual("seta ligada", esperada.arrow_enabled, o.arrow_enabled);
                d.igual(
                    "linha de gancho",
                    esperada.hookline_enabled,
                    o.hookline_enabled,
                );
                d.igual(
                    "direção do gancho",
                    esperada.hookline_direction,
                    o.hookline_direction,
                );
                d.numero("altura do texto", esperada.text_height, o.text_height);
                d.numero("largura do texto", esperada.text_width, o.text_width);
                d.igual(
                    "estilo de cota",
                    esperada.dimension_style.clone(),
                    o.dimension_style.clone(),
                );
                // Ligação ao texto: o handle da anotação aponta para o TEXT lido.
                let texto_lido = lido.get_entity(o.annotation_handle);
                match texto_lido {
                    Some(EntityType::Text(t)) => {
                        d.igual("texto ligado", "nota".to_string(), t.value.clone())
                    }
                    outro => d.falta(format!(
                        "anotação: o handle {:X} não aponta para um TEXT ({})",
                        o.annotation_handle.value(),
                        outro.map_or("nada", |e| e.as_entity().entity_type())
                    )),
                }
                d.igual(
                    "handle da anotação",
                    texto_origem.value(),
                    o.annotation_handle.value(),
                );
            }
        }
        resultado.push((formato, d));
    }
    // Limite do formato: o DWG 2010 ou mais novo não grava a altura e a largura da caixa de texto
    // da chamada (campos só até o 2007; ver `write_leader`, `object_writer/entities.rs`). Voltam
    // 2,5 e 0. O DWG 2000 e o DXF as preservam.
    conferir(
        "A5",
        mapa(resultado),
        &[
            ("DWG 2018", "altura do texto"),
            ("DWG 2018", "largura do texto"),
        ],
    );
}

// ---------------------------------------------------------------------------------------------
// A6: estilo de cota com estilo de texto "ROMANS"
// ---------------------------------------------------------------------------------------------

fn estilos_romans(doc: &mut CadDocument) {
    let mut romans = TextStyle::new("ROMANS");
    romans.handle = doc.allocate_handle();
    romans.font_file = "romans.shx".to_string();
    let handle_romans = romans.handle;
    doc.text_styles.add(romans).unwrap();
    let mut cota = DimStyle::new("COTA_ROMANS");
    cota.handle = doc.allocate_handle();
    cota.dimtxsty = "ROMANS".to_string();
    cota.dimtxsty_handle = handle_romans;
    doc.dim_styles.add(cota).unwrap();
}

/// Cota linear que usa o estilo `COTA_ROMANS`.
fn cota_com_estilo(doc: &mut CadDocument) {
    let mut cota = DimensionLinear::new(Vector3::new(0.0, 0.0, 0.0), Vector3::new(100.0, 0.0, 0.0));
    cota.base.style_name = "COTA_ROMANS".to_string();
    doc.add_entity(EntityType::Dimension(Box::new(Dimension::Linear(cota))))
        .unwrap();
}

#[test]
fn a6_estilo_de_cota_volta_apontando_para_romans() {
    let mut resultado = Vec::new();
    for formato in Formato::TODOS {
        let mut origem = CadDocument::with_version(formato.versao());
        estilos_romans(&mut origem);
        cota_com_estilo(&mut origem);
        let (lido, _) = ida_e_volta(&origem, formato);
        let mut d = Diferencas::default();
        match lido.dim_styles.get("COTA_ROMANS") {
            None => d.falta("estilo de cota ausente"),
            Some(e) => {
                d.igual(
                    "estilo de texto da cota",
                    "ROMANS".to_string(),
                    e.dimtxsty.clone(),
                );
                // O handle também tem de apontar para o estilo ROMANS lido.
                let handle_lido = lido.text_styles.get("ROMANS").map(|t| t.handle);
                d.igual(
                    "handle do estilo de texto",
                    handle_lido,
                    Some(e.dimtxsty_handle),
                );
            }
        }
        // A cota desenhada continua usando o estilo pelo nome.
        let nome_na_cota = lido.entities().find_map(|e| match e {
            EntityType::Dimension(c) => Some(c.base().style_name.clone()),
            _ => None,
        });
        d.igual(
            "estilo da cota desenhada",
            Some("COTA_ROMANS".to_string()),
            nome_na_cota,
        );
        resultado.push((formato, d));
    }
    conferir("A6", mapa(resultado), &[]);
}

#[test]
fn a6_estilo_de_cota_so_com_o_nome_do_estilo_de_texto() {
    // Quem monta o desenho pela API da `acadrust` e preenche só `dimtxsty` (o nome), sem o
    // `dimtxsty_handle`: o que volta? O DWG e o DXF guardam o handle, não o nome.
    let mut resultado = Vec::new();
    for formato in Formato::TODOS {
        let mut origem = CadDocument::with_version(formato.versao());
        let mut romans = TextStyle::new("ROMANS");
        romans.handle = origem.allocate_handle();
        origem.text_styles.add(romans).unwrap();
        let mut cota = DimStyle::new("COTA_ROMANS");
        cota.handle = origem.allocate_handle();
        cota.dimtxsty = "ROMANS".to_string();
        origem.dim_styles.add(cota).unwrap();
        let (lido, _) = ida_e_volta(&origem, formato);
        let mut d = Diferencas::default();
        match lido.dim_styles.get("COTA_ROMANS") {
            None => d.falta("estilo de cota ausente"),
            Some(e) => d.igual(
                "estilo de texto da cota",
                "ROMANS".to_string(),
                e.dimtxsty.clone(),
            ),
        }
        resultado.push((formato, d));
    }
    // Armadilha da API (achado 5 de `docs/leitor-dwg-achados.md`): o gravador de DWG e o de DXF
    // escrevem só o handle do estilo de texto (`dimtxsty_handle`) e ignoram o nome (`dimtxsty`).
    // Sem o handle, a cota volta com "Standard". Quem usa a API tem de preencher os dois.
    conferir(
        "A6 só nome",
        mapa(resultado),
        &[
            ("DWG 2018", "estilo de texto da cota"),
            ("DWG 2000", "estilo de texto da cota"),
            ("DXF", "estilo de texto da cota"),
        ],
    );
}

// ---------------------------------------------------------------------------------------------
// A7 e A8: definição de atributo e descrição de bloco
// ---------------------------------------------------------------------------------------------

fn definicao_invisivel_e_constante() -> AttributeDefinition {
    let mut a = AttributeDefinition::new("CODIGO".into(), "Código da peça".into(), "P-01".into());
    a.flags.invisible = true;
    a.flags.constant = true;
    a.height = 3.5;
    a.insertion_point = Vector3::new(10.0, 20.0, 0.0);
    a.alignment_point = Vector3::new(12.0, 22.0, 0.0);
    a.horizontal_alignment = HorizontalAlignment::Center;
    a.vertical_alignment = VerticalAlignment::Middle;
    a.width_factor = 0.8;
    a.oblique_angle = quinze_graus();
    a
}

fn definicao_verificada() -> AttributeDefinition {
    let mut a = AttributeDefinition::new("MEDIDA".into(), "Medida".into(), "600".into());
    a.flags.verify = true;
    a.flags.preset = true;
    a.height = 2.0;
    a.insertion_point = Vector3::new(1.0, 2.0, 0.0);
    a
}

const DESCRICAO_DO_BLOCO: &str = "Gaveta com divisória, 600 x 150 mm";

fn bloco_com_atributos(doc: &mut CadDocument) {
    let dono = novo_bloco(doc, "CAIXA", DESCRICAO_DO_BLOCO);
    for a in [definicao_invisivel_e_constante(), definicao_verificada()] {
        doc.add_entity(no_bloco(EntityType::AttributeDefinition(a), dono))
            .unwrap();
    }
    doc.add_entity(EntityType::Insert(Insert::new("CAIXA", Vector3::ZERO)))
        .unwrap();
}

#[test]
fn a7_definicao_de_atributo_volta_com_bandeiras_alinhamento_largura_e_inclinacao() {
    let mut resultado = Vec::new();
    for formato in Formato::TODOS {
        let mut origem = CadDocument::with_version(formato.versao());
        bloco_com_atributos(&mut origem);
        let (lido, _) = ida_e_volta(&origem, formato);
        let mut d = Diferencas::default();
        for esperada in [definicao_invisivel_e_constante(), definicao_verificada()] {
            let etiqueta = esperada.tag.clone();
            let obtida = lido.entities().find_map(|e| match e {
                EntityType::AttributeDefinition(a) if a.tag == etiqueta => Some(a),
                _ => None,
            });
            let Some(o) = obtida else {
                d.falta(format!("{etiqueta}: definição ausente"));
                continue;
            };
            let c = |campo: &str| format!("{etiqueta}.{campo}");
            d.igual(&c("prompt"), esperada.prompt.clone(), o.prompt.clone());
            d.igual(
                &c("valor padrão"),
                esperada.default_value.clone(),
                o.default_value.clone(),
            );
            d.igual(&c("invisível"), esperada.flags.invisible, o.flags.invisible);
            d.igual(&c("constante"), esperada.flags.constant, o.flags.constant);
            d.igual(&c("verificar"), esperada.flags.verify, o.flags.verify);
            d.igual(&c("predefinido"), esperada.flags.preset, o.flags.preset);
            d.igual(
                &c("alinhamento horizontal"),
                esperada.horizontal_alignment,
                o.horizontal_alignment,
            );
            d.igual(
                &c("alinhamento vertical"),
                esperada.vertical_alignment,
                o.vertical_alignment,
            );
            d.ponto(
                &c("ponto de inserção"),
                esperada.insertion_point,
                o.insertion_point,
            );
            d.ponto(
                &c("ponto de alinhamento"),
                esperada.alignment_point,
                o.alignment_point,
            );
            d.numero(&c("altura"), esperada.height, o.height);
            d.numero(
                &c("fator de largura"),
                esperada.width_factor,
                o.width_factor,
            );
            d.numero(
                &c("inclinação (rad)"),
                esperada.oblique_angle,
                o.oblique_angle,
            );
        }
        resultado.push((formato, d));
    }
    conferir("A7", mapa(resultado), &[]);
}

#[test]
fn a8_definicao_de_bloco_volta_com_a_descricao() {
    let mut resultado = Vec::new();
    for formato in Formato::TODOS {
        let mut origem = CadDocument::with_version(formato.versao());
        bloco_com_atributos(&mut origem);
        let (lido, _) = ida_e_volta(&origem, formato);
        let mut d = Diferencas::default();
        match lido.block_records.get("CAIXA") {
            None => d.falta("bloco ausente"),
            Some(b) => d.igual(
                "descrição",
                DESCRICAO_DO_BLOCO.to_string(),
                b.description.clone(),
            ),
        }
        resultado.push((formato, d));
    }
    conferir("A8", mapa(resultado), &[]);
}

// ---------------------------------------------------------------------------------------------
// A10: tipos de entidade, ida e volta no DWG 2018
// ---------------------------------------------------------------------------------------------

/// Achata a saída `{:#?}` de um valor em pares `caminho -> valor`. Lista e struct viram níveis
/// do caminho (`vertices[2].location.x`). Serve para comparar tipos de qualquer formato sem
/// escrever um comparador por tipo.
fn achatar(valor: &dyn Debug) -> BTreeMap<String, String> {
    let texto = format!("{valor:#?}");
    let mut pilha: Vec<(String, usize)> = vec![(String::new(), 0)];
    let mut saida = BTreeMap::new();
    for linha in texto.lines() {
        let t = linha.trim();
        if t.starts_with(['}', ')', ']']) {
            if pilha.len() > 1 {
                pilha.pop();
            }
            continue;
        }
        let t = t.strip_suffix(',').unwrap_or(t);
        let rotulo = t.split_once(": ").filter(|(nome, _)| {
            !nome.is_empty() && nome.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        });
        let topo = pilha.last_mut().expect("pilha não vazia");
        let (nome, resto) = match rotulo {
            Some((nome, resto)) => (nome.to_string(), resto),
            None => {
                let n = format!("[{}]", topo.1);
                topo.1 += 1;
                (n, t)
            }
        };
        let caminho = if topo.0.is_empty() {
            nome
        } else if nome.starts_with('[') {
            format!("{}{nome}", topo.0)
        } else {
            format!("{}.{nome}", topo.0)
        };
        if resto.ends_with(['{', '(', '[']) {
            pilha.push((caminho, 0));
        } else {
            saida.insert(caminho, resto.to_string());
        }
    }
    saida
}

/// Caminhos que o DWG redefine por conta própria (identidade no arquivo, não o conteúdo do desenho):
/// handles e referências a outros objetos, dono, reatores, cópia dos bytes originais...
fn caminho_de_controle(caminho: &str) -> bool {
    const CONTROLE: [&str; 12] = [
        "handle",
        "owner",
        "reactors",
        "raw_record",
        "xdictionary",
        "r12_metadata",
        "entity_mode",
        "has_ds_data",
        "extended_data",
        "graphic_data",
        "dwg_source_version",
        "raw_dwg",
    ];
    caminho
        .split(['.', '['])
        .any(|parte| CONTROLE.iter().any(|c| parte.contains(c)))
}

fn sem_indices(caminho: &str) -> String {
    let mut saida = String::new();
    let mut dentro = false;
    // O começo do caminho é o nome da variante (`[0][0]`): não faz parte do campo.
    let caminho = caminho.trim_start_matches(|c: char| c == '[' || c == ']' || c.is_ascii_digit());
    let caminho = caminho.strip_prefix('.').unwrap_or(caminho);
    for c in caminho.chars() {
        match c {
            '[' => {
                dentro = true;
                saida.push_str("[]");
            }
            ']' => dentro = false,
            _ if dentro => {}
            _ => saida.push(c),
        }
    }
    saida
}

fn valores_iguais(a: &str, b: &str) -> bool {
    match (a.parse::<f64>(), b.parse::<f64>()) {
        (Ok(x), Ok(y)) => numeros_proximos(x, y),
        _ => a == b,
    }
}

/// Diferenças (campos, sem índices) entre duas entidades, ignorando os campos de controle.
fn diferencas_da_entidade(a: &EntityType, b: &EntityType) -> BTreeSet<String> {
    let (fa, fb) = (achatar(a), achatar(b));
    let mut saida = BTreeSet::new();
    for (caminho, valor) in &fa {
        if caminho_de_controle(caminho) {
            continue;
        }
        match fb.get(caminho) {
            Some(outro) if valores_iguais(valor, outro) => {}
            Some(_) => {
                saida.insert(sem_indices(caminho));
            }
            None => {
                saida.insert(format!("{} (ausente na volta)", sem_indices(caminho)));
            }
        }
    }
    for caminho in fb.keys() {
        if !fa.contains_key(caminho) && !caminho_de_controle(caminho) {
            saida.insert(format!("{} (nova na volta)", sem_indices(caminho)));
        }
    }
    saida
}

type Construtor = fn(&mut CadDocument);

fn soma(doc: &mut CadDocument, e: EntityType) {
    doc.add_entity(e).expect("add_entity");
}

fn sat_simples() -> &'static str {
    "700 0 1 0\n\
     @7 unknown 12 ACIS 7.0 NT 24 Wed Jan 01 00:00:00 2025 1.0 9.9999999999999995e-007 1e-010\n\
     body $-1 $1 $-1 $-1 #\n\
     lump $-1 $-1 $2 $0 #\n\
     shell $-1 $-1 $-1 $3 $-1 $1 #\n\
     face $-1 $-1 $-1 $4 $2 $5 forward single #\n\
     loop $-1 $-1 $6 $3 #\n\
     plane-surface $-1 0 0 0 0 0 1 1 0 0 forward_v I I I I #\n\
     coedge $-1 $6 $6 $-1 $7 forward $4 $-1 #\n\
     edge $-1 $8 0 $8 1 $6 $9 forward #\n\
     vertex $-1 $7 $10 #\n\
     straight-curve $-1 -5 -5 0 1 0 0 I I #\n\
     point $-1 -5 -5 0 #\n\
     End-of-ACIS-data\n"
}

fn quadrado() -> Vec<Vector2> {
    vec![
        Vector2::new(0.0, 0.0),
        Vector2::new(100.0, 0.0),
        Vector2::new(100.0, 100.0),
        Vector2::new(0.0, 100.0),
    ]
}

/// Um desenho com uma entidade (ou um pequeno conjunto, quando o tipo precisa de bloco) de cada
/// tipo que a `acadrust` sabe gravar em DWG 2018.
fn construtores() -> Vec<(&'static str, Construtor)> {
    vec![
        ("POINT", |d| {
            soma(d, EntityType::Point(Point::from_coords(50.0, 50.0, 3.0)))
        }),
        ("LINE", |d| {
            soma(
                d,
                EntityType::Line(Line::from_coords(0.0, 1.0, 2.0, 100.0, 101.0, 102.0)),
            )
        }),
        ("CIRCLE", |d| {
            soma(
                d,
                EntityType::Circle(Circle::from_coords(50.0, 50.0, 0.0, 25.5)),
            )
        }),
        ("ARC", |d| {
            soma(
                d,
                EntityType::Arc(Arc::from_coords(50.0, 50.0, 0.0, 25.0, 0.25, 2.5)),
            );
        }),
        ("ELLIPSE", |d| {
            soma(
                d,
                EntityType::Ellipse(Ellipse::from_center_axes(
                    Vector3::new(50.0, 50.0, 0.0),
                    Vector3::new(40.0, 0.0, 0.0),
                    0.5,
                )),
            );
        }),
        ("RAY", |d| {
            soma(
                d,
                EntityType::Ray(Ray::new(Vector3::ZERO, Vector3::new(1.0, 1.0, 0.0))),
            );
        }),
        ("XLINE", |d| {
            soma(
                d,
                EntityType::XLine(XLine::new(
                    Vector3::new(50.0, 50.0, 0.0),
                    Vector3::new(1.0, 0.0, 0.0),
                )),
            );
        }),
        ("SOLID", |d| {
            soma(
                d,
                EntityType::Solid(Solid::new(
                    Vector3::new(0.0, 0.0, 0.0),
                    Vector3::new(10.0, 0.0, 0.0),
                    Vector3::new(10.0, 10.0, 0.0),
                    Vector3::new(0.0, 10.0, 0.0),
                )),
            );
        }),
        ("3DFACE", |d| {
            soma(
                d,
                EntityType::Face3D(Face3D::new(
                    Vector3::new(0.0, 0.0, 0.0),
                    Vector3::new(10.0, 0.0, 0.0),
                    Vector3::new(10.0, 10.0, 5.0),
                    Vector3::new(0.0, 10.0, 5.0),
                )),
            );
        }),
        ("TEXT", |d| {
            let mut t = Text::with_value("Prateleira 18mm", Vector3::new(10.0, 20.0, 0.0));
            t.height = 3.5;
            t.oblique_angle = quinze_graus();
            t.width_factor = 0.9;
            soma(d, EntityType::Text(t));
        }),
        ("MTEXT", |d| {
            let mut t = MText::with_value("Corte\\Pcom serra", Vector3::new(30.0, 40.0, 0.0));
            t.height = 2.5;
            soma(d, EntityType::MText(Box::new(t)));
        }),
        ("LWPOLYLINE", |d| {
            let mut p = LwPolyline::from_points(quadrado());
            p.is_closed = true;
            p.vertices[1].bulge = 0.5;
            soma(d, EntityType::LwPolyline(p));
        }),
        ("POLYLINE2D", |d| {
            soma(d, EntityType::Polyline2D(polilinha_antiga(true)))
        }),
        ("POLYLINE3D", |d| {
            soma(
                d,
                EntityType::Polyline3D(Polyline3D::from_points(vec![
                    Vector3::new(0.0, 0.0, 0.0),
                    Vector3::new(10.0, 0.0, 5.0),
                    Vector3::new(20.0, 10.0, 10.0),
                ])),
            );
        }),
        ("SPLINE", |d| {
            soma(
                d,
                EntityType::Spline(Spline::from_control_points(
                    3,
                    vec![
                        Vector3::new(0.0, 0.0, 0.0),
                        Vector3::new(5.0, 10.0, 0.0),
                        Vector3::new(10.0, 0.0, 0.0),
                        Vector3::new(15.0, 10.0, 0.0),
                    ],
                )),
            );
        }),
        ("LEADER", |d| {
            chamada_com_texto(d);
        }),
        ("DIMENSION_LINEAR", |d| {
            soma(
                d,
                EntityType::Dimension(Box::new(Dimension::Linear(DimensionLinear::new(
                    Vector3::new(0.0, 0.0, 0.0),
                    Vector3::new(100.0, 0.0, 0.0),
                )))),
            );
        }),
        ("DIMENSION_ALIGNED", |d| {
            soma(
                d,
                EntityType::Dimension(Box::new(Dimension::Aligned(DimensionAligned::new(
                    Vector3::new(0.0, 0.0, 0.0),
                    Vector3::new(60.0, 80.0, 0.0),
                )))),
            );
        }),
        ("DIMENSION_ANGULAR_2LINE", |d| {
            let mut a = DimensionAngular2Ln::new(
                Vector3::new(0.0, 0.0, 0.0),
                Vector3::new(10.0, 0.0, 0.0),
                Vector3::new(0.0, 10.0, 0.0),
            );
            a.base.definition_point = Vector3::new(5.0, 5.0, 0.0);
            soma(d, EntityType::Dimension(Box::new(Dimension::Angular2Ln(a))));
        }),
        ("DIMENSION_ANGULAR_3POINT", |d| {
            soma(
                d,
                EntityType::Dimension(Box::new(Dimension::Angular3Pt(DimensionAngular3Pt::new(
                    Vector3::new(0.0, 0.0, 0.0),
                    Vector3::new(10.0, 0.0, 0.0),
                    Vector3::new(0.0, 10.0, 0.0),
                )))),
            );
        }),
        ("DIMENSION_RADIUS", |d| {
            soma(
                d,
                EntityType::Dimension(Box::new(Dimension::Radius(DimensionRadius::new(
                    Vector3::new(0.0, 0.0, 0.0),
                    Vector3::new(25.0, 0.0, 0.0),
                )))),
            );
        }),
        ("DIMENSION_DIAMETER", |d| {
            soma(
                d,
                EntityType::Dimension(Box::new(Dimension::Diameter(DimensionDiameter::new(
                    Vector3::new(-25.0, 0.0, 0.0),
                    Vector3::new(25.0, 0.0, 0.0),
                )))),
            );
        }),
        ("DIMENSION_ORDINATE", |d| {
            soma(
                d,
                EntityType::Dimension(Box::new(Dimension::Ordinate(DimensionOrdinate::new(
                    Vector3::new(10.0, 20.0, 0.0),
                    Vector3::new(10.0, 40.0, 0.0),
                    true,
                )))),
            );
        }),
        ("TOLERANCE", |d| {
            soma(
                d,
                EntityType::Tolerance(Tolerance::with_text(
                    Vector3::new(10.0, 10.0, 0.0),
                    "{\\Fgdt;p}%%v0.5",
                )),
            );
        }),
        ("SHAPE", |d| {
            soma(
                d,
                EntityType::Shape(Shape::with_name(Vector3::new(50.0, 50.0, 0.0), "BOX", 5.0)),
            );
        }),
        ("VIEWPORT", |d| {
            soma(d, EntityType::Viewport(Box::new(Viewport::new())))
        }),
        ("INSERT", |d| {
            let dono = novo_bloco(d, "PECA", "");
            soma(
                d,
                no_bloco(
                    EntityType::Circle(Circle::from_coords(0.0, 0.0, 0.0, 10.0)),
                    dono,
                ),
            );
            soma(
                d,
                no_bloco(
                    EntityType::Line(Line::from_coords(-10.0, 0.0, 0.0, 10.0, 0.0, 0.0)),
                    dono,
                ),
            );
            let mut i = Insert::new("PECA", Vector3::new(50.0, 50.0, 0.0));
            i.set_x_scale(2.0);
            i.set_y_scale(3.0);
            i.rotation = 0.5;
            soma(d, EntityType::Insert(i));
        }),
        ("ATTDEF", |d| {
            let dono = novo_bloco(d, "ETIQUETA", "");
            soma(
                d,
                no_bloco(
                    EntityType::AttributeDefinition(definicao_invisivel_e_constante()),
                    dono,
                ),
            );
        }),
        ("ATTRIB", |d| {
            let dono = novo_bloco(d, "ETIQUETA", "");
            soma(
                d,
                no_bloco(
                    EntityType::AttributeDefinition(definicao_verificada()),
                    dono,
                ),
            );
            let mut i = Insert::new("ETIQUETA", Vector3::new(5.0, 5.0, 0.0));
            i.attributes.push(AttributeEntity::new(
                "MEDIDA".to_string(),
                "720".to_string(),
            ));
            soma(d, EntityType::Insert(i));
        }),
        ("HATCH_SOLID", |d| {
            let mut h = Hatch::solid();
            let mut laco = BoundaryPath::new();
            laco.add_edge(BoundaryEdge::Polyline(PolylineEdge::new(quadrado(), true)));
            h.add_path(laco);
            soma(d, EntityType::Hatch(Box::new(h)));
        }),
        ("HATCH_LINHAS", |d| {
            let mut h = Hatch::solid();
            let mut laco = BoundaryPath::with_flags(BoundaryPathFlags::new());
            for (a, b) in [
                ((0.0, 0.0), (50.0, 0.0)),
                ((50.0, 0.0), (50.0, 50.0)),
                ((50.0, 50.0), (0.0, 0.0)),
            ] {
                laco.add_edge(BoundaryEdge::Line(LineEdge {
                    start: Vector2::new(a.0, a.1),
                    end: Vector2::new(b.0, b.1),
                }));
            }
            h.add_path(laco);
            soma(d, EntityType::Hatch(Box::new(h)));
        }),
        ("MLINE", |d| {
            soma(
                d,
                EntityType::MLine(MLine::from_points(&[
                    Vector3::new(0.0, 0.0, 0.0),
                    Vector3::new(50.0, 0.0, 0.0),
                    Vector3::new(50.0, 50.0, 0.0),
                ])),
            );
        }),
        ("POLYFACE", |d| {
            let mut pf = PolyfaceMesh::new();
            let v1 = pf.add_vertex_xyz(0.0, 0.0, 0.0);
            let v2 = pf.add_vertex_xyz(10.0, 0.0, 0.0);
            let v3 = pf.add_vertex_xyz(5.0, 10.0, 0.0);
            let v4 = pf.add_vertex_xyz(10.0, 10.0, 5.0);
            pf.add_triangle(v1, v2, v3);
            pf.add_triangle(v2, v4, v3);
            soma(d, EntityType::PolyfaceMesh(pf));
        }),
        ("POLYGON_MESH", |d| {
            let mut m = PolygonMeshEntity::new();
            m.m_vertex_count = 3;
            m.n_vertex_count = 3;
            for i in 0..3 {
                for j in 0..3 {
                    m.vertices.push(PolygonMeshVertex::at(Vector3::new(
                        f64::from(i) * 10.0,
                        f64::from(j) * 10.0,
                        f64::from(i * j),
                    )));
                }
            }
            soma(d, EntityType::PolygonMesh(m));
        }),
        ("MULTILEADER", |d| {
            soma(
                d,
                EntityType::MultiLeader(Box::new(MultiLeader::with_text(
                    "Etiqueta",
                    Vector3::new(20.0, 20.0, 0.0),
                    vec![Vector3::new(0.0, 0.0, 0.0), Vector3::new(10.0, 10.0, 0.0)],
                ))),
            );
        }),
        ("MESH", |d| {
            soma(
                d,
                EntityType::Mesh(Mesh::from_triangles(
                    vec![
                        Vector3::new(0.0, 0.0, 0.0),
                        Vector3::new(10.0, 0.0, 0.0),
                        Vector3::new(5.0, 10.0, 5.0),
                    ],
                    &[(0, 1, 2)],
                )),
            );
        }),
        ("3DSOLID", |d| {
            soma(d, EntityType::Solid3D(Solid3D::from_sat(sat_simples())))
        }),
        ("REGION", |d| {
            soma(d, EntityType::Region(Region::from_sat(sat_simples())))
        }),
        ("BODY", |d| {
            soma(d, EntityType::Body(Body::from_sat(sat_simples())))
        }),
        ("WIPEOUT", |d| {
            soma(
                d,
                EntityType::Wipeout(Wipeout::from_corners(
                    Vector3::new(0.0, 0.0, 0.0),
                    Vector3::new(40.0, 30.0, 0.0),
                )),
            );
        }),
        ("HELIX", |d| {
            soma(d, EntityType::Helix(Box::new(Helix::new())))
        }),
    ]
}

/// Diferenças conhecidas do DWG 2018 (pela `acadrust` 0.6.9): tipo e campo (sem índices).
/// Preenchida depois da primeira rodada; ver os comentários de cada grupo.
const DIFERENCAS_CONHECIDAS_A10: &[(&str, &str)] = &[
    // ACIS (3DSOLID, REGION, BODY): o DWG 2013 ou mais novo guarda o sólido em binário (SAB). A
    // gravação converte o texto SAT em SAB, e a leitura devolve o SAB (`sab_data`, `is_binary`),
    // não o texto de origem. A geometria não é comparada aqui (a `acadrust` não a interpreta).
    ("3DSOLID", "3DSOLID: acis_data.is_binary"),
    ("3DSOLID", "3DSOLID: acis_data.sab_data (ausente na volta)"),
    ("3DSOLID", "3DSOLID: acis_data.sab_data[] (nova na volta)"),
    ("3DSOLID", "3DSOLID: acis_data.sat_data"),
    ("3DSOLID", "3DSOLID: acis_data.version"),
    ("BODY", "BODY: acis_data.is_binary"),
    ("BODY", "BODY: acis_data.sab_data (ausente na volta)"),
    ("BODY", "BODY: acis_data.sab_data[] (nova na volta)"),
    ("BODY", "BODY: acis_data.sat_data"),
    ("BODY", "BODY: acis_data.version"),
    ("REGION", "REGION: acis_data.is_binary"),
    ("REGION", "REGION: acis_data.sab_data (ausente na volta)"),
    ("REGION", "REGION: acis_data.sab_data[] (nova na volta)"),
    ("REGION", "REGION: acis_data.sat_data"),
    ("REGION", "REGION: acis_data.version"),
    // Campo derivado: o DWG grava só os campos do subtipo da cota (ponto de definição do subtipo,
    // `angle_vertex`...). `base.definition_point` não é gravado; a leitura o preenche a partir do
    // subtipo. Os campos do subtipo voltam iguais.
    (
        "DIMENSION_ANGULAR_2LINE",
        "DIMENSION_ANGULAR_2LINE: base.definition_point.x",
    ),
    (
        "DIMENSION_ANGULAR_2LINE",
        "DIMENSION_ANGULAR_2LINE: base.definition_point.y",
    ),
    (
        "DIMENSION_RADIUS",
        "DIMENSION_RADIUS: base.definition_point.x",
    ),
    // Metadado interno: a leitura de DWG marca a spline com o cenário em que foi lida
    // (`dwg_scenario`), a MTEXT com a direção X que leu (`dwg_x_direction`). Não vem do desenho.
    ("HELIX", "HELIX: spline.dwg_scenario (ausente na volta)"),
    ("HELIX", "HELIX: spline.dwg_scenario[] (nova na volta)"),
    ("SPLINE", "SPLINE: dwg_scenario (ausente na volta)"),
    ("SPLINE", "SPLINE: dwg_scenario[] (nova na volta)"),
    ("MTEXT", "MTEXT: dwg_x_direction (ausente na volta)"),
    ("MTEXT", "MTEXT: dwg_x_direction[].x (nova na volta)"),
    ("MTEXT", "MTEXT: dwg_x_direction[].y (nova na volta)"),
    ("MTEXT", "MTEXT: dwg_x_direction[].z (nova na volta)"),
    // LEADER: no DWG 2010 ou mais novo a altura e a largura da caixa de texto não são gravadas
    // (só até o 2007, ver `write_leader`); a leitura devolve 2,5 e 0.
    ("LEADER", "LEADER: text_height"),
    ("LEADER", "LEADER: text_width"),
    // SHAPE: o DWG guarda o número da forma no arquivo de formas, não o nome (o nome só existe no DXF).
    ("SHAPE", "SHAPE: shape_name"),
];

/// Tipos que a `acadrust` não consegue gravar ou reler em DWG 2018: tipo e motivo.
const NAO_GRAVAM_A10: &[(&str, &str)] = &[];

#[test]
fn a10_tipos_de_entidade_ida_e_volta_no_dwg_2018() {
    let mut obtidas: BTreeSet<(String, String)> = BTreeSet::new();
    let mut nao_gravaram: BTreeMap<String, String> = BTreeMap::new();
    let mut tipos_ok = BTreeSet::new();
    for (nome, construir) in construtores() {
        let mut origem = CadDocument::with_version(DxfVersion::AC1032);
        construir(&mut origem);
        let bytes = match gravar_dwg(&origem) {
            Ok(b) => b,
            Err(e) => {
                nao_gravaram.insert(nome.to_string(), e);
                continue;
            }
        };
        let lido = match ler_bytes(bytes, &opcoes_de_teste()) {
            Ok(l) => l.documento,
            Err(e) => {
                nao_gravaram.insert(nome.to_string(), format!("não abre de volta: {e}"));
                continue;
            }
        };
        tipos_ok.insert(nome);
        let originais: Vec<&EntityType> = origem.entities().collect();
        let lidas: Vec<&EntityType> = lido.entities().collect();
        if originais.len() != lidas.len() {
            obtidas.insert((
                nome.to_string(),
                format!(
                    "quantidade de entidades: {} x {}",
                    originais.len(),
                    lidas.len()
                ),
            ));
        }
        for original in &originais {
            let par = lidas
                .iter()
                .find(|l| l.common().handle == original.common().handle);
            match par {
                None => {
                    obtidas.insert((
                        nome.to_string(),
                        format!(
                            "{}: sem par pelo handle",
                            original.as_entity().entity_type()
                        ),
                    ));
                }
                Some(l) => {
                    for campo in diferencas_da_entidade(original, l) {
                        obtidas.insert((
                            nome.to_string(),
                            format!("{}: {campo}", original.as_entity().entity_type()),
                        ));
                    }
                }
            }
        }
    }
    println!(
        "tipos que fizeram a ida e volta: {} ({tipos_ok:?})",
        tipos_ok.len()
    );
    for (tipo, motivo) in &nao_gravaram {
        println!("não gravou/leu: {tipo}: {motivo}");
    }
    for (tipo, campo) in &obtidas {
        println!("DIFERENCA {tipo} | {campo}");
    }
    let conhecidas: BTreeSet<(String, String)> = DIFERENCAS_CONHECIDAS_A10
        .iter()
        .map(|(t, c)| ((*t).to_string(), (*c).to_string()))
        .collect();
    let nao_gravam_conhecidos: BTreeSet<String> = NAO_GRAVAM_A10
        .iter()
        .map(|(t, _)| (*t).to_string())
        .collect();
    let mut problemas = Vec::new();
    for nova in obtidas.difference(&conhecidas) {
        problemas.push(format!("diferença NOVA: {} | {}", nova.0, nova.1));
    }
    for sumida in conhecidas.difference(&obtidas) {
        problemas.push(format!(
            "diferença conhecida SUMIU (atualize a lista): {} | {}",
            sumida.0, sumida.1
        ));
    }
    let nao_gravaram_agora: BTreeSet<String> = nao_gravaram.keys().cloned().collect();
    for novo in nao_gravaram_agora.difference(&nao_gravam_conhecidos) {
        problemas.push(format!(
            "tipo NOVO que não grava: {novo}: {}",
            nao_gravaram[novo]
        ));
    }
    for voltou in nao_gravam_conhecidos.difference(&nao_gravaram_agora) {
        problemas.push(format!(
            "tipo que não gravava agora grava (atualize a lista): {voltou}"
        ));
    }
    assert!(
        tipos_ok.len() >= 35,
        "só {} tipos fizeram a ida e volta (a meta é 35 ou mais)",
        tipos_ok.len()
    );
    assert!(problemas.is_empty(), "\n{}", problemas.join("\n"));
}

// ---------------------------------------------------------------------------------------------
// A12: um registro estragado; o modo tolerante abre o resto
// ---------------------------------------------------------------------------------------------

/// Número no formato "modular" sem sinal do DWG (handles): 7 bits por byte, bit 7 = continua.
fn modular_sem_sinal(b: &[u8], p: &mut usize) -> u64 {
    let (mut valor, mut deslocamento) = (0u64, 0);
    loop {
        let x = b[*p];
        *p += 1;
        valor |= u64::from(x & 0x7F) << deslocamento;
        deslocamento += 7;
        if x & 0x80 == 0 {
            return valor;
        }
    }
}

/// Número modular com sinal: como o anterior, mas no último byte o bit 6 é o sinal.
fn modular_com_sinal(b: &[u8], p: &mut usize) -> i64 {
    let (mut valor, mut deslocamento) = (0i64, 0);
    loop {
        let x = b[*p];
        *p += 1;
        if x & 0x80 == 0 {
            let modulo = valor | (i64::from(x & 0x3F) << deslocamento);
            return if x & 0x40 != 0 { -modulo } else { modulo };
        }
        valor |= i64::from(x & 0x7F) << deslocamento;
        deslocamento += 7;
    }
}

fn u32_le(b: &[u8], desde: usize) -> usize {
    u32::from_le_bytes(b[desde..desde + 4].try_into().expect("4 bytes")) as usize
}

/// Posição (no arquivo) de cada objeto de um DWG 2000, pelo mapa de objetos: devolve
/// `handle -> deslocamento`. O DWG 2000 não é comprimido, então dá para localizar um objeto
/// sem decodificar nada; nos formatos mais novos as seções são comprimidas.
///
/// Cabeçalho: contagem de seções em 0x15; cada seção tem 9 bytes (número, posição, tamanho); a
/// seção 2 é o mapa de objetos, em blocos com tamanho de 2 bytes (big-endian), pares
/// (diferença de handle, diferença de posição) em números modulares e 2 bytes de CRC.
fn mapa_de_objetos_2000(b: &[u8]) -> BTreeMap<u64, usize> {
    assert_eq!(&b[..6], b"AC1015");
    let secoes = u32_le(b, 0x15);
    let (posicao, tamanho) = (0..secoes)
        .map(|i| 0x19 + 9 * i)
        .find(|&o| b[o] == 2)
        .map(|o| (u32_le(b, o + 1), u32_le(b, o + 5)))
        .expect("seção do mapa de objetos");
    let (mut handle, mut local) = (0u64, 0i64);
    let mut mapa = BTreeMap::new();
    let mut pos = posicao;
    while pos < posicao + tamanho {
        let bloco = usize::from(u16::from_be_bytes([b[pos], b[pos + 1]]));
        if bloco <= 2 {
            break;
        }
        let fim = pos + bloco;
        let mut p = pos + 2;
        while p < fim {
            handle += modular_sem_sinal(b, &mut p);
            local += modular_com_sinal(b, &mut p);
            mapa.insert(handle, usize::try_from(local).expect("posição positiva"));
        }
        pos = fim + 2;
    }
    mapa
}

/// Inverte todos os bytes de dados do objeto (a partir do tamanho, que fica intacto) e devolve
/// o arquivo estragado. O objeto é o do `handle`, achado pelo mapa de objetos.
fn estragar_objeto(mut bytes: Vec<u8>, handle: u64) -> Vec<u8> {
    let posicao = mapa_de_objetos_2000(&bytes)[&handle];
    // Tamanho do objeto: "modular short" (palavras de 16 bits; bit 15 = tem mais uma palavra).
    let mut p = posicao;
    let primeira = u16::from_le_bytes([bytes[p], bytes[p + 1]]);
    p += 2;
    let mut tamanho = usize::from(primeira & 0x7FFF);
    if primeira & 0x8000 != 0 {
        let segunda = u16::from_le_bytes([bytes[p], bytes[p + 1]]);
        p += 2;
        tamanho |= usize::from(segunda & 0x7FFF) << 15;
    }
    for byte in &mut bytes[p..p + tamanho] {
        *byte = !*byte;
    }
    bytes
}

fn entidades_do_tipo(doc: &CadDocument, tipo: &str) -> Vec<u64> {
    doc.entities()
        .filter(|e| e.as_entity().entity_type() == tipo)
        .map(|e| e.common().handle.value())
        .collect()
}

#[test]
fn a12_um_registro_estragado_o_modo_tolerante_abre_o_resto() {
    // DWG 2000 (sem compressão): o objeto é achado pelo mapa de objetos do próprio arquivo,
    // e a escolha do objeto (o primeiro de cada tipo) não depende de sorteio.
    let origem = documento_grande(DxfVersion::AC1015, 20);
    let bytes = gravar_dwg(&origem).expect("gravação");
    let total = origem.entities().count();

    // Controle: sem estrago, nada é pulado nem recuperado.
    let intacto = ler_bytes(bytes.clone(), &opcoes_de_teste()).expect("arquivo intacto abre");
    assert_eq!(intacto.relatorio.total_entidades(), total);
    assert_eq!(
        (
            intacto.relatorio.registros_pulados,
            intacto.relatorio.erros_recuperados
        ),
        (0, 0)
    );

    for tipo in ["LINE", "CIRCLE", "ARC", "TEXT", "LWPOLYLINE"] {
        let alvos = entidades_do_tipo(&origem, tipo);
        assert!(
            !alvos.is_empty(),
            "{tipo}: o desenho de teste não tem esse tipo"
        );
        let alvo = alvos[0];
        let estragado = estragar_objeto(bytes.clone(), alvo);
        assert_ne!(estragado, bytes);

        // Modo tolerante (o padrão): abre, com todas as outras entidades.
        let leitura = ler_bytes(estragado.clone(), &opcoes_de_teste()).unwrap_or_else(|e| {
            panic!(
                "{tipo}: o modo tolerante não abriu: {e} / {:?}",
                e.detalhe_tecnico()
            )
        });
        let r = &leitura.relatorio;
        assert!(r.dados_utilizaveis, "{tipo}");
        assert_eq!(
            r.total_entidades(),
            total - 1,
            "{tipo}: só o estragado some"
        );
        assert_eq!(r.registros_pulados, 1, "{tipo}: registros pulados");
        assert_eq!(r.erros_recuperados, 1, "{tipo}: erros recuperados");
        assert!(
            r.diagnosticos.contains_key("record-read-failed")
                || r.diagnosticos.contains_key("unknown-object-type"),
            "{tipo}: diagnósticos {:?}",
            r.diagnosticos
        );
        assert!(
            r.avisos_por_tipo()
                .get(&TipoAviso::Erro)
                .copied()
                .unwrap_or(0)
                >= 1,
            "{tipo}: o relatório deveria trazer um aviso do tipo erro recuperado"
        );
        // O resto é igual ao original: a única diferença é a falta de uma entidade do tipo.
        let c = comparar(&origem, &leitura.documento, true, 5);
        assert_eq!(c.total_diferencas, 1, "{tipo}: {c:?}");
        assert!(c.diferencas[0].contains("quantidade"), "{tipo}: {c:?}");
        assert_eq!(
            entidades_do_tipo(&leitura.documento, tipo).len(),
            alvos.len() - 1,
            "{tipo}"
        );
        assert!(
            !entidades_do_tipo(&leitura.documento, tipo).contains(&alvo),
            "{tipo}: a entidade estragada não deveria aparecer"
        );

        // Modo estrito: o mesmo arquivo não é aproveitado pela metade; devolve erro.
        let estrito = Opcoes {
            tolerante: false,
            ..opcoes_de_teste()
        };
        assert!(
            matches!(ler_bytes(estragado, &estrito), Err(Erro::Danificado { .. })),
            "{tipo}: o modo estrito deveria devolver Err(Danificado)"
        );
    }
}
