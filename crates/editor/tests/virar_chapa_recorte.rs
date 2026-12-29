//! Virar chapa com recorte (4b): a peça com sobra ou furo vira chapa com um `Usinagem::Recorte` por recorte.
//! Medidas inventadas, em milímetros; as áreas saem exatas em micrômetros quadrados (`i128`).

use arquivo::{Abertura, Configuracao as ConfigArquivo, Documento};
use editor::Sessao;
use editor::selecao::ModoSelecao;
use editor::virar_chapa::{ChapaSugerida, DestinoDaConversao};
use modelo::{
    Ambiente, Id, Medida, ObjetoLivre, OrigemUsinagem, Ponto2, Projeto, Transformacao, Usinagem,
};
use modelo::{Material, TipoMaterial};
use modelo_livre::pintar::{Quais, Tinta, pintar};
use modelo_livre::{DVec3, ModeloLivre, desenho, para_geometria, puxar};

/// Um milímetro quadrado em micrômetros quadrados.
const MM2_EM_UM2: i128 = 1_000_000;

/// Ponto em milímetros, convertido para metros (o núcleo trabalha em metros).
fn pm(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z) / 1000.0
}

/// Contorno fechado por linhas no plano z = 0, em mm (como o L de `tests/placa.rs` do `modelo_livre`).
fn contorno_por_linhas(m: &mut ModeloLivre, pts_mm: &[(f64, f64)]) {
    for (i, &(ax, ay)) in pts_mm.iter().enumerate() {
        let (bx, by) = pts_mm[(i + 1) % pts_mm.len()];
        desenho::desenhar_linha(m, None, pm(ax, ay, 0.0), pm(bx, by, 0.0), None)
            .expect("linha do contorno");
    }
}

/// Retângulo no plano `z_mm`, em mm; devolve a face.
fn retangulo_mm(m: &mut ModeloLivre, x0: f64, x1: f64, y0: f64, y1: f64, z_mm: f64) -> u32 {
    let cantos = [
        pm(x0, y0, z_mm),
        pm(x1, y0, z_mm),
        pm(x1, y1, z_mm),
        pm(x0, y1, z_mm),
    ];
    desenho::desenhar_retangulo(m, None, cantos, None)
        .expect("retângulo")
        .faces[0]
}

/// Puxa a face `altura_mm` (negativo: para baixo).
fn puxa_mm(m: &mut ModeloLivre, face: u32, altura_mm: f64) {
    puxar::puxar(m, face, altura_mm / 1000.0, None).expect("puxa");
}

/// A face de normal mais para cima, como `face_virada` de `tests/placa.rs`.
fn face_de_cima(m: &ModeloLivre) -> u32 {
    let md = m.modelo();
    md.faces
        .keys()
        .copied()
        .max_by(|a, b| md.normal(*a).z.total_cmp(&md.normal(*b).z))
        .expect("uma face")
}

/// O dobro da área de um polígono em micrômetros, em valor absoluto (exato: é a soma do produto cruzado).
fn dobro_da_area_um2(pontos: &[Ponto2]) -> i128 {
    let n = pontos.len();
    let soma: i128 = (0..n)
        .map(|i| {
            let a = pontos[i];
            let b = pontos[(i + 1) % n];
            a.x.um() as i128 * b.y.um() as i128 - b.x.um() as i128 * a.y.um() as i128
        })
        .sum();
    soma.abs()
}

/// A sessão com o objeto livre `m` (identidade) num projeto novo. Devolve a sessão e o id do objeto.
fn sessao_do_objeto(m: &ModeloLivre) -> (Sessao, Id<ObjetoLivre>) {
    let mut p = Projeto::novo("Teste");
    let geometria = para_geometria(m).expect("geometria");
    let (id, _) = p
        .transacao("objeto", |tx| {
            let ambiente = tx.inserir(Ambiente {
                codigo: 0,
                nome: "Sala".into(),
                pe_direito: 2700.0,
                ordem: 0,
                nivel: None,
                etiquetas: vec![],
            });
            Ok(tx.inserir(ObjetoLivre {
                ambiente,
                nome: "Caixa".into(),
                posicao: Transformacao::identidade(),
                geometria: geometria.clone(),
                etiquetas: Vec::new(),
            }))
        })
        .expect("objeto");
    (Sessao::com_projeto(p), id)
}

