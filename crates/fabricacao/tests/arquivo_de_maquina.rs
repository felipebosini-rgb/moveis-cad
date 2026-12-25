//! O arquivo de máquina (`.axmaq`): ida e volta, cada recusa e o autoteste da importação.

mod comum;

use comum::{cadastro_de_maquina, mm};
use fabricacao::arquivo_de_maquina::TAMANHO_MAXIMO;
use fabricacao::maquina::{
    ConfigGcode, EixoDaMesa, ModoDosArcos, TipoFerramenta, UsoDaFresa, ZeroZ,
};
use fabricacao::perfil::Canto;
use fabricacao::{ArquivoDeMaquina, ErroDoArquivo, ler_arquivo_de_maquina};
use serde_json::{Value, json};

/// A máquina dos testes com o dialeto genérico, sem os campos opcionais.
fn generica() -> ArquivoDeMaquina {
    let mut maquina = cadastro_de_maquina();
    maquina.gcode = Some(ConfigGcode::generico());
    ArquivoDeMaquina {
        nome: "Máquina genérica".to_owned(),
        fabricante: None,
        modelo: None,
        comando: None,
        observacoes: None,
        maquina,
        exemplo_de_saida: None,
        avisos: vec![],
    }
}

fn gcode(a: &mut ArquivoDeMaquina) -> &mut ConfigGcode {
    a.maquina.gcode.as_mut().expect("tem dialeto")
}

fn ler(a: &ArquivoDeMaquina) -> Result<ArquivoDeMaquina, ErroDoArquivo> {
    ler_arquivo_de_maquina(a.para_json().as_bytes())
}

/// O JSON da genérica, com uma mudança.
fn json_com(mudar: impl FnOnce(&mut Value)) -> Vec<u8> {
    let mut v: Value = serde_json::from_str(&generica().para_json()).expect("o JSON é bom");
    mudar(&mut v);
    v.to_string().into_bytes()
}

fn problemas(bytes: &[u8]) -> Vec<String> {
    match ler_arquivo_de_maquina(bytes) {
        Err(ErroDoArquivo::Problemas(p)) => p,
        outro => panic!("esperava problemas do cadastro: {outro:?}"),
    }
}

#[test]
fn ida_e_volta_com_todos_os_campos_e_sem_os_opcionais() {
    let simples = generica();
    let json = simples.para_json();
    for ausente in [
        "fabricante",
        "\"modelo\"",
        "comando",
        "observacoes",
        "exemplo_de_saida",
    ] {
        assert!(!json.contains(ausente), "{ausente} não é escrito: {json}");
    }
    let v: Value = serde_json::from_str(&json).expect("JSON");
    assert_eq!(v["tipo"], json!("axiordos_maquina"));
    assert_eq!(v["versao"], json!(1));
    assert_eq!(ler(&simples), Ok(simples.clone()));

    let mut completa = generica();
    completa.fabricante = Some("Fábrica de teste".to_owned());
    completa.modelo = Some("M".repeat(80));
    completa.comando = Some("Comando".to_owned());
    completa.observacoes = Some("Primeira linha\nSegunda linha".to_owned());
    completa.exemplo_de_saida = Some(completa.gerar_exemplo().expect("o exemplo sai"));
    let lida = ler(&completa).expect("a completa é aceita");
    assert_eq!(lida, completa);
    assert_eq!(lida.para_json(), completa.para_json());
}

#[test]
fn marca_de_ordem_de_bytes_no_comeco_e_aceita() {
    let mut bytes = b"\xEF\xBB\xBF".to_vec();
    bytes.extend(generica().para_json().bytes());
    assert_eq!(ler_arquivo_de_maquina(&bytes), Ok(generica()));
}

