//! Testes de aceite da etapa Q8c: simplificação de blocos com prévia antes/depois,
//! regra de bloqueio "Este bloco quase não fica mais leve", execução em segundo plano
//! cancelável, gravação limpa via Q3, troca de recurso sem guardar original (`recurso_original`
//! e `arquivo_original` ficam `None` quando o anterior é `.glb`) e `desfazer()`.

use editor::exemplo::projeto_de_exemplo;
use editor::recurso_arquivo::hash_sha256;
use editor::simplificacao_bloco::{DEFORMACAO_MAXIMA_MM, limite_de_deformacao_mm};
use editor::{
    ErroQuarentena, MENSAGEM_QUASE_NAO_ALIVIA, NivelDeReducao, Sessao, TarefaDeSimplificacao,
    calcular_previa_simplificacao, peso_do_projeto,
};
use importador::candidatas::Triangulo;
use importador::cena::{Cena, Eixo, Malha, Material, No};
use importador::escrita_glb::escrever_glb;
use importador::recursos::SemRecursos;
use importador::{Acompanhamento, Formato};
use modelo::{Id, ObjetoMalha, Recurso, Transformacao};
use vista3d::simplificacao::{AMOSTRAS_DA_MEDIDA, medir_desvio};
use vista3d::{ChaveCena, MalhaMundo};

const IDENTIDADE: [f64; 16] = [
    1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
];

/// Gera uma esfera fechada (malha densa manifold) em metros (mm_por_unidade = 1000.0) com raio
/// `raio_m` metros e subdivisão `aneis × setores`.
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

/// Gera uma malha de triângulos soltos texturizados estilo folhagem (cada folha desconexa com UV),
/// onde todas as arestas são bordas abertas com UV e o simplificador não consegue reduzir.
fn cena_folhagem_desconexa(quantidade: usize) -> Cena {
    let mut triangulos = Vec::with_capacity(quantidade);
    for i in 0..quantidade {
        let x = (i % 40) as f64 * 0.05;
        let y = ((i / 40) % 40) as f64 * 0.05;
        let z = (i / 1600) as f64 * 0.05;
        triangulos.push(Triangulo {
            posicoes: [[x, y, z], [x + 0.02, y, z], [x + 0.01, y + 0.02, z]],
            material: Some(0),
            uvs: Some([[0.0, 0.0], [1.0, 0.0], [0.5, 1.0]]),
            uv_para_veio: true,
        });
    }
    montar_cena_simples("Folhagem", triangulos)
}

/// Gera uma esfera de dupla face soldada (cada triângulo acompanhado da face invertida nos
/// mesmos vértices, típico de exportações SketchUp), onde toda aresta tem 4 faces (junção) e o
/// simplificador não consegue reduzir.
fn cena_dupla_face_soldada() -> Cena {
    let mut cena = cena_esfera_densa(0.25, 12, 24);
    let orig = cena.malhas[0].triangulos.clone();
    for t in orig {
        cena.malhas[0].triangulos.push(Triangulo {
            posicoes: [t.posicoes[0], t.posicoes[2], t.posicoes[1]],
            material: t.material,
            uvs: t.uvs,
            uv_para_veio: true,
        });
    }
    cena
}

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

/// Converte a primeira malha de uma `Cena` (em mm) em `MalhaMundo` para verificação geométrica.
fn cena_para_malha_mundo_mm(cena: &Cena) -> MalhaMundo {
    let mut m = MalhaMundo::default();
    let esc = cena.mm_por_unidade;
    for t in &cena.malhas[0].triangulos {
        let base = m.posicoes.len() as u32;
        for p in t.posicoes {
            m.posicoes.push([p[0] * esc, p[1] * esc, p[2] * esc]);
        }
        m.triangulos.push([base, base + 1, base + 2]);
        m.cores.push([200, 200, 200, 255]);
    }
    m
}

