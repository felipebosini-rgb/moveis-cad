//! Parte comum dos dois codecs do cadmpeg (3DM e STEP): decodifica o arquivo para o IR e monta
//! os sólidos pela estrutura de produtos (cada ocorrência de um corpo conta, com a sua
//! transformação). A triangulação é de `triangular.rs`; a estrutura, de `estrutura.rs`.

use crate::analise::{Analise, Objeto, Opcoes};
use crate::estrutura::percorrer;
use crate::indice::Indice;
use crate::triangular::{Rota, Triangulador, transforma, verifica_pontos};
use cadmpeg_core::ReadSeek;
use cadmpeg_core::decode::DecodeDepth;
use cadmpeg_ir::CadIr;
use cadmpeg_ir::codec::{Codec, CodecBackend, DecodeOptions};

/// Marca de etapa no stderr, só quando a variável AVALIACAO_ETAPAS está definida (diagnóstico).
fn etapa(texto: &str) {
    if std::env::var_os("AVALIACAO_ETAPAS").is_some() {
        eprintln!("[etapa {:?}] {texto}", std::time::SystemTime::now());
    }
}

/// Decodifica `bytes` com um codec do cadmpeg e devolve o IR e as perdas relatadas (código e
/// mensagem, por perda).
pub fn decodificar<C>(codec: &C, bytes: &[u8]) -> Result<(CadIr, Vec<String>), String>
where
    C: CodecBackend + Codec,
{
    etapa("decodificar: início");
    let mut leitor = std::io::Cursor::new(bytes);
    let opcoes = DecodeOptions {
        depth: DecodeDepth::Geometry,
        ..DecodeOptions::default()
    };
    let resultado = codec
        .decode(&mut leitor as &mut dyn ReadSeek, &opcoes)
        .map_err(|e| format!("{e}"))?;
    let perdas: Vec<String> = resultado
        .report()
        .losses
        .iter()
        .map(|p| format!("{}: {}", p.code, p.message))
        .collect();
    let (ir, _relatorio, _fidelidade) = resultado.into_parts();
    etapa("decodificar: fim");
    Ok((ir, perdas))
}

/// O censo de registros de objeto que o codec relata: `(transferidos, total)`. O codec do 3DM
/// escreve `object.record-census: decoded X/Y Rhino object records`. Sem essa perda, `None`.
pub fn censo_do_codec(perdas: &[String]) -> Option<(usize, usize)> {
    perdas
        .iter()
        .filter(|perda| perda.contains("object.record-census"))
        .find_map(|perda| {
            let resto = perda.split("decoded ").nth(1)?;
            let (transferidos, total) = resto.split_whitespace().next()?.split_once('/')?;
            Some((transferidos.parse().ok()?, total.parse().ok()?))
        })
}

