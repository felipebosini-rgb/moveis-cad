//! Orientação do FBX: arquivos destros e canhotos (`CoordAxisSign`), Z para cima e escala
//! negativa. A caixa de teste tem 200 × 100 × 50 cm, com Y para cima: a altura é de 100 cm,
//! então, depois da conversão para Z para cima, a altura tem de ir de 0 a 1000 mm em Z.

mod fbx_comum;
use fbx_comum::*;

/// Extensões (x, y, z) em milímetros do nó 0 no mundo.
fn extensoes_mm(cena: &Cena) -> [f64; 3] {
    let (minimo, maximo) = caixa_no_mundo_mm(cena, 0);
    [0, 1, 2].map(|k| maximo[k] - minimo[k])
}

/// A caixa 200 × 100 × 50 cm com o eixo de coordenadas trocado para canhoto
/// (`CoordAxisSign = -1`), como o FBX grava quando o programa de origem é canhoto.
fn caixa_canhota() -> Vec<u8> {
    let texto = String::from_utf8(caixa_ascii(200.0, 100.0, 50.0, Some(1.0))).unwrap();
    let canhota = texto.replace(
        "\"CoordAxisSign\", \"int\", \"Integer\", \"\",1",
        "\"CoordAxisSign\", \"int\", \"Integer\", \"\",-1",
    );
    assert_ne!(
        canhota, texto,
        "o arquivo de teste precisa ter o sinal trocado"
    );
    canhota.into_bytes()
}

fn assert_perto(valor: f64, esperado: f64, contexto: &str) {
    assert!(
        (valor - esperado).abs() < 1e-6,
        "{contexto}: {valor} (esperado {esperado})"
    );
}

/// Controle: um arquivo destro (sem troca de sinal) tem a altura em +Z de 0 a 1000 mm.
#[test]
fn arquivo_destro_tem_a_altura_de_zero_a_mil_em_z() {
    let cena = ler(&caixa_ascii(200.0, 100.0, 50.0, Some(1.0))).expect("destro");
    let (minimo, maximo) = caixa_no_mundo_mm(&cena, 0);
    assert_perto(minimo[2], 0.0, "z mínimo");
    assert_perto(maximo[2], 1000.0, "z máximo");
    let [x, y, z] = extensoes_mm(&cena);
    assert_perto(x, 2000.0, "x");
    assert_perto(y, 500.0, "y");
    assert_perto(z, 1000.0, "z");
}

/// D2: num arquivo canhoto, o "para cima" do arquivo continua em +Z (a caixa não fica de
/// cabeça para baixo nem abaixo do piso).
#[test]
fn arquivo_canhoto_fica_em_pe_com_a_altura_em_mais_z() {
    let cena = ler(&caixa_canhota()).expect("canhoto");
    let (minimo, maximo) = caixa_no_mundo_mm(&cena, 0);
    assert_perto(minimo[2], 0.0, "z mínimo do canhoto (a base fica no piso)");
    assert_perto(
        maximo[2],
        1000.0,
        "z máximo do canhoto (a altura é de 1000 mm)",
    );
    let [x, y, z] = extensoes_mm(&cena);
    assert_perto(x, 2000.0, "x do canhoto");
    assert_perto(y, 500.0, "y do canhoto");
    assert_perto(z, 1000.0, "z do canhoto");
}

/// D2: o canhoto e o destro medem a mesma caixa (a reflexão não muda as medidas).
#[test]
fn canhoto_e_destro_dao_as_mesmas_medidas() {
    let destro = ler(&caixa_ascii(200.0, 100.0, 50.0, Some(1.0))).expect("destro");
    let canhoto = ler(&caixa_canhota()).expect("canhoto");
    let (a, b) = (extensoes_mm(&destro), extensoes_mm(&canhoto));
    for k in 0..3 {
        assert_perto(a[k], b[k], "extensão");
    }
}

