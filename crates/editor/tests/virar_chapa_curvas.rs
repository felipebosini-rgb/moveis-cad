//! Virar chapa com curva (5b-2): a janela troca a peça redonda entre a versão arredondada (arco de círculo) e a
//! facetada (lados retos). Medidas inventadas, em milímetros: um disco de raio 400 mm, 24 lados, 18 mm de altura.
//! Imita os auxiliares de `virar_chapa_recorte.rs` e de `virar_chapa.rs`.

use std::collections::BTreeSet;

use editor::Sessao;
use editor::chapa_livre::OrigemDaOpcao;
use editor::virar_chapa::{ChapaSugerida, Conversao, DestinoDaConversao, MaterialDaLinha};
use modelo::{
    Ambiente, Id, Material, Medida, ObjetoLivre, OrigemUsinagem, Ponto2, Projeto, TipoMaterial,
    Transformacao, Usinagem, Veio,
};
use modelo_livre::pintar::{Quais, Tinta, pintar};
use modelo_livre::{DVec3, ModeloLivre, desenho, para_geometria, puxar};

/// Um milímetro quadrado em micrômetros quadrados.
const MM2_EM_UM2: i128 = 1_000_000;

/// Ponto em milímetros, convertido para metros (o núcleo trabalha em metros).
fn pm(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z) / 1000.0
}

/// Puxa a face `altura_m` no sentido de Z (positivo sobe, negativo desce), como `puxa_para_cima` de `placa.rs`.
fn puxa_para_cima(m: &mut ModeloLivre, face: u32, altura_m: f64) {
    let s = if m.modelo().normal(face).z > 0.0 {
        altura_m
    } else {
        -altura_m
    };
    puxar::puxar(m, face, s, None).expect("puxa");
}

/// Um disco de `raio_mm` e `lados` lados no plano z = 0, com o centro na origem, puxado `altura_mm` para cima.
fn disco_mm(m: &mut ModeloLivre, raio_mm: f64, lados: usize, altura_mm: f64) {
    let d = desenho::desenhar_circulo(
        m,
        None,
        pm(0.0, 0.0, 0.0),
        DVec3::Z,
        DVec3::X,
        raio_mm / 1000.0,
        lados,
        None,
    )
    .expect("círculo");
    puxa_para_cima(m, d.faces[0], altura_mm / 1000.0);
}

