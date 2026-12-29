//! Testes de `importador::cena::montar`: conferências, pré-ordem, matrizes globais e
//! medição, a partir de uma `CenaBruta` montada no próprio teste.

use importador::candidatas::Triangulo;
use importador::cena::{
    CenaBruta, Eixo, ErroCena, Formato, Malha, Material, MedicaoIncompleta, NoBruto, Opcoes,
    ProblemaHierarquia, Textura, montar,
};

const IDENTIDADE: [f64; 16] = [
    1.0, 0.0, 0.0, 0.0, //
    0.0, 1.0, 0.0, 0.0, //
    0.0, 0.0, 1.0, 0.0, //
    0.0, 0.0, 0.0, 1.0,
];

/// Matriz de translação (coluna-maior: a translação fica nos três primeiros números da
/// última coluna).
fn translacao(x: f64, y: f64, z: f64) -> [f64; 16] {
    let mut m = IDENTIDADE;
    m[12] = x;
    m[13] = y;
    m[14] = z;
    m
}

fn escala(s: f64) -> [f64; 16] {
    let mut m = IDENTIDADE;
    m[0] = s;
    m[5] = s;
    m[10] = s;
    m
}

fn no(filhos: &[usize]) -> NoBruto {
    NoBruto {
        nome: None,
        filhos: filhos.to_vec(),
        matriz_local: IDENTIDADE,
        malha: None,
        extras: None,
    }
}

fn bruta(nos: Vec<NoBruto>, raizes: &[usize]) -> CenaBruta {
    CenaBruta {
        formato: Formato::Obj,
        nos,
        raizes: raizes.to_vec(),
        malhas: Vec::new(),
        materiais: Vec::new(),
        texturas: Vec::new(),
        mm_por_unidade: 1.0,
        unidade_informada: false,
        eixo_para_cima: Eixo::Y,
        avisos: Vec::new(),
        ocorrencias: Vec::new(),
        gerador: None,
        extras: None,
    }
}

/// Caixa de 12 triângulos com um canto na origem.
fn caixa(c: f64, l: f64, e: f64, material: Option<usize>) -> Malha {
    let p = [
        [0.0, 0.0, 0.0],
        [c, 0.0, 0.0],
        [c, l, 0.0],
        [0.0, l, 0.0],
        [0.0, 0.0, e],
        [c, 0.0, e],
        [c, l, e],
        [0.0, l, e],
    ];
    const FACES: [[usize; 3]; 12] = [
        [0, 2, 1],
        [0, 3, 2],
        [4, 5, 6],
        [4, 6, 7],
        [0, 1, 5],
        [0, 5, 4],
        [1, 2, 6],
        [1, 6, 5],
        [2, 3, 7],
        [2, 7, 6],
        [3, 0, 4],
        [3, 4, 7],
    ];
    Malha {
        nome: Some("caixa".to_string()),
        triangulos: FACES
            .iter()
            .map(|f| Triangulo {
                posicoes: [p[f[0]], p[f[1]], p[f[2]]],
                uvs: None,
                uv_para_veio: true,
                material,
            })
            .collect(),
        extras: None,
    }
}

fn erro(bruta: CenaBruta) -> ErroCena {
    montar(bruta, &Opcoes::default()).expect_err("deveria dar erro")
}

fn hierarquia(erro: ErroCena) -> (usize, ProblemaHierarquia) {
    match erro {
        ErroCena::HierarquiaInvalida { no, problema } => (no, problema),
        outro => panic!("esperava HierarquiaInvalida, veio {outro:?}"),
    }
}

#[test]
fn cena_vazia() {
    let cena = montar(bruta(Vec::new(), &[]), &Opcoes::default()).unwrap();
    assert!(cena.nos.is_empty());
    assert!(cena.raizes.is_empty());
}

