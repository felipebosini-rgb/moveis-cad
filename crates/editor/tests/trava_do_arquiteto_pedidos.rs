//! Pedidos de simplificação e de redução com o modelo do arquiteto na conjunto (B2b-d, itens 6c e 6d).
//! Cada recusa confere que o número de passos de desfazer não mudou e o projeto ficou igual.
//! Dados inventados.

use editor::{
    DadosDaRemessa, NivelDeReducao, PreviaDeSimplificacao, Sessao, calcular_previa_simplificacao,
};
use importador::Acompanhamento;
use importador::Formato;
use importador::candidatas::Triangulo;
use importador::cena::{Cena, Eixo, Malha, Material, No};
use importador::recursos::SemRecursos;
use modelo::{Id, ObjetoMalha, Recurso, Remessa};

const IDENTIDADE: [f64; 16] = [
    1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
];
const CUBO: &str = "o Cubo\n\
    v 0 0 0\nv 300 0 0\nv 300 300 0\nv 0 300 0\n\
    v 0 0 300\nv 300 0 300\nv 300 300 300\nv 0 300 300\n\
    f 1 2 3 4\nf 5 8 7 6\nf 1 5 6 2\nf 2 6 7 3\nf 3 7 8 4\nf 4 8 5 1\n";
const CAIXA: &str = "o Caixa\n\
    v 0 0 0\nv 100 0 0\nv 100 100 0\nv 0 100 0\n\
    v 0 0 100\nv 100 0 100\nv 100 100 100\nv 0 100 100\n\
    f 1 2 3 4\nf 5 8 7 6\nf 1 5 6 2\nf 2 6 7 3\nf 3 7 8 4\nf 4 8 5 1\n";

fn dados() -> DadosDaRemessa {
    DadosDaRemessa {
        data: "2026-12-31".into(),
        de_quem: "Escritório Exemplo".into(),
        observacao: String::new(),
    }
}

/// Uma sessão com a remessa do arquiteto (a referência). Volta a remessa e a malha.
fn sessao_com_referencia() -> (Sessao, Id<Remessa>, Id<ObjetoMalha>) {
    let mut s = Sessao::nova();
    let imp = s
        .preparar_importacao(CUBO.as_bytes(), "arquiteto.obj", &SemRecursos)
        .expect("preparar");
    let remessa = s
        .confirmar_importacao_do_arquiteto(&imp, &dados())
        .expect("importar do arquiteto")
        .remessa
        .expect("remessa criada");
    let malha = s
        .projeto()
        .remessas()
        .obter(remessa)
        .expect("remessa")
        .malha
        .expect("malha");
    (s, remessa, malha)
}

fn passos(s: &Sessao) -> usize {
    s.historico().passos_desfazer()
}

fn projeto_em_texto(s: &Sessao) -> String {
    serde_json::to_string(s.projeto()).expect("projeto em JSON")
}

fn previa() -> PreviaDeSimplificacao {
    let cena = cena_esfera_densa(0.25, 8, 12);
    calcular_previa_simplificacao(
        &cena,
        None,
        NivelDeReducao::Media50,
        &Acompanhamento::default(),
    )
    .expect("prévia")
}

/// Gera uma esfera fechada (malha densa manifold) em metros (mm_por_unidade = 1000.0) com raio
/// `raio_m` metros e subdivisão `aneis × setores`.
fn montar_cena_simples(nome: &str, triangulos: Vec<Triangulo>) -> Cena {
    Cena {
        formato: Formato::Glb,
        mm_por_unidade: 1000.0,
        unidade_informada: true,
        eixo_para_cima: Eixo::Y,
        gerador: None,
        medicao_incompleta: None,
        malhas: vec![Malha {
            nome: Some(nome.to_owned()),
            triangulos,
            extras: None,
        }],
        nos: vec![No {
            nome: Some(nome.to_owned()),
            pai: None,
            filhos: Vec::new(),
            malha: Some(0),
            candidata: None,
            corpos: Vec::new(),
            matriz_local: IDENTIDADE,
            matriz_global: IDENTIDADE,
            indice_origem: 0,
            extras: None,
        }],
        raizes: vec![0],
        materiais: vec![Material {
            nome: Some("Padrao".to_owned()),
            cor_base: [0.75, 0.72, 0.68, 1.0],
            opacidade: 1.0,
            vidro: false,
            textura_cor_base: None,
            extras: None,
        }],
        texturas: Vec::new(),
        avisos: Vec::new(),
        ocorrencias: Vec::new(),
        extras: None,
    }
}