/// A chapa da única linha da conversão, que tem de estar marcada.
fn chapa_da_peca(m: &ModeloLivre) -> ChapaSugerida {
    let (s, id) = sessao_do_objeto(m);
    let conv = s.preparar_virar_chapa(id, None).expect("prepara");
    assert_eq!(conv.linhas().len(), 1, "uma linha: {:?}", conv.linhas());
    let linha = &conv.linhas()[0];
    assert!(
        linha.marcada,
        "a linha devia estar marcada: {:?}",
        linha.motivo
    );
    linha.chapa.clone().expect("a linha tem chapa")
}

/// Os recortes da chapa: cada um tem de ser `Usinagem::Recorte` manual, sem fita.
fn contornos_dos_recortes(usinagens: &[Usinagem]) -> Vec<Vec<Ponto2>> {
    usinagens
        .iter()
        .map(|u| match u {
            Usinagem::Recorte {
                contorno,
                origem,
                fita,
            } => {
                assert_eq!(*origem, OrigemUsinagem::Manual, "origem do recorte");
                assert!(fita.is_none(), "recorte sem fita: {fita:?}");
                contorno.clone()
            }
            outra => panic!("só recorte: {outra:?}"),
        })
        .collect()
}

#[test]
fn entalhe_em_l_vira_chapa_de_600_por_400_com_um_recorte_de_200_por_150() {
    let mut m = ModeloLivre::novo();
    contorno_por_linhas(
        &mut m,
        &[
            (0.0, 0.0),
            (600.0, 0.0),
            (600.0, 250.0),
            (400.0, 250.0),
            (400.0, 400.0),
            (0.0, 400.0),
        ],
    );
    let base = face_de_cima(&m);
    puxa_mm(&mut m, base, 18.0);
    let c = chapa_da_peca(&m);
    assert_eq!(c.comprimento, Medida::de_um(600_000));
    assert_eq!(c.largura, Medida::de_um(400_000));
    let recortes = contornos_dos_recortes(&c.usinagens);
    assert_eq!(recortes.len(), 1, "um recorte: {:?}", c.usinagens);
    assert_eq!(recortes[0].len(), 4, "retângulo: {:?}", recortes[0]);
    // O entalhe de 200 × 150 mm: 30.000 mm², o dobro sai em µm².
    assert_eq!(dobro_da_area_um2(&recortes[0]), 2 * 30_000 * MM2_EM_UM2);
}

#[test]
fn canto_cortado_a_45_graus_vira_recorte_de_3_pontos() {
    let mut m = ModeloLivre::novo();
    contorno_por_linhas(
        &mut m,
        &[
            (0.0, 0.0),
            (600.0, 0.0),
            (600.0, 400.0),
            (100.0, 400.0),
            (0.0, 300.0),
        ],
    );
    let base = face_de_cima(&m);
    puxa_mm(&mut m, base, 18.0);
    let c = chapa_da_peca(&m);
    let recortes = contornos_dos_recortes(&c.usinagens);
    assert_eq!(recortes.len(), 1, "um recorte: {:?}", c.usinagens);
    assert_eq!(recortes[0].len(), 3, "triângulo: {:?}", recortes[0]);
    // A sobra do canto: 100 × 100 / 2 = 5.000 mm².
    assert_eq!(dobro_da_area_um2(&recortes[0]), 2 * 5_000 * MM2_EM_UM2);
}