#[test]
fn copia_os_campos_comuns() {
    let mut b = bruta(vec![no(&[])], &[0]);
    b.formato = Formato::TresDs;
    b.mm_por_unidade = 25.4;
    b.unidade_informada = true;
    b.eixo_para_cima = Eixo::Z;
    b.avisos = vec!["um aviso".to_string()];
    b.gerador = Some("programa".to_string());
    b.texturas = vec![Textura {
        nome: None,
        arquivo: Some("a.png".to_string()),
        bytes: None,
    }];
    let cena = montar(b, &Opcoes::default()).unwrap();
    assert_eq!(cena.formato, Formato::TresDs);
    assert_eq!(cena.mm_por_unidade, 25.4);
    assert!(cena.unidade_informada);
    assert_eq!(cena.eixo_para_cima, Eixo::Z);
    assert_eq!(cena.avisos, vec!["um aviso".to_string()]);
    assert_eq!(cena.gerador.as_deref(), Some("programa"));
    assert_eq!(cena.texturas.len(), 1);
}

#[test]
fn pre_ordem_com_indice_de_origem() {
    // Ordem de entrada embaralhada: 2 é raiz com filhos [0, 3]; 0 tem o filho 1; 3 é
    // folha; 4 é outra raiz.
    let nos = vec![no(&[1]), no(&[]), no(&[0, 3]), no(&[]), no(&[])];
    let cena = montar(bruta(nos, &[2, 4]), &Opcoes::default()).unwrap();
    let origens: Vec<usize> = cena.nos.iter().map(|n| n.indice_origem).collect();
    assert_eq!(origens, vec![2, 0, 1, 3, 4]);
    assert_eq!(cena.raizes, vec![0, 4]);
    assert_eq!(cena.nos[0].filhos, vec![1, 3]);
    assert_eq!(cena.nos[1].filhos, vec![2]);
    assert_eq!(cena.nos[1].pai, Some(0));
    assert_eq!(cena.nos[2].pai, Some(1));
    assert_eq!(cena.nos[3].pai, Some(0));
    assert_eq!(cena.nos[4].pai, None);
}

#[test]
fn matriz_global_e_o_produto_das_locais() {
    let mut raiz = no(&[1]);
    raiz.matriz_local = translacao(10.0, 0.0, 0.0);
    let mut meio = no(&[2]);
    meio.matriz_local = escala(2.0);
    let mut folha = no(&[]);
    folha.matriz_local = translacao(1.0, 2.0, 3.0);
    let cena = montar(bruta(vec![raiz, meio, folha], &[0]), &Opcoes::default()).unwrap();
    assert_eq!(cena.nos[0].matriz_global, translacao(10.0, 0.0, 0.0));
    // Escala 2 depois da translação 10.
    let mut esperado = escala(2.0);
    esperado[12] = 10.0;
    assert_eq!(cena.nos[1].matriz_global, esperado);
    // A translação da folha é dobrada pela escala do pai.
    assert_eq!(cena.nos[2].matriz_local, translacao(1.0, 2.0, 3.0));
    assert_eq!(cena.nos[2].matriz_global[12..15], [12.0, 4.0, 6.0]);
}

#[test]
fn mede_a_malha_de_cada_no_na_posicao_global() {
    let mut b = bruta(vec![no(&[1]), no(&[])], &[0]);
    b.nos[0].matriz_local = escala(1000.0);
    b.nos[1].malha = Some(0);
    b.malhas = vec![caixa(0.6, 0.4, 0.018, None)];
    b.mm_por_unidade = 1.0;
    let cena = montar(b, &Opcoes::default()).unwrap();
    assert!(cena.nos[0].candidata.is_none());
    let c = cena.nos[1].candidata.expect("candidata");
    assert!((c.comprimento_mm - 600.0).abs() < 1e-6);
    assert!((c.largura_mm - 400.0).abs() < 1e-6);
    assert!((c.espessura_mm - 18.0).abs() < 1e-6);
    // Malha de um corpo só: sem corpos.
    assert!(cena.nos[1].corpos.is_empty());
}