/// Cria uma `Sessao` com `copias` objetos de malha compartilhando o mesmo recurso GLB de `cena`.
fn sessao_com_bloco(
    nome: &str,
    cena: &Cena,
    copias: usize,
) -> (Sessao, Id<Recurso>, Vec<Id<ObjetoMalha>>) {
    let glb_bytes = escrever_glb(cena).expect("escrever GLB inicial");
    let hash = hash_sha256(&glb_bytes);

    let mut projeto = projeto_de_exemplo();
    let ambiente = projeto.ambientes().iter().next().expect("ambiente").0;
    let mut ids_objetos = Vec::with_capacity(copias);
    let mut id_recurso = Id::novo();

    let ((), _) = projeto
        .transacao("Inserir bloco de teste", |tx| {
            let rec = tx.inserir(Recurso {
                nome_original: format!("{nome}.glb"),
                extensao: "glb".to_owned(),
                hash: hash.clone(),
            });
            id_recurso = rec;
            for c in 0..copias {
                let id_obj = tx.inserir(ObjetoMalha {
                    // As cópias levam crédito do acervo: a simplificação tem de dizer isso no `alterado`.
                    credito: Some(modelo::CreditoDoObjeto {
                        titulo: "Bloco original".into(),
                        autor: "Maria de Teste".into(),
                        url: "https://exemplo.org/bloco".into(),
                        licenca: "CC-BY-4.0".into(),
                        alterado: "malha sem mudança; cor ajustada".into(),
                        fonte: "Exemplo".into(),
                        aviso: None,
                    }),
                    parametrico: None,
                    nome: if copias == 1 {
                        nome.to_owned()
                    } else {
                        format!("{nome} {}", c + 1)
                    },
                    recurso: rec,
                    posicao: Transformacao::translacao(c as f64 * 600.0, 0.0, 0.0),
                    ambiente,
                    dicas: None,
                    etiquetas: Vec::new(),
                    mm_por_unidade: None,
                    partes_ocultas: Vec::new(),
                    impressoes_das_partes: Vec::new(),
                    quarentena: None,
                    partes_em_quarentena: Vec::new(),
                    impressoes_das_partes_em_quarentena: Vec::new(),
                    liberado_pela_pessoa: false,
                    recurso_original: None,
                    arquivo_original: None,
                    laudo: None,
                });
                ids_objetos.push(id_obj);
            }
            Ok(())
        })
        .expect("transação inicial");

    let mut sessao = Sessao::com_projeto(projeto);
    sessao.registrar_cena_importada(ChaveCena::nova(id_recurso, None), cena.clone());

    (sessao, id_recurso, ids_objetos)
}

#[test]
fn malha_densa_reduzida_a_50_fica_dentro_de_50_mais_ou_menos_5_porcento_e_erro_coerente() {
    // Esfera de raio 250 mm (0,25 m), 24 anéis × 48 setores = 2208 triângulos.
    let cena = cena_esfera_densa(0.25, 24, 48);
    let acomp = Acompanhamento::default();

    let previa_50 = calcular_previa_simplificacao(&cena, None, NivelDeReducao::Media50, &acomp)
        .expect("prévia 50% não deve ser cancelada");

    assert_eq!(previa_50.triangulos_antes, 2208);
    assert!(!previa_50.quase_nao_alivia);
    assert!(previa_50.pode_aplicar());
    assert!(previa_50.mensagem_aviso.is_none());

    // Alvo de 50% ± 5%: fração mantida entre 0,45 e 0,55.
    let fracao_mantida = previa_50.triangulos_depois as f64 / previa_50.triangulos_antes as f64;
    assert!(
        (0.45..=0.55).contains(&fracao_mantida),
        "esperado 50% ± 5% dos triângulos, obtido {:.2}% ({} de {})",
        fracao_mantida * 100.0,
        previa_50.triangulos_depois,
        previa_50.triangulos_antes
    );

    // Erro máximo em mm coerente com a medição geométrica direta entre as duas malhas.
    let malha_orig_mm = cena_para_malha_mundo_mm(&cena);
    let malha_simp_mm = cena_para_malha_mundo_mm(&previa_50.cena_simplificada);
    let desvio_direto_mm = medir_desvio(&malha_orig_mm, &malha_simp_mm, AMOSTRAS_DA_MEDIDA);

    assert!(previa_50.erro_maximo_mm.is_finite());
    assert!(previa_50.erro_maximo_mm > 0.0);
    // O erro informado pela prévia é o máximo entre QEM e Hausdorff medido, então deve cobrir o
    // desvio geométrico direto (dentro de pequena tolerância numérica) e não explodir.
    assert!(
        previa_50.erro_maximo_mm + 1e-6 >= desvio_direto_mm,
        "erro informado ({:.4} mm) menor que o medido diretamente ({:.4} mm)",
        previa_50.erro_maximo_mm,
        desvio_direto_mm
    );
    assert!(
        previa_50.erro_maximo_mm < 25.0,
        "erro máximo em esfera de 250 mm deveria ser moderado, obtido {:.4} mm",
        previa_50.erro_maximo_mm
    );

    // Determinismo e monotonicidade entre 25%, 50% e 75%.
    let previa_50_rep = calcular_previa_simplificacao(&cena, None, NivelDeReducao::Media50, &acomp)
        .expect("segunda execução");
    assert_eq!(previa_50.triangulos_depois, previa_50_rep.triangulos_depois);
    assert_eq!(
        previa_50.erro_maximo_mm.to_bits(),
        previa_50_rep.erro_maximo_mm.to_bits()
    );

    let previa_25 = calcular_previa_simplificacao(&cena, None, NivelDeReducao::Leve25, &acomp)
        .expect("prévia 25%");
    let previa_75 = calcular_previa_simplificacao(&cena, None, NivelDeReducao::Forte75, &acomp)
        .expect("prévia 75%");
    assert!(
        previa_25.triangulos_depois > previa_50.triangulos_depois
            && previa_50.triangulos_depois > previa_75.triangulos_depois,
        "níveis deveriam ser estritamente decrescentes: 25%={}, 50%={}, 75%={}",
        previa_25.triangulos_depois,
        previa_50.triangulos_depois,
        previa_75.triangulos_depois
    );
}

