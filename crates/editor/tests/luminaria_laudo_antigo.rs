//! Luminária ("Pôr luminária aqui") de bloco com B14: a fonte da posição e da potência.
//!
//! Laudo gravado ANTES do PR 136 (posição nos eixos do glTF, Y para cima, e `intensidade: 1.0` que o
//! importador antigo inventava): sem a cena importada carregada, a posição é convertida para Z para
//! cima e o `1.0` é tratado como ausente (800 lm). Com a cena carregada, vale o B14 da cena (importador
//! novo). Laudo novo, marcado com `"eixos": "z_para_cima"`, não gira a posição.
use editor::{POTENCIA_LUMINARIA_PADRAO_LM, Sessao};
use inspecao::{Achado, Codigo, Correcao, Gravidade, Laudo, ResumoDoLaudo};
use modelo::{
    Ambiente, ChaveDoLaudo, Id, ObjetoMalha, Projeto, Quarentena, Recurso, Transformacao,
};
use vista3d::ChaveCena;
use vista3d::realista::luzes::Fluxo;

/// Um GLB mínimo: um triângulo de 0,5 m × 2 m "em pé" (ao longo de +Y, o "para cima" do glTF) e
/// um nó com luz pontual `KHR_lights_punctual` SEM `intensity`, em (0,1; 1,5; -0,2) m.
fn glb_com_luz() -> Vec<u8> {
    let pos: [f32; 9] = [0.0, 0.0, 0.0, 0.5, 0.0, 0.0, 0.0, 2.0, 0.0];
    let mut bin: Vec<u8> = pos.iter().flat_map(|v| v.to_le_bytes()).collect();
    while !bin.len().is_multiple_of(4) {
        bin.push(0);
    }
    let json = format!(
        r#"{{"asset":{{"version":"2.0"}},
"extensionsUsed":["KHR_lights_punctual"],
"extensions":{{"KHR_lights_punctual":{{"lights":[{{"type":"point"}}]}}}},
"scene":0,"scenes":[{{"nodes":[0,1]}}],
"nodes":[{{"mesh":0,"name":"Abajur"}},
         {{"name":"Lampada","translation":[0.1,1.5,-0.2],"extensions":{{"KHR_lights_punctual":{{"light":0}}}}}}],
"meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}}}}]}}],
"accessors":[{{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","min":[0,0,0],"max":[0.5,2,0]}}],
"bufferViews":[{{"buffer":0,"byteOffset":0,"byteLength":36}}],
"buffers":[{{"byteLength":{}}}]}}"#,
        bin.len()
    );
    let mut j = json.into_bytes();
    while j.len() % 4 != 0 {
        j.push(b' ');
    }
    let total = 12 + 8 + j.len() + 8 + bin.len();
    let mut glb = Vec::new();
    glb.extend_from_slice(b"glTF");
    glb.extend_from_slice(&2u32.to_le_bytes());
    glb.extend_from_slice(&(total as u32).to_le_bytes());
    glb.extend_from_slice(&(j.len() as u32).to_le_bytes());
    glb.extend_from_slice(b"JSON");
    glb.extend_from_slice(&j);
    glb.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    glb.extend_from_slice(b"BIN\0");
    glb.extend_from_slice(&bin);
    glb
}

/// Sessão com um bloco (objeto na identidade) cujo laudo é `laudo`; a cena importada entra só se
/// `cena` for `Some`.
fn sessao_com(cena: Option<importador::Cena>, laudo: &Laudo) -> (Sessao, Id<ObjetoMalha>) {
    let mut p = Projeto::novo("luminaria");
    let hash = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    let chave = ChaveDoLaudo {
        hash_recurso: hash.into(),
        mm_por_unidade: 1000.0,
        versao_regras: laudo.versao_das_regras,
    };
    let (rec, id) = p
        .transacao("bloco", |tx| {
            let amb = tx.inserir(Ambiente {
                nome: "Sala".into(),
                pe_direito: 2800.0,
                nivel: None,
                ordem: 0,
                etiquetas: vec![],
                codigo: 1,
            });
            let rec: Id<Recurso> = tx.inserir(Recurso {
                hash: hash.into(),
                extensao: "glb".into(),
                nome_original: "abajur.glb".into(),
            });
            let id = tx.inserir(ObjetoMalha {
                credito: None,
                parametrico: None,
                ambiente: amb,
                recurso: rec,
                nome: "Abajur".into(),
                posicao: Transformacao::identidade(),
                dicas: None,
                etiquetas: vec![],
                partes_ocultas: vec![],
                mm_por_unidade: None,
                impressoes_das_partes: vec![],
                quarentena: None::<Quarentena>,
                partes_em_quarentena: vec![],
                impressoes_das_partes_em_quarentena: vec![],
                liberado_pela_pessoa: false,
                recurso_original: None,
                arquivo_original: None,
                laudo: Some(chave.clone()),
            });
            Ok((rec, id))
        })
        .unwrap()
        .0;
    let mut s = Sessao::com_projeto(p);
    if let Some(cena) = cena {
        s.registrar_cena_importada(ChaveCena::nova(rec, None), cena);
    }
    s.registrar_laudo(&chave, laudo).unwrap();
    (s, id)
}

/// O laudo de um B14 com `dados`, como estava em um `.axarq` salvo antes do PR 136.
fn laudo_com_b14(dados: serde_json::Value) -> Laudo {
    Laudo {
        versao_das_regras: inspecao::VERSAO_REGRAS_PADRAO,
        mm_por_unidade: 1000.0,
        achados: vec![Achado {
            codigo: Codigo::B14,
            gravidade: Gravidade::Atencao,
            parte: None,
            quantidade: 1,
            medida: None,
            correcao: Correcao::Automatica,
            dados_extras: Some(dados),
        }],
        resumo: ResumoDoLaudo {
            atencao: 1,
            ..Default::default()
        },
    }
}

fn cena_do_glb() -> importador::Cena {
    importador::gltf::ler_glb(&glb_com_luz(), &importador::Opcoes::default()).unwrap()
}

fn perto(a: [f64; 3], b: [f64; 3]) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1.0)
}

