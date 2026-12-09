//! Ida e volta com o nosso exportador (critério de aprovado da etapa 0): cada parede, abertura,
//! porta, janela, cômodo, cobertura e chapa que o exportador gravou tem uma malha na leitura do
//! `ifc-lite`, e a caixa dela, em mm, bate com a caixa calculada a partir do nosso modelo
//! (tolerância de 0,1 mm). Casamento por GlobalId.

mod comum;

use std::collections::HashMap;

use comum::oraculo::esperados;
use comum::{exportar_exemplo, opcoes};
use leitor_ifc::{Caixa, MalhaLida};

/// Tolerância da caixa, em mm.
const TOLERANCIA_MM: f64 = 0.1;

/// Maior diferença, em mm, entre duas caixas (em qualquer dos seis valores).
fn diferenca(a: &[f64; 3], b: &Caixa, mn_ou_mx: bool) -> f64 {
    let v = if mn_ou_mx { b.minimo } else { b.maximo };
    (0..3).map(|i| (a[i] - v[i]).abs()).fold(0.0, f64::max)
}

fn roda(indice: usize, nome: &str) {
    let (ifc_bytes, projeto, perfil, exportacao) = exportar_exemplo(indice);
    let leitura = leitor_ifc::ler_bytes(ifc_bytes, &opcoes(true)).expect("ler o modelo exportado");
    let (esperados, sem_corpo) = esperados(&projeto, &perfil);
    let por_gid: HashMap<&str, &MalhaLida> = leitura
        .malhas
        .iter()
        .map(|m| (m.global_id.as_str(), m))
        .collect();

    let mut faltam = Vec::new();
    let mut tipos_errados = Vec::new();
    let mut maior_mm: f64 = 0.0;
    let mut maior_elemento = String::new();
    for e in &esperados {
        let Some(m) = por_gid.get(e.global_id.as_str()) else {
            faltam.push(format!("{} {}", e.tipo, e.global_id));
            continue;
        };
        if m.tipo_ifc != e.tipo {
            tipos_errados.push(format!("{} lido como {}", e.tipo, m.tipo_ifc));
        }
        for (valor, mn) in [(&e.minimo, true), (&e.maximo, false)] {
            let d = diferenca(valor, &m.caixa_mm, mn);
            if d > maior_mm {
                maior_mm = d;
                maior_elemento = format!("{} {}", e.tipo, e.global_id);
            }
        }
    }
    let gids_esperados: std::collections::HashSet<&str> =
        esperados.iter().map(|e| e.global_id.as_str()).collect();
    let sobrando: Vec<String> = leitura
        .malhas
        .iter()
        .filter(|m| !gids_esperados.contains(m.global_id.as_str()))
        .map(|m| format!("{} {}", m.tipo_ifc, m.global_id))
        .collect();

    eprintln!(
        "ida e volta {nome}: {} elementos esperados, {} malhas lidas, maior diferença {maior_mm:.6} mm ({maior_elemento}); sem corpo no modelo: {sem_corpo:?}; avisos do exportador: {}",
        esperados.len(),
        leitura.malhas.len(),
        exportacao.avisos.len(),
    );
    assert!(faltam.is_empty(), "elementos sem malha: {faltam:?}");
    assert!(tipos_errados.is_empty(), "{tipos_errados:?}");
    assert!(
        sobrando.is_empty(),
        "malhas que não estavam no modelo: {sobrando:?}"
    );
    assert!(
        maior_mm <= TOLERANCIA_MM,
        "diferença de {maior_mm} mm em {maior_elemento}, acima de {TOLERANCIA_MM} mm"
    );
    assert_eq!(
        leitura.relatorio.elementos_com_falha, 0,
        "{:?}",
        leitura.relatorio.falhas
    );
}

#[test]
fn ida_e_volta_perfil_completo_bate_com_o_modelo() {
    roda(0, "completo (partes)");
}

#[test]
fn ida_e_volta_perfil_leve_bate_com_o_modelo() {
    roda(1, "leve (corpo único)");
}

/// Controle negativo: o comparador acusa uma caixa deslocada 1 mm (a tolerância não é folgada
/// a ponto de deixar passar erro de verdade).
#[test]
fn comparador_acusa_desvio_de_um_milimetro() {
    let caixa = Caixa {
        minimo: [0.0, 0.0, 0.0],
        maximo: [1000.0, 2000.0, 2700.0],
    };
    assert!(diferenca(&[0.0, 0.0, 0.0], &caixa, true) < TOLERANCIA_MM);
    assert!(diferenca(&[0.0, 0.0, 1.0], &caixa, true) > TOLERANCIA_MM);
    assert!(diferenca(&[1000.0, 2000.0, 2701.0], &caixa, false) > TOLERANCIA_MM);
}
