//! Robustez do leitor de Collada: nenhum arquivo corrompido pode causar pânico, estouro
//! de pilha, laço infinito ou alocação desproporcional. A função só pode devolver `Ok`
//! ou `Err`. Também confere que a mesma peça dá as mesmas medidas em mm que o `.glb`.

mod collada_comum;
use collada_comum::*;

#[path = "gltf_comum/mod.rs"]
mod gltf_comum;

use importador::recursos::SemRecursos;
use importador::{ErroImportacao, ler_bytes};

struct Gerador(u64);

impl Gerador {
    fn proximo(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn ate(&mut self, limite: usize) -> usize {
        (self.proximo() % limite as u64) as usize
    }
}

/// Limites apertados: a robustez inclui não gastar tempo nem memória demais.
fn opcoes() -> Opcoes {
    Opcoes {
        limites: limites(|l| {
            l.tamanho_max_bytes = 1 << 20;
            l.max_nos = 1000;
            l.max_triangulos_lidos = 100_000;
            l.max_triangulos_medidos = 1_000_000;
        }),
        ..Opcoes::default()
    }
}

fn tentar(bytes: &[u8]) -> bool {
    ler_collada(bytes, &SemRecursos, &opcoes()).is_ok()
}

/// Um arquivo que usa quase tudo: materiais, textura, UV, matrizes, instance_node,
/// dois painéis na mesma malha e polylist.
fn exemplo() -> String {
    let efeito = "<library_images><image id=\"img\"><init_from>m.png</init_from></image>\
        </library_images><library_effects><effect id=\"ef\"><profile_COMMON>\
        <newparam sid=\"s\"><surface type=\"2D\"><init_from>img</init_from></surface></newparam>\
        <newparam sid=\"a\"><sampler2D><source>s</source></sampler2D></newparam>\
        <technique sid=\"t\"><phong><diffuse><texture texture=\"a\" texcoord=\"UV\"/></diffuse>\
        </phong></technique></profile_COMMON></effect></library_effects>\
        <library_materials><material id=\"mat\" name=\"M\"><instance_effect url=\"#ef\"/>\
        </material></library_materials>";
    let geom = geometria(
        "g",
        &[
            ([0.0, 0.0, 0.0], [600.0, 400.0, 18.0]),
            ([0.0, 0.0, 100.0], [600.0, 400.0, 18.0]),
        ],
        Primitiva::Polylist,
        Some("s"),
    );
    let outra = geometria(
        "h",
        &[([0.0; 3], [300.0, 200.0, 18.0])],
        Primitiva::Triangulos,
        None,
    );
    documento(
        ASSET_MM,
        &format!(
            "{efeito}<library_geometries>{geom}{outra}</library_geometries>\
             <library_nodes><node id=\"mod\"><translate>0 0 10</translate>\
             <instance_geometry url=\"#h\"/></node></library_nodes>{}",
            cena_com(
                "<node id=\"a\"><matrix>1 0 0 5  0 1 0 6  0 0 1 7  0 0 0 1</matrix>\
                 <rotate>0 0 1 90</rotate>\
                 <instance_geometry url=\"#g\"><bind_material><technique_common>\
                 <instance_material symbol=\"s\" target=\"#mat\"/></technique_common>\
                 </bind_material></instance_geometry><instance_node url=\"#mod\"/></node>"
            )
        ),
    )
}

#[test]
fn o_exemplo_sem_alteracao_e_lido() {
    let cena = ler_ok(&exemplo());
    assert_eq!(cena.nos.len(), 2);
    assert_eq!(cena.nos[0].corpos.len(), 2);
    assert!(cena.nos[1].candidata.is_some());
}

#[test]
fn truncado_em_todos_os_comprimentos() {
    let bytes = exemplo().into_bytes();
    let mut erros = 0;
    for tamanho in 0..bytes.len() {
        if !tentar(&bytes[..tamanho]) {
            erros += 1;
        }
    }
    // Truncar sempre deixa o XML sem fechar a raiz.
    assert_eq!(erros, bytes.len());
}

#[test]
fn bytes_invertidos_em_posicoes_aleatorias() {
    let original = exemplo().into_bytes();
    let mut g = Gerador(0x9E37_79B9_7F4A_7C15);
    let mut aceitos = 0;
    let casos = 3000;
    for _ in 0..casos {
        let mut bytes = original.clone();
        for _ in 0..1 + g.ate(4) {
            let posicao = g.ate(bytes.len());
            bytes[posicao] ^= 1u8 << g.ate(8);
        }
        if tentar(&bytes) {
            aceitos += 1;
        }
    }
    assert!(aceitos > 0 && aceitos < casos, "aceitos: {aceitos}");
}

#[test]
fn bytes_trocados_por_valores_extremos_e_digitos() {
    let original = exemplo().into_bytes();
    let digitos: Vec<usize> = (0..original.len())
        .filter(|&i| original[i].is_ascii_digit())
        .collect();
    let extremos = [0x00u8, 0xFF, 0x7F, b'-', b'e', b'.', b' ', b'<', b'>', b'#'];
    let mut g = Gerador(0xDEAD_BEEF_CAFE_F00D);
    for _ in 0..3000 {
        let mut bytes = original.clone();
        for _ in 0..1 + g.ate(3) {
            if g.ate(2) == 0 {
                let i = digitos[g.ate(digitos.len())];
                bytes[i] = b'0' + g.ate(10) as u8;
            } else {
                let i = g.ate(bytes.len());
                bytes[i] = extremos[g.ate(extremos.len())];
            }
        }
        tentar(&bytes);
    }
}

#[test]
fn bytes_aleatorios_apos_o_inicio_do_xml() {
    let mut g = Gerador(0x0123_4567_89AB_CDEF);
    for _ in 0..500 {
        let n = g.ate(2000);
        let mut bytes = b"<COLLADA>".to_vec();
        bytes.extend((0..n).map(|_| g.proximo() as u8));
        tentar(&bytes);
    }
}

#[test]
fn numeros_absurdos_nao_estouram() {
    // Contagens, strides, offsets e índices gigantes em todos os lugares.
    let gigantes = [
        "18446744073709551615",
        "4294967296",
        "4294967295",
        "-1",
        "1e308",
        "1e999",
    ];
    let original = exemplo();
    let mut g = Gerador(42);
    for _ in 0..2000 {
        let mut texto = original.clone();
        for _ in 0..1 + g.ate(3) {
            // Troca um número inteiro do texto por um valor absurdo.
            let alvos: Vec<usize> = texto
                .match_indices(|c: char| c.is_ascii_digit())
                .map(|(i, _)| i)
                .collect();
            let i = alvos[g.ate(alvos.len())];
            texto.replace_range(i..=i, gigantes[g.ate(gigantes.len())]);
        }
        tentar(texto.as_bytes());
    }
}

#[test]
fn bomba_de_escala_e_matrizes_enormes_viram_ocorrencia_matriz_nao_finita() {
    // Matrizes que estouram para infinito ao multiplicar: viram ocorrência sem pânico.
    let nos = format!(
        "{}{}",
        "<node><scale>1e200 1e200 1e200</scale>".repeat(3),
        "</node>".repeat(3)
    );
    let xml = documento(ASSET_MM, &cena_com(&nos));
    let cena = ler_ok(&xml);
    assert!(
        cena.ocorrencias
            .iter()
            .any(|o| { o.codigo == importador::CodigoDeOcorrencia::MatrizNaoFinita })
    );
}

#[test]
fn entidades_e_referencias_de_caractere_comuns_funcionam() {
    // Entidades predefinidas e referências numéricas não precisam de DTD.
    let xml = documento(
        ASSET_MM,
        &cena_com("<node name=\"A &amp; B &#233; &lt;x&gt;\"/>"),
    );
    assert_eq!(ler_ok(&xml).nos[0].nome.as_deref(), Some("A & B é <x>"));
}

#[test]
fn cdata_e_comentarios_no_meio_dos_numeros() {
    let xml = documento_painel(600.0, 400.0, 18.0, Primitiva::Triangulos)
        .replace("<p>", "<p><!-- c -->")
        .replace("</p>", "<![CDATA[ ]]></p>");
    assert!(ler(&xml).is_ok());
}

#[test]
fn arquivo_grande_com_muitos_triangulos_e_lido() {
    // 5 mil painéis (60 mil triângulos) em uma malha só.
    let caixas: Vec<([f64; 3], [f64; 3])> = (0..5000)
        .map(|i| {
            let x = (i % 100) as f64 * 700.0;
            let y = (i / 100) as f64 * 500.0;
            ([x, y, 0.0], [600.0, 400.0, 18.0])
        })
        .collect();
    let geom = geometria("g", &caixas, Primitiva::Triangulos, None);
    let xml = documento_geometria(&geom);
    let opcoes = Opcoes {
        limites: limites(|l| l.tamanho_max_bytes = 64 << 20),
        ..Opcoes::default()
    };
    let inicio = std::time::Instant::now();
    let cena = ler_com(&xml, &opcoes).expect("arquivo grande");
    assert_eq!(cena.malhas[0].triangulos.len(), 60_000);
    assert_eq!(cena.nos[0].corpos.len(), 5000);
    assert!(inicio.elapsed().as_secs() < 60);
}

// ----- mesma peça, mesmas medidas -----

fn medidas_do_glb(c: f32, l: f32, e: f32) -> [f64; 3] {
    let mut doc = gltf_comum::Doc::novo();
    let malha = doc.malha_caixa(c, l, e);
    let no = doc.no(serde_json::json!({"mesh": malha}));
    doc.raizes(&[no]);
    let cena = doc.ler_ok();
    gltf_comum::medidas(cena.nos[0].candidata.as_ref().expect("candidata do glb"))
}

#[test]
fn a_mesma_peca_da_as_mesmas_medidas_em_mm_no_glb_e_no_collada() {
    let esperado = medidas_do_glb(600.0, 400.0, 18.0);
    // O mesmo painel em metros, centímetros, milímetros e polegadas.
    for (meter, fator) in [
        (1.0, 0.001),
        (0.01, 0.1),
        (0.001, 1.0),
        (0.0254, 1.0 / 25.4),
    ] {
        let geom = geometria(
            "g",
            &[([0.0; 3], [600.0 * fator, 400.0 * fator, 18.0 * fator])],
            Primitiva::Triangulos,
            None,
        );
        let xml = documento(
            &format!("<unit meter=\"{meter}\"/>"),
            &format!(
                "<library_geometries>{geom}</library_geometries>{}",
                cena_com("<node><instance_geometry url=\"#g\"/></node>")
            ),
        );
        let cena = ler_ok(&xml);
        let medidas = gltf_comum::medidas(cena.nos[0].candidata.as_ref().unwrap());
        for i in 0..3 {
            assert!(
                (medidas[i] - esperado[i]).abs() < 1e-3,
                "meter={meter}: {medidas:?} contra {esperado:?}"
            );
        }
    }
}

#[test]
fn entrada_unica_despacha_para_o_collada() {
    let xml = documento_painel(600.0, 400.0, 18.0, Primitiva::Triangulos);
    let formato = importador::Formato::detectar(Some("dae"), xml.as_bytes());
    assert_eq!(formato, Some(Formato::Collada));
    let cena = ler_bytes(
        Formato::Collada,
        xml.as_bytes(),
        &SemRecursos,
        &Opcoes::default(),
    )
    .expect("leitura pela entrada única");
    assert_eq!(cena.formato, Formato::Collada);
    let erro = ler_bytes(Formato::Collada, b"<x/>", &SemRecursos, &Opcoes::default()).unwrap_err();
    assert!(matches!(
        erro,
        ErroImportacao::Collada(ErroCollada::RaizInvalida { .. })
    ));
}