#[test]
fn tipo_versao_e_json_errados_sao_recusados() {
    use ErroDoArquivo::{Json, MuitoGrande, OutroTipo, VersaoInvalida, VersaoMaisNova};
    // Um perfil, ou outro JSON qualquer.
    assert_eq!(ler_arquivo_de_maquina(b"{}"), Err(OutroTipo));
    let outro = json_com(|v| v["tipo"] = json!("axiordos_perfil"));
    assert_eq!(ler_arquivo_de_maquina(&outro), Err(OutroTipo));

    // Versão nova com um campo que este programa não conhece: a resposta é "atualize".
    let nova = json_com(|v| {
        v["versao"] = json!(2);
        v["campo_do_futuro"] = json!(true);
    });
    let erro = ler_arquivo_de_maquina(&nova).expect_err("versão 2");
    assert_eq!(erro, VersaoMaisNova(2));
    assert!(erro.to_string().contains("programa mais novo"), "{erro}");
    for versao in [json!(0), json!(-1), json!(1.5), json!("1"), Value::Null] {
        let b = json_com(|v| v["versao"] = versao.clone());
        assert_eq!(ler_arquivo_de_maquina(&b), Err(VersaoInvalida), "{versao}");
    }

    let json_ruim: [(&str, Vec<u8>); 8] = [
        ("vazio", vec![]),
        ("cortado", generica().para_json().as_bytes()[..200].to_vec()),
        ("não é UTF-8", vec![b'"', 0xFF, b'"']),
        (
            "sem nome",
            json_com(|v| {
                v.as_object_mut().expect("objeto").remove("nome");
            }),
        ),
        (
            "sem máquina",
            json_com(|v| {
                v.as_object_mut().expect("objeto").remove("maquina");
            }),
        ),
        ("campo a mais", json_com(|v| v["script"] = json!("rm"))),
        (
            "campo a mais na máquina",
            json_com(|v| v["maquina"]["mesa"]["macro"] = json!("x")),
        ),
        (
            "campo a mais no dialeto",
            json_com(|v| v["maquina"]["gcode"]["pos"] = json!("x")),
        ),
    ];
    for (nome, bytes) in json_ruim {
        let r = ler_arquivo_de_maquina(&bytes);
        assert!(matches!(r, Err(Json(_))), "{nome}: {r:?}");
    }

    // O limite vale antes de ler: espaço no fim é JSON bom, e um byte a mais recusa.
    let mut cheio = generica().para_json().into_bytes();
    cheio.resize(TAMANHO_MAXIMO, b' ');
    assert!(ler_arquivo_de_maquina(&cheio).is_ok());
    cheio.push(b' ');
    assert_eq!(ler_arquivo_de_maquina(&cheio), Err(MuitoGrande));
}

#[test]
fn textos_fora_do_limite_sao_recusados() {
    for campo in ["nome", "fabricante", "modelo", "comando"] {
        let com = |texto: String| json_com(|v| v[campo] = json!(texto));
        // Conta caractere, e não byte.
        assert!(
            ler_arquivo_de_maquina(&com("ç".repeat(80))).is_ok(),
            "{campo}"
        );
        for ruim in ["ç".repeat(81), "a\nb".to_owned(), "a\u{2028}b".to_owned()] {
            let p = problemas(&com(ruim));
            assert_eq!(p.len(), 1, "{p:?}");
            assert!(p[0].starts_with(campo), "{p:?}");
        }
    }
    let obs = |texto: String| json_com(|v| v["observacoes"] = json!(texto));
    assert!(ler_arquivo_de_maquina(&obs("a\n".repeat(500))).is_ok());
    assert_eq!(problemas(&obs("a".repeat(1_001))).len(), 1);
    assert_eq!(problemas(&obs("a\tb".to_owned())).len(), 1);
    assert_eq!(problemas(&json_com(|v| v["nome"] = json!("  "))).len(), 1);
}

#[test]
fn problemas_do_cadastro_vem_todos_juntos() {
    let bytes = json_com(|v| {
        v["nome"] = json!("");
        v["maquina"]["mesa"]["altura_segura"] = json!(0.0);
        v["maquina"]["ferramentas"][0]["rotacao"] = json!(0);
        v["maquina"]["gcode"]["corte"] = json!("G1 X{x}{y} Z{z} F{f}");
        v["maquina"]
            .as_object_mut()
            .expect("objeto")
            .remove("corte");
    });
    let p = problemas(&bytes);
    for campo in [
        "nome",
        "maquina.corte",
        "maquina.mesa.altura_segura",
        "maquina.ferramentas[0].rotacao",
        "maquina.gcode.corte",
    ] {
        assert!(p.iter().any(|m| m.starts_with(campo)), "{campo}: {p:?}");
    }
    let sem_gcode = json_com(|v| {
        v["maquina"]
            .as_object_mut()
            .expect("objeto")
            .remove("gcode");
    });
    let p = problemas(&sem_gcode);
    assert!(p.len() == 1 && p[0].starts_with("maquina.gcode"), "{p:?}");
}

