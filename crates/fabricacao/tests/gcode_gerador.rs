//! Gerador de G-code: programas montados à mão, com o texto esperado escrito à mão (nenhum número
//! esperado vem de chamar o gerador).

use fabricacao::gcode::{ErroGcode, Programa, escrever_programa};
use fabricacao::maquina::{
    ConfigGcode, ConfigMaquina, EixoDaMesa, EstiloDeComentario, Ferramenta, FimDeLinha, Mesa,
    ModoDosArcos, TipoFerramenta, ZeroZ,
};
use fabricacao::perfil::Canto;
use fabricacao::trajetoria::{Movimento, Operacao, TipoDeOperacao};
use modelo::Medida;

/// Chapa de 2750 x 1850 x 18 mm, em micrômetros.
const COMPRIMENTO: i64 = 2_750_000;
const LARGURA: i64 = 1_850_000;
const ESPESSURA: i64 = 18_000;

fn um(v: i32) -> Medida {
    Medida::de_um(v)
}

fn ferramenta(
    posicao: u32,
    nome: &str,
    tipo: TipoFerramenta,
    diametro_um: i32,
    rotacao: u32,
) -> Ferramenta {
    Ferramenta {
        posicao,
        nome: nome.to_owned(),
        tipo,
        diametro: um(diametro_um),
        comprimento_util: um(22_000),
        profundidade_por_passada: um(5_000),
        avanco_de_entrada: 3_000,
        avanco_de_corte: 6_000,
        rotacao,
        usos: Vec::new(),
    }
}

/// Cadastro com a fresa 6 (T1, 18000 rpm) e a broca 8 (T2, 12000 rpm).
fn cadastro(tamanho: (i32, i32), origem: Canto, eixo: EixoDaMesa, zero_z: ZeroZ) -> ConfigMaquina {
    ConfigMaquina {
        mesa: Mesa {
            tamanho_x: um(tamanho.0),
            tamanho_y: um(tamanho.1),
            origem,
            comprimento_da_chapa_em: eixo,
            zero_z,
            altura_segura: um(10_000),
            entrada_maxima_na_mesa: um(500),
        },
        troca_automatica: true,
        ferramentas: vec![
            ferramenta(1, "Fresa 6", TipoFerramenta::Fresa, 6_000, 18_000),
            ferramenta(2, "Broca 8", TipoFerramenta::Broca, 8_000, 12_000),
        ],
        corte: None,
        gcode: None,
    }
}

/// A mesa de 2750 x 1850 mm, zero no canto inferior esquerdo, comprimento em X, zero do Z no topo.
fn padrao() -> ConfigMaquina {
    cadastro(
        (2_750_000, 1_850_000),
        Canto::InferiorEsquerdo,
        EixoDaMesa::X,
        ZeroZ::TopoDaChapa,
    )
}

fn op(tipo: TipoDeOperacao, ferramenta: u32, peca: &str, movimentos: Vec<Movimento>) -> Operacao {
    Operacao {
        tipo,
        ferramenta,
        peca: peca.to_owned(),
        movimentos,
    }
}

fn rapido(x: i64, y: i64, z: i64) -> Movimento {
    Movimento::Rapido { x, y, z }
}

fn corte(x: i64, y: i64, z: i64, avanco: u32) -> Movimento {
    Movimento::Corte { x, y, z, avanco }
}

fn arco(x: i64, y: i64, z: i64, cx: i64, cy: i64, horario: bool, avanco: u32) -> Movimento {
    Movimento::Arco {
        x,
        y,
        z,
        cx,
        cy,
        horario,
        avanco,
    }
}

fn programa<'a>(
    operacoes: &'a [Operacao],
    maquina: &'a ConfigMaquina,
    config: &'a ConfigGcode,
) -> Programa<'a> {
    Programa {
        operacoes,
        maquina,
        config,
        comprimento: COMPRIMENTO,
        largura: LARGURA,
        espessura: ESPESSURA,
        obra: "Casa Teste",
        material: "MDF 18",
        numero: 1,
        total: 1,
    }
}

