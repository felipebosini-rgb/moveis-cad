//! Painel do modo de edição do modelo livre (PR 2A, item 4): o que está escolhido e as medidas. Contas puras, sem
//! janela: a sessão entrega os alvos do objeto e a escolha, e o painel de Slint mostra as linhas que saem daqui.
//!
//! - **Uma aresta**: o comprimento.
//! - **Uma face**: a área em m², com os furos descontados. Se a face é um retângulo (quatro cantos de ângulo reto e
//!   sem furo), também os dois lados. Com furo, a área vem com essa nota e não há lados.
//! - **Uma ponta**: X, Y e Z no sistema do objeto, em mm.
//! - **Uma peça** (instância de componente): as medidas da caixa que a envolve (largura, profundidade, altura), em mm.
//! - **Vários do mesmo tipo**: a contagem no título e a soma (comprimento total ou área total). Pontas e peças só
//!   têm a contagem.
//! - **Tipos misturados**: a contagem por tipo.
//! - **Nada escolhido**: uma frase curta do que fazer.
//!
//! Os números saem por `medida::formatar_mm` (vírgula decimal, "1200 mm") e, para área, com duas casas em m².

use std::collections::BTreeSet;

use modelo_livre::alvos::{AlvoFace, AlvosLivres};
use modelo_livre::unidades::metros_para_mm;
use modelo_livre::{AlvoRef, DVec3};

use crate::medida::formatar_mm;
use crate::sessao::grupos_livres::{grupos_da_escolha, tudo_dos_grupos};

/// O painel do modo: o título (o que está escolhido), as linhas de medida (rótulo e valor) e a dica do que fazer.
#[derive(Clone, Debug, PartialEq)]
pub struct PainelDaEscolha {
    pub titulo: String,
    pub linhas: Vec<(String, String)>,
    pub dica: String,
    /// O grupo do usuário que a escolha toca, se toca algum (ver `LinhaDoGrupo`).
    pub grupo: Option<LinhaDoGrupo>,
    /// A escolha tem o que o Agrupar junta: algo que não é só instância, e não é exatamente um grupo inteiro.
    pub pode_agrupar: bool,
    /// A escolha é um `Grupo` só e nenhum grupo está aberto: dá para abrir (duplo clique ou o botão Abrir, G4b).
    pub pode_abrir_grupo: bool,
    /// Com um grupo aberto, a linha dele: "Grupo aberto: 2 peças" (singular "1 peça"). `None` sem grupo aberto.
    pub aberto: Option<String>,
}

/// A linha do grupo do usuário no painel: o texto ("Grupo: 2 peças", "Na escolha: 2 grupos") e se dá para escolher o
/// grupo todo (algum grupo da escolha não está inteiro nela).
#[derive(Clone, Debug, PartialEq)]
pub struct LinhaDoGrupo {
    pub texto: String,
    pub pode_escolher_todo: bool,
}

/// Área em m², com duas casas e vírgula decimal ("0,36 m²").
pub fn formatar_m2(m2: f64) -> String {
    format!("{m2:.2} m²").replace('.', ",")
}

pub(crate) fn plural(n: usize, um: &str, varios: &str) -> String {
    if n == 1 {
        format!("1 {um}")
    } else {
        format!("{n} {varios}")
    }
}

/// Resumo do que está escolhido, em português simples ("Escolhido: 1 face", "Escolhido: 3 faces, 4 arestas").
pub fn resumo_da_escolha(escolhidos: &BTreeSet<AlvoRef>) -> String {
    let (mut grupos, mut faces, mut arestas, mut pontas, mut pecas) = (0, 0, 0, 0, 0);
    for a in escolhidos {
        match a {
            AlvoRef::Face(_) => faces += 1,
            AlvoRef::Aresta(_) => arestas += 1,
            AlvoRef::Vertice(_) => pontas += 1,
            AlvoRef::Instancia(_) => pecas += 1,
            AlvoRef::Grupo(_) => grupos += 1,
        }
    }
    let mut partes = Vec::new();
    // Os grupos vêm primeiro: "Escolhido: 2 grupos, 1 face".
    if grupos > 0 {
        partes.push(plural(grupos, "grupo", "grupos"));
    }
    if faces > 0 {
        partes.push(plural(faces, "face", "faces"));
    }
    if arestas > 0 {
        partes.push(plural(arestas, "aresta", "arestas"));
    }
    if pontas > 0 {
        partes.push(plural(pontas, "ponta", "pontas"));
    }
    if pecas > 0 {
        partes.push(plural(pecas, "peça", "peças"));
    }
    if partes.is_empty() {
        "Nada escolhido".to_owned()
    } else {
        format!("Escolhido: {}", partes.join(", "))
    }
}