#[test]
fn piso_da_altura_segura_e_2_mm() {
    // Quem escreve em metros (0,015) ou em centímetros (1,5) ganha folga quase nula: o piso recusa.
    for (altura, mostrado) in [(0.015, "0.015"), (1.999, "1.999")] {
        let p = problemas(&json_com(|v| {
            v["maquina"]["mesa"]["altura_segura"] = json!(altura)
        }));
        let linha = format!("maquina.mesa.altura_segura: tem {mostrado} mm, e o mínimo é 2 mm");
        assert!(p.contains(&linha), "{altura}: {p:?}");
    }
    let mut aceita = generica();
    aceita.maquina.mesa.altura_segura = mm(2.0);
    assert!(ler(&aceita).is_ok());
    // Zero é de `validar`, uma vez só: o piso não repete o recado.
    let p = problemas(&json_com(|v| {
        v["maquina"]["mesa"]["altura_segura"] = json!(0.0)
    }));
    let da_altura: Vec<&String> = p
        .iter()
        .filter(|m| m.starts_with("maquina.mesa.altura_segura"))
        .collect();
    assert_eq!(da_altura.len(), 1, "{p:?}");
    assert!(
        da_altura[0].contains("use mais que 0 e até 500 mm"),
        "{p:?}"
    );
}

#[test]
fn arquivo_da_maquina_com_altura_de_1_5_mm_nao_sai() {
    let mut arquivo = generica();
    arquivo.exemplo_de_saida = None;
    let catalogo = fabricacao::perfis_da_empresa::CatalogoDePerfis::novo();
    let mut perfil =
        fabricacao::maquina_no_perfil::perfil_da_maquina(&arquivo, &catalogo, "Oficina de teste")
            .expect("importa");
    perfil.maquina.as_mut().expect("máquina").mesa.altura_segura = mm(1.5);
    let erro = fabricacao::maquina_no_perfil::arquivo_da_maquina(&perfil)
        .expect_err("altura de 1,5 mm não pode sair");
    assert!(
        matches!(
            erro,
            fabricacao::maquina_no_perfil::ErroAoSalvar::NaoSeriaAceito(_)
        ),
        "{erro}"
    );
    assert!(erro.to_string().contains("o mínimo é 2 mm"), "{erro}");
}

#[test]
fn autoteste_passa_nos_quatro_cantos_nos_dois_arcos_e_nos_dois_zeros() {
    for origem in [
        Canto::InferiorEsquerdo,
        Canto::InferiorDireito,
        Canto::SuperiorEsquerdo,
        Canto::SuperiorDireito,
    ] {
        for eixo in [EixoDaMesa::X, EixoDaMesa::Y] {
            for zero_z in [ZeroZ::TopoDaChapa, ZeroZ::MesaDeSacrificio] {
                for arcos in [ModoDosArcos::CentroRelativo, ModoDosArcos::SoRetas] {
                    for casas in [2, 3] {
                        let mut a = generica();
                        a.maquina.mesa.origem = origem;
                        a.maquina.mesa.comprimento_da_chapa_em = eixo;
                        a.maquina.mesa.zero_z = zero_z;
                        gcode(&mut a).arcos = arcos;
                        gcode(&mut a).casas_decimais = casas;
                        a.exemplo_de_saida = Some(a.gerar_exemplo().expect("sai"));
                        assert_eq!(ler(&a), Ok(a.clone()));
                    }
                }
            }
        }
    }
}

