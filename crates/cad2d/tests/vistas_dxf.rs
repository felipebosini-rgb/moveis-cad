//! A vista em DXF: camadas nomeadas com cor e tipo de linha, em mm, e a ida e volta pelo leitor
//! do próprio programa (o que se grava é o que se lê).

mod comum_vistas;

use std::collections::BTreeMap;

use cad2d::dxf::ler_dxf;
use cad2d::vistas::{
    Escopo, Olhar, ParametrosVista, Vista, gerar_corte, gerar_detalhe_do_movel, gerar_elevacao,
    gerar_planta, para_dxf,
};
use comum_vistas::*;
use modelo::{
    Documento2D, Entidade2D, Forma2D, LadoPorta, LadoReferencia, PontoPlanta, Projeto,
    TipoAbertura, Transformacao,
};

fn r(x: f64) -> i64 {
    (x * 1000.0).round() as i64
}

/// Uma assinatura de cada entidade do modelo: camada, forma e a geometria em micrômetros. A
/// ordem não importa (a leitura pode reordenar), então é um multiconjunto.
fn assinaturas(doc: &Documento2D) -> BTreeMap<String, usize> {
    let mut m: BTreeMap<String, usize> = BTreeMap::new();
    for e in &doc.modelo {
        let g = match &e.forma {
            Forma2D::Linha(l) => {
                // A linha não tem sentido: ordena as pontas.
                let mut p = [(r(l.inicio.x), r(l.inicio.y)), (r(l.fim.x), r(l.fim.y))];
                p.sort_unstable();
                format!("linha {p:?}")
            }
            Forma2D::Polilinha(p) => {
                let v: Vec<(i64, i64)> = p.vertices.iter().map(|v| (r(v.x), r(v.y))).collect();
                format!("polilinha fechada={} {v:?}", p.fechada)
            }
            Forma2D::Arco(a) => format!(
                "arco {:?} r={} {} {}",
                (r(a.centro.x), r(a.centro.y)),
                r(a.raio),
                r(a.angulo_inicio),
                r(a.angulo_fim)
            ),
            Forma2D::Texto(t) => format!(
                "texto {:?} h={} {:?}",
                (r(t.posicao.x), r(t.posicao.y)),
                r(t.altura),
                t.valor
            ),
            Forma2D::Hachura(h) => format!(
                "hachura solida={} contornos={} {}",
                h.solida,
                h.contornos.len(),
                h.nome_padrao
            ),
            Forma2D::Cota(c) => format!(
                "cota {:?} {:?} {:?} {:?} medida={}",
                c.tipo,
                (r(c.ponto13.x), r(c.ponto13.y)),
                (r(c.ponto14.x), r(c.ponto14.y)),
                (r(c.ponto_definicao.x), r(c.ponto_definicao.y)),
                r(c.medida)
            ),
            outra => format!("{outra:?}").chars().take(30).collect(),
        };
        *m.entry(format!("{} | {g}", e.comuns.camada)).or_default() += 1;
    }
    m
}

fn ida_e_volta(v: &Vista) -> Documento2D {
    let g = para_dxf(v).expect("gravar o DXF");
    assert!(g.avisos.is_empty(), "avisos do gravador: {:?}", g.avisos);
    // O DXF R2000 é gravado em ANSI_1252 (não é UTF-8): só se procura a versão.
    let texto = String::from_utf8_lossy(&g.bytes);
    assert!(texto.contains("AC1015"), "R2000");
    let lido = ler_dxf(&g.bytes).expect("ler o DXF gravado");
    assert!(
        lido.avisos.is_empty(),
        "avisos da leitura: {:?}",
        lido.avisos
    );
    lido.documento
}

fn confere(v: &Vista) {
    let lido = ida_e_volta(v);
    // Unidade: milímetros.
    assert_eq!(lido.unidade, 4);
    assert_eq!(v.documento.unidade, 4);
    // Camadas: os nomes, as cores e os tipos de linha das camadas das vistas.
    for c in &v.documento.camadas {
        let l = lido
            .camadas
            .iter()
            .find(|x| x.nome.eq_ignore_ascii_case(&c.nome))
            .unwrap_or_else(|| panic!("a camada {} sumiu", c.nome));
        assert_eq!(l.cor, c.cor, "cor de {}", c.nome);
        assert_eq!(l.tipo_linha, c.tipo_linha, "tipo de linha de {}", c.nome);
    }
    assert_eq!(lido.escala_tipos_linha, v.documento.escala_tipos_linha);
    // As entidades: as mesmas, camada por camada, com a mesma geometria.
    let (antes, depois) = (assinaturas(&v.documento), assinaturas(&lido));
    assert_eq!(antes, depois);
    // Nenhuma ligação a objeto do projeto sobrevive (o DXF não tem como guardá-la).
    for e in &lido.modelo {
        if let Forma2D::Cota(c) = &e.forma {
            assert!(c.ligacoes.iter().all(|l| l.objeto.is_none()));
            assert!(!c.nome_bloco.is_empty(), "a cota lida tem o bloco dela");
        }
    }
    // Um bloco `*D` por cota, com o desenho dentro.
    let cotas = v.cotas;
    let blocos_d = lido
        .blocos
        .iter()
        .filter(|b| b.nome.starts_with("*D") && !b.entidades.is_empty())
        .count();
    assert_eq!(blocos_d, cotas);
}