#[test]
fn furo_quadrado_de_100_vira_recorte_interno() {
    let mut m = ModeloLivre::novo();
    let base = retangulo_mm(&mut m, 0.0, 600.0, 0.0, 500.0, 0.0);
    puxa_mm(&mut m, base, 18.0);
    let furo = retangulo_mm(&mut m, 250.0, 350.0, 200.0, 300.0, 18.0);
    puxa_mm(&mut m, furo, -18.0);
    let c = chapa_da_peca(&m);
    let recortes = contornos_dos_recortes(&c.usinagens);
    assert_eq!(recortes.len(), 1, "um furo: {:?}", c.usinagens);
    assert_eq!(recortes[0].len(), 4);
    // 100 × 100 mm: 10.000 mm².
    assert_eq!(dobro_da_area_um2(&recortes[0]), 2 * 10_000 * MM2_EM_UM2);
}

#[test]
fn gravar_o_l_grava_o_recorte_e_a_peca_fica_com_210_mil_mm2() {
    let mut m = ModeloLivre::novo();
    contorno_por_linhas(
        &mut m,
        &[
            (0.0, 0.0),
            (600.0, 0.0),
            (600.0, 250.0),
            (400.0, 250.0),
            (400.0, 400.0),
            (0.0, 400.0),
        ],
    );
    let base = face_de_cima(&m);
    puxa_mm(&mut m, base, 18.0);
    let (mut s, id) = sessao_do_objeto(&m);
    let conv = s.preparar_virar_chapa(id, None).expect("prepara");
    let esperada = conv.linhas()[0].chapa.clone().expect("chapa");
    let r = s
        .virar_chapa(&conv, DestinoDaConversao::MovelNovo, None)
        .expect("converte");
    let gravada = s
        .projeto()
        .chapas()
        .obter(r.chapas[0])
        .expect("chapa gravada");
    assert_eq!(
        gravada.usinagens, esperada.usinagens,
        "os recortes vão para a chapa"
    );
    // A face da peça: o retângulo menos o entalhe, 210.000 mm².
    let partes: i128 = gravada
        .partes_poligonais()
        .iter()
        .map(|p| dobro_da_area_um2(p))
        .sum();
    assert_eq!(partes, 2 * 210_000 * MM2_EM_UM2);
}

/// A peça em L da 4b (600 × 400 × 18, entalhe de 200 × 150 no canto); espelhada em x se pedido.
fn peca_em_l(espelhada: bool) -> ModeloLivre {
    let mut pontos = vec![
        (0.0, 0.0),
        (600.0, 0.0),
        (600.0, 250.0),
        (400.0, 250.0),
        (400.0, 400.0),
        (0.0, 400.0),
    ];
    if espelhada {
        for p in pontos.iter_mut() {
            p.0 = 600.0 - p.0;
        }
    }
    let mut m = ModeloLivre::novo();
    contorno_por_linhas(&mut m, &pontos);
    let base = face_de_cima(&m);
    puxa_mm(&mut m, base, 18.0);
    m
}

/// A peça de canto cortado a 45 graus da 4b (600 × 400 × 18, canto de 100 × 100 cortado).
fn peca_com_canto_cortado() -> ModeloLivre {
    let mut m = ModeloLivre::novo();
    contorno_por_linhas(
        &mut m,
        &[
            (0.0, 0.0),
            (600.0, 0.0),
            (600.0, 400.0),
            (100.0, 400.0),
            (0.0, 300.0),
        ],
    );
    let base = face_de_cima(&m);
    puxa_mm(&mut m, base, 18.0);
    m
}

/// A peça com furo quadrado de 100 mm da 4b (600 × 500 × 18, furo que atravessa).
fn peca_com_furo() -> ModeloLivre {
    let mut m = ModeloLivre::novo();
    let base = retangulo_mm(&mut m, 0.0, 600.0, 0.0, 500.0, 0.0);
    puxa_mm(&mut m, base, 18.0);
    let furo = retangulo_mm(&mut m, 250.0, 350.0, 200.0, 300.0, 18.0);
    puxa_mm(&mut m, furo, -18.0);
    m
}

/// O projeto em texto, para o desfazer comparar byte a byte.
fn texto_do_projeto(s: &Sessao) -> String {
    serde_json::to_string(s.projeto()).expect("projeto em texto")
}