fn gerar(operacoes: &[Operacao], maquina: &ConfigMaquina, config: &ConfigGcode) -> String {
    escrever_programa(&programa(operacoes, maquina, config)).expect("o programa sai")
}

/// As linhas esperadas, cada uma com o fim de linha dado.
fn montar(linhas: &[&str], fim: &str) -> String {
    let mut texto = String::new();
    for linha in linhas {
        texto.push_str(linha);
        texto.push_str(fim);
    }
    texto
}

/// As três operações do programa de referência (furo com a broca, contorno com a fresa com um arco,
/// e outro furo com a broca, sem peça).
fn programa_de_referencia() -> Vec<Operacao> {
    vec![
        op(
            TipoDeOperacao::Furo,
            2,
            "A-01-01",
            vec![
                rapido(100_000, 200_000, 10_000),
                corte(100_000, 200_000, -18_500, 3_000),
                rapido(100_000, 200_000, 10_000),
            ],
        ),
        op(
            TipoDeOperacao::Contorno,
            1,
            "A-01-01",
            vec![
                rapido(0, 0, 10_000),
                corte(500_000, 0, -18_500, 6_000),
                arco(0, 500_000, -18_500, 0, 0, false, 6_000),
                rapido(0, 500_000, 10_000),
            ],
        ),
        op(
            TipoDeOperacao::Furo,
            2,
            "",
            vec![
                rapido(2_000_000, 1_000_000, 10_000),
                corte(2_000_000, 1_000_000, -18_500, 3_000),
                rapido(2_000_000, 1_000_000, 10_000),
            ],
        ),
    ]
}

#[test]
fn programa_inteiro_pequeno_sai_linha_a_linha_com_crlf() {
    let operacoes = programa_de_referencia();
    let maquina = padrao();
    let config = ConfigGcode::generico();
    let esperado = montar(
        &[
            "(Axiordos Arq - PROGRAMA NAO VALIDADO EM MAQUINA)",
            "(Teste no ar e em material de sacrificio antes de cortar)",
            "(Obra: Casa Teste)",
            "(Chapa 1 de 1: MDF 18 2750 x 1850 x 18 mm)",
            "(Zero: canto inferior esquerdo da chapa, Z no topo da chapa)",
            "(T2 Broca 8 D8 mm 12000 rpm)",
            "(T1 Fresa 6 D6 mm 18000 rpm)",
            "G21",
            "G17",
            "G90",
            "G40",
            "G49",
            "G80",
            "(T2 Broca 8)",
            "M6 T2",
            "G43 H2",
            "S12000 M3",
            "G0 Z10.000",
            "(A-01-01 furo)",
            "G0 X100.000 Y200.000",
            "G1 X100.000 Y200.000 Z-18.500 F3000",
            "G0 Z10.000",
            "M5",
            "(T1 Fresa 6)",
            "M6 T1",
            "G43 H1",
            "S18000 M3",
            "G0 Z10.000",
            "(A-01-01 contorno)",
            "G0 X0.000 Y0.000",
            "G1 X500.000 Y0.000 Z-18.500 F6000",
            "G3 X0.000 Y500.000 Z-18.500 I-500.000 J0.000 F6000",
            "G0 Z10.000",
            "M5",
            "(T2 Broca 8)",
            "M6 T2",
            "G43 H2",
            "S12000 M3",
            "G0 Z10.000",
            "(furo)",
            "G0 X2000.000 Y1000.000",
            "G1 X2000.000 Y1000.000 Z-18.500 F3000",
            "G0 Z10.000",
            "M5",
            "G0 X0 Y0",
            "M30",
        ],
        "\r\n",
    );
    assert_eq!(gerar(&operacoes, &maquina, &config), esperado);
}

#[test]
fn fim_de_linha_lf_troca_so_o_fim() {
    let operacoes = programa_de_referencia();
    let maquina = padrao();
    let mut config = ConfigGcode::generico();
    config.fim_de_linha = FimDeLinha::Lf;
    let texto = gerar(&operacoes, &maquina, &config);
    assert!(!texto.contains('\r'), "LF não tem retorno de carro");
    assert!(texto.starts_with("(Axiordos Arq - PROGRAMA NAO VALIDADO EM MAQUINA)\n"));
    assert!(texto.ends_with("G0 X0 Y0\nM30\n"));
}