/// O disco da peça redonda da 5b: raio 400 mm, 24 lados, 18 mm de altura.
fn disco_da_peca() -> ModeloLivre {
    let mut m = ModeloLivre::novo();
    disco_mm(&mut m, 400.0, 24, 18.0);
    m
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

/// Contorno fechado por linhas no plano z = 0, em mm (como o L de `virar_chapa_recorte.rs`).
fn contorno_por_linhas(m: &mut ModeloLivre, pts_mm: &[(f64, f64)]) {
    for (i, &(ax, ay)) in pts_mm.iter().enumerate() {
        let (bx, by) = pts_mm[(i + 1) % pts_mm.len()];
        desenho::desenhar_linha(m, None, pm(ax, ay, 0.0), pm(bx, by, 0.0), None)
            .expect("linha do contorno");
    }
}

/// A face de normal mais para cima.
fn face_de_cima(m: &ModeloLivre) -> u32 {
    let md = m.modelo();
    md.faces
        .keys()
        .copied()
        .max_by(|a, b| md.normal(*a).z.total_cmp(&md.normal(*b).z))
        .expect("uma face")
}

/// Pinta todas as faces do modelo com o material `mat` do projeto.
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

/// Uma chapa do projeto de 18 mm (inventada), com ou sem veio.
fn material_chapa(nome: &str, tem_veio: bool) -> Material {
    Material {
        nome: nome.into(),
        codigo: nome.into(),
        revisao: 1,
        codigos_externos: Default::default(),
        tipo: TipoMaterial::Chapa {
            espessura: Medida::de_decimos(180),
            comprimento: Medida::de_decimos(27500),
            largura: Medida::de_decimos(18500),
            tem_veio,
            refilo: Medida::ZERO,
        },
        cor: Some([10, 20, 30]),
        textura: None,
        aparencia: None,
    }
}

/// Um projeto com duas chapas de 18 mm: a primeira com veio, a segunda sem.
fn projeto_com_dois_materiais() -> (Projeto, Id<Material>, Id<Material>) {
    let mut p = Projeto::novo("Teste");
    let (ids, _) = p
        .transacao("materiais", |tx| {
            let com_veio = tx.inserir(material_chapa("MDF 18 com veio", true));
            let sem_veio = tx.inserir(material_chapa("MDF 18 sem veio", false));
            Ok((com_veio, sem_veio))
        })
        .expect("materiais");
    (p, ids.0, ids.1)
}

/// A sessão do projeto `p` com o objeto livre `m` (identidade). Devolve a sessão e o id do objeto.
fn sessao_com(mut p: Projeto, m: &ModeloLivre) -> (Sessao, Id<ObjetoLivre>) {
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

/// A conversão do objeto `id`, sem catálogo.
fn preparar(s: &Sessao, id: Id<ObjetoLivre>) -> Conversao {
    s.preparar_virar_chapa(id, None).expect("prepara")
}

/// A chapa da linha `i` da conversão, que tem de ter chapa.
fn chapa_da_linha(conv: &Conversao, i: usize) -> ChapaSugerida {
    conv.linhas()[i].chapa.clone().expect("a linha tem chapa")
}

/// Os recortes da chapa (só os `Usinagem::Recorte`), na ordem.
fn contornos(usinagens: &[Usinagem]) -> Vec<Vec<Ponto2>> {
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

/// Os vértices dos arcos: os pontos de todos os recortes que não são os cantos do quadrado de 800 × 800 mm. Sem
/// repetição (os pontos em que dois cantos se encostam contam uma vez).
fn vertices_da_curva(usinagens: &[Usinagem]) -> BTreeSet<(i32, i32)> {
    let cantos = [(0, 0), (800_000, 0), (800_000, 800_000), (0, 800_000)];
    contornos(usinagens)
        .iter()
        .flatten()
        .map(|p| (p.x.um(), p.y.um()))
        .filter(|p| !cantos.contains(p))
        .collect()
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

/// Os erros de `chapas::verificar` que o projeto tem depois de virar a peça `m` (pelo texto do nível).
fn erros_ao_virar(m: &ModeloLivre) -> Vec<String> {
    let (mut s, id) = sessao_com(Projeto::novo("Teste"), m);
    let conv = preparar(&s, id);
    s.virar_chapa(&conv, DestinoDaConversao::MovelNovo, None)
        .expect("converte");
    chapas::verificar(s.projeto())
        .iter()
        .filter(|a| format!("{:?}", a.nivel) == "Erro")
        .map(|a| format!("{a:?}"))
        .collect()
}

/// O projeto em texto, para o desfazer comparar byte a byte.
fn texto_do_projeto(s: &Sessao) -> String {
    serde_json::to_string(s.projeto()).expect("projeto em texto")
}

#[test]
fn a_linha_nasce_arredondada_com_800_por_800_e_quatro_recortes() {
    let (s, id) = sessao_com(Projeto::novo("Teste"), &disco_da_peca());
    let conv = preparar(&s, id);
    assert_eq!(conv.linhas().len(), 1, "um disco, uma linha");
    assert_eq!(conv.linhas()[0].arredondar, Some(true));
    let chapa = chapa_da_linha(&conv, 0);
    assert_eq!(chapa.comprimento, Medida::de_um(800_000));
    assert_eq!(chapa.largura, Medida::de_um(800_000));
    assert_eq!(chapa.usinagens.len(), 4, "um recorte por canto");
    assert!(!chapa.curva_em_lados_retos, "o arco é de círculo");
}

#[test]
fn arredondar_falso_da_a_facetada_com_24_vertices_e_area_do_24_lados() {
    let (s, id) = sessao_com(Projeto::novo("Teste"), &disco_da_peca());
    let mut conv = preparar(&s, id);
    assert!(conv.arredondar(0, false), "troca para a facetada");
    let chapa = chapa_da_linha(&conv, 0);
    assert_eq!(chapa.comprimento, Medida::de_um(800_000));
    assert_eq!(chapa.largura, Medida::de_um(800_000));
    assert_eq!(contornos(&chapa.usinagens).len(), 4, "um recorte por canto");
    // Os 24 lados: 24 vértices distintos fora dos cantos do quadrado.
    assert_eq!(
        vertices_da_curva(&chapa.usinagens).len(),
        24,
        "a facetada tem 24 vértices: {:?}",
        vertices_da_curva(&chapa.usinagens)
    );
    // A área da peça é o quadrado menos as sobras dos cantos: a do polígono de 24 lados, com folga de 0,001%.
    let sobra_mm2: f64 = contornos(&chapa.usinagens)
        .iter()
        .map(|r| dobro_da_area_um2(r) as f64 / 2.0 / MM2_EM_UM2 as f64)
        .sum();
    let area_mm2 = 800.0 * 800.0 - sobra_mm2;
    let esperada = 12.0 * 400.0 * 400.0 * (std::f64::consts::PI / 12.0).sin();
    assert!(
        (area_mm2 - esperada).abs() <= esperada * 1e-5,
        "área {area_mm2} mm², polígono de 24 lados {esperada} mm²"
    );
}

#[test]
fn arredondar_verdadeiro_volta_igual_a_inicial_e_repetir_ou_indice_invalido_devolve_falso() {
    let (s, id) = sessao_com(Projeto::novo("Teste"), &disco_da_peca());
    let mut conv = preparar(&s, id);
    let inicial = chapa_da_linha(&conv, 0);
    assert!(conv.arredondar(0, false));
    assert_eq!(
        vertices_da_curva(&chapa_da_linha(&conv, 0).usinagens).len(),
        24,
        "a facetada traz os recortes dela, com 24 vértices"
    );
    assert!(!conv.arredondar(0, false), "repetir o mesmo valor");
    assert!(conv.arredondar(0, true), "volta para a arredondada");
    assert_eq!(
        chapa_da_linha(&conv, 0),
        inicial,
        "ida e volta: a chapa é igual à inicial"
    );
    assert!(!conv.arredondar(0, true), "já é a arredondada");
    assert!(!conv.arredondar(7, false), "índice inválido");
}

#[test]
fn peca_retangular_e_l_nao_tem_versao_arredondada() {
    let mut retangular = ModeloLivre::novo();
    let base = retangulo_mm(&mut retangular, 0.0, 600.0, 0.0, 400.0, 0.0);
    puxa_para_cima(&mut retangular, base, 0.018);
    let mut em_l = ModeloLivre::novo();
    contorno_por_linhas(
        &mut em_l,
        &[
            (0.0, 0.0),
            (600.0, 0.0),
            (600.0, 250.0),
            (400.0, 250.0),
            (400.0, 400.0),
            (0.0, 400.0),
        ],
    );
    let base_l = face_de_cima(&em_l);
    puxa_para_cima(&mut em_l, base_l, 0.018);
    for (nome, m) in [("retangular", &retangular), ("L", &em_l)] {
        let (s, id) = sessao_com(Projeto::novo("Teste"), m);
        let mut conv = preparar(&s, id);
        assert_eq!(conv.linhas()[0].arredondar, None, "{nome}: sem arco");
        assert!(!conv.arredondar(0, false), "{nome}: não troca");
        assert!(!conv.arredondar(0, true), "{nome}: não troca");
    }
}

#[test]
fn veio_girado_e_material_continuam_e_trocar_o_material_mantem_a_versao_em_uso() {
    let (p, com_veio, sem_veio) = projeto_com_dois_materiais();
    let mut m = disco_da_peca();
    pinta_tudo(&mut m, com_veio);
    let (s, id) = sessao_com(p, &m);
    let mut conv = preparar(&s, id);
    let veio_antes = chapa_da_linha(&conv, 0).veio;
    assert_ne!(veio_antes, Veio::Indiferente, "a chapa com veio tem veio");
    assert!(conv.girar_veio(0), "gira o veio");
    let girado = chapa_da_linha(&conv, 0).veio;
    assert_ne!(girado, veio_antes);
    assert!(conv.arredondar(0, false), "troca para a facetada");
    let chapa = chapa_da_linha(&conv, 0);
    assert_eq!(chapa.veio, girado, "o veio girado continua");
    assert_eq!(chapa.espessura, Medida::de_decimos(180), "espessura igual");
    assert_eq!(chapa.material, MaterialDaLinha::DoProjeto(com_veio));
    assert_eq!(vertices_da_curva(&chapa.usinagens).len(), 24, "facetada");
    // Trocar o material depois mantém a versão em uso (a facetada).
    assert!(conv.trocar_material(
        s.projeto(),
        None,
        0,
        Some(&OrigemDaOpcao::Projeto(sem_veio))
    ));
    let trocada = chapa_da_linha(&conv, 0);
    assert_eq!(trocada.material, MaterialDaLinha::DoProjeto(sem_veio));
    assert_eq!(
        vertices_da_curva(&trocada.usinagens).len(),
        24,
        "a versão em uso continua facetada"
    );
    assert_eq!(conv.linhas()[0].arredondar, Some(false));
}

#[test]
fn gravar_o_disco_arredondado_grava_800_por_800_sem_erro_de_chapa() {
    let m = disco_da_peca();
    let (mut s, id) = sessao_com(Projeto::novo("Teste"), &m);
    let conv = preparar(&s, id);
    let r = s
        .virar_chapa(&conv, DestinoDaConversao::MovelNovo, None)
        .expect("converte");
    let gravada = s
        .projeto()
        .chapas()
        .obter(r.chapas[0])
        .expect("chapa gravada");
    assert_eq!(gravada.comprimento, Medida::de_um(800_000));
    assert_eq!(gravada.largura, Medida::de_um(800_000));
    assert_eq!(
        erros_ao_virar(&m),
        Vec::<String>::new(),
        "chapas::verificar sem erro"
    );
}

#[test]
fn gravar_o_disco_com_furo_de_35_no_centro_nao_tem_ch003() {
    let mut m = disco_da_peca();
    // Furo de face de 35 mm no centro, no topo do disco (z = 18 mm), puxado para dentro: atravessa.
    let d = desenho::desenhar_circulo(
        &mut m,
        None,
        pm(0.0, 0.0, 18.0),
        DVec3::Z,
        DVec3::X,
        17.5 / 1000.0,
        24,
        None,
    )
    .expect("furo");
    puxa_para_cima(&mut m, d.faces[0], -18.0 / 1000.0);
    let erros = erros_ao_virar(&m);
    assert!(erros.is_empty(), "sem CH003 nem outro erro: {erros:?}");
    let (s, id) = sessao_com(Projeto::novo("Teste"), &m);
    let conv = preparar(&s, id);
    assert_eq!(
        chapa_da_linha(&conv, 0).usinagens.len(),
        5,
        "4 cantos e o furo"
    );
}

#[test]
fn desfazer_traz_o_disco_de_volta_byte_a_byte() {
    let (mut s, id) = sessao_com(Projeto::novo("Teste"), &disco_da_peca());
    let antes = texto_do_projeto(&s);
    let conv = preparar(&s, id);
    s.virar_chapa(&conv, DestinoDaConversao::MovelNovo, None)
        .expect("converte");
    assert_eq!(s.desfazer().as_deref(), Some("Virar chapa"));
    assert_eq!(texto_do_projeto(&s), antes, "o desenho volta igual");
}

/// Os quatro recortes do tampo arredondado são os da peça A da prova: um por canto de 800 × 800 mm, com o canto da
/// chapa e 55 pontos do arco (raio 400 mm em volta do centro, 0,002 mm de folga). Cada recorte encosta em dois pontos
/// médios dos lados. A ordem dos recortes e o ponto de partida de cada contorno não importam: cada canto acha o seu.
#[test]
fn os_quatro_recortes_do_tampo_arredondado_sao_os_arcos_de_raio_400() {
    let (s, id) = sessao_com(Projeto::novo("Teste"), &disco_da_peca());
    let conv = preparar(&s, id);
    let chapa = chapa_da_linha(&conv, 0);
    let recortes: Vec<Vec<(i64, i64)>> = contornos(&chapa.usinagens)
        .iter()
        .map(|c| {
            c.iter()
                .map(|p| (i64::from(p.x.um()), i64::from(p.y.um())))
                .collect()
        })
        .collect();
    assert_eq!(recortes.len(), 4, "um recorte por canto");

    let cantos: [(i64, i64); 4] = [(0, 0), (800_000, 0), (800_000, 800_000), (0, 800_000)];
    // O recorte do canto k encosta em `medios[k]` e em `medios[k - 1]`, os pontos médios dos lados vizinhos.
    let medios: [(i64, i64); 4] = [
        (400_000, 0),
        (800_000, 400_000),
        (400_000, 800_000),
        (0, 400_000),
    ];
    let centro = (400_000.0_f64, 400_000.0_f64);

    for (k, canto) in cantos.iter().enumerate() {
        let achados: Vec<&Vec<(i64, i64)>> =
            recortes.iter().filter(|r| r.contains(canto)).collect();
        assert_eq!(achados.len(), 1, "um só recorte tem o canto {canto:?}");
        let pontos = achados[0];
        assert_eq!(
            pontos.len(),
            56,
            "canto mais 55 pontos do arco, em {canto:?}"
        );
        let arco: Vec<&(i64, i64)> = pontos.iter().filter(|p| *p != canto).collect();
        assert_eq!(arco.len(), 55, "55 pontos do arco, em {canto:?}");
        for (x, y) in arco {
            let d = (*x as f64 - centro.0).hypot(*y as f64 - centro.1);
            // Em µm, a mesma regra de `confere_disco_800` (modelo_livre/tests/placa.rs): folga de 2 µm. Sobre a borda
            // da chapa, o `recortes_da_placa` encosta na borda o que está a até 20 µm dela; então, para fora, a folga
            // é de 20 µm + 2 µm. Ex.: (402327, 800000) fica a 400,0068 mm do centro.
            let sobre_a_borda = *x == 0 || *x == 800_000 || *y == 0 || *y == 800_000;
            let (para_dentro, para_fora) = if sobre_a_borda {
                (2.0, 22.0)
            } else {
                (2.0, 2.0)
            };
            assert!(
                d >= 400_000.0 - para_dentro && d <= 400_000.0 + para_fora,
                "ponto ({x}, {y}) a {d} µm do centro, em {canto:?}"
            );
        }
        for m in [medios[k], medios[(k + 3) % 4]] {
            assert!(
                pontos.contains(&m),
                "encontro {m:?} no recorte de {canto:?}"
            );
        }
    }
}