/// Área de um polígono em mm², pela fórmula do cadarço (as coordenadas são inteiras, a conta é exata).
fn area_do_poligono_mm2(pontos: &[(f64, f64)]) -> f64 {
    let n = pontos.len();
    let soma: f64 = (0..n)
        .map(|i| {
            let (ax, ay) = pontos[i];
            let (bx, by) = pontos[(i + 1) % n];
            ax * by - bx * ay
        })
        .sum();
    soma.abs() / 2.0
}

/// Converte a peça e devolve os erros que `chapas::verificar` acha no projeto (pelo texto do nível).
fn erros_de_chapa_ao_virar(m: &ModeloLivre) -> Vec<String> {
    let (mut s, id) = sessao_do_objeto(m);
    let conv = s.preparar_virar_chapa(id, None).expect("prepara");
    s.virar_chapa(&conv, DestinoDaConversao::MovelNovo, None)
        .expect("converte");
    chapas::verificar(s.projeto())
        .iter()
        .filter(|a| format!("{:?}", a.nivel) == "Erro")
        .map(|a| format!("{a:?}"))
        .collect()
}

/// Desfaz e refaz a conversão da peça `m`: o projeto volta igual, e refazer leva ao de depois.
fn desfazer_e_refazer_byte_a_byte(m: &ModeloLivre, nome: &str) {
    let (mut s, id) = sessao_do_objeto(m);
    let conv = s.preparar_virar_chapa(id, None).expect("prepara");
    let antes = texto_do_projeto(&s);
    s.virar_chapa(&conv, DestinoDaConversao::MovelNovo, None)
        .expect("converte");
    let depois = texto_do_projeto(&s);
    assert_ne!(depois, antes, "{nome}: a conversão mudou o projeto");
    assert_eq!(s.desfazer().as_deref(), Some("Virar chapa"), "{nome}");
    assert_eq!(
        texto_do_projeto(&s),
        antes,
        "{nome}: desfazer devolve o projeto igual, byte a byte"
    );
    assert_eq!(s.refazer().as_deref(), Some("Virar chapa"), "{nome}");
    assert_eq!(
        texto_do_projeto(&s),
        depois,
        "{nome}: refazer leva ao mesmo projeto"
    );
}

#[test]
fn ctrl_z_devolve_o_projeto_byte_a_byte_nas_quatro_pecas() {
    desfazer_e_refazer_byte_a_byte(&peca_em_l(false), "L");
    desfazer_e_refazer_byte_a_byte(&peca_com_canto_cortado(), "canto a 45 graus");
    desfazer_e_refazer_byte_a_byte(&peca_com_furo(), "furo");
    desfazer_e_refazer_byte_a_byte(&peca_em_l(true), "L espelhada");
}

#[test]
fn gravar_e_abrir_a_peca_em_l_devolve_a_chapa_com_o_recorte_igual() {
    let (mut s, id) = sessao_do_objeto(&peca_em_l(false));
    let conv = s.preparar_virar_chapa(id, None).expect("prepara");
    let r = s
        .virar_chapa(&conv, DestinoDaConversao::MovelNovo, None)
        .expect("converte");
    let chapa_id = r.chapas[0];
    let antes =
        serde_json::to_string(s.projeto().chapas().obter(chapa_id).expect("chapa")).expect("texto");

    let pasta = std::env::temp_dir().join(format!(
        "axiordos-virar-chapa-recorte-{}-{}",
        std::process::id(),
        modelo::Uuid::new_v4().simple()
    ));
    std::fs::create_dir_all(&pasta).expect("pasta temporária");
    let caminho = pasta.join("recorte.axarq");
    let mut doc = Documento::novo(s.projeto(), ConfigArquivo::padrao()).expect("doc novo");
    doc.salvar_como(&caminho, s.projeto()).expect("salvar");
    doc.fechar().expect("fechar o documento que gravou");
    let aberto = match Documento::abrir(&caminho, ConfigArquivo::padrao()).expect("abrir") {
        Abertura::Aberto(a) => a,
        _ => panic!("esperava Abertura::Aberto"),
    };
    let lido = aberto.projeto;
    let _ = std::fs::remove_dir_all(&pasta);

    let chapa_lida = lido.chapas().obter(chapa_id).expect("chapa lida");
    assert_eq!(
        serde_json::to_string(chapa_lida).expect("texto"),
        antes,
        "a chapa reabre igual, com o recorte"
    );
    let recortes = contornos_dos_recortes(&chapa_lida.usinagens);
    assert_eq!(recortes.len(), 1, "um recorte ao reabrir");
}