fn projeto_exemplo() -> (
    Projeto,
    modelo::Id<modelo::Ambiente>,
    modelo::Id<modelo::Parede>,
    modelo::Id<modelo::Movel>,
) {
    let mut p = Projeto::novo("t");
    let amb = ambiente(&mut p, "Cozinha", None);
    let ps = sala(&mut p, amb, 4000.0, 3000.0, 150.0);
    parede(
        &mut p,
        amb,
        (2000.0, 0.0),
        (2000.0, 1500.0),
        100.0,
        LadoReferencia::Centro,
    );
    abertura(
        &mut p,
        ps[0],
        TipoAbertura::Porta,
        400.0,
        900.0,
        sentido(LadoPorta::Esquerda, true),
    );
    abertura(&mut p, ps[0], TipoAbertura::Janela, 2400.0, 1200.0, None);
    abertura(&mut p, ps[1], TipoAbertura::Vao, 700.0, 800.0, None);
    let m = movel(
        &mut p,
        amb,
        "Balcão",
        Transformacao::rotacao_z(180.0).com_translacao(1500.0, 750.0, 0.0),
        (1200.0, 600.0, 900.0),
    );
    encostar(&mut p, m, ps[0]);
    movel_em(&mut p, amb, "Aéreo", 2600.0, 1800.0, (900.0, 350.0, 700.0));
    (p, amb, ps[0], m)
}

#[test]
fn planta_em_dxf_volta_igual_pelo_leitor_do_programa() {
    let (p, amb, _, _) = projeto_exemplo();
    let v = gerar_planta(&p, Escopo::Ambiente(amb), &ParametrosVista::default());
    assert!(v.cotas > 20);
    confere(&v);
}

#[test]
fn elevacao_corte_e_detalhe_em_dxf_voltam_iguais() {
    let (p, amb, sul, m) = projeto_exemplo();
    let par = ParametrosVista::default();
    confere(&gerar_elevacao(&p, sul, Olhar::ParaDireita, &par));
    confere(&gerar_corte(
        &p,
        Escopo::Ambiente(amb),
        PontoPlanta::novo(-300.0, 1000.0),
        PontoPlanta::novo(4300.0, 1000.0),
        Olhar::ParaEsquerda,
        &par,
    ));
    confere(&gerar_detalhe_do_movel(&p, m, &par));
}

#[test]
fn dxf_tem_as_camadas_com_nome_cor_e_tipo_de_linha_por_camada() {
    let (p, amb, _, _) = projeto_exemplo();
    let v = gerar_planta(&p, Escopo::Ambiente(amb), &ParametrosVista::default());
    let lido = ida_e_volta(&v);
    let camada = |n: &str| {
        lido.camadas
            .iter()
            .find(|c| c.nome == n)
            .unwrap_or_else(|| panic!("camada {n}"))
    };
    // Convenção do Axiordos: nome, cor ACI e tipo de linha de cada camada.
    for (nome, cor, tipo) in [
        ("AX-PAREDE", 7, "Continuous"),
        ("AX-PAREDE-DEMOLIR", 2, "DASHED"),
        ("AX-PAREDE-CONSTRUIR", 1, "Continuous"),
        ("AX-HACHURA", 8, "Continuous"),
        ("AX-ABERTURA", 4, "Continuous"),
        ("AX-MOVEL", 5, "Continuous"),
        ("AX-MOVEL-ACIMA", 5, "DASHED"),
        ("AX-COTA", 3, "Continuous"),
        ("AX-TEXTO", 7, "Continuous"),
        ("AX-EIXO", 1, "CENTER"),
    ] {
        let c = camada(nome);
        assert_eq!((c.cor, c.tipo_linha.as_str()), (cor, tipo), "{nome}");
    }
    // Os tipos de linha usados existem na tabela de tipos do DXF.
    for t in ["DASHED", "CENTER"] {
        assert!(lido.tipos_linha.iter().any(|x| x.nome == t), "{t}");
    }
    // Tudo o que foi desenhado está numa camada AX-.
    for e in &lido.modelo {
        assert!(e.comuns.camada.starts_with("AX-"), "{}", e.comuns.camada);
    }
}

#[test]
fn gravar_de_novo_o_documento_lido_da_os_mesmos_numeros() {
    let (p, amb, _, _) = projeto_exemplo();
    let v = gerar_planta(&p, Escopo::Ambiente(amb), &ParametrosVista::default());
    let lido = ida_e_volta(&v);
    let nova = Vista {
        documento: lido.clone(),
        ..v.clone()
    };
    let de_novo = ida_e_volta(&nova);
    assert_eq!(assinaturas(&lido), assinaturas(&de_novo));
    let _: Option<&Entidade2D> = de_novo.modelo.first();
}