/// A peça de prova, com os números feitos à mão: furo de 5 mm em (100, 150) e retângulo de (200, 100) a
/// (350, 200) com cantos de 20 mm, o de cima e da direita côncavo. A rampa do cadastro é de 20 mm por
/// passada de 5 mm, e o lado livre tem 110 mm: cabe.
#[test]
fn o_exemplo_e_a_peca_de_prova() {
    let linhas = generica().gerar_exemplo().expect("sai");
    // Sem o cabeçalho e os outros comentários do programa.
    assert_eq!(
        linhas,
        [
            "G21",
            "G17",
            "G90",
            "G94",
            "G40",
            "G49",
            "G80",
            "M5",
            "M6 T2",
            "G43 H2",
            "S18000 M3",
            "G0 Z50.000",
            "G0 X100.000 Y150.000",
            "G0 Z10.000",
            "G1 X100.000 Y150.000 Z-5.000 F3000",
            "G0 Z10.000",
            "G0 Z50.000",
            "M5",
            "M6 T1",
            "G43 H1",
            "S18000 M3",
            "G0 Z50.000",
            "G0 X330.000 Y100.000",
            "G0 Z10.000",
            "G1 X330.000 Y100.000 Z0.000 F3000",
            "G1 X220.000 Y100.000 Z-5.000 F3000",
            "G2 X200.000 Y120.000 Z-5.000 I0.000 J20.000 F6000",
            "G1 X200.000 Y180.000 Z-5.000 F6000",
            "G2 X220.000 Y200.000 Z-5.000 I20.000 J0.000 F6000",
            "G1 X330.000 Y200.000 Z-5.000 F6000",
            "G3 X350.000 Y180.000 Z-5.000 I20.000 J0.000 F6000",
            "G1 X350.000 Y120.000 Z-5.000 F6000",
            "G2 X330.000 Y100.000 Z-5.000 I-20.000 J0.000 F6000",
            "G1 X220.000 Y100.000 Z-5.000 F6000",
            "G0 Z10.000",
            "G0 Z50.000",
            "M5",
            "G0 X0 Y0",
            "M30",
        ]
    );
}

#[test]
fn a_prova_nao_passa_do_que_a_ferramenta_aguenta_nem_da_rampa() {
    let fundo = |a: &ArquivoDeMaquina, ferramenta: &str| -> f64 {
        let linhas = a.gerar_exemplo().expect("sai");
        let troca = format!("M6 {ferramenta}");
        linhas
            .iter()
            .skip_while(|l| **l != troca)
            .skip(1)
            .take_while(|l| !l.starts_with("M6 "))
            .filter(|l| l.starts_with("G1 "))
            .filter_map(|l| l.split(" Z").nth(1)?.split(' ').next()?.parse().ok())
            .fold(0.0, f64::min)
    };
    let mut a = generica();
    a.maquina.ferramentas[1].comprimento_util = mm(4.0);
    a.maquina.ferramentas[1].profundidade_por_passada = mm(3.5);
    a.maquina.ferramentas[0].profundidade_por_passada = mm(2.0);
    assert_eq!(fundo(&a, "T2"), -3.5, "a passada da broca");
    assert_eq!(fundo(&a, "T1"), -2.0, "a passada da fresa");
    a.maquina.ferramentas[1].comprimento_util = mm(3.5);
    a.maquina.ferramentas[1].profundidade_por_passada = mm(3.5);
    assert_eq!(fundo(&a, "T2"), -3.5, "o comprimento da broca");
    // Rampa de 220 mm num lado de 110: só metade da passada.
    let corte = a.maquina.corte.as_mut().expect("corte");
    corte.comprimento_da_rampa = mm(220.0);
    assert_eq!(fundo(&a, "T1"), -1.0, "a inclinação da rampa");
}

#[test]
fn so_com_broca_e_so_com_fresa() {
    let com = |tipo: TipoFerramenta| {
        let mut a = generica();
        a.maquina.ferramentas.retain(|f| f.tipo == tipo);
        a
    };
    let broca = com(TipoFerramenta::Broca);
    ler(&broca).expect("furadeira");
    let linhas = broca.gerar_exemplo().expect("sai");
    assert_eq!(linhas.iter().filter(|l| l.starts_with("M6 ")).count(), 1);
    assert!(!linhas.iter().any(|l| l.starts_with("G2 ")));

    let fresa = com(TipoFerramenta::Fresa);
    ler(&fresa).expect("só fresa");
    let linhas = fresa.gerar_exemplo().expect("sai");
    assert_eq!(linhas.iter().filter(|l| l.starts_with("M6 ")).count(), 1);
    assert!(linhas.iter().any(|l| l.starts_with("G2 ")));

    // Só uma fresa que não faz contorno: não há com que provar o arquivo.
    let mut rasgo = com(TipoFerramenta::Fresa);
    rasgo
        .maquina
        .ferramentas
        .retain(|f| f.usos.contains(&UsoDaFresa::Rasgo));
    assert_eq!(rasgo.maquina.ferramentas.len(), 1);
    assert_eq!(ler(&rasgo), Err(ErroDoArquivo::SemFerramentaDeProva));
}