/// Caixa fechada de 12 triângulos (medidas em metros).
fn triangulos_da_caixa(lado: [f64; 3]) -> Vec<Triangulo> {
    let v = |i: usize| {
        [
            if i & 1 == 0 { 0.0 } else { lado[0] },
            if i & 2 == 0 { 0.0 } else { lado[1] },
            if i & 4 == 0 { 0.0 } else { lado[2] },
        ]
    };
    [
        [0, 2, 3],
        [0, 3, 1],
        [4, 5, 7],
        [4, 7, 6],
        [0, 1, 5],
        [0, 5, 4],
        [2, 6, 7],
        [2, 7, 3],
        [0, 4, 6],
        [0, 6, 2],
        [1, 3, 7],
        [1, 7, 5],
    ]
    .into_iter()
    .map(|t: [usize; 3]| Triangulo {
        posicoes: t.map(v),
        material: Some(0),
        uvs: None,
        uv_para_veio: true,
    })
    .collect()
}

#[test]
fn num_ambiente_a_peca_simples_fica_intacta_e_so_a_densa_emagrece() {
    // Uma parede de 6 m, um fundo de armário de 6 mm e uma esfera densa: o ambiente de uma suíte.
    let mut cena = cena_esfera_densa(0.25, 24, 48);
    for (nome, lado) in [("Parede", [6.0, 2.7, 0.15]), ("Fundo", [0.8, 2.0, 0.006])] {
        let mut no = cena.nos[0].clone();
        no.nome = Some(nome.to_owned());
        no.malha = Some(cena.malhas.len());
        no.indice_origem = cena.nos.len();
        cena.raizes.push(cena.nos.len());
        cena.nos.push(no);
        cena.malhas.push(Malha {
            nome: Some(nome.to_owned()),
            triangulos: triangulos_da_caixa(lado),
            extras: None,
        });
    }
    let posicoes = |c: &Cena, m: usize| -> Vec<[[f64; 3]; 3]> {
        c.malhas[m].triangulos.iter().map(|t| t.posicoes).collect()
    };

    for nivel in [
        NivelDeReducao::Leve25,
        NivelDeReducao::Media50,
        NivelDeReducao::Forte75,
    ] {
        let previa =
            calcular_previa_simplificacao(&cena, None, nivel, &Acompanhamento::default()).unwrap();
        for m in [1, 2] {
            assert_eq!(
                posicoes(&previa.cena_simplificada, m),
                posicoes(&cena, m),
                "a peça simples {m} mudou em {nivel:?}"
            );
        }
        assert!(
            previa.cena_simplificada.malhas[0].triangulos.len() < cena.malhas[0].triangulos.len()
        );
        assert!(
            previa.erro_maximo_mm > 0.0 && previa.erro_maximo_mm <= DEFORMACAO_MAXIMA_MM * 1.0001,
            "erro de {} mm em {nivel:?}",
            previa.erro_maximo_mm
        );
    }
}