/// Analisa o IR de um codec do cadmpeg: sólidos montados, triângulos em mm e motivos.
pub fn analisar(ir: &CadIr, perdas: Vec<String>, opcoes: &Opcoes) -> Analise {
    let mut analise = Analise {
        unidade: "mm (IR do cadmpeg, normalizado em milímetros)".to_string(),
        up_axis: format!("{:?}", ir.up_axis),
        ..Analise::default()
    };
    if !perdas.is_empty() {
        // Perdas agrupadas pelo texto (sem números): cada grupo traz a contagem e um exemplo.
        let mut por_texto: std::collections::BTreeMap<String, (usize, String)> = Default::default();
        for p in &perdas {
            let chave: String = p.chars().filter(|c| !c.is_ascii_digit()).take(90).collect();
            let entrada = por_texto.entry(chave).or_insert((0, p.clone()));
            entrada.0 += 1;
        }
        for (n, exemplo) in por_texto.values().take(6) {
            analise.observacoes.push(format!(
                "perda x{n}: {}",
                exemplo.chars().take(400).collect::<String>()
            ));
        }
    }

    let indice = Indice::new(ir);
    let percurso = percorrer(ir, &indice);
    for (texto, n) in &percurso.motivos {
        *analise.motivos.entry(texto.clone()).or_insert(0) += n;
    }
    for (texto, n) in &indice.ignoradas {
        analise.observacoes.push(format!("{texto} x{n}"));
    }
    analise
        .observacoes
        .extend(percurso.observacoes.iter().cloned());

    etapa("analisar: início (triangulação dos alvos)");
    let mut triangulador = Triangulador::new(ir, &indice, opcoes.teto_vertices);
    let (mut de_render, mut brep, mut solta, mut sem_corpo) = (0usize, 0usize, 0usize, 0usize);
    for colocacao in &percurso.colocacoes {
        analise.solidos += 1;
        match triangulador.triangulos(colocacao.alvo) {
            Err(motivo) => analise.motivo(motivo.clone()),
            // R2: a checagem de faixa vem depois da transformação: a ocorrência pode levar a peça
            // para fora de ±1e7 mm mesmo com a geometria de origem certa.
            Ok((rota, base)) => match transforma(colocacao.transformacao, base)
                .and_then(|t| verifica_pontos(t.iter().flatten().copied()).map(|()| t))
            {
                Ok(triangulos) => {
                    analise.convertidos += 1;
                    match rota {
                        Rota::MalhaDeRender => de_render += 1,
                        Rota::Brep => brep += 1,
                        Rota::MalhaSolta => solta += 1,
                        Rota::RenderSemCorpo => sem_corpo += 1,
                    }
                    analise.objetos.push(Objeto { triangulos });
                }
                Err(motivo) => analise.motivo(motivo),
            },
        }
    }
    etapa("analisar: fim");

    // Registros que o codec não transferiu entram no denominador: a % de geometria é sobre tudo
    // o que o arquivo tem, e não só sobre o que o codec entregou.
    if let Some((transferidos, total)) = censo_do_codec(&perdas) {
        let nao_transferidos = total.saturating_sub(transferidos);
        if nao_transferidos > 0 {
            analise.solidos += nao_transferidos;
            *analise
                .motivos
                .entry("registro de objeto não transferido pelo codec (censo)".to_string())
                .or_insert(0) += nao_transferidos;
        }
    }
    analise.observacoes.push(format!(
        "origem dos sólidos montados (por ocorrência): malha de render guardada x{de_render}, triangulado pelo cadmpeg-tessellate x{brep}, malha solta x{solta}, malha de render sem corpo x{sem_corpo}"
    ));
    analise
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::medida::medir;
    use cadmpeg_codec_rhino::RhinoCodec;
    use cadmpeg_core::text::{CodecId, NonBlankString};
    use cadmpeg_ir::SourceObjectAssociation;
    use cadmpeg_ir::codec::write::{EncodeInput, Encoder};
    use cadmpeg_ir::ids::{BodyId, OccurrenceId, ProductDefinitionId};
    use cadmpeg_ir::math::Point3;
    use cadmpeg_ir::products::{Occurrence, ProductDefinition, Storage};
    use cadmpeg_ir::tessellation::{Meshed, Tessellation, TessellationId, TessellationMesh};
    use cadmpeg_ir::topology::EdgeCarrier;
    use cadmpeg_ir::transform::Transform;

    /// O bloco de 600 x 400 x 18 mm escrito à mão (AP214), corrigido: a face de baixo tem o laço
    /// no sentido de -Z. Cópia dos sintéticos de bloco à mão da pasta de arquivos do projeto
    /// (fora do GitHub).
    const BLOCO_MM: &str = include_str!("../tests/fixtures/bloco-600x400x18-mm-ap214.step");

    fn translacao(x: f64, y: f64, z: f64) -> Transform {
        Transform::affine([[1.0, 0.0, 0.0, x], [0.0, 1.0, 0.0, y], [0.0, 0.0, 1.0, z]])
            .expect("translação afim")
    }

    /// Gira 90° em torno de Z e põe a origem em (0, ty, 0): x' = -y, y' = x + ty.
    fn giro_z_90(ty: f64) -> Transform {
        Transform::affine([
            [0.0, -1.0, 0.0, 0.0],
            [1.0, 0.0, 0.0, ty],
            [0.0, 0.0, 1.0, 0.0],
        ])
        .expect("giro afim")
    }

    /// O cubo de 10 mm como um corpo de definição `teste:bloco`, montado uma vez por transformação
    /// numa definição raiz. É a estrutura que o codec entrega para um 3DM com blocos.
    fn cubo_em_montagem(transformacoes: &[Transform]) -> CadIr {
        let mut ir = cadmpeg_ir::examples::unit_cube().expect("cubo");
        let corpo = ir.geometry.bodies[0].id.clone();
        let bloco_id = ProductDefinitionId::mint("teste:montagem:definicao#bloco").expect("id");
        let mut bloco = ProductDefinition::new(bloco_id.clone(), Storage::Embedded);
        bloco.bodies = vec![corpo];
        let mut raiz = ProductDefinition::new(
            ProductDefinitionId::mint("teste:montagem:definicao#raiz").expect("id"),
            Storage::Embedded,
        );
        for (i, transformacao) in transformacoes.iter().enumerate() {
            let id = OccurrenceId::mint(format!("teste:montagem:ocorrencia#{i}")).expect("id");
            raiz.occurrences.push(id.clone());
            ir.model
                .occurrences
                .push(Occurrence::new(id, bloco_id.clone(), Some(*transformacao)));
        }
        ir.model.product_definitions = vec![raiz, bloco];
        ir
    }

    fn origem(id: &str, caminho: Vec<String>) -> SourceObjectAssociation {
        SourceObjectAssociation {
            format: CodecId::new("rhino").expect("codec"),
            geometry_role: None,
            object_id: NonBlankString::new(id).expect("id de objeto"),
            instance_path: caminho,
        }
    }

    fn ligar_superficies(ir: &mut CadIr, id: &str) {
        for superficie in &mut ir.geometry.surfaces {
            superficie.source_object = Some(origem(id, Vec::new()));
        }
    }

    fn malha(
        id: &str,
        de: Meshed,
        origem: Option<SourceObjectAssociation>,
        vertices: Vec<Point3>,
        triangulos: Vec<[u32; 3]>,
    ) -> Tessellation {
        Tessellation::new(
            TessellationId::mint(id).expect("id de malha"),
            TessellationMesh::List {
                vertices,
                triangles: triangulos,
            },
            Vec::new(),
        )
        .expect("malha admitida")
        .with_of(de)
        .with_source_object(origem)
    }

    fn tetraedro() -> (Vec<Point3>, Vec<[u32; 3]>) {
        (
            vec![
                Point3::new(0.0, 0.0, 0.0),
                Point3::new(5.0, 0.0, 0.0),
                Point3::new(0.0, 5.0, 0.0),
                Point3::new(0.0, 0.0, 5.0),
            ],
            vec![[0, 1, 2], [0, 1, 3], [0, 2, 3], [1, 2, 3]],
        )
    }

    fn real(valor: f64) -> String {
        format!("{valor:.1}")
    }

    /// Os mesmos blocos de `BLOCO_MM` com z deslocado por `dz`: cada CARTESIAN_POINT ganha `dz`.
    fn desloca_z(texto: &str, dz: f64) -> String {
        let mut saida = String::new();
        for linha in texto.lines() {
            match linha.find("CARTESIAN_POINT('',(") {
                Some(inicio) => {
                    let resto = &linha[inicio + "CARTESIAN_POINT('',(".len()..];
                    let (coords, _) = resto.split_once("))").expect("ponto STEP");
                    let v: Vec<f64> = coords
                        .split(',')
                        .map(|c| c.trim().parse().expect("real STEP"))
                        .collect();
                    saida.push_str(&format!(
                        "{}CARTESIAN_POINT('',({},{},{}));\n",
                        &linha[..inicio],
                        real(v[0]),
                        real(v[1]),
                        real(v[2] + dz)
                    ));
                }
                None => {
                    saida.push_str(linha);
                    saida.push('\n');
                }
            }
        }
        saida
    }

    /// Monta uma montagem AP214 sobre o bloco: a raiz `montagem` tem uma ocorrência por entrada de
    /// `colocacoes` (x, y, z da origem e a direção de referência do eixo X no sistema da peça).
    fn montagem_step(colocacoes: &[(f64, f64, f64, [f64; 2])]) -> String {
        let mut e = String::new();
        e += "#1001=PRODUCT('montagem','montagem','',(#2));\n";
        e += "#1002=PRODUCT_DEFINITION_FORMATION('','',#1001);\n";
        e += "#1003=PRODUCT_DEFINITION('montagem','',#1002,#6);\n";
        e += "#1004=PRODUCT_DEFINITION_SHAPE('','',#1003);\n";
        e += "#1005=SHAPE_REPRESENTATION('montagem',(),#144);\n";
        e += "#1006=SHAPE_DEFINITION_REPRESENTATION(#1004,#1005);\n";
        for (k, (x, y, z, referencia)) in colocacoes.iter().enumerate() {
            let b = 3000 + 100 * k as u32;
            e += &format!(
                "#{}=NEXT_ASSEMBLY_USAGE_OCCURRENCE('occ{k}','ocorrencia {k}','',#1003,#7,$);\n",
                b + 1
            );
            e += &format!("#{}=PRODUCT_DEFINITION_SHAPE('','',#{});\n", b + 2, b + 1);
            e += &format!("#{}=CARTESIAN_POINT('',(0.0,0.0,0.0));\n", b + 3);
            e += &format!("#{}=DIRECTION('',(0.0,0.0,1.0));\n", b + 4);
            e += &format!("#{}=DIRECTION('',(1.0,0.0,0.0));\n", b + 5);
            e += &format!(
                "#{}=AXIS2_PLACEMENT_3D('',#{},#{},#{});\n",
                b + 6,
                b + 3,
                b + 4,
                b + 5
            );
            e += &format!(
                "#{}=CARTESIAN_POINT('',({},{},{}));\n",
                b + 7,
                real(*x),
                real(*y),
                real(*z)
            );
            e += &format!("#{}=DIRECTION('',(0.0,0.0,1.0));\n", b + 8);
            e += &format!(
                "#{}=DIRECTION('',({},{},0.0));\n",
                b + 9,
                real(referencia[0]),
                real(referencia[1])
            );
            e += &format!(
                "#{}=AXIS2_PLACEMENT_3D('',#{},#{},#{});\n",
                b + 10,
                b + 7,
                b + 8,
                b + 9
            );
            e += &format!(
                "#{}=ITEM_DEFINED_TRANSFORMATION('','',#{},#{});\n",
                b + 11,
                b + 6,
                b + 10
            );
            e += &format!(
                "#{}=(REPRESENTATION_RELATIONSHIP('','',#10,#1005) REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION(#{}) SHAPE_REPRESENTATION_RELATIONSHIP());\n",
                b + 12,
                b + 11
            );
            e += &format!(
                "#{}=CONTEXT_DEPENDENT_SHAPE_REPRESENTATION(#{},#{});\n",
                b + 13,
                b + 12,
                b + 2
            );
        }
        BLOCO_MM.replace(
            "ENDSEC;\nEND-ISO-10303-21;",
            &format!("{e}ENDSEC;\nEND-ISO-10303-21;"),
        )
    }

    fn caixa_de(analise: &Analise) -> [f64; 6] {
        medir(&analise.objetos).caixa.expect("caixa")
    }

    fn perto(a: f64, b: f64, tolerancia: f64) -> bool {
        (a - b).abs() <= tolerancia
    }

    #[test]
    fn censo_le_o_par_transferidos_total_do_codec() {
        let perdas = vec![
            "rhino/object.record-census: decoded 3/5 Rhino object records".to_string(),
            "outra perda".to_string(),
        ];
        assert_eq!(censo_do_codec(&perdas), Some((3, 5)));
        assert_eq!(censo_do_codec(&["outra perda".to_string()]), None);
    }

    #[test]
    fn registro_nao_transferido_entra_no_denominador() {
        let ir = cadmpeg_ir::examples::unit_cube().expect("cubo");
        let perdas =
            vec!["rhino/object.record-census: decoded 1/4 Rhino object records".to_string()];
        let analise = analisar(&ir, perdas, &Opcoes::default());
        assert_eq!(analise.convertidos, 1);
        assert_eq!(
            analise.solidos, 4,
            "1 montado + 3 registros que o codec não transferiu"
        );
        assert_eq!(
            analise
                .motivos
                .get("registro de objeto não transferido pelo codec (censo)"),
            Some(&3)
        );
    }

    /// DEFEITO-1: uma montagem com três ocorrências do mesmo corpo vira três sólidos, cada um com
    /// a sua transformação (a terceira girada 90°).
    #[test]
    fn montagem_com_tres_ocorrencias_vira_tres_solidos() {
        let ir = cubo_em_montagem(&[
            translacao(0.0, 0.0, 0.0),
            translacao(1000.0, 0.0, 0.0),
            giro_z_90(1000.0),
        ]);
        let analise = analisar(&ir, Vec::new(), &Opcoes::default());
        assert_eq!(analise.solidos, 3);
        assert_eq!(analise.convertidos, 3, "motivos: {:?}", analise.motivos);
        let medida = medir(&analise.objetos);
        assert_eq!(medida.triangulos, 36, "3 x 12 triângulos do cubo");
        let caixa = caixa_de(&analise);
        // Origem: x 0..10; (1000,0,0): x 1000..1010; giro em (0,1000): x -10..0 e y 1000..1010.
        assert!(perto(caixa[0], -10.0, 1e-6), "x mín {}", caixa[0]);
        assert!(perto(caixa[3], 1010.0, 1e-6), "x máx {}", caixa[3]);
        assert!(perto(caixa[1], 0.0, 1e-6), "y mín {}", caixa[1]);
        assert!(perto(caixa[4], 1010.0, 1e-6), "y máx {}", caixa[4]);
        assert!(
            perto(medida.volume_mm3, 3.0 * 1000.0, 1e-6),
            "volume {}",
            medida.volume_mm3
        );
    }

    /// DEFEITO-1 com a estrutura que o codec STEP entrega, lida de um arquivo AP214 de montagem.
    #[test]
    fn montagem_step_com_tres_ocorrencias_vira_tres_solidos() {
        let texto = montagem_step(&[
            (0.0, 0.0, 0.0, [1.0, 0.0]),
            (1000.0, 0.0, 0.0, [1.0, 0.0]),
            (0.0, 1000.0, 0.0, [0.0, 1.0]),
        ]);
        let analise = crate::step::processar(texto.as_bytes(), &Opcoes::default())
            .expect("montagem STEP abre");
        assert_eq!(analise.solidos, 3, "observações: {:?}", analise.observacoes);
        assert_eq!(analise.convertidos, 3, "motivos: {:?}", analise.motivos);
        let caixa = caixa_de(&analise);
        assert!(perto(caixa[0], -400.0, 1e-3), "x mín {}", caixa[0]);
        assert!(perto(caixa[3], 1600.0, 1e-3), "x máx {}", caixa[3]);
        assert!(perto(caixa[1], 0.0, 1e-3), "y mín {}", caixa[1]);
        assert!(perto(caixa[4], 1600.0, 1e-3), "y máx {}", caixa[4]);
        assert!(perto(caixa[5], 18.0, 1e-3), "z máx {}", caixa[5]);
        let medida = medir(&analise.objetos);
        assert!(
            perto(medida.volume_mm3, 3.0 * 4_320_000.0, 3.0 * 432.0),
            "volume {}",
            medida.volume_mm3
        );
    }

    /// DEFEITO-2: a malha de render do Brep substitui a triangulação e não vira objeto solto;
    /// a malha de análise não conta; a malha de render sem corpo fica de fora com motivo.
    #[test]
    fn render_do_brep_substitui_triangulacao_sem_objeto_solto() {
        let mut ir = cadmpeg_ir::examples::unit_cube().expect("cubo");
        ligar_superficies(&mut ir, "cubo#1");
        let raiz = ProductDefinitionId::mint("teste:montagem:definicao#raiz").expect("id");
        let (vertices, triangulos) = tetraedro();
        ir.model.tessellations = vec![
            malha(
                "rhino:object:tessellation#cubo.render-0",
                Meshed::Display {
                    definition: raiz.clone(),
                },
                Some(origem("cubo#1", Vec::new())),
                vertices.clone(),
                triangulos.clone(),
            ),
            malha(
                "rhino:object:tessellation#cubo.analysis-0",
                Meshed::Display {
                    definition: raiz.clone(),
                },
                Some(origem("cubo#1", Vec::new())),
                vertices.clone(),
                triangulos.clone(),
            ),
            malha(
                "rhino:object:tessellation#outro.render-0",
                Meshed::Display {
                    definition: raiz.clone(),
                },
                Some(origem("outro#9", Vec::new())),
                vertices.clone(),
                triangulos.clone(),
            ),
            malha(
                "rhino:object:tessellation#solta",
                Meshed::Display {
                    definition: raiz.clone(),
                },
                None,
                vec![
                    Point3::new(0.0, 0.0, 0.0),
                    Point3::new(1.0, 0.0, 0.0),
                    Point3::new(0.0, 1.0, 0.0),
                ],
                vec![[0, 1, 2]],
            ),
        ];
        let analise = analisar(&ir, Vec::new(), &Opcoes::default());
        // Corpo (com a malha de render do cubo) + malha solta + malha de render órfã (R1).
        // A malha de render do cubo e a de análise não contam como objeto a mais.
        assert_eq!(
            analise.solidos, 3,
            "corpo + malha solta + render órfã; render do cubo e análise não contam"
        );
        assert_eq!(analise.convertidos, 3, "motivos: {:?}", analise.motivos);
        assert_eq!(
            analise.objetos[0].triangulos.len(),
            4,
            "o corpo usa a malha de render"
        );
        assert_eq!(analise.objetos[1].triangulos.len(), 1, "a malha solta");
        assert_eq!(analise.objetos[2].triangulos.len(), 4, "a render órfã");
        assert!(analise.motivos.is_empty(), "motivos: {:?}", analise.motivos);
        let obs = analise.observacoes.join(" | ");
        assert!(
            obs.contains("malha de análise do Brep (ignorada, não é exibição) x1"),
            "{obs}"
        );
        assert!(obs.contains("malha de render sem corpo"), "{obs}");
        assert!(obs.contains("malha de render guardada x1"), "{obs}");
    }

    /// D1: malha STEP sem dono (papel não estabelecido, `Meshed::Unresolved`) conta como malha
    /// solta na raiz. Antes era descartada em silêncio (200 mm² viravam 50 mm² e "100%").
    #[test]
    fn malha_de_papel_nao_estabelecido_entra_na_raiz() {
        let mut ir = cadmpeg_ir::examples::unit_cube().expect("cubo");
        let (vertices, triangulos) = tetraedro();
        ir.model.tessellations = vec![malha(
            "teste:malha:sem-dono#ap242",
            Meshed::Unresolved,
            None,
            vertices,
            triangulos,
        )];
        let analise = analisar(&ir, Vec::new(), &Opcoes::default());
        assert_eq!(analise.solidos, 2, "cubo + malha sem dono");
        assert_eq!(analise.convertidos, 2, "motivos: {:?}", analise.motivos);
        assert!(analise.motivos.is_empty(), "motivos: {:?}", analise.motivos);
        assert_eq!(analise.objetos[1].triangulos.len(), 4, "a malha inteira");
        let obs = analise.observacoes.join(" | ");
        assert!(!obs.contains("ignorada"), "{obs}");
    }

    /// Extrusão do Rhino montada à mão: o cubo de 10 mm com o id de corpo `….caps` que o codec
    /// grava para as tampas (`stage_extrusion_caps`), superfícies ligadas ao objeto `extr#1` e,
    /// se `com_cache`, a malha `….cache-0` que o codec grava com a mesma origem.
    fn extrusao_sintetica(com_cache: bool) -> CadIr {
        let mut ir = cadmpeg_ir::examples::unit_cube().expect("cubo");
        let antigo = ir.geometry.bodies[0].id.clone();
        let novo = BodyId::mint("rhino:object:body#extr.caps").expect("id de corpo");
        ir.geometry.bodies[0].id = novo.clone();
        for regiao in &mut ir.geometry.regions {
            if regiao.body == antigo {
                regiao.body = novo.clone();
            }
        }
        for definicao in &mut ir.model.product_definitions {
            for corpo in &mut definicao.bodies {
                if *corpo == antigo {
                    *corpo = novo.clone();
                }
            }
        }
        ligar_superficies(&mut ir, "extr#1");
        if com_cache {
            let (vertices, triangulos) = tetraedro();
            ir.model.tessellations = vec![malha(
                "rhino:object:tessellation#extr.cache-0",
                Meshed::Display {
                    definition: ProductDefinitionId::mint("teste:montagem:definicao#raiz")
                        .expect("id"),
                },
                Some(origem("extr#1", Vec::new())),
                vertices,
                triangulos,
            )];
        }
        ir
    }

    /// D2: a malha de cache de uma extrusão é a malha guardada do corpo (preferida), sem contar
    /// a malha como objeto solto a mais (antes eram 2 sólidos para 1 extrusão).
    #[test]
    fn extrusao_com_cache_usa_a_malha_guardada_sem_contar_dois_solidos() {
        let analise = analisar(&extrusao_sintetica(true), Vec::new(), &Opcoes::default());
        assert_eq!(analise.solidos, 1, "motivos: {:?}", analise.motivos);
        assert_eq!(analise.convertidos, 1, "motivos: {:?}", analise.motivos);
        assert!(analise.motivos.is_empty(), "motivos: {:?}", analise.motivos);
        assert_eq!(analise.objetos[0].triangulos.len(), 4, "a malha de cache");
        assert!(
            analise
                .observacoes
                .join(" | ")
                .contains("malha de render guardada x1"),
            "{:?}",
            analise.observacoes
        );
    }

    /// D2: extrusão sem malha guardada ("Salvar pequeno") tem só as tampas no IR. Recusa com o
    /// motivo, em vez de contar um volume sem a lateral.
    #[test]
    fn extrusao_sem_cache_e_so_tampas_e_recusada_com_motivo() {
        let analise = analisar(&extrusao_sintetica(false), Vec::new(), &Opcoes::default());
        assert_eq!(analise.solidos, 1);
        assert_eq!(analise.convertidos, 0, "motivos: {:?}", analise.motivos);
        assert_eq!(
            analise
                .motivos
                .get("extrusão sem malha guardada: só tampas"),
            Some(&1),
            "motivos: {:?}",
            analise.motivos
        );
    }

    /// R1: Brep cuja topologia não monta (`free_carrier_fallback` do codec) perde corpo, região,
    /// casca e face, mas mantém superfície e malha de render. A malha de render entra como objeto,
    /// com o motivo no texto, em vez de sumir da conta.
    #[test]
    fn brep_em_fallback_com_malha_de_render_entra_com_motivo() {
        let mut ir = cadmpeg_ir::examples::unit_cube().expect("cubo");
        ligar_superficies(&mut ir, "cubo#1");
        ir.geometry.bodies.clear();
        ir.geometry.regions.clear();
        ir.geometry.shells.clear();
        ir.geometry.faces.clear();
        for definicao in &mut ir.model.product_definitions {
            definicao.bodies.clear();
        }
        let raiz = ProductDefinitionId::mint("teste:montagem:definicao#raiz").expect("id");
        let (vertices, triangulos) = tetraedro();
        ir.model.tessellations = vec![malha(
            "rhino:object:tessellation#cubo.render-0",
            Meshed::Display { definition: raiz },
            Some(origem("cubo#1", Vec::new())),
            vertices,
            triangulos,
        )];
        let analise = analisar(&ir, Vec::new(), &Opcoes::default());
        assert_eq!(analise.solidos, 1, "motivos: {:?}", analise.motivos);
        assert_eq!(analise.convertidos, 1, "motivos: {:?}", analise.motivos);
        assert!(analise.motivos.is_empty(), "motivos: {:?}", analise.motivos);
        assert_eq!(analise.objetos[0].triangulos.len(), 4, "a malha de render");
        let obs = analise.observacoes.join(" | ");
        assert!(obs.contains("malha de render sem corpo"), "{obs}");
    }

    /// DEFEITO-2: sem malha de render, o Brep é triangulado pelo tessellate (a rota do cubo).
    #[test]
    fn sem_malha_de_render_o_brep_e_triangulado() {
        let ir = cadmpeg_ir::examples::unit_cube().expect("cubo");
        let analise = analisar(&ir, Vec::new(), &Opcoes::default());
        assert_eq!(analise.convertidos, 1);
        assert!(
            analise
                .observacoes
                .join(" | ")
                .contains("triangulado pelo cadmpeg-tessellate x1")
        );
    }

    /// Item 4: coordenada absurda recusa o corpo antes de triangular, com motivo.
    #[test]
    fn coordenada_absurda_recusa_o_corpo_antes_de_triangular() {
        let mut ir = cadmpeg_ir::examples::unit_cube().expect("cubo");
        let ponto = ir.geometry.points.first_mut().expect("ponto");
        ponto.set_position(
            cadmpeg_ir::units::FinitePoint3::new(Point3::new(1.0e20, 0.0, 0.0)).expect("finito"),
        );
        let analise = analisar(&ir, Vec::new(), &Opcoes::default());
        assert_eq!(analise.convertidos, 0);
        assert_eq!(analise.solidos, 1);
        assert!(
            analise
                .motivos
                .keys()
                .any(|m| m.contains("fora da faixa de ±1e7 mm")),
            "motivos: {:?}",
            analise.motivos
        );
    }

    /// Troca o `x` da origem (`"origin"`) de uma superfície do JSON por `novo`. Devolve se achou.
    fn troca_origem_x(valor: &mut serde_json::Value, novo: f64) -> bool {
        match valor {
            serde_json::Value::Object(mapa) => {
                if let Some(origem) = mapa.get_mut("origin").and_then(|o| o.as_object_mut()) {
                    origem.insert("x".to_string(), serde_json::json!(novo));
                    return true;
                }
                mapa.values_mut().any(|f| troca_origem_x(f, novo))
            }
            serde_json::Value::Array(itens) => itens.iter_mut().any(|f| troca_origem_x(f, novo)),
            _ => false,
        }
    }

    /// R2: uma ocorrência com transformação que leva a peça para x = 1e20 é recusada depois de
    /// transformar, com o motivo da faixa. Antes saía como sólido convertido, com caixa em 1e20.
    #[test]
    fn ocorrencia_com_transformacao_fora_da_faixa_e_recusada() {
        let ir = cubo_em_montagem(&[translacao(1.0e20, 0.0, 0.0)]);
        let analise = analisar(&ir, Vec::new(), &Opcoes::default());
        assert_eq!(analise.solidos, 1);
        assert_eq!(analise.convertidos, 0, "motivos: {:?}", analise.motivos);
        assert!(
            analise
                .motivos
                .keys()
                .any(|m| m.contains("fora da faixa de ±1e7 mm")),
            "motivos: {:?}",
            analise.motivos
        );
    }

    /// R2 no caminho STEP: a mesma ocorrência em x = 1e20, lida de uma montagem AP214.
    #[test]
    fn montagem_step_com_ocorrencia_em_1e20_e_recusada() {
        let texto = montagem_step(&[(1.0e20, 0.0, 0.0, [1.0, 0.0])]);
        let analise = crate::step::processar(texto.as_bytes(), &Opcoes::default())
            .expect("montagem STEP abre");
        assert_eq!(analise.convertidos, 0, "motivos: {:?}", analise.motivos);
        assert!(
            analise
                .motivos
                .keys()
                .any(|m| m.contains("fora da faixa de ±1e7 mm")),
            "motivos: {:?}",
            analise.motivos
        );
    }

    /// Item 4, caso real: uma origem de superfície absurda (a corrupção não aparece nos vértices)
    /// recusa o corpo antes do tessellate, com o motivo do Brep.
    #[test]
    fn origem_absurda_na_superficie_recusa_o_corpo_antes_de_triangular() {
        let mut ir = cadmpeg_ir::examples::unit_cube().expect("cubo");
        let mut json = serde_json::to_value(&ir.geometry.surfaces[0]).expect("json da superfície");
        assert!(
            troca_origem_x(&mut json, 1.0e20),
            "a superfície tem uma coordenada"
        );
        ir.geometry.surfaces[0] = serde_json::from_value(json).expect("superfície admitida");
        let analise = analisar(&ir, Vec::new(), &Opcoes::default());
        assert_eq!(analise.convertidos, 0);
        assert!(
            analise
                .motivos
                .keys()
                .any(|m| m.starts_with("corpo recusado antes de triangular: geometria do Brep")),
            "motivos: {:?}",
            analise.motivos
        );
    }

    /// Raiz → sub (com a transformação `sub`) → bloco (com a transformação `bloco`), em dois níveis.
    fn cubo_em_dois_niveis(sub: Transform, bloco: Transform) -> CadIr {
        let mut ir = cadmpeg_ir::examples::unit_cube().expect("cubo");
        let corpo = ir.geometry.bodies[0].id.clone();
        let id_bloco = ProductDefinitionId::mint("teste:montagem:definicao#bloco").expect("id");
        let id_sub = ProductDefinitionId::mint("teste:montagem:definicao#sub").expect("id");
        let id_raiz = ProductDefinitionId::mint("teste:montagem:definicao#raiz").expect("id");
        let mut def_bloco = ProductDefinition::new(id_bloco.clone(), Storage::Embedded);
        def_bloco.bodies = vec![corpo];
        let mut def_sub = ProductDefinition::new(id_sub.clone(), Storage::Embedded);
        let occ_bloco = OccurrenceId::mint("teste:montagem:ocorrencia#bloco").expect("id");
        def_sub.occurrences.push(occ_bloco.clone());
        ir.model
            .occurrences
            .push(Occurrence::new(occ_bloco, id_bloco, Some(bloco)));
        let mut def_raiz = ProductDefinition::new(id_raiz, Storage::Embedded);
        let occ_sub = OccurrenceId::mint("teste:montagem:ocorrencia#sub").expect("id");
        def_raiz.occurrences.push(occ_sub.clone());
        ir.model
            .occurrences
            .push(Occurrence::new(occ_sub, id_sub, Some(sub)));
        ir.model.product_definitions = vec![def_raiz, def_sub, def_bloco];
        ir
    }

    /// M3: a composição de dois níveis é pai * filho (o bloco primeiro, na frame da sub; depois a
    /// sub). A sub gira 90° e está em (1000, 0, 0); o bloco está em (100, 0, 0) dentro dela. Com
    /// a ordem invertida a caixa sai em x 1090..1100, e o certo é x 990..1000 e y 100..110.
    #[test]
    fn montagem_em_dois_niveis_compoe_na_ordem_certa() {
        let sub = Transform::affine([
            [0.0, -1.0, 0.0, 1000.0],
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
        ])
        .expect("sub afim");
        let ir = cubo_em_dois_niveis(sub, translacao(100.0, 0.0, 0.0));
        let analise = analisar(&ir, Vec::new(), &Opcoes::default());
        assert_eq!(analise.convertidos, 1, "motivos: {:?}", analise.motivos);
        let caixa = caixa_de(&analise);
        assert!(perto(caixa[0], 990.0, 1e-6), "x mín {}", caixa[0]);
        assert!(perto(caixa[3], 1000.0, 1e-6), "x máx {}", caixa[3]);
        assert!(perto(caixa[1], 100.0, 1e-6), "y mín {}", caixa[1]);
        assert!(perto(caixa[4], 110.0, 1e-6), "y máx {}", caixa[4]);
    }

    /// Troca o `x` de todo ponto `{x, y, …}` do JSON por `novo`, menos os vetores `direction`
    /// (têm comprimento unitário, e o admissor da curva recusa um vetor fora disso). Devolve se
    /// achou algum ponto.
    fn troca_todos_x(valor: &mut serde_json::Value, novo: f64) -> bool {
        match valor {
            serde_json::Value::Object(mapa) => {
                let mut achou = false;
                if mapa.contains_key("x") && mapa.contains_key("y") {
                    mapa.insert("x".to_string(), serde_json::json!(novo));
                    achou = true;
                }
                for (chave, filho) in mapa.iter_mut() {
                    if chave != "direction" {
                        achou |= troca_todos_x(filho, novo);
                    }
                }
                achou
            }
            serde_json::Value::Array(itens) => {
                let mut achou = false;
                for item in itens {
                    achou |= troca_todos_x(item, novo);
                }
                achou
            }
            _ => false,
        }
    }

    /// M8: um polo absurdo numa curva de aresta (o caso real dos 4 arquivos 3DM, num polo NURBS
    /// e não num vértice) recusa o corpo antes do tessellate, com o motivo do Brep.
    #[test]
    fn polo_absurdo_em_curva_de_aresta_recusa_o_corpo_antes_de_triangular() {
        let mut ir = cadmpeg_ir::examples::unit_cube().expect("cubo");
        let curva_id = ir
            .geometry
            .edges
            .iter()
            .find_map(|aresta| match &aresta.carrier {
                EdgeCarrier::Curve(id) | EdgeCarrier::Bounded(id, _) => Some(id.clone()),
                _ => None,
            })
            .expect("uma aresta com curva");
        let curva = ir
            .geometry
            .curves
            .iter_mut()
            .find(|curva| curva.id == curva_id)
            .expect("a curva da aresta");
        let mut json = serde_json::to_value(&*curva).expect("json da curva");
        assert!(troca_todos_x(&mut json, 1.0e20), "a curva tem pontos");
        *curva = serde_json::from_value(json).expect("curva admitida");
        let analise = analisar(&ir, Vec::new(), &Opcoes::default());
        assert_eq!(analise.convertidos, 0, "motivos: {:?}", analise.motivos);
        assert!(
            analise
                .motivos
                .keys()
                .any(|m| m.starts_with("corpo recusado antes de triangular: geometria do Brep")),
            "motivos: {:?}",
            analise.motivos
        );
    }

    /// Item 4: um 3DM escrito pelo próprio cadmpeg (sem malha de render) abre e triangula pelo Brep.
    #[test]
    fn cubo_3dm_sem_malha_triangula_pelo_brep() {
        let ir = cadmpeg_ir::examples::unit_cube().expect("cubo");
        let plano = RhinoCodec
            .plan(EncodeInput::new(&ir, None))
            .expect("plano de escrita");
        let mut bytes: Vec<u8> = Vec::new();
        plano.write_to(&mut bytes).expect("escrita do 3DM");
        let analise = crate::rhino::processar(&bytes, &Opcoes::default()).expect("3DM abre");
        assert_eq!(analise.convertidos, 1, "motivos: {:?}", analise.motivos);
        let medida = medir(&analise.objetos);
        assert!(
            perto(medida.volume_mm3, 1000.0, 1e-3),
            "volume {}",
            medida.volume_mm3
        );
        assert!(
            perto(medida.area_mm2, 600.0, 1e-3),
            "área {}",
            medida.area_mm2
        );
        assert!(
            analise
                .observacoes
                .join(" | ")
                .contains("triangulado pelo cadmpeg-tessellate x1")
        );
    }

    /// DEFEITO-3: o bloco à mão, deslocado para z = 100, tem o volume de 4,32 milhões de mm³
    /// (com a face de baixo invertida o volume saía 20,32 milhões).
    #[test]
    fn bloco_step_deslocado_para_z_100_tem_volume_4_32_milhoes() {
        let texto = desloca_z(BLOCO_MM, 100.0);
        let analise = crate::step::processar(texto.as_bytes(), &Opcoes::default()).expect("abre");
        assert_eq!(analise.convertidos, 1, "motivos: {:?}", analise.motivos);
        let medida = medir(&analise.objetos);
        assert!(
            perto(medida.volume_mm3, 4_320_000.0, 4_320_000.0 * 1e-4),
            "volume {} (esperado 4 320 000 mm³, tolerância 0,01%)",
            medida.volume_mm3
        );
        let caixa = caixa_de(&analise);
        assert!(perto(caixa[2], 100.0, 0.1), "z mín {}", caixa[2]);
        assert!(perto(caixa[5], 118.0, 0.1), "z máx {}", caixa[5]);
        assert!(
            perto(medida.area_mm2, 516_000.0, 516.0),
            "área {}",
            medida.area_mm2
        );
    }

    #[test]
    fn bloco_step_na_origem_tem_o_mesmo_volume() {
        let analise =
            crate::step::processar(BLOCO_MM.as_bytes(), &Opcoes::default()).expect("abre");
        let medida = medir(&analise.objetos);
        assert!(
            perto(medida.volume_mm3, 4_320_000.0, 432.0),
            "volume {}",
            medida.volume_mm3
        );
    }
}