#[test]
fn sem_comentarios_o_programa_so_tem_comandos() {
    let operacoes = programa_de_referencia();
    let maquina = padrao();
    let mut config = ConfigGcode::generico();
    config.comentarios = EstiloDeComentario::Nenhum;
    let esperado = montar(
        &[
            "G21",
            "G17",
            "G90",
            "G40",
            "G49",
            "G80",
            "M6 T2",
            "G43 H2",
            "S12000 M3",
            "G0 Z10.000",
            "G0 X100.000 Y200.000",
            "G1 X100.000 Y200.000 Z-18.500 F3000",
            "G0 Z10.000",
            "M5",
            "M6 T1",
            "G43 H1",
            "S18000 M3",
            "G0 Z10.000",
            "G0 X0.000 Y0.000",
            "G1 X500.000 Y0.000 Z-18.500 F6000",
            "G3 X0.000 Y500.000 Z-18.500 I-500.000 J0.000 F6000",
            "G0 Z10.000",
            "M5",
            "M6 T2",
            "G43 H2",
            "S12000 M3",
            "G0 Z10.000",
            "G0 X2000.000 Y1000.000",
            "G1 X2000.000 Y1000.000 Z-18.500 F3000",
            "G0 Z10.000",
            "M5",
            "G0 X0 Y0",
            "M30",
        ],
        "\r\n",
    );
    assert_eq!(gerar(&operacoes, &maquina, &config), esperado);
}

#[test]
fn comentario_com_ponto_e_virgula_no_estilo_do_cadastro() {
    let operacoes = programa_de_referencia();
    let maquina = padrao();
    let mut config = ConfigGcode::generico();
    config.comentarios = EstiloDeComentario::PontoEVirgula;
    let texto = gerar(&operacoes, &maquina, &config);
    let linhas: Vec<&str> = texto.lines().collect();
    assert_eq!(
        linhas[0],
        "; Axiordos Arq - PROGRAMA NAO VALIDADO EM MAQUINA"
    );
    assert!(linhas.contains(&"; A-01-01 furo"), "{texto}");
    assert!(linhas.contains(&"; T1 Fresa 6"), "{texto}");
    assert!(!texto.contains('('), "sem parênteses neste estilo");
}

#[test]
fn percento_da_primeira_linha_do_inicio_sai_antes_dos_comentarios() {
    let operacoes = programa_de_referencia();
    let maquina = padrao();
    let mut config = ConfigGcode::generico();
    config.inicio.insert(0, "%".to_owned());
    let texto = gerar(&operacoes, &maquina, &config);
    let linhas: Vec<&str> = texto.lines().collect();
    assert_eq!(linhas[0], "%");
    assert_eq!(
        linhas[1],
        "(Axiordos Arq - PROGRAMA NAO VALIDADO EM MAQUINA)"
    );
    assert_eq!(linhas.iter().filter(|l| **l == "%").count(), 1);
    assert!(linhas.contains(&"G21"));
}