#[test]
fn pedir_mais_reducao_nunca_alivia_menos_mesmo_quando_o_limite_barra() {
    // Esfera em que 75% passa do limite: vale a maior redução que coube, não a malha original.
    let cena = cena_esfera_densa(0.625, 24, 48);
    let depois = NivelDeReducao::TODOS.map(|nivel| {
        let previa =
            calcular_previa_simplificacao(&cena, None, nivel, &Acompanhamento::default()).unwrap();
        assert!(previa.erro_maximo_mm <= DEFORMACAO_MAXIMA_MM * 1.0001);
        previa.triangulos_depois
    });
    assert!(depois[0] < cena.malhas[0].triangulos.len() as u64);
    assert!(
        depois[0] >= depois[1] && depois[1] >= depois[2],
        "{depois:?}"
    );
}

#[test]
fn o_limite_de_deformacao_segue_o_tamanho_e_a_espessura_da_peca() {
    let limite = |lados, esperado: f64| {
        let l = limite_de_deformacao_mm(lados);
        assert!(
            (l - esperado).abs() < 1e-9,
            "{lados:?}: {l} em vez de {esperado}"
        );
    };
    // Peça pequena: 2% da diagonal.
    limite([30.0, 40.0, 0.0], 1.0);
    // Chapa de 6 mm: 10% da espessura.
    limite([800.0, 2000.0, 6.0], 0.6);
    // Ambiente inteiro: o teto.
    limite([30_000.0, 12_000.0, 3_000.0], DEFORMACAO_MAXIMA_MM);
    // Sem tamanho ou sem vértice, nada se mexe.
    limite([0.0; 3], 0.0);
    limite([f64::NEG_INFINITY; 3], 0.0);
}

#[test]
fn folhagem_desconexa_dispara_quase_nao_alivia_e_bloqueia_aplicacao() {
    let cena = cena_folhagem_desconexa(600);
    let acomp = Acompanhamento::default();

    let previa = calcular_previa_simplificacao(&cena, None, NivelDeReducao::Media50, &acomp)
        .expect("prévia de folhagem");

    assert_eq!(previa.triangulos_antes, 600);
    assert_eq!(previa.triangulos_depois, 600);
    assert!(previa.quase_nao_alivia);
    assert!(!previa.pode_aplicar());
    assert_eq!(
        previa.mensagem_aviso.as_deref(),
        Some(MENSAGEM_QUASE_NAO_ALIVIA)
    );
    assert_eq!(
        MENSAGEM_QUASE_NAO_ALIVIA,
        "Este bloco quase não fica mais leve"
    );

    // Tentar aplicar na sessão deve falhar com a mensagem exata e não alterar o projeto.
    let (mut sessao, id_recurso, objetos) = sessao_com_bloco("Samambaia", &cena, 1);
    let versao_antes = sessao.versao_do_projeto();

    let erro = sessao
        .aplicar_simplificacao_do_bloco(objetos[0], &previa)
        .expect_err("aplicação deveria ser bloqueada");
    match erro {
        ErroQuarentena::Invalido(msg) => assert_eq!(msg, MENSAGEM_QUASE_NAO_ALIVIA),
        outro => panic!("erro inesperado: {outro:?}"),
    }

    let erro_rec = sessao
        .aplicar_simplificacao_do_recurso(id_recurso, &previa)
        .expect_err("aplicação por recurso também deveria ser bloqueada");
    match erro_rec {
        ErroQuarentena::Invalido(msg) => assert_eq!(msg, MENSAGEM_QUASE_NAO_ALIVIA),
        outro => panic!("erro inesperado: {outro:?}"),
    }

    assert_eq!(sessao.versao_do_projeto(), versao_antes);
    let obj = sessao.projeto().obter(objetos[0]).expect("objeto existe");
    assert_eq!(obj.recurso, id_recurso);
    assert_eq!(obj.recurso_original, None);

    // Também verifica dupla face soldada (típica do SketchUp): redução < 10% do pedido -> bloqueia.
    let cena_dupla = cena_dupla_face_soldada();
    let previa_dupla =
        calcular_previa_simplificacao(&cena_dupla, None, NivelDeReducao::Media50, &acomp)
            .expect("prévia dupla face");
    assert!(previa_dupla.quase_nao_alivia);
    assert!(!previa_dupla.pode_aplicar());
    assert_eq!(
        previa_dupla.mensagem_aviso.as_deref(),
        Some(MENSAGEM_QUASE_NAO_ALIVIA)
    );
}