#[test]
fn chapas_verificar_sem_erro_no_l_no_canto_a_45_e_no_furo() {
    for (nome, m) in [
        ("L", peca_em_l(false)),
        ("canto a 45 graus", peca_com_canto_cortado()),
        ("furo", peca_com_furo()),
    ] {
        let erros = erros_de_chapa_ao_virar(&m);
        assert!(erros.is_empty(), "{nome}: {erros:?}");
    }
}

#[test]
fn area_da_chapa_menos_recortes_e_a_face_do_desenho_com_ate_1_mm2() {
    let um_mm2 = MM2_EM_UM2;
    let casos: [(&str, ModeloLivre, f64); 4] = [
        ("L", peca_em_l(false), 210_000.0),
        ("L espelhada", peca_em_l(true), 210_000.0),
        (
            "canto a 45 graus",
            peca_com_canto_cortado(),
            area_do_poligono_mm2(&[
                (0.0, 0.0),
                (600.0, 0.0),
                (600.0, 400.0),
                (100.0, 400.0),
                (0.0, 300.0),
            ]),
        ),
        // Retângulo de 600 × 500 menos o furo de 100 × 100.
        ("furo", peca_com_furo(), 600.0 * 500.0 - 100.0 * 100.0),
    ];
    for (nome, m, face_mm2) in casos {
        let c = chapa_da_peca(&m);
        let recortes = contornos_dos_recortes(&c.usinagens);
        let area_dos_recortes: i128 = recortes.iter().map(|r| dobro_da_area_um2(r) / 2).sum();
        let chapa_menos_recortes =
            c.comprimento.um() as i128 * c.largura.um() as i128 - area_dos_recortes;
        let face_em_um2 = (face_mm2 * um_mm2 as f64).round() as i128;
        assert!(
            (chapa_menos_recortes - face_em_um2).abs() <= um_mm2,
            "{nome}: chapa menos recortes {chapa_menos_recortes} µm², face {face_em_um2} µm²"
        );
    }
}

/// Peça em L de 600 × 400 com entalhe de 200 × 150, puxada `esp_mm` (o desenho, sem pintura).
fn peca_em_l_de(esp_mm: f64) -> ModeloLivre {
    let mut m = ModeloLivre::novo();
    contorno_por_linhas(
        &mut m,
        &[
            (0.0, 0.0),
            (600.0, 0.0),
            (600.0, 250.0),
            (400.0, 250.0),
            (400.0, 400.0),
            (0.0, 400.0),
        ],
    );
    let base = face_de_cima(&m);
    puxa_mm(&mut m, base, esp_mm);
    m
}

/// Material de chapa, com a espessura dada em mm; o veio, se `tem_veio`.
fn material_chapa(nome: &str, codigo: &str, espessura_mm: f64, tem_veio: bool) -> Material {
    Material {
        nome: nome.into(),
        codigo: codigo.into(),
        revisao: 1,
        codigos_externos: Default::default(),
        tipo: TipoMaterial::Chapa {
            espessura: Medida::de_mm(espessura_mm).expect("medida"),
            comprimento: Medida::de_mm(2750.0).expect("medida"),
            largura: Medida::de_mm(1850.0).expect("medida"),
            tem_veio,
            refilo: Medida::ZERO,
        },
        cor: Some([10, 20, 30]),
        textura: None,
        aparencia: None,
    }
}