#[test]
fn a_unidade_da_cena_entra_na_medicao() {
    let mut b = bruta(vec![no(&[])], &[0]);
    b.nos[0].malha = Some(0);
    b.malhas = vec![caixa(0.6, 0.4, 0.018, None)];
    b.mm_por_unidade = 1000.0;
    let cena = montar(b, &Opcoes::default()).unwrap();
    let c = cena.nos[0].candidata.expect("candidata");
    assert!((c.comprimento_mm - 600.0).abs() < 1e-6);
}

#[test]
fn nos_fora_das_raizes_sao_descartados() {
    let nos = vec![no(&[]), no(&[]), no(&[])];
    let cena = montar(bruta(nos, &[1]), &Opcoes::default()).unwrap();
    assert_eq!(cena.nos.len(), 1);
    assert_eq!(cena.nos[0].indice_origem, 1);
}

// ---------------------------------------------------------------------------
// Hierarquia
// ---------------------------------------------------------------------------

#[test]
fn ciclo_a_partir_da_raiz() {
    // O ciclo passa pela raiz: 0 -> 1 -> 0.
    let erro = erro(bruta(vec![no(&[1]), no(&[0])], &[0]));
    assert_eq!(hierarquia(erro), (0, ProblemaHierarquia::Ciclo));
}

#[test]
fn no_que_e_filho_de_si_mesmo() {
    let erro = erro(bruta(vec![no(&[0])], &[0]));
    assert_eq!(hierarquia(erro), (0, ProblemaHierarquia::Ciclo));
}

#[test]
fn ciclo_fora_das_raizes_tambem_e_erro() {
    // 0 é a raiz; 1 e 2 formam um ciclo que ninguém alcança.
    let erro = erro(bruta(vec![no(&[]), no(&[2]), no(&[1])], &[0]));
    let (_, problema) = hierarquia(erro);
    assert_eq!(problema, ProblemaHierarquia::Ciclo);
}

#[test]
fn ciclo_sem_raizes() {
    let erro = erro(bruta(vec![no(&[1]), no(&[0])], &[]));
    let (_, problema) = hierarquia(erro);
    assert_eq!(problema, ProblemaHierarquia::Ciclo);
}

#[test]
fn dois_pais() {
    let erro = erro(bruta(vec![no(&[2]), no(&[2]), no(&[])], &[0, 1]));
    assert_eq!(hierarquia(erro), (2, ProblemaHierarquia::DoisPais));
}

#[test]
fn mesmo_filho_duas_vezes_no_mesmo_pai() {
    let erro = erro(bruta(vec![no(&[1, 1]), no(&[])], &[0]));
    assert_eq!(hierarquia(erro), (1, ProblemaHierarquia::DoisPais));
}

#[test]
fn raiz_que_tem_pai() {
    // 1 é filho de 0, mas também foi dado como raiz.
    let erro = erro(bruta(vec![no(&[1]), no(&[])], &[0, 1]));
    assert_eq!(hierarquia(erro), (1, ProblemaHierarquia::DoisPais));
}

#[test]
fn raiz_repetida() {
    let erro = erro(bruta(vec![no(&[])], &[0, 0]));
    assert_eq!(hierarquia(erro), (0, ProblemaHierarquia::DoisPais));
}

#[test]
fn cadeia_profunda_nao_estoura_a_pilha() {
    let n = 200_000;
    let nos: Vec<NoBruto> = (0..n)
        .map(|i| if i + 1 < n { no(&[i + 1]) } else { no(&[]) })
        .collect();
    let mut opcoes = Opcoes::default();
    opcoes.limites.max_nos = n;
    let cena = montar(bruta(nos, &[0]), &opcoes).unwrap();
    assert_eq!(cena.nos.len(), n);
    assert_eq!(cena.nos[n - 1].pai, Some(n - 2));
}