#[test]
fn aplicar_grava_glb_limpo_sem_guardar_original_e_desfazer_restaura() {
    let cena = cena_esfera_densa(0.25, 20, 40);
    let (mut sessao, id_recurso_orig, objetos) = sessao_com_bloco("LuminariaEsfera", &cena, 2);

    let peso_antes = peso_do_projeto(&sessao);
    let tris_bloco_antes = peso_antes
        .blocos
        .iter()
        .find(|b| b.recurso == id_recurso_orig)
        .expect("bloco no peso antes")
        .triangulos;

    // Calcula prévia em segundo plano via `TarefaDeSimplificacao`.
    let acomp = Acompanhamento::default();
    let tarefa = sessao
        .iniciar_previa_simplificacao_do_recurso(id_recurso_orig, NivelDeReducao::Media50, acomp)
        .expect("iniciar tarefa");
    let previa = tarefa.aguardar().expect("prévia concluída");
    assert!(previa.pode_aplicar());

    // Aplica em todas as cópias do recurso numa única transação desfazível.
    let res = sessao
        .aplicar_simplificacao_do_recurso(id_recurso_orig, &previa)
        .expect("aplicar simplificação");

    assert_ne!(res.novo_recurso, id_recurso_orig);
    assert_eq!(res.copias_atualizadas, 2);

    // Ambas as cópias apontam para o novo recurso limpo. O recurso anterior era `.glb` (versão limpa
    // feita por nós, não o arquivo recebido): nenhuma cópia guarda `recurso_original` nem `arquivo_original`.
    for &id_obj in &objetos {
        let obj = sessao.projeto().obter(id_obj).expect("objeto existe");
        assert_eq!(obj.recurso, res.novo_recurso);
        assert_eq!(obj.recurso_original, None);
        assert_eq!(obj.arquivo_original, None);
        assert!(obj.laudo.is_some());
    }

    // O recurso novo foi gravado como GLB limpo e o anterior, sem uso, sai da tabela.
    let rec_novo = sessao
        .projeto()
        .obter(res.novo_recurso)
        .expect("recurso novo existe");
    assert_eq!(rec_novo.extensao, "glb");
    assert!(
        sessao.arquivos_dos_recursos().contains_key(&rec_novo.hash),
        "bytes do GLB limpo devem estar registrados na sessão"
    );
    assert!(
        !sessao.projeto().recursos().contem(id_recurso_orig),
        "o recurso anterior não tem mais uso e deve sair da tabela"
    );

    // O peso do projeto refletiu a redução de triângulos.
    let peso_depois = peso_do_projeto(&sessao);
    let tris_bloco_depois = peso_depois
        .blocos
        .iter()
        .find(|b| b.recurso == res.novo_recurso)
        .expect("bloco no peso depois")
        .triangulos;
    assert!(
        tris_bloco_depois < tris_bloco_antes,
        "triângulos deveriam cair: antes={tris_bloco_antes}, depois={tris_bloco_depois}"
    );

    // Um único `desfazer()` volta exatamente ao recurso anterior, que volta à tabela, e mantém
    // `recurso_original` e `arquivo_original` como `None`.
    assert!(sessao.desfazer().is_some());
    assert!(sessao.projeto().recursos().contem(id_recurso_orig));
    for &id_obj in &objetos {
        let obj = sessao.projeto().obter(id_obj).expect("objeto existe");
        assert_eq!(obj.recurso, id_recurso_orig);
        assert_eq!(obj.recurso_original, None);
        assert_eq!(obj.arquivo_original, None);
    }

    // `refazer()` reaplica o recurso simplificado, sem guardar original, e o anterior sai da tabela de novo.
    assert!(sessao.refazer().is_some());
    assert!(!sessao.projeto().recursos().contem(id_recurso_orig));
    for &id_obj in &objetos {
        let obj = sessao.projeto().obter(id_obj).expect("objeto existe");
        assert_eq!(obj.recurso, res.novo_recurso);
        assert_eq!(obj.recurso_original, None);
        assert_eq!(obj.arquivo_original, None);
    }
}

#[test]
fn tarefa_em_segundo_plano_cancelada_devolve_none() {
    let cena = cena_esfera_densa(0.25, 20, 40);
    let acomp = Acompanhamento::default();
    acomp.cancelar();

    let tarefa = TarefaDeSimplificacao::iniciar(
        std::sync::Arc::new(cena),
        None,
        NivelDeReducao::Media50,
        acomp,
    );
    assert!(tarefa.aguardar().is_none());
}