#[test]
fn quatro_cantos_nos_dois_eixos_com_o_numero_feito_a_mao() {
    // Ponto (300, 400) mm da chapa, mesa de 3000 x 3000 mm. Com o comprimento em X, a chapa é
    // 2750 x 1850; com o comprimento em Y (giro de 90° anti-horário), o ponto vai para (L − y, x)
    // e a chapa é 1850 x 2750.
    let casos = [
        (
            Canto::InferiorEsquerdo,
            EixoDaMesa::X,
            "G0 X300.000 Y400.000",
        ),
        (
            Canto::InferiorDireito,
            EixoDaMesa::X,
            "G0 X-2450.000 Y400.000",
        ),
        (
            Canto::SuperiorEsquerdo,
            EixoDaMesa::X,
            "G0 X300.000 Y-1450.000",
        ),
        (
            Canto::SuperiorDireito,
            EixoDaMesa::X,
            "G0 X-2450.000 Y-1450.000",
        ),
        (
            Canto::InferiorEsquerdo,
            EixoDaMesa::Y,
            "G0 X1450.000 Y300.000",
        ),
        (
            Canto::InferiorDireito,
            EixoDaMesa::Y,
            "G0 X-400.000 Y300.000",
        ),
        (
            Canto::SuperiorEsquerdo,
            EixoDaMesa::Y,
            "G0 X1450.000 Y-2450.000",
        ),
        (
            Canto::SuperiorDireito,
            EixoDaMesa::Y,
            "G0 X-400.000 Y-2450.000",
        ),
    ];
    let config = ConfigGcode::generico();
    for (origem, eixo, esperado) in casos {
        let maquina = cadastro((3_000_000, 3_000_000), origem, eixo, ZeroZ::TopoDaChapa);
        let operacoes = [op(
            TipoDeOperacao::Furo,
            2,
            "A-01-01",
            vec![rapido(300_000, 400_000, 10_000)],
        )];
        let texto = gerar(&operacoes, &maquina, &config);
        assert!(
            texto.lines().any(|l| l == esperado),
            "{origem:?} {eixo:?}: falta `{esperado}` em\n{texto}"
        );
    }
}

#[test]
fn zero_do_z_na_chapa_e_na_mesa_de_sacrificio() {
    let config = ConfigGcode::generico();
    let operacoes = [op(
        TipoDeOperacao::Furo,
        2,
        "A-01-01",
        vec![
            rapido(100_000, 100_000, 10_000),
            corte(100_000, 100_000, -18_500, 3_000),
        ],
    )];
    // Topo da chapa: o Z da máquina é o da chapa.
    let topo = gerar(&operacoes, &padrao(), &config);
    assert!(
        topo.lines()
            .any(|l| l == "G1 X100.000 Y100.000 Z-18.500 F3000")
    );
    assert!(topo.lines().any(|l| l == "G0 Z10.000"));
    // Mesa de sacrifício: o Z da máquina sobe a espessura. A altura segura vira 28 e o fundo −0,5.
    let sacrificio = cadastro(
        (2_750_000, 1_850_000),
        Canto::InferiorEsquerdo,
        EixoDaMesa::X,
        ZeroZ::MesaDeSacrificio,
    );
    let texto = gerar(&operacoes, &sacrificio, &config);
    assert!(texto.lines().any(|l| l == "G0 Z28.000"), "{texto}");
    assert!(
        texto
            .lines()
            .any(|l| l == "G1 X100.000 Y100.000 Z-0.500 F3000"),
        "{texto}"
    );
    // A altura segura também vai ao início, pela variável `{z_seguro}`.
    let mut com_inicio = ConfigGcode::generico();
    com_inicio.inicio = vec!["G0 Z{z_seguro}".to_owned()];
    let texto = gerar(&operacoes, &sacrificio, &com_inicio);
    assert!(texto.lines().any(|l| l == "G0 Z28.000"), "{texto}");
}

#[test]
fn arcos_de_centro_relativo_tem_i_e_j_nos_dois_eixos() {
    let config = ConfigGcode::generico();
    // Comprimento em X, zero embaixo à esquerda: centro (100, 100) mm, raio 50 mm, anti-horário de
    // (150, 100) até (100, 150). I = 100 − 150 = −50; J = 100 − 100 = 0.
    let anti = [op(
        TipoDeOperacao::Contorno,
        1,
        "A-01-01",
        vec![
            rapido(150_000, 100_000, 10_000),
            arco(100_000, 150_000, -18_500, 100_000, 100_000, false, 6_000),
        ],
    )];
    let texto = gerar(&anti, &padrao(), &config);
    assert!(texto.lines().any(|l| l == "G0 X150.000 Y100.000"));
    assert!(
        texto
            .lines()
            .any(|l| l == "G3 X100.000 Y150.000 Z-18.500 I-50.000 J0.000 F6000"),
        "{texto}"
    );
    // Horário de (100, 150) até (150, 100): I = 0; J = 100 − 150 = −50, com G2.
    let horario = [op(
        TipoDeOperacao::Contorno,
        1,
        "A-01-01",
        vec![
            rapido(100_000, 150_000, 10_000),
            arco(150_000, 100_000, -18_500, 100_000, 100_000, true, 6_000),
        ],
    )];
    let texto = gerar(&horario, &padrao(), &config);
    assert!(
        texto
            .lines()
            .any(|l| l == "G2 X150.000 Y100.000 Z-18.500 I0.000 J-50.000 F6000"),
        "{texto}"
    );
    // Comprimento em Y: o mesmo arco na mesa girada. A chapa é 2750 x 1850 com L = 1850:
    // (x, y) vira (1850 − y, x). Início (1750, 150), centro (1750, 100), final (1700, 100).
    let girada = cadastro(
        (3_000_000, 3_000_000),
        Canto::InferiorEsquerdo,
        EixoDaMesa::Y,
        ZeroZ::TopoDaChapa,
    );
    let texto = gerar(&anti, &girada, &config);
    assert!(
        texto.lines().any(|l| l == "G0 X1750.000 Y150.000"),
        "{texto}"
    );
    assert!(
        texto
            .lines()
            .any(|l| l == "G3 X1700.000 Y100.000 Z-18.500 I0.000 J-50.000 F6000"),
        "{texto}"
    );
}