fn cena_esfera_densa(raio_m: f64, aneis: usize, setores: usize) -> Cena {
    let mut vertices: Vec<[f64; 3]> = Vec::new();
    // Polo norte (índice 0)
    vertices.push([0.0, raio_m, 0.0]);
    for i in 1..aneis {
        let phi = std::f64::consts::PI * (i as f64) / (aneis as f64);
        let y = raio_m * phi.cos();
        let r = raio_m * phi.sin();
        for j in 0..setores {
            let theta = 2.0 * std::f64::consts::PI * (j as f64) / (setores as f64);
            vertices.push([r * theta.cos(), y, r * theta.sin()]);
        }
    }
    // Polo sul
    let polo_sul = vertices.len();
    vertices.push([0.0, -raio_m, 0.0]);

    let mut triangulos = Vec::new();
    let idx = |anel: usize, setor: usize| -> usize { 1 + (anel - 1) * setores + (setor % setores) };

    // Calota norte
    for j in 0..setores {
        let a = 0;
        let b = idx(1, j);
        let c = idx(1, j + 1);
        triangulos.push(Triangulo {
            posicoes: [vertices[a], vertices[b], vertices[c]],
            material: Some(0),
            uvs: None,
            uv_para_veio: true,
        });
    }
    // Faixas intermediárias
    for i in 1..(aneis - 1) {
        for j in 0..setores {
            let v00 = idx(i, j);
            let v01 = idx(i, j + 1);
            let v10 = idx(i + 1, j);
            let v11 = idx(i + 1, j + 1);
            triangulos.push(Triangulo {
                posicoes: [vertices[v00], vertices[v10], vertices[v01]],
                material: Some(0),
                uvs: None,
                uv_para_veio: true,
            });
            triangulos.push(Triangulo {
                posicoes: [vertices[v01], vertices[v10], vertices[v11]],
                material: Some(0),
                uvs: None,
                uv_para_veio: true,
            });
        }
    }
    // Calota sul
    for j in 0..setores {
        let a = polo_sul;
        let b = idx(aneis - 1, j + 1);
        let c = idx(aneis - 1, j);
        triangulos.push(Triangulo {
            posicoes: [vertices[a], vertices[b], vertices[c]],
            material: Some(0),
            uvs: None,
            uv_para_veio: true,
        });
    }

    montar_cena_simples("Esfera", triangulos)
}

#[test]
fn pedido_de_simplificacao_por_recurso_recusa_com_a_referencia_no_conjunto() {
    let (mut s, _, referencia) = sessao_com_referencia();
    let comum = s
        .importar_decoracao(CUBO.as_bytes(), "arquiteto.obj", &SemRecursos)
        .expect("decoração comum");
    let recurso: Id<Recurso> = s.projeto().malhas().obter(comum).expect("comum").recurso;
    assert_eq!(
        s.projeto().malhas().obter(referencia).expect("ref").recurso,
        recurso
    );
    let passos_antes = passos(&s);
    let erro = match s.pedido_de_simplificacao_do_recurso(recurso, previa()) {
        Err(e) => e,
        Ok(_) => panic!("devia recusar"),
    };
    assert!(erro.to_string().contains("modelo do arquiteto"), "{erro}");
    assert_eq!(passos(&s), passos_antes);
}

#[test]
fn pedido_de_simplificacao_por_bloco_recusa_a_referencia() {
    let (s, _, referencia) = sessao_com_referencia();
    let passos_antes = passos(&s);
    let erro = match s.pedido_de_simplificacao_do_bloco(referencia, previa()) {
        Err(e) => e,
        Ok(_) => panic!("devia recusar"),
    };
    assert!(erro.to_string().contains("modelo do arquiteto"), "{erro}");
    assert_eq!(passos(&s), passos_antes);
}

#[test]
fn pedido_de_reducao_por_recurso_recusa_com_a_referencia_no_conjunto() {
    let (mut s, _, referencia) = sessao_com_referencia();
    let comum = s
        .importar_decoracao(CUBO.as_bytes(), "arquiteto.obj", &SemRecursos)
        .expect("decoração comum");
    let recurso = s.projeto().malhas().obter(comum).expect("comum").recurso;
    let passos_antes = passos(&s);
    let erro = match s.pedido_de_reducao_de_texturas_do_recurso(recurso) {
        Err(e) => e,
        Ok(_) => panic!("devia recusar"),
    };
    assert!(erro.to_string().contains("modelo do arquiteto"), "{erro}");
    assert_eq!(passos(&s), passos_antes);
    assert!(s.projeto().malhas().obter(referencia).is_some());
}

#[test]
fn aplicar_simplificacao_com_pedido_feito_antes_da_referencia_recusa_e_nada_muda() {
    let (mut s, remessa, _) = sessao_com_referencia();
    let comum = s
        .importar_decoracao(CAIXA.as_bytes(), "caixa.obj", &SemRecursos)
        .expect("decoração comum");
    let pedido = s
        .pedido_de_simplificacao_do_bloco(comum, previa())
        .expect("pedido da comum");
    let versao = pedido.calcular().expect("versão simplificada");
    // Depois do pedido, a comum vira referência (uma remessa que aponta para ela).
    let mut outra = s
        .projeto()
        .remessas()
        .obter(remessa)
        .expect("remessa")
        .clone();
    outra.malha = Some(comum);
    outra.travada = false;
    outra.encaixe = None;
    s.aplicar_no_projeto(|p| {
        p.transacao("Remessa apontando para a comum", move |tx| {
            tx.inserir(outra);
            Ok(())
        })
    })
    .expect("remessa");
    let antes = projeto_em_texto(&s);
    let passos_antes = passos(&s);
    let erro = match s.aplicar_simplificacao(pedido, versao) {
        Err(e) => e,
        Ok(_) => panic!("devia recusar"),
    };
    assert!(erro.to_string().contains("modelo do arquiteto"), "{erro}");
    assert_eq!(projeto_em_texto(&s), antes, "o projeto fica idêntico");
    assert_eq!(passos(&s), passos_antes, "nenhum passo novo");
}