/// R11: simplificar não tira partes da quarentena. Com uma parte isolada, a simplificação é
/// recusada com mensagem, e a parte continua isolada (no mesmo índice, no mesmo projeto).
#[test]
fn simplificar_recusa_bloco_com_parte_em_quarentena_sem_soltar_a_parte() {
    let cena = cena_esfera_densa(0.25, 20, 40);
    let (mut sessao, id_recurso_orig, objetos) = sessao_com_bloco("LuminariaEsfera", &cena, 1);
    sessao
        .por_partes_em_quarentena(
            objetos[0],
            vec![modelo::ParteDaMalha { no: 0, corpo: None }],
        )
        .expect("quarentena parcial");

    let tarefa = sessao
        .iniciar_previa_simplificacao_do_recurso(
            id_recurso_orig,
            NivelDeReducao::Media50,
            importador::Acompanhamento::default(),
        )
        .expect("iniciar tarefa");
    let previa = tarefa.aguardar().expect("prévia concluída");
    let r = sessao.aplicar_simplificacao_do_recurso(id_recurso_orig, &previa);
    assert!(
        matches!(r, Err(ErroQuarentena::Invalido(_))),
        "a simplificação devia ser recusada: {:?}",
        r.as_ref().map(|_| ())
    );
    let isoladas = sessao
        .projeto()
        .obter(objetos[0])
        .expect("bloco")
        .partes_em_quarentena
        .clone();
    assert_eq!(
        isoladas,
        vec![modelo::ParteDaMalha { no: 0, corpo: None }],
        "a simplificação tirou a parte da quarentena"
    );
}

/// A versão limpa calculada em segundo plano não é aplicada se o bloco mudou no meio do cálculo:
/// a edição da pessoa fica, e o recurso do bloco não é trocado por cima dela.
#[test]
fn aplicar_simplificacao_recusa_bloco_que_mudou_durante_o_calculo() {
    let cena = cena_esfera_densa(0.25, 20, 40);
    let (mut sessao, id_recurso, objetos) = sessao_com_bloco("Esfera", &cena, 1);
    let previa = sessao
        .iniciar_previa_simplificacao_do_recurso(
            id_recurso,
            NivelDeReducao::Media50,
            Acompanhamento::default(),
        )
        .expect("iniciar tarefa")
        .aguardar()
        .expect("prévia concluída");
    assert!(previa.pode_aplicar());
    let pedido = sessao
        .pedido_de_simplificacao_do_recurso(id_recurso, previa)
        .expect("pedido");
    let versao = pedido.calcular().expect("versão limpa");

    // A pessoa põe o bloco em quarentena enquanto a versão limpa estaria sendo calculada.
    let id = objetos[0];
    sessao
        .por_em_quarentena(id, vec!["B19".into()])
        .expect("edição do usuário");

    let r = sessao.aplicar_simplificacao(pedido, versao);
    assert!(
        r.is_err(),
        "a simplificação calculada sobre outra versão foi aplicada"
    );
    let obj = sessao.projeto().obter(id).expect("bloco");
    assert_eq!(
        obj.recurso, id_recurso,
        "o recurso do bloco foi trocado apesar da recusa"
    );
    assert!(
        obj.quarentena.is_some(),
        "a edição feita durante o cálculo foi sobrescrita"
    );
}

/// Uma esfera em OBJ (em mm, raio de 250 mm): a mesma geometria densa de `cena_esfera_densa`.
fn esfera_obj(aneis: usize, setores: usize) -> String {
    let mut texto = String::from("o esfera\n");
    for i in 0..=aneis {
        let phi = std::f64::consts::PI * i as f64 / aneis as f64;
        for j in 0..setores {
            let theta = 2.0 * std::f64::consts::PI * j as f64 / setores as f64;
            texto += &format!(
                "v {:.6} {:.6} {:.6}\n",
                250.0 * phi.sin() * theta.cos(),
                250.0 * phi.sin() * theta.sin(),
                250.0 * phi.cos()
            );
        }
    }
    for i in 0..aneis {
        for j in 0..setores {
            let a = i * setores + j + 1;
            let b = i * setores + (j + 1) % setores + 1;
            let c = (i + 1) * setores + (j + 1) % setores + 1;
            let d = (i + 1) * setores + j + 1;
            texto += &format!("f {a} {b} {c}\nf {a} {c} {d}\n");
        }
    }
    texto
}