#[test]
fn troca_uma_vez_quando_a_ferramenta_repete_e_fim_no_fim() {
    let config = ConfigGcode::generico();
    let operacoes = [
        op(
            TipoDeOperacao::Furo,
            1,
            "A-01-01",
            vec![rapido(100_000, 100_000, 10_000)],
        ),
        op(
            TipoDeOperacao::Furo,
            1,
            "A-01-02",
            vec![rapido(200_000, 200_000, 10_000)],
        ),
    ];
    let texto = gerar(&operacoes, &padrao(), &config);
    assert_eq!(texto.matches("M6 T1").count(), 1, "{texto}");
    assert_eq!(
        texto.matches("M5").count(),
        1,
        "sem M5 entre as duas operações: {texto}"
    );
}

#[test]
fn dois_casas_arredonda_metade_para_longe_e_sem_sinal_no_zero() {
    let mut config = ConfigGcode::generico();
    config.casas_decimais = 2;
    let operacoes = [op(
        TipoDeOperacao::Contorno,
        1,
        "A-01-01",
        vec![
            rapido(1_004_995, 1, 10_000),
            corte(1_004_995, 1, -18_005, 6_000),
        ],
    )];
    let texto = gerar(&operacoes, &padrao(), &config);
    // 1004,995 mm vai a 1005,00 (metade para longe do zero); 0,001 mm vai a 0,00; −18,005 mm a −18,01.
    assert!(texto.lines().any(|l| l == "G0 X1005.00 Y0.00"), "{texto}");
    assert!(
        texto
            .lines()
            .any(|l| l == "G1 X1005.00 Y0.00 Z-18.01 F6000"),
        "{texto}"
    );
    assert!(texto.lines().any(|l| l == "G0 Z10.00"), "{texto}");
    assert!(
        !texto.contains("-0.00"),
        "zero nunca sai com sinal: {texto}"
    );
}

#[test]
fn menos_zero_de_um_micrometro_sai_como_zero() {
    // Superior esquerdo: Y = ym − 1850 mm. Com ym = 1849,999 mm, Y = −0,001 mm, que com duas casas
    // arredonda para zero.
    let mut config = ConfigGcode::generico();
    config.casas_decimais = 2;
    let maquina = cadastro(
        (2_750_000, 1_850_000),
        Canto::SuperiorEsquerdo,
        EixoDaMesa::X,
        ZeroZ::TopoDaChapa,
    );
    let operacoes = [op(
        TipoDeOperacao::Contorno,
        1,
        "A-01-01",
        vec![
            rapido(0, 1_849_999, 10_000),
            corte(0, 1_849_999, -18_005, 6_000),
        ],
    )];
    let texto = gerar(&operacoes, &maquina, &config);
    assert!(texto.lines().any(|l| l == "G0 X0.00 Y0.00"), "{texto}");
    assert!(
        texto.lines().any(|l| l == "G1 X0.00 Y0.00 Z-18.01 F6000"),
        "{texto}"
    );
    assert!(!texto.contains("-0."), "{texto}");
}