/// Área de um contorno plano (fórmula de Newell), em unidades do contorno ao quadrado.
fn area_do_contorno(pontos: &[DVec3]) -> f64 {
    let mut n = DVec3::ZERO;
    for i in 0..pontos.len() {
        n += pontos[i].cross(pontos[(i + 1) % pontos.len()]);
    }
    n.length() * 0.5
}

/// Os cantos do contorno externo da face, em metros, se a face não tem furo e é um retângulo. Sem furo quer dizer que
/// a área que o núcleo dá (com os furos descontados) é a do contorno externo. O retângulo tem quatro cantos com
/// ângulo reto entre lados de comprimento não nulo.
pub fn retangulo_da_face(face: &AlvoFace, alvos: &AlvosLivres) -> Option<(f64, f64)> {
    let pontos: Vec<DVec3> = face
        .contorno
        .iter()
        .map(|id| alvos.vertice(*id).map(|v| v.ponto))
        .collect::<Option<_>>()?;
    if pontos.len() != 4 {
        return None;
    }
    let area_externa = area_do_contorno(&pontos);
    if area_externa <= 0.0 || (face.area_m2 - area_externa).abs() > 1e-9 * area_externa.max(1.0) {
        return None;
    }
    for i in 0..4 {
        let (p0, p1, p2) = (pontos[i], pontos[(i + 1) % 4], pontos[(i + 2) % 4]);
        let (e1, e2) = (p1 - p0, p2 - p1);
        let (c1, c2) = (e1.length(), e2.length());
        if c1 <= 0.0 || c2 <= 0.0 || e1.dot(e2).abs() > 1e-9 * c1 * c2 {
            return None;
        }
    }
    Some((
        (pontos[1] - pontos[0]).length(),
        (pontos[2] - pontos[1]).length(),
    ))
}

/// Comprimento de uma aresta, em mm.
fn comprimento_mm(a: DVec3, b: DVec3) -> f64 {
    metros_para_mm((b - a).length())
}

fn mm3(p: DVec3) -> [f64; 3] {
    [p.x, p.y, p.z].map(metros_para_mm)
}

/// O grupo do usuário da escolha e se ela tem o que o Agrupar junta. Sem grupo na escolha, o primeiro é `None`.
fn grupo_e_agrupar(
    alvos: &AlvosLivres,
    escolhidos: &BTreeSet<AlvoRef>,
) -> (Option<LinhaDoGrupo>, bool) {
    // Sem alvo que seja peça ou linha, nem grupo no modelo, nem grupo na escolha: só conta o que não é instância.
    let tem_algo_que_junta = escolhidos
        .iter()
        .any(|a| !matches!(a, AlvoRef::Instancia(_)));
    if alvos.grupos.vazia() {
        return (None, tem_algo_que_junta);
    }
    let grupos = grupos_da_escolha(alvos, escolhidos);
    if grupos.is_empty() {
        return (None, tem_algo_que_junta);
    }
    let tudo = tudo_dos_grupos(alvos, &grupos);
    // `Grupo(p)` na escolha vale como p inteiro: o que p tem visível conta como escolhido.
    let mut cobertos = escolhidos.clone();
    for a in escolhidos {
        if let AlvoRef::Grupo(p) = a {
            cobertos.extend(tudo.get(p).into_iter().flatten().copied());
        }
    }
    // Exatamente um grupo inteiro e nada mais: agrupar não tem o que juntar. Toda a escolha é desse grupo, e tudo o que
    // ele tem visível está nela (arestas e pontas dele podem estar junto).
    let inteiro = grupos.len() == 1
        && escolhidos
            .iter()
            .all(|a| alvos.grupo_de_cima(*a).is_some_and(|g| grupos.contains(&g)))
        && tudo.values().all(|t| t.is_subset(&cobertos));
    let pode_agrupar = tem_algo_que_junta && !inteiro;
    let texto = match grupos.iter().copied().next() {
        Some(p)
            if grupos.len() == 1
                && escolhidos
                    .iter()
                    .all(|a| alvos.grupo_de_cima(*a) == Some(p)) =>
        {
            let pecas = alvos.grupos.grupo(p).map_or(0, |g| g.numero_de_pecas());
            format!("Grupo: {}", plural(pecas, "peça", "peças"))
        }
        _ => format!("Na escolha: {}", plural(grupos.len(), "grupo", "grupos")),
    };
    let pode_escolher_todo = tudo.values().any(|t| !t.is_subset(&cobertos));
    (
        Some(LinhaDoGrupo {
            texto,
            pode_escolher_todo,
        }),
        pode_agrupar,
    )
}