#[test]
fn mesa_menor_que_a_chapa_de_prova_e_recusada() {
    let com = |x: f64, y: f64, eixo: EixoDaMesa| {
        let mut a = generica();
        a.maquina.mesa.tamanho_x = mm(x);
        a.maquina.mesa.tamanho_y = mm(y);
        a.maquina.mesa.comprimento_da_chapa_em = eixo;
        ler(&a).map(|_| ())
    };
    let pequena = Err(ErroDoArquivo::MesaPequena);
    assert_eq!(com(400.0, 300.0, EixoDaMesa::X), Ok(()));
    assert_eq!(com(399.0, 300.0, EixoDaMesa::X), pequena);
    assert_eq!(com(400.0, 299.0, EixoDaMesa::X), pequena);
    assert_eq!(com(300.0, 400.0, EixoDaMesa::Y), Ok(()));
    assert_eq!(com(400.0, 300.0, EixoDaMesa::Y), pequena);
}

#[test]
fn modelo_que_faz_outra_coisa_e_recusado_com_a_linha() {
    type Mudar = fn(&mut ConfigGcode);
    let casos: [(&str, Mudar, &str); 6] = [
        (
            "G2 escrito como G3",
            |g| g.arco_horario = "G3 X{x} Y{y} Z{z} I{i} J{j} F{f}".to_owned(),
            "G3 X200.000",
        ),
        (
            "G3 escrito como G2",
            |g| g.arco_anti_horario = "G2 X{x} Y{y} Z{z} I{i} J{j} F{f}".to_owned(),
            "G2 X350.000",
        ),
        (
            "corte em rápido",
            |g| g.corte = "G0 X{x} Y{y} Z{z} F{f}".to_owned(),
            "G0 X100.000 Y150.000 Z-5.000",
        ),
        ("polegada", |g| g.inicio[0] = "G20".to_owned(), "G20"),
        (
            "fuso que não liga",
            |g| g.troca[2] = "S{rpm}".to_owned(),
            "G1 X100.000",
        ),
        (
            "comprimento de outra ferramenta",
            |g| g.troca[1] = "G43 H9".to_owned(),
            "G43 H9",
        ),
    ];
    for (nome, mudar, trecho) in casos {
        let mut a = generica();
        mudar(gcode(&mut a));
        match ler(&a) {
            Err(erro @ ErroDoArquivo::NaoConfere { linha, .. }) => {
                assert!(linha > 0, "{nome}");
                assert!(erro.to_string().contains(trecho), "{nome}: {erro}");
            }
            outro => panic!("{nome}: {outro:?}"),
        }
    }
    // Sem fim de programa a divergência é do programa todo.
    let mut a = generica();
    gcode(&mut a).fim = vec!["M5".to_owned()];
    let r = ler(&a);
    assert!(
        matches!(r, Err(ErroDoArquivo::NaoConfere { linha: 0, .. })),
        "{r:?}"
    );
}

#[test]
fn exemplo_diferente_do_gerado_e_recusado_com_a_primeira_linha() {
    let bom = generica().gerar_exemplo().expect("sai");
    let com = |exemplo: Vec<String>| {
        let mut a = generica();
        a.exemplo_de_saida = Some(exemplo);
        ler(&a)
    };
    assert!(com(bom.clone()).is_ok());

    let mut mudado = bom.clone();
    let i = bom
        .iter()
        .position(|l| l.starts_with("G2 "))
        .expect("tem G2");
    mudado[i] = "G2 X200.000 Y120.001 Z-5.000 I0.000 J20.000 F6000".to_owned();
    mudado[i + 2] = "outra".to_owned();
    let erro = com(mudado.clone()).expect_err("uma linha mudou");
    assert_eq!(
        erro,
        ErroDoArquivo::ExemploDiferente {
            linha: i + 1,
            esperada: Some(mudado[i].clone()),
            gerada: Some(bom[i].clone()),
        }
    );
    let texto = erro.to_string();
    assert!(
        texto.contains("Y120.001") && texto.contains("Y120.000"),
        "{texto}"
    );

    let faltando = bom[..bom.len() - 1].to_vec();
    assert_eq!(
        com(faltando),
        Err(ErroDoArquivo::ExemploDiferente {
            linha: bom.len(),
            esperada: None,
            gerada: Some("M30".to_owned()),
        })
    );
    let mut sobrando = bom.clone();
    sobrando.push("G0 X1".to_owned());
    assert!(com(sobrando).is_err());
    assert!(com(vec![]).is_err(), "exemplo vazio não prova nada");
}