#[test]
fn rapido_so_escreve_o_que_muda_e_desce_depois_do_xy() {
    let config = {
        let mut c = ConfigGcode::generico();
        c.comentarios = EstiloDeComentario::Nenhum;
        c
    };
    let operacoes = [op(
        TipoDeOperacao::Furo,
        1,
        "A-01-01",
        vec![
            rapido(100_000, 100_000, 20_000),
            rapido(100_000, 100_000, 20_000),
            rapido(200_000, 200_000, 10_000),
        ],
    )];
    let texto = gerar(&operacoes, &padrao(), &config);
    let linhas: Vec<&str> = texto.lines().collect();
    let inicio = linhas
        .iter()
        .position(|l| *l == "S18000 M3")
        .expect("a troca tem rotação")
        + 1;
    // Troca: Z à altura segura. Primeiro rápido sobe (Z antes de X e Y), o segundo não mexe, o
    // terceiro desce (X e Y antes do Z).
    assert_eq!(
        &linhas[inicio..],
        [
            "G0 Z10.000",
            "G0 Z20.000",
            "G0 X100.000 Y100.000",
            "G0 X200.000 Y200.000",
            "G0 Z10.000",
            "M5",
            "G0 X0 Y0",
            "M30",
        ]
    );
}

#[test]
fn corte_sai_sempre_mesmo_sem_mudanca() {
    let config = ConfigGcode::generico();
    let operacoes = [op(
        TipoDeOperacao::Contorno,
        1,
        "A-01-01",
        vec![
            rapido(100_000, 100_000, 10_000),
            corte(100_000, 100_000, -18_500, 6_000),
            corte(100_000, 100_000, -18_500, 6_000),
        ],
    )];
    let texto = gerar(&operacoes, &padrao(), &config);
    assert_eq!(
        texto.lines().filter(|l| l.starts_with("G1 ")).count(),
        2,
        "{texto}"
    );
}

#[test]
fn arco_em_segmentos_tem_flecha_ate_10_um_e_o_final_exato() {
    let mut config = ConfigGcode::generico();
    config.arcos = ModoDosArcos::SoRetas;
    // Quarto de círculo de raio 50 mm, anti-horário, de (50, 0) até (0, 50) mm.
    let operacoes = [op(
        TipoDeOperacao::Contorno,
        1,
        "A-01-01",
        vec![
            rapido(50_000, 0, 10_000),
            arco(0, 50_000, -18_500, 0, 0, false, 6_000),
        ],
    )];
    let texto = gerar(&operacoes, &padrao(), &config);
    let cortes: Vec<&str> = texto.lines().filter(|l| l.starts_with("G1 ")).collect();
    assert_eq!(cortes.len(), 40, "{texto}");
    assert_eq!(cortes.last(), Some(&"G1 X0.000 Y50.000 Z-18.500 F6000"));
    assert!(
        !texto
            .lines()
            .any(|l| l.starts_with("G2 ") || l.starts_with("G3 "))
    );
    // Flecha medida em cada corda, lendo o texto: raio menos a distância do centro ao meio da corda.
    let pontos: Vec<(f64, f64)> = std::iter::once((50_000.0, 0.0))
        .chain(cortes.iter().map(|linha| {
            let x = linha.split_whitespace().nth(1).expect("X");
            let y = linha.split_whitespace().nth(2).expect("Y");
            let x: f64 = x[1..].parse().expect("número de X");
            let y: f64 = y[1..].parse().expect("número de Y");
            (x * 1000.0, y * 1000.0)
        }))
        .collect();
    for par in pontos.windows(2) {
        let (mx, my) = ((par[0].0 + par[1].0) / 2.0, (par[0].1 + par[1].1) / 2.0);
        let flecha = 50_000.0 - mx.hypot(my);
        assert!(flecha > -1.0 && flecha < 11.0, "flecha {flecha} µm");
    }
}