/// O painel do modo para a escolha dada, sobre os alvos do objeto em edição, e o grupo aberto (`aberto`, G4b). Só lê:
/// não muda nada. Com grupo aberto, a linha do grupo e o Agrupar saem: o que se faz é dentro do grupo.
pub fn painel(
    alvos: &AlvosLivres,
    escolhidos: &BTreeSet<AlvoRef>,
    aberto: Option<u32>,
) -> PainelDaEscolha {
    let titulo = resumo_da_escolha(escolhidos);
    let (grupo, pode_agrupar) = if aberto.is_some() {
        (None, false)
    } else {
        grupo_e_agrupar(alvos, escolhidos)
    };
    // Só um `Grupo` escolhido, sem grupo aberto: dá para abrir (duplo clique ou o botão Abrir).
    let pode_abrir_grupo = aberto.is_none()
        && escolhidos.len() == 1
        && matches!(escolhidos.iter().next(), Some(AlvoRef::Grupo(_)));
    let aberto_texto = aberto.map(|p| {
        let pecas = alvos.grupos.grupo(p).map_or(0, |g| g.numero_de_pecas());
        format!("Grupo aberto: {}", plural(pecas, "peça", "peças"))
    });
    if escolhidos.is_empty() {
        let dica = if aberto.is_some() {
            "Clique numa peça do grupo. Esc fecha o grupo."
        } else {
            "Clique numa face, aresta ou ponta para ver as medidas."
        };
        return PainelDaEscolha {
            titulo,
            linhas: Vec::new(),
            dica: dica.to_owned(),
            grupo,
            pode_agrupar,
            pode_abrir_grupo,
            aberto: aberto_texto,
        };
    }
    // Com grupo aberto, o Esc que sobra fecha o grupo; sem ele, sai do modo.
    let dica = if aberto.is_some() {
        "Ctrl soma, Shift alterna. Esc limpa a escolha, e de novo fecha o grupo."
    } else if pode_abrir_grupo {
        "Duplo clique abre o grupo. Ctrl soma, Shift alterna. Esc limpa a escolha."
    } else {
        "Ctrl soma, Shift alterna. Esc limpa a escolha, e de novo sai do modo."
    }
    .to_owned();
    let (mut faces, mut arestas, mut pontas, mut pecas) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for a in escolhidos {
        match a {
            AlvoRef::Face(id) => faces.extend(alvos.face(*id)),
            AlvoRef::Aresta(id) => arestas.extend(alvos.aresta(*id)),
            AlvoRef::Vertice(id) => pontas.extend(alvos.vertice(*id)),
            AlvoRef::Instancia(id) => pecas.extend(alvos.instancia(*id)),
            AlvoRef::Grupo(_) => {}
        }
    }
    let tipos = [
        !faces.is_empty(),
        !arestas.is_empty(),
        !pontas.is_empty(),
        !pecas.is_empty(),
    ]
    .iter()
    .filter(|t| **t)
    .count();
    let mut linhas: Vec<(String, String)> = Vec::new();
    // Grupo misturado com outras coisas: a contagem vem antes das medidas.
    let grupos_na_escolha = escolhidos
        .iter()
        .filter(|a| matches!(a, AlvoRef::Grupo(_)))
        .count();
    if grupos_na_escolha > 0 && grupos_na_escolha < escolhidos.len() {
        linhas.push(("Grupos".into(), grupos_na_escolha.to_string()));
    }
    if tipos > 1 {
        // Misturados: a contagem por tipo.
        if !faces.is_empty() {
            linhas.push(("Faces".into(), faces.len().to_string()));
        }
        if !arestas.is_empty() {
            linhas.push(("Arestas".into(), arestas.len().to_string()));
        }
        if !pontas.is_empty() {
            linhas.push(("Pontas".into(), pontas.len().to_string()));
        }
        if !pecas.is_empty() {
            linhas.push(("Peças".into(), pecas.len().to_string()));
        }
        return PainelDaEscolha {
            titulo,
            linhas,
            dica,
            grupo,
            pode_agrupar,
            pode_abrir_grupo,
            aberto: aberto_texto,
        };
    }
    if let [face] = faces.as_slice() {
        linhas.push(("Área".into(), formatar_m2(face.area_m2)));
        let externa = {
            let pontos: Option<Vec<DVec3>> = face
                .contorno
                .iter()
                .map(|id| alvos.vertice(*id).map(|v| v.ponto))
                .collect();
            pontos.map(|p| area_do_contorno(&p))
        };
        match (retangulo_da_face(face, alvos), externa) {
            (Some((a, b)), _) => linhas.push((
                "Lados".into(),
                format!(
                    "{} × {}",
                    formatar_mm(metros_para_mm(a)),
                    formatar_mm(metros_para_mm(b))
                ),
            )),
            (None, Some(ext)) if face.area_m2 + 1e-12 < ext => {
                linhas.push(("Nota".into(), "tem furo: a área já desconta o furo".into()));
            }
            _ => {}
        }
    } else if faces.len() > 1 {
        let total: f64 = faces.iter().map(|f| f.area_m2).sum();
        linhas.push(("Área total".into(), formatar_m2(total)));
    }
    if let [aresta] = arestas.as_slice() {
        linhas.push((
            "Comprimento".into(),
            formatar_mm(comprimento_mm(aresta.a, aresta.b)),
        ));
    } else if arestas.len() > 1 {
        let total: f64 = arestas.iter().map(|a| (a.b - a.a).length()).sum();
        linhas.push((
            "Comprimento total".into(),
            formatar_mm(metros_para_mm(total)),
        ));
    }
    if let [ponta] = pontas.as_slice() {
        let [x, y, z] = mm3(ponta.ponto);
        linhas.push(("X".into(), formatar_mm(x)));
        linhas.push(("Y".into(), formatar_mm(y)));
        linhas.push(("Z".into(), formatar_mm(z)));
    }
    if let [peca] = pecas.as_slice() {
        let (lo, hi) = peca.caixa;
        let dim = [hi.x - lo.x, hi.y - lo.y, hi.z - lo.z].map(metros_para_mm);
        linhas.push(("Largura".into(), formatar_mm(dim[0])));
        linhas.push(("Profundidade".into(), formatar_mm(dim[1])));
        linhas.push(("Altura".into(), formatar_mm(dim[2])));
    }
    // Um grupo só, sem mais nada: as medidas da caixa de P, como as da peça.
    if let Some(AlvoRef::Grupo(p)) = escolhidos.iter().next().filter(|_| escolhidos.len() == 1)
        && let Some((lo, hi)) = alvos.grupos.grupo(*p).and_then(|g| g.caixa)
    {
        let dim = [hi.x - lo.x, hi.y - lo.y, hi.z - lo.z].map(metros_para_mm);
        linhas.push(("Largura".into(), formatar_mm(dim[0])));
        linhas.push(("Profundidade".into(), formatar_mm(dim[1])));
        linhas.push(("Altura".into(), formatar_mm(dim[2])));
    }
    PainelDaEscolha {
        titulo,
        linhas,
        dica,
        grupo,
        pode_agrupar,
        pode_abrir_grupo,
        aberto: aberto_texto,
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use modelo_livre::alvos::{AlvoAresta, AlvoInstancia, AlvoVertice};

    /// Os testes de antes do grupo aberto (G4b): o painel sem grupo aberto.
    fn painel(a: &AlvosLivres, e: &BTreeSet<AlvoRef>) -> PainelDaEscolha {
        super::painel(a, e, None)
    }

    /// Uma face de contorno dado (ids dos cantos), com a área que o núcleo daria e dois triângulos de apoio.
    fn face(id: u32, contorno: Vec<u32>, area_m2: f64) -> AlvoFace {
        AlvoFace {
            id,
            grupo: None,
            normal: DVec3::Z,
            area_m2,
            triangulos: Vec::new(),
            vertices: contorno.clone(),
            contorno,
        }
    }

    fn aresta(id: u32, a: DVec3, b: DVec3) -> AlvoAresta {
        AlvoAresta {
            id,
            vertices: [0, 1],
            a,
            b,
            soft: false,
            grupo: None,
            curva: None,
        }
    }

    /// Alvos com os vértices 0..4 nos pontos dados, e as faces e arestas dadas.
    fn alvos(pontos: &[DVec3], faces: Vec<AlvoFace>, arestas: Vec<AlvoAresta>) -> AlvosLivres {
        AlvosLivres::montar(
            faces,
            arestas,
            pontos
                .iter()
                .enumerate()
                .map(|(i, p)| AlvoVertice {
                    id: i as u32,
                    ponto: *p,
                    grupo: None,
                })
                .collect(),
            Vec::new(),
        )
    }

    fn escolha(alvos: &[AlvoRef]) -> BTreeSet<AlvoRef> {
        alvos.iter().copied().collect()
    }

    fn linhas(p: &PainelDaEscolha) -> Vec<(&str, &str)> {
        p.linhas
            .iter()
            .map(|(r, v)| (r.as_str(), v.as_str()))
            .collect()
    }

    #[test]
    fn formatacao_de_area_com_virgula_e_duas_casas() {
        assert_eq!(formatar_m2(0.36), "0,36 m²");
        assert_eq!(formatar_m2(1.0), "1,00 m²");
        assert_eq!(formatar_m2(0.127), "0,13 m²");
    }

    #[test]
    fn resumo_da_escolha_conta_por_tipo_e_diz_nada() {
        let e = escolha(&[
            AlvoRef::Face(1),
            AlvoRef::Face(2),
            AlvoRef::Face(3),
            AlvoRef::Aresta(4),
            AlvoRef::Aresta(5),
            AlvoRef::Aresta(6),
            AlvoRef::Aresta(7),
        ]);
        assert_eq!(resumo_da_escolha(&e), "Escolhido: 3 faces, 4 arestas");
        assert_eq!(resumo_da_escolha(&BTreeSet::new()), "Nada escolhido");
    }

    #[test]
    fn aresta_mostra_o_comprimento() {
        let a = alvos(
            &[DVec3::ZERO, DVec3::new(1.0, 0.0, 0.0)],
            vec![],
            vec![aresta(9, DVec3::ZERO, DVec3::new(1.0, 0.0, 0.0))],
        );
        let p = painel(&a, &escolha(&[AlvoRef::Aresta(9)]));
        assert_eq!(p.titulo, "Escolhido: 1 aresta");
        assert_eq!(linhas(&p), vec![("Comprimento", "1000 mm")]);
    }

    #[test]
    fn face_retangular_inclinada_mostra_area_e_os_dois_lados() {
        // Um retângulo de 600 x 300 mm girado 30 graus em torno de Z: o comprimento e a área não mudam com o giro.
        let (c, s) = (30f64.to_radians().cos(), 30f64.to_radians().sin());
        let gira = |x: f64, y: f64| DVec3::new(x * c - y * s, x * s + y * c, 0.0);
        let pontos = [
            gira(0.0, 0.0),
            gira(0.6, 0.0),
            gira(0.6, 0.3),
            gira(0.0, 0.3),
        ];
        let a = alvos(&pontos, vec![face(7, vec![0, 1, 2, 3], 0.18)], vec![]);
        let p = painel(&a, &escolha(&[AlvoRef::Face(7)]));
        assert_eq!(p.titulo, "Escolhido: 1 face");
        assert_eq!(
            linhas(&p),
            vec![("Área", "0,18 m²"), ("Lados", "600 mm × 300 mm")]
        );
    }

    #[test]
    fn losango_nao_e_retangulo_so_mostra_a_area() {
        let pontos = [
            DVec3::new(0.0, 0.0, 0.0),
            DVec3::new(1.0, 0.0, 0.0),
            DVec3::new(1.5, 1.0, 0.0),
            DVec3::new(0.5, 1.0, 0.0),
        ];
        let a = alvos(&pontos, vec![face(7, vec![0, 1, 2, 3], 1.0)], vec![]);
        let p = painel(&a, &escolha(&[AlvoRef::Face(7)]));
        assert_eq!(linhas(&p), vec![("Área", "1,00 m²")]);
    }

    #[test]
    fn face_com_furo_desconta_o_furo_e_nao_mostra_lados() {
        // Contorno externo de 1 m x 1 m; o furo tira 0,25 m²: a área que o núcleo dá é 0,75 m².
        let pontos = [
            DVec3::new(0.0, 0.0, 0.0),
            DVec3::new(1.0, 0.0, 0.0),
            DVec3::new(1.0, 1.0, 0.0),
            DVec3::new(0.0, 1.0, 0.0),
        ];
        let a = alvos(&pontos, vec![face(7, vec![0, 1, 2, 3], 0.75)], vec![]);
        let p = painel(&a, &escolha(&[AlvoRef::Face(7)]));
        assert_eq!(p.linhas[0], ("Área".into(), "0,75 m²".into()));
        assert!(
            p.linhas.iter().all(|(r, _)| r != "Lados"),
            "com furo não há lados: {p:?}"
        );
        assert!(p.linhas.iter().any(|(r, _)| r == "Nota"), "{p:?}");
    }

    #[test]
    fn ponta_mostra_xyz_no_sistema_do_objeto_em_mm() {
        let a = alvos(&[DVec3::new(0.1, 0.2, 0.3)], vec![], vec![]);
        let p = painel(&a, &escolha(&[AlvoRef::Vertice(0)]));
        assert_eq!(p.titulo, "Escolhido: 1 ponta");
        assert_eq!(
            linhas(&p),
            vec![("X", "100 mm"), ("Y", "200 mm"), ("Z", "300 mm")]
        );
    }

    #[test]
    fn peca_mostra_as_medidas_da_caixa() {
        let mut a = alvos(&[], vec![], vec![]);
        a.instancias.push(AlvoInstancia {
            id: 4,
            triangulos: Vec::new(),
            caixa: (DVec3::ZERO, DVec3::new(0.6, 0.5, 0.9)),
            grupo: None,
        });
        let p = painel(&a, &escolha(&[AlvoRef::Instancia(4)]));
        assert_eq!(p.titulo, "Escolhido: 1 peça");
        assert_eq!(
            linhas(&p),
            vec![
                ("Largura", "600 mm"),
                ("Profundidade", "500 mm"),
                ("Altura", "900 mm")
            ]
        );
    }

    #[test]
    fn varias_faces_somam_a_area_e_varias_arestas_o_comprimento() {
        let pontos = [DVec3::ZERO, DVec3::X, DVec3::Y, DVec3::Z];
        let a = alvos(
            &pontos,
            vec![
                face(1, vec![0, 1, 2, 3], 0.5),
                face(2, vec![0, 1, 2, 3], 0.25),
            ],
            vec![
                aresta(5, DVec3::ZERO, DVec3::X),
                aresta(6, DVec3::ZERO, DVec3::new(0.5, 0.0, 0.0)),
            ],
        );
        let p = painel(&a, &escolha(&[AlvoRef::Face(1), AlvoRef::Face(2)]));
        assert_eq!(p.titulo, "Escolhido: 2 faces");
        assert_eq!(linhas(&p), vec![("Área total", "0,75 m²")]);
        let p = painel(&a, &escolha(&[AlvoRef::Aresta(5), AlvoRef::Aresta(6)]));
        assert_eq!(p.titulo, "Escolhido: 2 arestas");
        assert_eq!(linhas(&p), vec![("Comprimento total", "1500 mm")]);
    }

    #[test]
    fn varias_pontas_so_contam_e_misturados_contam_por_tipo() {
        let pontos = [DVec3::ZERO, DVec3::X];
        let a = alvos(
            &pontos,
            vec![face(1, vec![0, 1, 0, 1], 0.1)],
            vec![aresta(5, DVec3::ZERO, DVec3::X)],
        );
        let p = painel(&a, &escolha(&[AlvoRef::Vertice(0), AlvoRef::Vertice(1)]));
        assert_eq!(p.titulo, "Escolhido: 2 pontas");
        assert!(p.linhas.is_empty());
        let p = painel(
            &a,
            &escolha(&[AlvoRef::Face(1), AlvoRef::Aresta(5), AlvoRef::Aresta(5)]),
        );
        assert_eq!(linhas(&p), vec![("Faces", "1"), ("Arestas", "1")]);
    }

    #[test]
    fn nada_escolhido_diz_o_que_fazer() {
        let a = alvos(&[], vec![], vec![]);
        let p = painel(&a, &BTreeSet::new());
        assert_eq!(p.titulo, "Nada escolhido");
        assert!(p.linhas.is_empty());
        assert!(p.dica.starts_with("Clique"), "{}", p.dica);
    }
}