/// O exemplo gravado hoje tem de valer num programa que mude o cabeçalho: comentário e linha vazia não
/// contam, nem no que se gera nem no que está no arquivo.
#[test]
fn comentario_e_linha_vazia_nao_entram_na_comparacao_do_exemplo() {
    let mut a = generica();
    gcode(&mut a).inicio.push(String::new());
    gcode(&mut a).fim_da_ferramenta = vec!["M5 (desliga)".to_owned()];
    let linhas = a.gerar_exemplo().expect("sai");
    assert!(
        linhas.iter().all(|l| !l.contains('(') && !l.is_empty()),
        "{linhas:?}"
    );
    assert!(linhas.contains(&"M5".to_owned()), "{linhas:?}");

    // O mesmo exemplo com outro cabeçalho, no outro estilo, e com linha vazia.
    let mut antigo = vec!["(Outro programa)".to_owned(), String::new()];
    antigo.extend(linhas.iter().map(|l| format!("{l} ; velho")));
    a.exemplo_de_saida = Some(antigo.clone());
    ler(&a).expect("só mudaram comentários");
    // A linha do erro é a do arquivo: a terceira é o primeiro comando.
    antigo[2] = "G20 ; velho".to_owned();
    a.exemplo_de_saida = Some(antigo);
    assert_eq!(
        ler(&a),
        Err(ErroDoArquivo::ExemploDiferente {
            linha: 3,
            esperada: Some("G20".to_owned()),
            gerada: Some("G21".to_owned()),
        })
    );
}

#[test]
fn avisos_do_autoteste_chegam_a_quem_importa_e_nao_vao_para_o_json() {
    assert_eq!(ler(&generica()).expect("a genérica").avisos, [""; 0]);
    let mut a = generica();
    gcode(&mut a).inicio.push("M98 P100".to_owned());
    gcode(&mut a).troca.push("M8".to_owned());
    let lida = ler(&a).expect("são avisos");
    assert_eq!(lida.avisos.len(), 2, "{:?}", lida.avisos);
    assert!(lida.avisos[0].contains("M98") && lida.avisos[1].contains("M8"));
    assert_eq!(lida.para_json(), a.para_json());
    let com_avisos = json_com(|v| v["avisos"] = json!([]));
    assert!(matches!(
        ler_arquivo_de_maquina(&com_avisos),
        Err(ErroDoArquivo::Json(_))
    ));
}

/// Os modelos que levam o Z sem o comprimento da ferramenta, os que desligam o fuso tarde demais e os que
/// andam ou descem abaixo da altura de troca não são instalados.
#[test]
fn modelo_perigoso_fora_do_corte_e_recusado_na_importacao() {
    for (nome, mudar, motivo) in modelos_perigosos() {
        let mut a = generica();
        mudar(gcode(&mut a));
        match ler(&a) {
            Err(ErroDoArquivo::NaoConfere {
                linha, motivo: m, ..
            }) => {
                assert!(linha > 0 && m.contains(motivo), "{nome}: {m}");
            }
            outro => panic!("{nome}: {outro:?}"),
        }
    }
}

/// Nome, mudança no dialeto genérico e motivo da recusa.
type ModeloPerigoso = (&'static str, fn(&mut ConfigGcode), &'static str);