#[test]
fn arco_em_segmentos_leva_o_z_linear_no_angulo() {
    let mut config = ConfigGcode::generico();
    config.arcos = ModoDosArcos::SoRetas;
    let operacoes = [op(
        TipoDeOperacao::Contorno,
        1,
        "A-01-01",
        vec![
            rapido(50_000, 0, 10_000),
            arco(0, 50_000, -10_000, 0, 0, false, 6_000),
        ],
    )];
    let texto = gerar(&operacoes, &padrao(), &config);
    let cortes: Vec<&str> = texto.lines().filter(|l| l.starts_with("G1 ")).collect();
    assert_eq!(cortes.len(), 40);
    // De Z 10 a −10 mm: no décimo segmento (um quarto do arco) o Z é 5; no vigésimo, 0.
    assert!(cortes[9].ends_with("Z5.000 F6000"), "{}", cortes[9]);
    assert!(cortes[19].ends_with("Z0.000 F6000"), "{}", cortes[19]);
    assert_eq!(cortes[39], "G1 X0.000 Y50.000 Z-10.000 F6000");
}

#[test]
fn corda_curta_vira_reta_ate_o_fim() {
    let config = ConfigGcode::generico();
    // Início (1000, 0) mm; final (1000, 0,030) mm: corda de 30 µm, dentro dos 50 µm.
    let operacoes = [op(
        TipoDeOperacao::Contorno,
        1,
        "A-01-01",
        vec![
            rapido(1_000_000, 0, 10_000),
            arco(1_000_000, 30, -18_500, 0, 0, false, 6_000),
        ],
    )];
    let texto = gerar(&operacoes, &padrao(), &config);
    assert!(
        texto
            .lines()
            .any(|l| l == "G1 X1000.000 Y0.030 Z-18.500 F6000"),
        "{texto}"
    );
    assert!(!texto.lines().any(|l| l.starts_with("G3 ")), "{texto}");
}

#[test]
fn semicirculo_sai_e_mais_que_meia_volta_e_erro_interno() {
    let config = ConfigGcode::generico();
    // Semicírculo de raio 300 mm, centro (1000, 500) mm, de (1300, 500) até (700, 500) anti-horário.
    let meia = [op(
        TipoDeOperacao::Contorno,
        1,
        "A-01-01",
        vec![
            rapido(1_300_000, 500_000, 10_000),
            arco(700_000, 500_000, -18_500, 1_000_000, 500_000, false, 6_000),
        ],
    )];
    let texto = gerar(&meia, &padrao(), &config);
    assert!(
        texto
            .lines()
            .any(|l| l == "G3 X700.000 Y500.000 Z-18.500 I-300.000 J0.000 F6000"),
        "{texto}"
    );
    // Anti-horário de (1300, 500) até (1000, 200): 270°, e a máquina leria o contrário.
    let grande = [op(
        TipoDeOperacao::Contorno,
        1,
        "A-01-01",
        vec![
            rapido(1_300_000, 500_000, 10_000),
            arco(
                1_000_000, 200_000, -18_500, 1_000_000, 500_000, false, 6_000,
            ),
        ],
    )];
    let erro =
        escrever_programa(&programa(&grande, &padrao(), &config)).expect_err("tem de recusar");
    assert!(matches!(erro, ErroGcode::Interno(_)), "{erro}");
    // O mesmo arco pelo sentido horário, de (1300, 500) até (1000, 800): também 270°.
    let grande_horario = [op(
        TipoDeOperacao::Contorno,
        1,
        "A-01-01",
        vec![
            rapido(1_300_000, 500_000, 10_000),
            arco(1_000_000, 800_000, -18_500, 1_000_000, 500_000, true, 6_000),
        ],
    )];
    let erro = escrever_programa(&programa(&grande_horario, &padrao(), &config))
        .expect_err("tem de recusar");
    assert!(matches!(erro, ErroGcode::Interno(_)), "{erro}");
}

