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
