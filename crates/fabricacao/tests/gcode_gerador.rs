//! Gerador de G-code: programas montados à mão, com o texto esperado escrito à mão (nenhum número
//! esperado vem de chamar o gerador).

mod comum;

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
        de_exemplo: false,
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

/// Uma operação. Se os movimentos não terminam com um rápido, a subida à altura segura entra aqui.
fn op(
    tipo: TipoDeOperacao,
    ferramenta: u32,
    peca: &str,
    mut movimentos: Vec<Movimento>,
) -> Operacao {
    if let Some(Movimento::Corte { x, y, .. } | Movimento::Arco { x, y, .. }) =
        movimentos.last().copied()
    {
        movimentos.push(rapido(x, y, 10_000));
    }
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
            "G94",
            "G40",
            "G49",
            "G80",
            "M5",
            "(T2 Broca 8)",
            "M6 T2",
            "G43 H2",
            "S12000 M3",
            "G0 Z50.000",
            "(A-01-01 furo)",
            "G0 X100.000 Y200.000",
            "G0 Z10.000",
            "G1 X100.000 Y200.000 Z-18.500 F3000",
            "G0 Z10.000",
            "G0 Z50.000",
            "M5",
            "(T1 Fresa 6)",
            "M6 T1",
            "G43 H1",
            "S18000 M3",
            "G0 Z50.000",
            "(A-01-01 contorno)",
            "G0 X0.000 Y0.000",
            "G0 Z10.000",
            "G1 X500.000 Y0.000 Z-18.500 F6000",
            "G3 X0.000 Y500.000 Z-18.500 I-500.000 J0.000 F6000",
            "G0 Z10.000",
            "G0 Z50.000",
            "M5",
            "(T2 Broca 8)",
            "M6 T2",
            "G43 H2",
            "S12000 M3",
            "G0 Z50.000",
            "(furo)",
            "G0 X2000.000 Y1000.000",
            "G0 Z10.000",
            "G1 X2000.000 Y1000.000 Z-18.500 F3000",
            "G0 Z10.000",
            "G0 Z50.000",
            "M5",
            "G0 X0 Y0",
            "M30",
        ],
        "\r\n",
    );
    assert_eq!(gerar(&operacoes, &maquina, &config), esperado);
}