#[test]
fn arco_em_segmentos_com_mais_que_meia_volta_tambem_e_erro() {
    let mut config = ConfigGcode::generico();
    config.arcos = ModoDosArcos::SoRetas;
    let grande = [op(
        TipoDeOperacao::Contorno,
        1,
        "A-01-01",
        vec![
            rapido(1_300_000, 500_000, 10_000),
            arco(
                1_000_000, 200_000, -18_500, 1_000_000, 500_000, false, 6_000,
            ),
        ],
    )];
    let erro =
        escrever_programa(&programa(&grande, &padrao(), &config)).expect_err("tem de recusar");
    assert!(matches!(erro, ErroGcode::Interno(_)), "{erro}");
}

#[test]
fn movimento_fora_do_curso_e_recusado_com_peca_e_eixo() {
    let config = ConfigGcode::generico();
    let operacoes = [op(
        TipoDeOperacao::Furo,
        1,
        "A-01-01",
        vec![rapido(2_800_000, 0, 10_000)],
    )];
    let erro =
        escrever_programa(&programa(&operacoes, &padrao(), &config)).expect_err("tem de recusar");
    assert_eq!(
        erro,
        ErroGcode::ForaDoCurso {
            peca: "A-01-01".to_owned(),
            eixo: 'X',
            valor: 2_800_000,
        }
    );
}

#[test]
fn ferramenta_fora_do_cadastro_e_arco_sem_ponto_inicial_sao_erro_interno() {
    let config = ConfigGcode::generico();
    let sem_ferramenta = [op(
        TipoDeOperacao::Furo,
        9,
        "A-01-01",
        vec![rapido(100_000, 100_000, 10_000)],
    )];
    let erro = escrever_programa(&programa(&sem_ferramenta, &padrao(), &config))
        .expect_err("tem de recusar");
    assert!(matches!(erro, ErroGcode::Interno(_)), "{erro}");
    let sem_inicio = [op(
        TipoDeOperacao::Contorno,
        1,
        "A-01-01",
        vec![arco(0, 50_000, -18_500, 0, 0, false, 6_000)],
    )];
    let erro =
        escrever_programa(&programa(&sem_inicio, &padrao(), &config)).expect_err("tem de recusar");
    assert!(matches!(erro, ErroGcode::Interno(_)), "{erro}");
}

#[test]
fn cadastro_invalido_nao_gera_programa() {
    let mut config = ConfigGcode::generico();
    config.casas_decimais = 4;
    let operacoes = programa_de_referencia();
    let erro =
        escrever_programa(&programa(&operacoes, &padrao(), &config)).expect_err("tem de recusar");
    assert!(matches!(erro, ErroGcode::Interno(_)), "{erro}");
}

#[test]
fn nome_de_obra_ferramenta_e_material_nao_viram_comando() {
    let config = ConfigGcode::generico();
    let mut maquina = padrao();
    maquina.ferramentas[0].nome = "Fresa 6) M3 X0".to_owned();
    let operacoes = [op(
        TipoDeOperacao::Furo,
        1,
        "A-01-01",
        vec![rapido(100_000, 100_000, 10_000)],
    )];
    let mut programa_com_texto = programa(&operacoes, &maquina, &config);
    programa_com_texto.obra = "Casa) M3 X0 G0 Z-99";
    programa_com_texto.material = "MDF\nG0 Z-99 Ação ÇÃO";
    let texto = escrever_programa(&programa_com_texto).expect("o programa sai");
    assert!(
        texto.lines().any(|l| l == "(Obra: Casa M3 X0 G0 Z-99)"),
        "{texto}"
    );
    assert!(
        texto
            .lines()
            .any(|l| l == "(Chapa 1 de 1: MDF G0 Z-99 Acao CAO 2750 x 1850 x 18 mm)"),
        "{texto}"
    );
    assert!(
        texto
            .lines()
            .any(|l| l == "(T1 Fresa 6 M3 X0 D6 mm 18000 rpm)"),
        "{texto}"
    );
    // Só os comentários podem levar o texto do projeto: nenhuma linha de comando traz as palavras
    // injetadas (o M30 do fim do programa é do cadastro, não do projeto).
    for linha in texto.lines().filter(|l| !l.starts_with('(')) {
        assert!(
            !linha.contains("Z-99") && !linha.contains("M3 X0") && linha != "M3",
            "texto do projeto virou comando: {linha}"
        );
    }
}