/// Uma cópia criada durante o cálculo (importar o mesmo arquivo reaproveita o recurso, pelo hash
/// dos bytes) não recebe o resultado: a aplicação do pedido de todas as cópias recusa e não muda
/// nenhuma delas.
#[test]
fn aplicar_do_recurso_recusa_copia_criada_durante_o_calculo() {
    let obj = esfera_obj(20, 40);
    let mut sessao = Sessao::nova();
    let primeira = sessao
        .importar_decoracao(obj.as_bytes(), "esfera.obj", &SemRecursos)
        .expect("primeira cópia");
    let id_recurso = sessao.projeto().obter(primeira).expect("cópia").recurso;
    let previa = sessao
        .iniciar_previa_simplificacao_do_recurso(
            id_recurso,
            NivelDeReducao::Media50,
            Acompanhamento::default(),
        )
        .expect("iniciar tarefa")
        .aguardar()
        .expect("prévia concluída");
    let pedido = sessao
        .pedido_de_simplificacao_do_recurso(id_recurso, previa)
        .expect("pedido");
    let versao = pedido.calcular().expect("versão limpa");

    // Durante o cálculo, o mesmo arquivo entra de novo: surge uma cópia do recurso.
    let segunda = sessao
        .importar_decoracao(obj.as_bytes(), "esfera.obj", &SemRecursos)
        .expect("segunda cópia");
    let copias: Vec<Id<ObjetoMalha>> = sessao
        .projeto()
        .malhas()
        .iter()
        .filter(|(_, m)| m.recurso == id_recurso)
        .map(|(id, _)| id)
        .collect();
    assert_eq!(
        copias.len(),
        2,
        "a segunda importação reaproveita o recurso"
    );
    assert!(copias.contains(&segunda));

    let r = sessao.aplicar_simplificacao(pedido, versao);
    assert!(r.is_err(), "a cópia nova ficaria com o recurso pesado");
    for id in copias {
        assert_eq!(
            sessao.projeto().obter(id).expect("cópia").recurso,
            id_recurso,
            "uma cópia mudou de recurso apesar da recusa"
        );
    }
}

#[test]
fn simplificar_soma_malha_simplificada_no_credito_uma_vez_e_desfazer_devolve() {
    let cena = cena_esfera_densa(0.25, 20, 40);
    let (mut sessao, id_recurso_orig, objetos) = sessao_com_bloco("LuminariaCredito", &cena, 2);
    let alterado_de = |s: &Sessao, id: Id<ObjetoMalha>| {
        s.projeto()
            .obter(id)
            .and_then(|o| o.credito.as_ref().map(|c| c.alterado.clone()))
    };
    let tarefa = sessao
        .iniciar_previa_simplificacao_do_recurso(
            id_recurso_orig,
            NivelDeReducao::Media50,
            Acompanhamento::default(),
        )
        .expect("iniciar tarefa");
    let previa = tarefa.aguardar().expect("prévia concluída");
    sessao
        .aplicar_simplificacao_do_recurso(id_recurso_orig, &previa)
        .expect("aplicar simplificação");
    for &id in &objetos {
        assert_eq!(
            alterado_de(&sessao, id).as_deref(),
            Some("cor ajustada; malha simplificada no Axiordos Arq"),
            "a malha mudou: a frase sem mudança sai e o trecho entra uma vez"
        );
    }
    sessao.desfazer().expect("desfaz a simplificação");
    for &id in &objetos {
        assert_eq!(
            alterado_de(&sessao, id).as_deref(),
            Some("malha sem mudança; cor ajustada"),
            "desfazer devolve o texto do licenciador"
        );
    }
}

/// A prévia de um recurso pega a cena da sessão por `Arc`, sem copiar.
#[test]
fn cena_do_recurso_para_simplificar_devolve_o_mesmo_arc_da_sessao() {
    let cena = cena_esfera_densa(0.25, 20, 40);
    let (sessao, id_recurso, _objetos) = sessao_com_bloco("LuminariaEsfera", &cena, 1);
    let (da_previa, _, _) = sessao
        .cena_do_recurso_para_simplificar(id_recurso)
        .expect("cena do recurso");
    let na_sessao = sessao
        .cenas_importadas()
        .values()
        .next()
        .expect("cena na sessão");
    assert!(std::sync::Arc::ptr_eq(&da_previa, na_sessao));
}
