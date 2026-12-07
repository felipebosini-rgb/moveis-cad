//! O bit de trava da janela no DXF (pendência do 6A, entregue no 6D): `Janela::travada` vira o bit
//! 16384 do grupo 90 da VIEWPORT, e o leitor o lê de volta.

use cad2d::dxf::{gravar_dxf, ler_dxf};
use modelo::{Documento2D, Entidade2D, Folha, Forma2D, Janela, Vetor3D};

fn documento(travada: bool, com_grupos: bool) -> Documento2D {
    let mut d = Documento2D::novo();
    let mut f = Folha::nova("Layout1");
    let mut j = Janela {
        centro: Vetor3D::novo(100.0, 100.0, 0.0),
        largura: 80.0,
        altura: 60.0,
        altura_vista: 3000.0,
        travada,
        ..Janela::default()
    };
    if com_grupos {
        // Janela vinda de um arquivo: os grupos guardados, sem o 90 (arquivo muito antigo).
        j.grupos = [
            (10, "0"),
            (20, "0"),
            (30, "0"),
            (40, "0"),
            (41, "0"),
            (68, "1"),
            (69, "2"),
            (72, "1000"),
        ]
        .into_iter()
        .map(|(c, v)| modelo::GrupoDxf::novo(c, v))
        .collect();
    }
    f.entidades
        .push(Entidade2D::nova(Forma2D::Janela(j.clone())));
    // A janela 1 (a da folha) para a gravação não inventar uma.
    f.entidades.insert(
        0,
        Entidade2D::nova(Forma2D::Janela(Janela {
            numero: 1,
            centro: Vetor3D::novo(210.0, 148.5, 0.0),
            largura: 420.0,
            altura: 297.0,
            altura_vista: 297.0,
            ..Janela::default()
        })),
    );
    d.folhas.push(f);
    d
}

fn janelas(d: &Documento2D) -> Vec<Janela> {
    d.folhas[0]
        .entidades
        .iter()
        .filter_map(|e| match &e.forma {
            Forma2D::Janela(j) => Some(j.clone()),
            _ => None,
        })
        .collect()
}

fn flags_do_grupo_90(bytes: &[u8], numero_da_janela: i32) -> Vec<i32> {
    // Os grupos 90 do texto da VIEWPORT de número dado, por varredura simples do texto.
    let texto = String::from_utf8_lossy(bytes);
    let linhas: Vec<&str> = texto.lines().map(str::trim).collect();
    let mut achados = Vec::new();
    let mut i = 0;
    while i + 1 < linhas.len() {
        if linhas[i] == "0" && linhas[i + 1] == "VIEWPORT" {
            let mut j = i + 2;
            let mut flags = None;
            let mut numero = None;
            while j + 1 < linhas.len() && linhas[j] != "0" {
                match linhas[j] {
                    "90" => flags = linhas[j + 1].parse::<i32>().ok(),
                    "69" => numero = linhas[j + 1].parse::<i32>().ok(),
                    _ => {}
                }
                j += 2;
            }
            if numero == Some(numero_da_janela) {
                achados.extend(flags);
            }
            i = j;
        } else {
            i += 1;
        }
    }
    achados
}

#[test]
fn janela_travada_grava_o_bit_16384_e_le_de_volta() {
    for com_grupos in [false, true] {
        let g = gravar_dxf(&documento(true, com_grupos)).expect("gravar");
        let flags = flags_do_grupo_90(&g.bytes, 2);
        assert_eq!(flags.len(), 1, "com_grupos={com_grupos}");
        assert_eq!(
            flags[0] & 16384,
            16384,
            "bit de trava, com_grupos={com_grupos}"
        );
        let lido = ler_dxf(&g.bytes).expect("ler");
        let j = janelas(&lido.documento);
        let dois = j.iter().find(|j| j.numero == 2).expect("janela 2");
        assert!(dois.travada, "voltou travada, com_grupos={com_grupos}");
        let um = j.iter().find(|j| j.numero == 1).expect("janela 1");
        assert!(!um.travada);
    }
}