/// Modelos que o conferidor tem de barrar.
fn modelos_perigosos() -> Vec<ModeloPerigoso> {
    fn l(itens: &[&str]) -> Vec<String> {
        itens.iter().map(|i| (*i).to_owned()).collect()
    }
    vec![
        (
            "fim com G49 e Z",
            |g| g.fim = l(&["G49", "G0 Z{z_de_troca}", "G0 X0 Y0", "M30"]),
            "sem o comprimento dela",
        ),
        (
            "troca com o Z antes do G43",
            |g| {
                g.troca = l(&["M6 T{t}", "G0 Z{z_de_troca}", "G43 H{t}", "S{rpm} M3"]);
            },
            "sem o comprimento dela",
        ),
        (
            "fim da ferramenta com G49 e Z",
            |g| g.fim_da_ferramenta = l(&["M5", "G49", "G0 Z{z_de_troca}"]),
            "sem o comprimento dela",
        ),
        (
            "início com G49 e Z",
            |g| g.inicio = l(&["G21", "G17", "G90", "G49", "G0 Z{z_de_troca}"]),
            "antes da primeira troca",
        ),
        (
            "nenhum M5 no fim",
            |g| {
                g.fim_da_ferramenta = vec![];
                g.troca.insert(0, "M5".to_owned());
            },
            "falta M5 antes do fim",
        ),
        (
            "desce logo depois da troca",
            |g| g.troca.push("G0 Z{z_seguro}".to_owned()),
            "sem se saber o X e o Y",
        ),
        (
            "vai baixo para a troca",
            |g| g.fim_da_ferramenta.push("G0 Z{z_seguro}".to_owned()),
            "abaixo da altura de troca",
        ),
        (
            "estaciona baixo",
            |g| g.fim.insert(0, "G0 Z{z_seguro}".to_owned()),
            "depois do último corte",
        ),
    ]
}

#[test]
fn problemas_demais_mostram_os_vinte_primeiros() {
    let com = |ruins: usize| {
        problemas(&json_com(|v| {
            v["maquina"]["gcode"]["troca"]
                .as_array_mut()
                .expect("lista")
                .extend(vec![json!("ç"); ruins]);
        }))
    };
    let p = com(20);
    assert_eq!(p.len(), 20, "{p:?}");
    assert!(p[19].starts_with("maquina.gcode.troca[22]"), "{p:?}");
    let p = com(23);
    assert_eq!(p.len(), 21, "{p:?}");
    assert!(p[19].starts_with("maquina.gcode.troca[22]"), "{p:?}");
    assert_eq!(p[20], "e mais 3");
}

/// Um arquivo dentro de 1 MB não vira uma mensagem de megabytes na tela.
#[test]
fn arquivo_ruim_e_grande_tem_mensagem_curta() {
    let gcode = |campo: &str, valor: Value| json_com(|v| v["maquina"]["gcode"][campo] = valor);
    for (nome, bytes) in [
        (
            "muitas linhas ruins",
            gcode("troca", json!(vec!["ç"; 150_000])),
        ),
        (
            "muitas linhas boas",
            gcode("inicio", json!(vec!["G55"; 100_000])),
        ),
        (
            "uma linha enorme",
            gcode("corte", json!("{a}".repeat(300_000))),
        ),
        (
            "um campo enorme",
            json_com(|v| v["ç".repeat(400_000)] = json!(1)),
        ),
    ] {
        let erro = ler_arquivo_de_maquina(&bytes).expect_err(nome).to_string();
        assert!(erro.len() < 1_000, "{nome}: {} bytes", erro.len());
    }
}

#[test]
fn motivo_do_json_ruim_vai_ate_300_caracteres() {
    // O corte cai no meio de letras de dois bytes, com o começo par e com o começo ímpar.
    for campo in ["ç".repeat(400), format!("a{}", "ç".repeat(400))] {
        match ler_arquivo_de_maquina(&json_com(|v| v[campo.as_str()] = json!(1))) {
            Err(ErroDoArquivo::Json(motivo)) => {
                assert_eq!(motivo.chars().count(), 300, "{motivo}");
                assert!(motivo.contains("çç") && motivo.ends_with('…'), "{motivo}");
            }
            outro => panic!("{outro:?}"),
        }
    }
}

#[test]
fn aviso_repetido_no_autoteste_chega_uma_vez() {
    let mut a = generica();
    for _ in 0..20 {
        gcode(&mut a)
            .inicio
            .extend(["G55".to_owned(), "G54".to_owned()]);
    }
    let lida = ler(&a).expect("são avisos");
    assert_eq!(lida.avisos.len(), 2, "{:?}", lida.avisos);
}