#[test]
fn ciclo_longo_nao_estoura_a_pilha() {
    let n = 200_000;
    let nos: Vec<NoBruto> = (0..n).map(|i| no(&[(i + 1) % n])).collect();
    let mut opcoes = Opcoes::default();
    opcoes.limites.max_nos = n;
    let erro = montar(bruta(nos, &[0]), &opcoes).unwrap_err();
    assert_eq!(hierarquia(erro).1, ProblemaHierarquia::Ciclo);
}

// ---------------------------------------------------------------------------
// Índices fora do intervalo
// ---------------------------------------------------------------------------

fn fora(o_que: &'static str, indice: usize, total: usize) -> ErroCena {
    ErroCena::IndiceForaDoIntervalo {
        o_que,
        indice,
        total,
    }
}

#[test]
fn indice_de_raiz_fora_do_intervalo() {
    assert_eq!(erro(bruta(vec![no(&[])], &[1])), fora("nó", 1, 1));
}

#[test]
fn indice_de_filho_fora_do_intervalo() {
    assert_eq!(erro(bruta(vec![no(&[5])], &[0])), fora("nó", 5, 1));
}

#[test]
fn indice_de_filho_fora_do_intervalo_em_no_fora_das_raizes() {
    let b = bruta(vec![no(&[]), no(&[7])], &[0]);
    assert_eq!(erro(b), fora("nó", 7, 2));
}

#[test]
fn indice_de_malha_fora_do_intervalo() {
    let mut b = bruta(vec![no(&[])], &[0]);
    b.nos[0].malha = Some(0);
    assert_eq!(erro(b), fora("malha", 0, 0));
}

#[test]
fn indice_de_material_fora_do_intervalo() {
    let mut b = bruta(Vec::new(), &[]);
    b.malhas = vec![caixa(1.0, 1.0, 1.0, Some(3))];
    b.materiais = vec![Material {
        nome: None,
        cor_base: [1.0; 4],
        textura_cor_base: None,
        opacidade: 1.0,
        vidro: false,
        extras: None,
    }];
    assert_eq!(erro(b), fora("material", 3, 1));
}

#[test]
fn indice_de_textura_fora_do_intervalo() {
    let mut b = bruta(Vec::new(), &[]);
    b.materiais = vec![Material {
        nome: None,
        cor_base: [1.0; 4],
        textura_cor_base: Some(2),
        opacidade: 1.0,
        vidro: false,
        extras: None,
    }];
    assert_eq!(erro(b), fora("textura", 2, 0));
}

// ---------------------------------------------------------------------------
// Limites e valores não finitos
// ---------------------------------------------------------------------------

#[test]
fn max_nos() {
    let mut opcoes = Opcoes::default();
    opcoes.limites.max_nos = 2;
    let erro = montar(bruta(vec![no(&[]), no(&[]), no(&[])], &[0]), &opcoes).unwrap_err();
    assert_eq!(
        erro,
        ErroCena::LimiteExcedido {
            limite: "o número de nós",
            valor: 3,
            maximo: 2,
        }
    );
    // No limite, passa.
    opcoes.limites.max_nos = 3;
    assert!(montar(bruta(vec![no(&[]), no(&[]), no(&[])], &[0]), &opcoes).is_ok());
}