/// Um projeto com os materiais dados, e os ids deles na mesma ordem.
fn projeto_com_materiais(materiais: Vec<Material>) -> (Projeto, Vec<Id<Material>>) {
    let mut p = Projeto::novo("Teste");
    let (ids, _) = p
        .transacao("materiais", |tx| {
            Ok(materiais
                .into_iter()
                .map(|mat| tx.inserir(mat))
                .collect::<Vec<_>>())
        })
        .expect("materiais");
    (p, ids)
}

/// A sessão do projeto `p` com o objeto livre `m` na posição `posicao` (uma sala, sem outros móveis).
fn sessao_com_objeto(
    mut p: Projeto,
    m: &ModeloLivre,
    posicao: Transformacao,
) -> (Sessao, Id<ObjetoLivre>) {
    let geometria = para_geometria(m).expect("geometria");
    let (id, _) = p
        .transacao("objeto", |tx| {
            let ambiente = tx.inserir(Ambiente {
                codigo: 0,
                nome: "Sala".into(),
                pe_direito: 2700.0,
                ordem: 0,
                nivel: None,
                etiquetas: vec![],
            });
            Ok(tx.inserir(ObjetoLivre {
                ambiente,
                nome: "Caixa".into(),
                posicao,
                geometria: geometria.clone(),
                etiquetas: Vec::new(),
            }))
        })
        .expect("objeto");
    (Sessao::com_projeto(p), id)
}

/// Pinta todas as faces de `m` com o material `mat`, como `pinta_tudo` de `virar_chapa_gravar.rs`.
fn pinta_tudo(m: &mut ModeloLivre, mat: Id<Material>) {
    let faces: Vec<u32> = m.modelo().faces.keys().copied().collect();
    pintar(
        m,
        &faces,
        Some(&Tinta::do_projeto(mat, [10, 20, 30])),
        Quais::Todas,
        None,
    )
    .expect("pinta");
}

#[test]
fn trocar_material_e_girar_o_veio_mantem_os_recortes_do_l() {
    let (p, mats) = projeto_com_materiais(vec![
        material_chapa("Branco 18", "BR18", 18.0, false),
        material_chapa("Veio 18", "VE18", 18.0, true),
    ]);
    let (mut s, id) = sessao_com_objeto(p, &peca_em_l_de(18.0), Transformacao::identidade());
    let conv = s.preparar_virar_chapa(id, None).expect("prepara");
    let esperados = conv.linhas()[0].chapa.clone().expect("chapa").usinagens;
    let r = s
        .virar_chapa(&conv, DestinoDaConversao::MovelNovo, None)
        .expect("converte");
    let chapa_id = r.chapas[0];
    s.selecionar_chapas(r.movel, &[chapa_id], ModoSelecao::Substituir);

    let troca = s.trocar_material_da_chapa_livre(mats[1]).expect("troca");
    assert!(troca.mudou, "a troca muda a chapa");
    assert_eq!(
        s.projeto()
            .chapas()
            .obter(chapa_id)
            .expect("chapa")
            .usinagens,
        esperados,
        "trocar o material mantém os recortes"
    );

    let giro = s.girar_veio_da_chapa_livre().expect("gira o veio");
    assert!(giro.mudou, "o material com veio gira");
    assert_eq!(
        s.projeto()
            .chapas()
            .obter(chapa_id)
            .expect("chapa")
            .usinagens,
        esperados,
        "girar o veio mantém os recortes"
    );
}

/// Converte o L pintado com `p` (o projeto com o material) e devolve os recortes e a espessura da chapa.
fn recortes_e_espessura_virados(p: Projeto, m: &ModeloLivre) -> (Vec<Usinagem>, Medida) {
    let (mut s, id) = sessao_com_objeto(p, m, Transformacao::identidade());
    let conv = s.preparar_virar_chapa(id, None).expect("prepara");
    let r = s
        .virar_chapa(&conv, DestinoDaConversao::MovelNovo, None)
        .expect("converte");
    let chapa = s.projeto().chapas().obter(r.chapas[0]).expect("chapa");
    (chapa.usinagens.clone(), chapa.espessura)
}