/// A luminária do laudo antigo, sem cena carregada: a posição sai em Z para cima (o Y do arquivo vira
/// Z) e o `intensidade: 1.0` antigo não conta: 800 lm, não 4π ≈ 12,6 lm.
#[test]
fn laudo_antigo_sem_cena_converte_o_eixo_e_ignora_intensidade_1() {
    let laudo = laudo_com_b14(serde_json::json!({
        "posicao_mm": [100.0, 1500.0, -200.0],
        "cor": [1.0, 1.0, 1.0],
        "intensidade": 1.0,
        "tipo": "point",
    }));
    let (mut s, id) = sessao_com(None, &laudo);
    let lum = s.por_luminaria_do_bloco(id).unwrap();
    assert!(
        perto(lum.luz.posicao, [100.0, 200.0, 1500.0]),
        "posição {:?}",
        lum.luz.posicao
    );
    assert_eq!(lum.luz.fluxo, Fluxo::Lumens(POTENCIA_LUMINARIA_PADRAO_LM));
}

/// Com a cena importada carregada (importador novo), a posição e a potência vêm do B14 da cena, mesmo
/// com o laudo antigo gravado.
#[test]
fn laudo_antigo_com_cena_carregada_usa_o_b14_da_cena() {
    let laudo = laudo_com_b14(serde_json::json!({
        "posicao_mm": [100.0, 1500.0, -200.0],
        "intensidade": 1.0,
        "tipo": "point",
    }));
    let (mut s, id) = sessao_com(Some(cena_do_glb()), &laudo);
    let lum = s.por_luminaria_do_bloco(id).unwrap();
    assert!(
        perto(lum.luz.posicao, [100.0, 200.0, 1500.0]),
        "posição {:?}",
        lum.luz.posicao
    );
    assert_eq!(lum.luz.fluxo, Fluxo::Lumens(POTENCIA_LUMINARIA_PADRAO_LM));
}

/// Laudo novo, marcado como Z para cima: a posição não gira e a intensidade do arquivo vale (4π × 2 cd).
#[test]
fn laudo_novo_marcado_nao_gira_a_posicao_e_usa_a_intensidade() {
    let laudo = laudo_com_b14(serde_json::json!({
        "posicao_mm": [100.0, 200.0, 1500.0],
        "eixos": "z_para_cima",
        "intensidade": 2.0,
        "tipo": "point",
    }));
    let (mut s, id) = sessao_com(None, &laudo);
    let lum = s.por_luminaria_do_bloco(id).unwrap();
    assert!(perto(lum.luz.posicao, [100.0, 200.0, 1500.0]));
    match lum.luz.fluxo {
        Fluxo::Lumens(lm) => assert!((lm - 4.0 * std::f64::consts::PI * 2.0).abs() < 1e-6, "{lm}"),
        outro => panic!("fluxo {outro:?}"),
    }
}