#[test]
fn orcamento_de_triangulos_medidos_nao_e_erro() {
    // Dois nós com a mesma malha (12 triângulos) e a mesma matriz: o segundo sai do cache e não
    // gasta orçamento. Com 11 de orçamento, o primeiro não cabe: a cena sai sem erro, sem medir
    // nenhum dos dois, com a informação de que a medição ficou incompleta.
    let mut b = bruta(vec![no(&[1, 2]), no(&[]), no(&[])], &[0]);
    b.nos[1].malha = Some(0);
    b.nos[2].malha = Some(0);
    b.malhas = vec![caixa(600.0, 400.0, 18.0, None)];
    let mut opcoes = Opcoes::default();
    opcoes.limites.max_triangulos_medidos = 11;
    let cena = montar(b.clone(), &opcoes).expect("o orçamento estourado não é erro");
    assert_eq!(
        cena.medicao_incompleta,
        Some(MedicaoIncompleta {
            nos_sem_medir: 2,
            limite: 11,
        })
    );
    assert!(cena.nos.iter().all(|n| n.candidata.is_none()));

    // Com 12 cabe o primeiro nó, e o segundo sai do cache: a medição termina inteira.
    opcoes.limites.max_triangulos_medidos = 12;
    let cena = montar(b, &opcoes).unwrap();
    assert_eq!(cena.medicao_incompleta, None);
    assert!(cena.nos[1].candidata.is_some());
    assert!(cena.nos[2].candidata.is_some());
}

#[test]
fn matriz_local_nao_finita() {
    for ruim in [f64::NAN, f64::INFINITY] {
        let mut b = bruta(vec![no(&[])], &[0]);
        b.nos[0].matriz_local[12] = ruim;
        let cena = montar(b, &Opcoes::default()).unwrap();
        assert!(cena.nos[0].malha.is_none());
        assert!(cena.ocorrencias.iter().any(|o| {
            o.codigo == importador::CodigoDeOcorrencia::MatrizNaoFinita && o.no == Some(0)
        }));
    }
}

#[test]
fn escalas_acumuladas_que_estouram() {
    let nos: Vec<NoBruto> = (0..3)
        .map(|i| {
            let filhos: Vec<usize> = if i < 2 { vec![i + 1] } else { Vec::new() };
            let mut n = no(&filhos);
            n.matriz_local = escala(1e200);
            n
        })
        .collect();
    let cena = montar(bruta(nos, &[0]), &Opcoes::default()).unwrap();
    assert!(
        cena.ocorrencias
            .iter()
            .any(|o| { o.codigo == importador::CodigoDeOcorrencia::MatrizNaoFinita })
    );
}

#[test]
fn unidade_nao_finita() {
    let mut b = bruta(vec![no(&[])], &[0]);
    b.mm_por_unidade = f64::NAN;
    assert!(matches!(erro(b), ErroCena::ValorNaoFinito { .. }));
}

#[test]
fn avisos_demais_sao_cortados_em_cem() {
    let mut b = bruta(Vec::new(), &[]);
    b.avisos = (0..250).map(|i| format!("aviso {i}")).collect();
    let cena = montar(b, &Opcoes::default()).unwrap();
    assert_eq!(cena.avisos.len(), 100);
    assert_eq!(cena.avisos[98], "aviso 98");
    assert!(cena.avisos[99].contains("151"), "{}", cena.avisos[99]);
    let mut b = bruta(Vec::new(), &[]);
    b.avisos = (0..100).map(|i| format!("aviso {i}")).collect();
    assert_eq!(montar(b, &Opcoes::default()).unwrap().avisos.len(), 100);
}

#[test]
fn mensagens_em_portugues() {
    let casos = [
        ErroCena::LimiteExcedido {
            limite: "o número de nós",
            valor: 3,
            maximo: 2,
        },
        ErroCena::ValorNaoFinito {
            onde: "a matriz".to_string(),
        },
        ErroCena::HierarquiaInvalida {
            no: 4,
            problema: ProblemaHierarquia::Ciclo,
        },
        ErroCena::HierarquiaInvalida {
            no: 4,
            problema: ProblemaHierarquia::DoisPais,
        },
        fora("malha", 1, 0),
    ];
    for caso in casos {
        let texto = caso.to_string();
        assert!(texto.ends_with('.'), "{texto}");
        assert!(texto.chars().any(|c| c.is_alphabetic()));
        let _: &dyn std::error::Error = &caso;
    }
}