#[test]
fn espessura_desenhada_de_18_04_com_material_de_18_mantem_os_recortes() {
    let (p, mats) = projeto_com_materiais(vec![material_chapa("MDF 18", "MDF18", 18.0, false)]);
    let mut certa = peca_em_l_de(18.0);
    pinta_tudo(&mut certa, mats[0]);
    let mut desalinhada = peca_em_l_de(18.04);
    pinta_tudo(&mut desalinhada, mats[0]);

    let (recortes_certos, esp_certa) = recortes_e_espessura_virados(p.clone(), &certa);
    let (recortes_desalinhados, esp_desalinhada) = recortes_e_espessura_virados(p, &desalinhada);
    assert_eq!(
        esp_desalinhada,
        Medida::de_mm(18.0).expect("medida"),
        "a espessura é a do material"
    );
    assert_eq!(esp_certa, esp_desalinhada);
    assert!(!recortes_desalinhados.is_empty(), "o recorte existe");
    assert_eq!(
        recortes_desalinhados, recortes_certos,
        "os recortes não mudam com 18,04"
    );
}

#[test]
fn cantos_e_vertices_da_chapa_caem_onde_os_do_desenho_caem_a_0_002_mm_com_o_objeto_girado_e_deslocado()
 {
    // Girado 30 graus em Z e deslocado (em mm), como o objeto de uma obra de verdade.
    let posicao =
        Transformacao::translacao(1200.0, -300.0, 0.0).compor(&Transformacao::rotacao_z(30.0));
    let desenho = peca_em_l_de(18.0);
    let (p, _) = projeto_com_materiais(vec![]);
    let (mut s, id) = sessao_com_objeto(p, &desenho, posicao);
    let obra_do_objeto = s
        .projeto()
        .posicao_do_modelo_livre_na_obra(s.projeto().modelos_livres().obter(id).expect("objeto"));
    let conv = s.preparar_virar_chapa(id, None).expect("prepara");
    let r = s
        .virar_chapa(&conv, DestinoDaConversao::MovelNovo, None)
        .expect("converte");
    let movel_na_obra = s
        .projeto()
        .posicao_do_movel_na_obra(s.projeto().moveis().obter(r.movel).expect("móvel"));
    let chapa = s.projeto().chapas().obter(r.chapas[0]).expect("chapa");
    let na_obra = movel_na_obra.compor(&chapa.posicao);

    // Pontos no mesmo referencial da peça (em mm, nas duas faces): os quatro cantos do retângulo
    // 600 × 400, os vértices dos recortes e os vértices do desenho. O canto (600, 400) é do retângulo e
    // cai no entalhe, por isso não é vértice do desenho; ainda assim tem de cair no lugar.
    let mut locais: Vec<[f64; 3]> = Vec::new();
    for [x, y] in [[0.0, 0.0], [600.0, 0.0], [600.0, 400.0], [0.0, 400.0]] {
        for z in [0.0, 18.0] {
            locais.push([x, y, z]);
        }
    }
    for usinagem in &chapa.usinagens {
        if let Usinagem::Recorte { contorno, .. } = usinagem {
            for p in contorno {
                for z in [0.0, 18.0] {
                    locais.push([p.x.um() as f64 / 1000.0, p.y.um() as f64 / 1000.0, z]);
                }
            }
        }
    }
    for v in desenho.modelo().vertices.values() {
        locais.push([v.p.x * 1000.0, v.p.y * 1000.0, v.p.z * 1000.0]);
    }

    for q in &locais {
        let pela_chapa = na_obra.aplicar(*q);
        let pelo_desenho = obra_do_objeto.aplicar(*q);
        let d = (0..3)
            .map(|k| (pela_chapa[k] - pelo_desenho[k]).powi(2))
            .sum::<f64>()
            .sqrt();
        assert!(
            d <= 0.002,
            "o ponto {q:?} da peça cai em {pela_chapa:?} pela chapa e em {pelo_desenho:?} pelo desenho ({d:.6} mm)"
        );
    }
}