/// Um arquivo com Z para cima (UpAxis = 2, FrontAxis = 1) e o sinal da frente dado. Com
/// `FrontAxisSign = +1` a base de eixos é canhota; com `-1`, destra (o caso do 3ds Max, como a
/// revisão registrou).
fn caixa_z_para_cima(sinal_da_frente: i32) -> Vec<u8> {
    let texto = String::from_utf8(caixa_ascii(200.0, 100.0, 50.0, Some(1.0))).unwrap();
    let z_para_cima = texto
        .replace(
            "\"UpAxis\", \"int\", \"Integer\", \"\",1",
            "\"UpAxis\", \"int\", \"Integer\", \"\",2",
        )
        .replace(
            "\"FrontAxis\", \"int\", \"Integer\", \"\",2",
            "\"FrontAxis\", \"int\", \"Integer\", \"\",1",
        )
        .replace(
            "\"FrontAxisSign\", \"int\", \"Integer\", \"\",1",
            &format!("\"FrontAxisSign\", \"int\", \"Integer\", \"\",{sinal_da_frente}"),
        );
    assert_ne!(z_para_cima, texto);
    z_para_cima.into_bytes()
}

/// Z para cima, canhoto (`FrontAxisSign = +1`): a caixa de 200 × 100 × 50 cm tem a altura de
/// 50 cm, então sai com 500 mm de altura, base no piso e 2000 × 1000 mm no chão.
#[test]
fn arquivo_canhoto_com_z_para_cima_mantem_a_altura_no_eixo_certo() {
    let cena = ler(&caixa_z_para_cima(1)).expect("z para cima, canhoto");
    let (minimo, maximo) = caixa_no_mundo_mm(&cena, 0);
    assert_perto(minimo[2], 0.0, "base no piso");
    assert_perto(maximo[2], 500.0, "altura de 50 cm");
    let [x, y, _] = extensoes_mm(&cena);
    assert_perto(x, 2000.0, "x");
    assert_perto(y, 1000.0, "y");
}

/// Z para cima, destro (`FrontAxisSign = -1`): a mesma caixa, com a mesma base no piso e as
/// mesmas medidas. Garante que o caso destro com Z para cima não fica espelhado nem de cabeça
/// para baixo.
#[test]
fn arquivo_destro_com_z_para_cima_mantem_a_altura_no_eixo_certo() {
    let cena = ler(&caixa_z_para_cima(-1)).expect("z para cima, destro");
    let (minimo, maximo) = caixa_no_mundo_mm(&cena, 0);
    assert_perto(minimo[0], 0.0, "x mínimo");
    assert_perto(minimo[2], 0.0, "base no piso");
    assert_perto(maximo[2], 500.0, "altura de 50 cm");
    let [x, y, z] = extensoes_mm(&cena);
    assert_perto(x, 2000.0, "x");
    assert_perto(y, 1000.0, "y");
    assert_perto(z, 500.0, "z");
}

/// Escala negativa num eixo (espelho) não muda as medidas. A caixa 60 × 40 × 1,8 cm (Y para
/// cima) sai com 600 mm em X, 18 mm de espessura em Y e 400 mm de altura em Z.
#[test]
fn escala_negativa_espelha_sem_mudar_as_medidas() {
    let (v, f) = caixa(60.0, 40.0, 1.8);
    let mut arquivo = Arquivo::novo();
    arquivo
        .objetos
        .push(geometria(100, "C", &v, &f, None, None));
    arquivo
        .objetos
        .push(modelo(200, "C", [0.0; 3], [0.0; 3], [-1.0, 1.0, 1.0]));
    arquivo.conexoes.push(ligar(100, 200));
    arquivo.conexoes.push(ligar(200, 0));
    let cena = ler(&arquivo.bytes()).expect("escala negativa");
    let [x, y, z] = extensoes_mm(&cena);
    assert_perto(x, 600.0, "x");
    assert_perto(y, 18.0, "espessura em y");
    assert_perto(z, 400.0, "altura em z");
}