#[test]
fn erro_gltf_converte_cada_variante_do_erro_da_cena() {
    use importador::gltf::ErroGltf;
    assert_eq!(
        ErroGltf::from(ErroCena::LimiteExcedido {
            limite: "o número de nós",
            valor: 3,
            maximo: 2,
        }),
        ErroGltf::LimiteExcedido {
            limite: "o número de nós",
            valor: 3,
            maximo: 2,
        }
    );
    assert_eq!(
        ErroGltf::from(ErroCena::ValorNaoFinito {
            onde: "x".to_string()
        }),
        ErroGltf::ValorNaoFinito {
            onde: "x".to_string()
        }
    );
    assert_eq!(
        ErroGltf::from(ErroCena::HierarquiaInvalida {
            no: 1,
            problema: ProblemaHierarquia::Ciclo,
        }),
        ErroGltf::HierarquiaInvalida {
            no: 1,
            problema: ProblemaHierarquia::Ciclo,
        }
    );
    assert_eq!(
        ErroGltf::from(fora("malha", 2, 1)),
        ErroGltf::IndiceForaDoIntervalo {
            o_que: "malha",
            indice: 2,
            total: 1,
        }
    );
}

// ---------------------------------------------------------------------------
// Cancelamento e progresso
// ---------------------------------------------------------------------------

#[test]
fn montar_acompanhado_cancelado_antes_devolve_cancelado() {
    let b = bruta(vec![no(&[])], &[0]);
    let acomp = importador::Acompanhamento::default();
    acomp.cancelar();
    let erro = importador::cena::montar_acompanhado(b, &Opcoes::default(), &acomp).unwrap_err();
    assert_eq!(erro, ErroCena::Cancelado);
    assert_eq!(erro.to_string(), "Importação cancelada.");
}

#[test]
fn cancelar_no_meio_da_medicao_para_em_menos_de_1_segundo() {
    // As cópias saem do cache (a chave ignora a posição), então a medição é rápida: quem a segura é o gancho abaixo.
    let nos: Vec<NoBruto> = (0..20_000)
        .map(|i| {
            let mut n = no(&[]);
            n.matriz_local = translacao(i as f64 * 700.0, 0.0, 0.0);
            n.malha = Some(0);
            n
        })
        .collect();
    let raizes: Vec<usize> = (0..nos.len()).collect();
    let mut b = bruta(nos, &raizes);
    b.malhas = vec![caixa(600.0, 400.0, 18.0, None)];
    let acomp = importador::Acompanhamento::default();
    // A partir de 20% cada consulta espera 1 ms: sobram 16 mil nós, ou seja, pelo menos 16 s de medição.
    // Sem isso, em máquina rápida a medição acaba antes de dar tempo de cancelar.
    acomp.definir_gancho_de_consultas(|p| {
        if p.fracao.is_some_and(|f| f >= 0.2) {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    });
    let de_dentro = acomp.clone();
    let trabalho = std::thread::spawn(move || {
        importador::cena::montar_acompanhado(b, &Opcoes::default(), &de_dentro)
    });
    // Espera a medição andar um pouco (a etapa e a fração chegam pelo progresso).
    let inicio = std::time::Instant::now();
    loop {
        let progresso = acomp.progresso();
        if progresso.fracao.is_some_and(|f| f >= 0.2) {
            assert_eq!(progresso.etapa, "Analisando peças");
            break;
        }
        assert!(
            inicio.elapsed() < std::time::Duration::from_secs(60) && !trabalho.is_finished(),
            "a medição terminou (ou demorou demais) antes de dar tempo de cancelar"
        );
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    let sinal = std::time::Instant::now();
    acomp.cancelar();
    let resultado = trabalho.join().unwrap();
    assert!(
        sinal.elapsed() < std::time::Duration::from_secs(1),
        "o cancelamento demorou {:?}",
        sinal.elapsed()
    );
    assert_eq!(resultado.unwrap_err(), ErroCena::Cancelado);
}