/// A altura de troca é medida do topo da chapa: na mesa de sacrifício soma a espessura (50 + 18), com a
/// variável `{z_de_troca}` igual. E vale também sem `fim_da_ferramenta` e com 2 casas.
#[test]
fn altura_de_troca_no_comeco_e_no_fim_de_cada_ferramenta() {
    let furo = |x: i64| {
        [
            rapido(x, 200_000, 10_000),
            corte(x, 200_000, -18_500, 3_000),
            rapido(x, 200_000, 10_000),
        ]
    };
    let operacoes = [
        op(TipoDeOperacao::Furo, 2, "A", furo(100_000).to_vec()),
        op(TipoDeOperacao::Furo, 2, "B", furo(300_000).to_vec()),
    ];
    let maquina = cadastro(
        (2_750_000, 1_850_000),
        Canto::InferiorEsquerdo,
        EixoDaMesa::X,
        ZeroZ::MesaDeSacrificio,
    );
    let mut config = ConfigGcode::generico();
    config.comentarios = EstiloDeComentario::Nenhum;
    config.casas_decimais = 2;
    config.inicio = vec!["G90".to_owned()];
    config.fim_da_ferramenta = vec![];
    config.fim = vec!["G0 Z{z_de_troca}".to_owned(), "M5 M30".to_owned()];
    let esperado = [
        "G90",
        "M6 T2",
        "G43 H2",
        "S12000 M3",
        "G0 Z68.00",
        "G0 X100.00 Y200.00",
        "G0 Z28.00",
        "G1 X100.00 Y200.00 Z-0.50 F3000",
        "G0 Z28.00",
        "G0 X300.00 Y200.00",
        "G1 X300.00 Y200.00 Z-0.50 F3000",
        "G0 Z28.00",
        "G0 Z68.00",
        "G0 Z68.00",
        "M5 M30",
    ];
    assert_eq!(
        gerar(&operacoes, &maquina, &config),
        montar(&esperado, "\r\n")
    );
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
            "G94",
            "G40",
            "G49",
            "G80",
            "M5",
            "M6 T2",
            "G43 H2",
            "S12000 M3",
            "G0 Z50.000",
            "G0 X100.000 Y200.000",
            "G0 Z10.000",
            "G1 X100.000 Y200.000 Z-18.500 F3000",
            "G0 Z10.000",
            "G0 Z50.000",
            "M5",
            "M6 T1",
            "G43 H1",
            "S18000 M3",
            "G0 Z50.000",
            "G0 X0.000 Y0.000",
            "G0 Z10.000",
            "G1 X500.000 Y0.000 Z-18.500 F6000",
            "G3 X0.000 Y500.000 Z-18.500 I-500.000 J0.000 F6000",
            "G0 Z10.000",
            "G0 Z50.000",
            "M5",
            "M6 T2",
            "G43 H2",
            "S12000 M3",
            "G0 Z50.000",
            "G0 X2000.000 Y1000.000",
            "G0 Z10.000",
            "G1 X2000.000 Y1000.000 Z-18.500 F3000",
            "G0 Z10.000",
            "G0 Z50.000",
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
    let (inicio, cortes) = texto.split_once("M6 T1").expect("tem troca");
    assert!(!cortes.contains("M6 T1"), "{texto}");
    assert_eq!(inicio.matches("M5").count(), 1, "o do início");
    assert_eq!(
        cortes.matches("M5").count(),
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
        c.altura_de_troca = um(15_000);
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
    // Troca: Z à altura de troca (15). Primeiro rápido sobe (Z antes de X e Y), o segundo não mexe, o
    // terceiro desce (X e Y antes do Z).
    assert_eq!(
        &linhas[inicio..],
        [
            "G0 Z15.000",
            "G0 Z20.000",
            "G0 X100.000 Y100.000",
            "G0 X200.000 Y200.000",
            "G0 Z10.000",
            "G0 Z15.000",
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

/// O erro de um programa com uma operação só, de fresa.
fn erro_de(movimentos: Vec<Movimento>, maquina: &ConfigMaquina, config: &ConfigGcode) -> ErroGcode {
    let operacoes = [op(TipoDeOperacao::Contorno, 1, "A-01-01", movimentos)];
    escrever_programa(&programa(&operacoes, maquina, config)).expect_err("tem de recusar")
}

fn so_retas() -> ConfigGcode {
    let mut c = ConfigGcode::generico();
    c.arcos = ModoDosArcos::SoRetas;
    c
}

fn fora(eixo: char, valor: i64) -> ErroGcode {
    ErroGcode::ForaDoCurso {
        peca: "A-01-01".to_owned(),
        eixo,
        valor,
    }
}

#[test]
fn curso_vale_no_limite_e_recusa_um_micrometro_depois_nos_quatro_cantos() {
    // Chapa de 2750 x 1850 mm na mesa do mesmo tamanho: os quatro cantos da chapa são os limites.
    let config = ConfigGcode::generico();
    for (origem, x_do_lado, y_do_lado) in [
        // O valor de X fora por 1 µm depois do lado direito e o de Y depois do lado de cima.
        (Canto::InferiorEsquerdo, 2_750_001, 1_850_001),
        (Canto::InferiorDireito, 1, 1_850_001),
        (Canto::SuperiorEsquerdo, 2_750_001, 1),
        (Canto::SuperiorDireito, 1, 1),
    ] {
        let m = cadastro(
            (2_750_000, 1_850_000),
            origem,
            EixoDaMesa::X,
            ZeroZ::TopoDaChapa,
        );
        let dentro = [op(
            TipoDeOperacao::Contorno,
            1,
            "A-01-01",
            vec![rapido(0, 0, 10_000), rapido(2_750_000, 1_850_000, 10_000)],
        )];
        gerar(&dentro, &m, &config);
        assert_eq!(
            erro_de(vec![rapido(2_750_001, 0, 10_000)], &m, &config),
            fora('X', x_do_lado)
        );
        assert_eq!(
            erro_de(vec![rapido(0, 1_850_001, 10_000)], &m, &config),
            fora('Y', y_do_lado)
        );
    }
}

#[test]
fn curso_com_o_comprimento_em_y_usa_o_y_da_mesa() {
    // Chapa girada: o x da chapa anda no Y da mesa (2750 mm) e o y, no X (1850 mm).
    let m = cadastro(
        (1_850_000, 2_750_000),
        Canto::InferiorEsquerdo,
        EixoDaMesa::Y,
        ZeroZ::TopoDaChapa,
    );
    let config = ConfigGcode::generico();
    let dentro = [op(
        TipoDeOperacao::Contorno,
        1,
        "A-01-01",
        vec![rapido(2_750_000, 0, 10_000), rapido(0, 1_850_000, 10_000)],
    )];
    gerar(&dentro, &m, &config);
    assert_eq!(
        erro_de(vec![rapido(2_750_500, 0, 10_000)], &m, &config),
        fora('Y', 2_750_500)
    );
    assert_eq!(
        erro_de(vec![rapido(0, 1_850_500, 10_000)], &m, &config),
        fora('X', -500)
    );
}

#[test]
fn corte_e_fim_de_arco_fora_do_curso_sao_recusados() {
    let config = ConfigGcode::generico();
    assert_eq!(
        erro_de(
            vec![rapido(0, 0, 10_000), corte(0, -5_000, -5_000, 6_000)],
            &padrao(),
            &config
        ),
        fora('Y', -5_000)
    );
    // Quarto de volta de (20, 30) a (−10, 60), centro (−10, 30).
    assert_eq!(
        erro_de(
            vec![
                rapido(20_000, 30_000, 10_000),
                arco(-10_000, 60_000, -5_000, -10_000, 30_000, false, 6_000),
            ],
            &padrao(),
            &config
        ),
        fora('X', -10_000)
    );
}

#[test]
fn meio_do_arco_fora_do_curso_e_recusado_nos_quatro_lados() {
    // Raio de 50 mm com as duas pontas dentro e o centro a 40 mm da borda: o meio passa 10 mm.
    // Na chapa de 2750 x 1850, com o centro no meio do outro lado.
    let lados = [
        // início, fim, centro, eixo, extremo (anti-horário)
        ((40, 950), (40, 850), (40, 900), 'X', -10_000),
        ((2710, 850), (2710, 950), (2710, 900), 'X', 2_760_000),
        ((950, 40), (1050, 40), (1000, 40), 'Y', -10_000),
        ((1050, 1810), (950, 1810), (1000, 1810), 'Y', 1_860_000),
    ];
    let mm = |p: (i64, i64)| (p.0 * 1000, p.1 * 1000);
    for (de, ate, centro, eixo, extremo) in lados {
        let (de, ate, centro) = (mm(de), mm(ate), mm(centro));
        for config in [ConfigGcode::generico(), so_retas()] {
            let ida = vec![
                rapido(de.0, de.1, 10_000),
                arco(ate.0, ate.1, -5_000, centro.0, centro.1, false, 6_000),
            ];
            assert_eq!(erro_de(ida, &padrao(), &config), fora(eixo, extremo));
            // O mesmo caminho ao contrário, no sentido horário.
            let volta = vec![
                rapido(ate.0, ate.1, 10_000),
                arco(de.0, de.1, -5_000, centro.0, centro.1, true, 6_000),
            ];
            assert_eq!(erro_de(volta, &padrao(), &config), fora(eixo, extremo));
            // As mesmas pontas pelo outro lado do círculo não saem da mesa.
            let por_dentro = [op(
                TipoDeOperacao::Contorno,
                1,
                "A-01-01",
                vec![
                    rapido(de.0, de.1, 10_000),
                    arco(ate.0, ate.1, -5_000, centro.0, centro.1, true, 6_000),
                ],
            )];
            gerar(&por_dentro, &padrao(), &config);
        }
    }
}

#[test]
fn arco_que_encosta_no_limite_do_curso_passa() {
    // Meia volta de raio 50 mm com o centro a 50 mm da borda: o extremo é exatamente X = 0.
    let operacoes = [op(
        TipoDeOperacao::Contorno,
        1,
        "A-01-01",
        vec![
            rapido(50_000, 950_000, 10_000),
            arco(50_000, 850_000, -5_000, 50_000, 900_000, false, 6_000),
        ],
    )];
    for config in [ConfigGcode::generico(), so_retas()] {
        gerar(&operacoes, &padrao(), &config);
    }
}

#[test]
fn corda_de_50_um_vira_reta_e_de_51_continua_arco() {
    for (corda, comando) in [(50, "G1"), (51, "G3")] {
        let operacoes = [op(
            TipoDeOperacao::Contorno,
            1,
            "A-01-01",
            vec![
                rapido(1_000_000, 0, 10_000),
                arco(1_000_000, corda, -18_500, 0, 0, false, 6_000),
            ],
        )];
        let texto = gerar(&operacoes, &padrao(), &ConfigGcode::generico());
        let inicio = format!("{comando} X1000.000 Y0.0{corda} Z-18.500");
        assert!(texto.lines().any(|l| l.starts_with(&inicio)), "{texto}");
    }
}

#[test]
fn corda_que_so_fica_curta_depois_de_arredondar_tambem_vira_reta() {
    // De Y 0,003 a 0,054 mm são 51 µm; com duas casas, de 0,00 a 0,05 são 50.
    let operacoes = [op(
        TipoDeOperacao::Contorno,
        1,
        "A-01-01",
        vec![
            rapido(1_000_000, 3, 10_000),
            arco(1_000_000, 54, -18_500, 0, 0, false, 6_000),
        ],
    )];
    let mut config = ConfigGcode::generico();
    config.casas_decimais = 2;
    let texto = gerar(&operacoes, &padrao(), &config);
    assert!(
        texto
            .lines()
            .any(|l| l == "G1 X1000.00 Y0.05 Z-18.50 F6000"),
        "{texto}"
    );
    assert!(!texto.contains("G3 X"), "{texto}");
}

#[test]
fn pontas_invertidas_pelo_arredondamento_viram_reta_e_nao_volta_inteira() {
    // Anti-horário de (1000, 0,002) a (1000, 0): pela conta seria quase uma volta inteira.
    let operacoes = [op(
        TipoDeOperacao::Contorno,
        1,
        "A-01-01",
        vec![
            rapido(1_000_000, 2, 10_000),
            arco(1_000_000, 0, -18_500, 500_000, 0, false, 6_000),
        ],
    )];
    for config in [ConfigGcode::generico(), so_retas()] {
        let texto = gerar(&operacoes, &padrao(), &config);
        let cortes: Vec<&str> = texto
            .lines()
            .filter(|l| l.starts_with("G1 ") || l.starts_with("G3 "))
            .collect();
        assert_eq!(cortes, ["G1 X1000.000 Y0.000 Z-18.500 F6000"]);
    }
}

#[test]
fn i_e_j_com_duas_casas_saem_da_diferenca_dos_arredondados() {
    // Início 100,004 -> 100,00; centro 50,005 -> 50,01: I = −49,99 (a diferença crua, −49,999,
    // daria −50,00 e a máquina poria o centro em 50,00).
    let operacoes = [op(
        TipoDeOperacao::Contorno,
        1,
        "A-01-01",
        vec![
            rapido(100_004, 200_000, 10_000),
            arco(50_005, 249_999, -5_000, 50_005, 200_000, false, 6_000),
        ],
    )];
    let mut config = ConfigGcode::generico();
    config.casas_decimais = 2;
    let texto = gerar(&operacoes, &padrao(), &config);
    assert!(
        texto
            .lines()
            .any(|l| l == "G3 X50.01 Y250.00 Z-5.00 I-49.99 J0.00 F6000"),
        "{texto}"
    );
}

#[test]
fn arco_horario_em_segmentos_anda_para_o_lado_certo() {
    // Horário de (100, 150) a (150, 100), centro (100, 100): os pontos ficam em X e Y maiores que
    // 100, com X crescendo e Y caindo.
    let operacoes = [op(
        TipoDeOperacao::Contorno,
        1,
        "A-01-01",
        vec![
            rapido(100_000, 150_000, 10_000),
            arco(150_000, 100_000, -5_000, 100_000, 100_000, true, 6_000),
        ],
    )];
    let texto = gerar(&operacoes, &padrao(), &so_retas());
    let mut anterior = (100.0f64, 150.0f64);
    let mut vistos = 0;
    for linha in texto.lines().filter(|l| l.starts_with("G1 ")) {
        let valor = |letra: char| -> f64 {
            linha
                .split(' ')
                .find_map(|p| p.strip_prefix(letra))
                .and_then(|n| n.parse().ok())
                .expect("a palavra existe")
        };
        let (x, y) = (valor('X'), valor('Y'));
        assert!(x > anterior.0 && y < anterior.1, "{linha}");
        assert!(((x - 100.0).hypot(y - 100.0) - 50.0).abs() < 0.002);
        anterior = (x, y);
        vistos += 1;
    }
    assert_eq!((anterior, vistos), ((150.0, 100.0), 40));
}

#[test]
fn operacao_que_nao_comeca_e_termina_no_alto_e_recusada() {
    let casos: [(&str, Vec<Movimento>); 5] = [
        ("vazia", vec![]),
        (
            "começa cortando",
            vec![corte(0, 0, -5_000, 6_000), rapido(0, 0, 10_000)],
        ),
        (
            "termina embaixo",
            vec![rapido(0, 0, 10_000), corte(0, 0, -5_000, 6_000)],
        ),
        (
            "rápido no meio, dentro da chapa",
            vec![
                rapido(0, 0, 10_000),
                corte(0, 0, -5_000, 6_000),
                rapido(500_000, 0, -5_000),
                rapido(500_000, 0, 10_000),
            ],
        ),
        ("um micrômetro abaixo", vec![rapido(0, 0, 9_999)]),
    ];
    for (nome, movimentos) in casos {
        let operacoes = [Operacao {
            tipo: TipoDeOperacao::Contorno,
            ferramenta: 1,
            peca: "A-01-01".to_owned(),
            movimentos,
        }];
        let erro = escrever_programa(&programa(&operacoes, &padrao(), &ConfigGcode::generico()))
            .expect_err(nome);
        assert!(matches!(erro, ErroGcode::Interno(_)), "{nome}: {erro}");
    }
}

#[test]
fn chapa_sem_operacao_nao_vira_programa() {
    let erro = escrever_programa(&programa(&[], &padrao(), &ConfigGcode::generico()))
        .expect_err("tem de recusar");
    assert!(matches!(erro, ErroGcode::Interno(_)), "{erro}");
}

#[test]
fn comentario_comprido_corta_o_nome_e_guarda_as_medidas() {
    let mut maquina = padrao();
    maquina.ferramentas[0].nome = "F".repeat(90);
    let operacoes = [op(
        TipoDeOperacao::Contorno,
        1,
        &"P".repeat(90),
        vec![rapido(0, 0, 10_000)],
    )];
    let config = ConfigGcode::generico();
    let mut p = programa(&operacoes, &maquina, &config);
    let (obra, material) = ("O".repeat(90), "M".repeat(90));
    p.obra = &obra;
    p.material = &material;
    let texto = escrever_programa(&p).expect("o programa sai");
    let linhas: Vec<&str> = texto.lines().collect();
    // 70 caracteres entre os parênteses.
    for esperada in [
        format!("(Obra: {})", "O".repeat(64)),
        format!("(Chapa 1 de 1: {} 2750 x 1850 x 18 mm)", "M".repeat(36)),
        format!("(T1 {} D6 mm 18000 rpm)", "F".repeat(51)),
        format!("(T1 {})", "F".repeat(67)),
        format!("({} contorno)", "P".repeat(61)),
    ] {
        assert_eq!(esperada.len(), 72, "{esperada}");
        assert!(
            linhas.contains(&esperada.as_str()),
            "falta {esperada}\n{texto}"
        );
    }
}

#[test]
fn numero_da_peca_com_comando_fica_no_comentario() {
    let operacoes = [op(
        TipoDeOperacao::Furo,
        1,
        "A)\r\nM3\r\nG0 Z-99",
        vec![rapido(100_000, 100_000, 10_000)],
    )];
    for (estilo, esperada) in [
        (EstiloDeComentario::Parenteses, "(A M3 G0 Z-99 furo)"),
        (EstiloDeComentario::PontoEVirgula, "; A M3 G0 Z-99 furo"),
    ] {
        let mut config = ConfigGcode::generico();
        config.comentarios = estilo;
        let texto = gerar(&operacoes, &padrao(), &config);
        assert!(texto.split("\r\n").any(|l| l == esperada), "{texto}");
        assert_eq!(texto.matches("Z-99").count(), 1, "{texto}");
    }
}

/// A trajetória de verdade de uma peça com furo de broca e furo de fresa (hélice) sai em todos os cantos, eixos, zeros, casas e modos de arco. A prova de que o
/// texto faz a trajetória é do conferidor; aqui, que o gerador não recusa o que a trajetória promete.
#[test]
fn trajetoria_de_verdade_sai_em_todas_as_mesas_e_dialetos() {
    use fabricacao::perfil::ConfigNesting;
    use modelo::{Face, OrigemUsinagem, Usinagem};
    let furo = |diametro: f64, profundidade: f64, passante: bool| Usinagem::Furo {
        face: Face::Principal,
        x: comum::mm(100.0 + diametro),
        y: comum::mm(100.0),
        diametro: comum::mm(diametro),
        profundidade: comum::mm(profundidade),
        passante,
        escareado: false,
        origem: OrigemUsinagem::Manual,
    };
    let projeto = comum::projeto_de_uma_peca(
        vec![furo(8.0, 12.0, false), furo(35.0, 18.0, true)],
        600.0,
        400.0,
        18.0,
    );
    let mut maquina = comum::cadastro_de_maquina();
    maquina.mesa.tamanho_x = um(3_000_000);
    maquina.mesa.tamanho_y = um(3_000_000);
    let mut perfil = fabricacao::perfis_de_fabrica().remove(2);
    perfil.plano.nesting = Some(ConfigNesting {
        diametro_da_fresa: None,
        folga: comum::mm(0.0),
    });
    let mut com_arco = 0;
    for origem in [
        Canto::InferiorEsquerdo,
        Canto::InferiorDireito,
        Canto::SuperiorEsquerdo,
        Canto::SuperiorDireito,
    ] {
        for eixo in [EixoDaMesa::X, EixoDaMesa::Y] {
            for zero_z in [ZeroZ::TopoDaChapa, ZeroZ::MesaDeSacrificio] {
                maquina.mesa.origem = origem;
                maquina.mesa.comprimento_da_chapa_em = eixo;
                maquina.mesa.zero_z = zero_z;
                perfil.maquina = Some(maquina.clone());
                let t = fabricacao::trajetoria::trajetorias_do_projeto(&projeto, &perfil);
                let plano = t.plano.as_ref().expect("o plano sai");
                assert!(!t.chapas.is_empty(), "{:?}", t.verificacoes);
                for chapa in &t.chapas {
                    let medidas = &plano.chapas[chapa.chapa];
                    for casas in [2, 3] {
                        for arcos in [ModoDosArcos::CentroRelativo, ModoDosArcos::SoRetas] {
                            let mut config = ConfigGcode::generico();
                            config.casas_decimais = casas;
                            config.arcos = arcos;
                            let mut p = programa(&chapa.operacoes, &maquina, &config);
                            p.comprimento = i64::from(medidas.comprimento.um());
                            p.largura = i64::from(medidas.largura.um());
                            p.espessura = i64::from(medidas.espessura.um());
                            let texto = escrever_programa(&p).expect("o programa sai");
                            assert!(texto.is_ascii());
                            let tem_arco = texto.contains("\r\nG3 ");
                            assert_eq!(
                                tem_arco || texto.contains("\r\nG2 "),
                                arcos == ModoDosArcos::CentroRelativo
                            );
                            com_arco += usize::from(tem_arco);
                        }
                    }
                }
            }
        }
    }
    assert!(com_arco > 0, "o projeto de prova tem arco");
}

/// Um arco com as pontas a 5 µm e quase uma volta inteira no meio não é arredondamento: a reta de 5 µm
/// deixaria a volta toda sem cortar. Até 4 µm, é só o arredondamento que inverteu as pontas.
#[test]
fn volta_quase_inteira_com_pontas_a_mais_de_4_um_e_erro_e_nao_reta() {
    for config in [ConfigGcode::generico(), so_retas()] {
        for corda in [5, 50] {
            // Anti-horário de (1000, corda) a (1000, 0) em volta de (500, 0).
            let movimentos = vec![
                rapido(1_000_000, corda, 10_000),
                arco(1_000_000, 0, -18_500, 500_000, 0, false, 6_000),
            ];
            let erro = erro_de(movimentos, &padrao(), &config);
            assert!(
                matches!(&erro, ErroGcode::Interno(m) if m.contains("meia volta")),
                "corda {corda}: {erro:?}"
            );
        }
        let juntas = [op(
            TipoDeOperacao::Contorno,
            1,
            "A-01-01",
            vec![
                rapido(1_000_000, 4, 10_000),
                arco(1_000_000, 0, -18_500, 500_000, 0, false, 6_000),
            ],
        )];
        let texto = gerar(&juntas, &padrao(), &config);
        assert!(texto.contains("G1 X1000.000 Y0.000 Z-18.500"), "{texto}");
    }
}

#[test]
fn percento_no_fim_fecha_o_arquivo_depois_do_m30() {
    let mut config = ConfigGcode::generico();
    config.fim.push("%".to_owned());
    let texto = gerar(&programa_de_referencia(), &padrao(), &config);
    assert!(texto.ends_with("M30\r\n%\r\n"), "{texto}");
}

/// Círculo de décimos de milímetro com 2 casas: segmento menor que o passo do texto viraria ponto
/// repetido ou volta sobre o corte. Raio 0,036 mm, meia volta: três retas, de 60 em 60 graus.
#[test]
fn arco_minusculo_em_segmentos_nao_repete_ponto_nem_volta() {
    let mut config = so_retas();
    config.casas_decimais = 2;
    let operacoes = [op(
        TipoDeOperacao::Furo,
        1,
        "A-01-01",
        vec![
            rapido(100_036, 100_000, 10_000),
            corte(100_036, 100_000, 0, 3_000),
            arco(99_964, 100_000, -900, 100_000, 100_000, false, 3_000),
        ],
    )];
    let texto = gerar(&operacoes, &padrao(), &config);
    let cortes: Vec<&str> = texto.lines().filter(|l| l.starts_with("G1 ")).collect();
    // O Z é o do ponto arredondado: (0,02; 0,03) está a 56,3 graus, 31,3 % da descida de 0,9 mm.
    assert_eq!(
        cortes,
        [
            "G1 X100.04 Y100.00 Z0.00 F3000",
            "G1 X100.02 Y100.03 Z-0.28 F3000",
            "G1 X99.98 Y100.03 Z-0.62 F3000",
            "G1 X99.96 Y100.00 Z-0.90 F3000",
        ]
    );
}