#[test]
fn janela_livre_nao_leva_o_bit_e_o_destravar_o_tira() {
    let g = gravar_dxf(&documento(false, false)).expect("gravar");
    let flags = flags_do_grupo_90(&g.bytes, 2);
    assert_eq!(flags.len(), 1);
    assert_eq!(flags[0] & 16384, 0);
    let lido = ler_dxf(&g.bytes).expect("ler");
    assert!(janelas(&lido.documento).iter().all(|j| !j.travada));

    // Travada -> lida -> destravada -> gravada: o bit sai (o valor lido é ajustado, não copiado).
    let g = gravar_dxf(&documento(true, false)).expect("gravar");
    let mut d = ler_dxf(&g.bytes).expect("ler").documento;
    for e in &mut d.folhas[0].entidades {
        if let Forma2D::Janela(j) = &mut e.forma {
            j.travada = false;
        }
    }
    let g2 = gravar_dxf(&d).expect("gravar");
    assert_eq!(flags_do_grupo_90(&g2.bytes, 2)[0] & 16384, 0);
}

#[test]
fn a_travada_faz_ida_e_volta_com_os_mesmos_bytes() {
    let g1 = gravar_dxf(&documento(true, false)).expect("gravar");
    let d = ler_dxf(&g1.bytes).expect("ler").documento;
    let g2 = gravar_dxf(&d).expect("gravar de novo");
    assert_eq!(g1.bytes, g2.bytes);
}

#[test]
fn o_cabecalho_diz_psltscale_1() {
    let g = gravar_dxf(&documento(false, false)).expect("gravar");
    let texto = String::from_utf8_lossy(&g.bytes);
    let linhas: Vec<&str> = texto.lines().map(str::trim).collect();
    let i = linhas
        .iter()
        .position(|l| *l == "$PSLTSCALE")
        .expect("$PSLTSCALE no cabeçalho");
    assert_eq!(&linhas[i + 1..i + 3], &["70", "1"]);
}

/// Troca o valor do grupo 90 da VIEWPORT de número `numero` (linha a linha, no texto do DXF).
fn trocar_o_90(bytes: &[u8], numero: i32, novo: &str) -> Vec<u8> {
    let texto = String::from_utf8_lossy(bytes).into_owned();
    let mut linhas: Vec<String> = texto.split("\r\n").map(str::to_owned).collect();
    let mut i = 0;
    let mut feito = false;
    while i + 1 < linhas.len() {
        if linhas[i].trim() == "0" && linhas[i + 1].trim() == "VIEWPORT" {
            let mut j = i + 2;
            let (mut p90, mut n) = (None, None);
            while j + 1 < linhas.len() && linhas[j].trim() != "0" {
                match linhas[j].trim() {
                    "90" => p90 = Some(j + 1),
                    "69" => n = linhas[j + 1].trim().parse::<i32>().ok(),
                    _ => {}
                }
                j += 2;
            }
            if n == Some(numero)
                && let Some(p) = p90
            {
                linhas[p] = novo.to_owned();
                feito = true;
            }
            i = j;
        } else {
            i += 1;
        }
    }
    assert!(feito, "VIEWPORT {numero} sem grupo 90");
    linhas.join("\r\n").into_bytes()
}

/// O5 (revisão do PR 6D): as bandeiras do grupo 90 da VIEWPORT são de 32 bits **sem sinal** em
/// muitos arquivos; um valor acima de `i32::MAX` não pode derrubar a leitura inteira.
#[test]
fn grupo_90_fora_do_i32_nao_derruba_a_leitura() {
    let g = gravar_dxf(&documento(false, false)).expect("gravar");
    // 0xFFFFFFFF: todos os bits ligados, inclusive o 16384 da trava.
    let bytes = trocar_o_90(&g.bytes, 2, "4294967295");
    let lido = ler_dxf(&bytes).expect("a leitura estrita não pode falhar por causa do grupo 90");
    let dois = janelas(&lido.documento)
        .into_iter()
        .find(|j| j.numero == 2)
        .expect("janela 2");
    assert!(dois.travada, "o bit 16384 de 0xFFFFFFFF está ligado");
    // Sem o bit: 0x80000000 (2147483648).
    let bytes = trocar_o_90(&g.bytes, 2, "2147483648");
    let lido = ler_dxf(&bytes).expect("ler");
    let dois = janelas(&lido.documento)
        .into_iter()
        .find(|j| j.numero == 2)
        .expect("janela 2");
    assert!(!dois.travada);
    // E o que foi lido ainda grava (o valor fora do i32 não vira erro na saída).
    gravar_dxf(&lido.documento).expect("regravar");
}
