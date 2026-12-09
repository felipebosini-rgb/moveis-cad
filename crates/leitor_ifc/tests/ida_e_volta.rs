//! Ida e volta com o nosso exportador (critério de aprovado da etapa 0): cada parede, abertura,
//! porta, janela, cômodo, cobertura e chapa que o exportador gravou tem uma malha na leitura do
//! `ifc-lite`, e a caixa dela, em mm, bate com a caixa calculada a partir do nosso modelo
//! (tolerância de 0,1 mm). Casamento por GlobalId. Os elementos que o exportador grava sem corpo
//! (forro de espessura zero, por exemplo) não são esperados, e cada um deles tem de estar avisado
//! pelo exportador (IF004): nenhum some sem aviso.

mod comum;

use std::collections::HashMap;

use comum::oraculo::{Esperado, esperados};
use comum::{exportar_exemplo, opcoes};
use leitor_ifc::{Caixa, MalhaLida, Opcoes};

/// Tolerância da caixa, em mm.
const TOLERANCIA_MM: f64 = 0.1;

/// Maior diferença, em mm, entre duas caixas (em qualquer dos seis valores).
fn diferenca(a: &[f64; 3], b: &Caixa, mn_ou_mx: bool) -> f64 {
    let v = if mn_ou_mx { b.minimo } else { b.maximo };
    (0..3).map(|i| (a[i] - v[i]).abs()).fold(0.0, f64::max)
}

/// O resultado da conferência entre o que o modelo manda ter e o que a leitura devolveu.
#[derive(Debug, Default)]
struct Conferencia {
    /// Elementos esperados sem malha.
    faltam: Vec<String>,
    /// Malhas com tipo diferente do esperado.
    tipos_errados: Vec<String>,
    /// Malhas que não estavam no modelo.
    sobrando: Vec<String>,
    /// Maior diferença encontrada, em mm, e o elemento.
    maior_mm: f64,
    maior_elemento: String,
}

/// Confere as malhas lidas contra os elementos esperados (caixas, por GlobalId).
fn conferir(esperados: &[Esperado], malhas: &[MalhaLida]) -> Conferencia {
    let por_gid: HashMap<&str, &MalhaLida> =
        malhas.iter().map(|m| (m.global_id.as_str(), m)).collect();
    let mut c = Conferencia::default();
    for e in esperados {
        let Some(m) = por_gid.get(e.global_id.as_str()) else {
            c.faltam.push(format!("{} {}", e.tipo, e.global_id));
            continue;
        };
        if m.tipo_ifc != e.tipo {
            c.tipos_errados
                .push(format!("{} lido como {}", e.tipo, m.tipo_ifc));
        }
        for (valor, mn) in [(&e.minimo, true), (&e.maximo, false)] {
            let d = diferenca(valor, &m.caixa_mm, mn);
            if d > c.maior_mm {
                c.maior_mm = d;
                c.maior_elemento = format!("{} {}", e.tipo, e.global_id);
            }
        }
    }
    let gids_esperados: std::collections::HashSet<&str> =
        esperados.iter().map(|e| e.global_id.as_str()).collect();
    c.sobrando = malhas
        .iter()
        .filter(|m| !gids_esperados.contains(m.global_id.as_str()))
        .map(|m| format!("{} {}", m.tipo_ifc, m.global_id))
        .collect();
    c
}

fn roda(indice: usize, nome: &str, vazios: bool) {
    let (ifc_bytes, projeto, perfil, exportacao) = exportar_exemplo(indice);
    let opcoes_da_leitura = Opcoes {
        aplicar_vazios: vazios,
        ..opcoes(true)
    };
    let leitura =
        leitor_ifc::ler_bytes(ifc_bytes, &opcoes_da_leitura).expect("ler o modelo exportado");
    let (todos, sem_corpo) = esperados(&projeto, &perfil);
    // Com vazios, as aberturas não viram malha (o furo já está no hospedeiro): são contadas no
    // relatório e saem da conferência de caixas. Sem vazios, elas são conferidas como as outras.
    let aberturas = todos
        .iter()
        .filter(|e| e.tipo == "IFCOPENINGELEMENT")
        .count();
    let esperados: Vec<Esperado> = todos
        .iter()
        .filter(|e| !(vazios && e.tipo == "IFCOPENINGELEMENT"))
        .cloned()
        .collect();
    let c = conferir(&esperados, &leitura.malhas);
    assert_eq!(
        leitura.relatorio.aberturas_nao_geradas,
        if vazios { aberturas } else { 0 },
        "aberturas contadas no relatório"
    );

    eprintln!(
        "ida e volta {nome}: {} elementos esperados, {} malhas lidas, {} aberturas sem malha, maior diferença {:.6} mm ({}); sem corpo no modelo: {sem_corpo:?}; avisos do exportador: {}",
        todos.len(),
        leitura.malhas.len(),
        leitura.relatorio.aberturas_nao_geradas,
        c.maior_mm,
        c.maior_elemento,
        exportacao.avisos.len(),
    );
    assert!(c.faltam.is_empty(), "elementos sem malha: {:?}", c.faltam);
    assert!(c.tipos_errados.is_empty(), "{:?}", c.tipos_errados);
    assert!(
        c.sobrando.is_empty(),
        "malhas que não estavam no modelo: {:?}",
        c.sobrando
    );
    assert!(
        c.maior_mm <= TOLERANCIA_MM,
        "diferença de {} mm em {}, acima de {TOLERANCIA_MM} mm",
        c.maior_mm,
        c.maior_elemento
    );
    assert_eq!(
        leitura.relatorio.elementos_com_falha, 0,
        "{:?}",
        leitura.relatorio.falhas
    );
    // Os elementos com corpo viram IfcProduct com representação: são exatamente os esperados.
    assert_eq!(
        leitura.relatorio.elementos_construcao,
        todos.len(),
        "elementos de construção com representação na leitura"
    );
    assert_eq!(leitura.relatorio.elementos_sem_malha, 0);
    // O que o exportador grava sem corpo tem aviso dele: um IF004 por forro de espessura zero.
    let forros_sem_corpo = sem_corpo
        .get("forro de espessura zero")
        .copied()
        .unwrap_or(0);
    let if004 = exportacao
        .avisos
        .iter()
        .filter(|a| a.codigo == "IF004")
        .count();
    assert_eq!(
        if004, forros_sem_corpo,
        "IF004 do exportador: um por forro sem corpo"
    );
}

#[test]
fn ida_e_volta_perfil_completo_bate_com_o_modelo() {
    roda(0, "completo (partes), com vazios", true);
}

#[test]
fn ida_e_volta_perfil_completo_sem_vazios_bate_com_o_modelo() {
    roda(0, "completo (partes), sem vazios", false);
}

#[test]
fn ida_e_volta_perfil_leve_bate_com_o_modelo() {
    roda(1, "leve (corpo único), com vazios", true);
}

/// Controle negativo: a conferência acusa uma malha deslocada 1 mm (a tolerância não é folgada a
/// ponto de deixar passar erro de verdade). Usa a própria `conferir`, não só a conta da diferença.
#[test]
fn comparador_acusa_desvio_de_um_milimetro() {
    let (ifc_bytes, projeto, perfil, _) = exportar_exemplo(0);
    let leitura = leitor_ifc::ler_bytes(ifc_bytes, &opcoes(true)).expect("ler");
    let (esperados, _) = esperados(&projeto, &perfil);
    let limpa = conferir(&esperados, &leitura.malhas);
    assert!(limpa.maior_mm <= TOLERANCIA_MM, "{}", limpa.maior_mm);

    let mut deslocadas = leitura.malhas.clone();
    deslocadas[0].caixa_mm.maximo[2] += 1.0;
    let gid = deslocadas[0].global_id.clone();
    let suja = conferir(&esperados, &deslocadas);
    assert!(
        suja.maior_mm > TOLERANCIA_MM,
        "um desvio de 1 mm passou: {}",
        suja.maior_mm
    );
    assert!(
        suja.maior_elemento.contains(&gid),
        "{}",
        suja.maior_elemento
    );

    let caixa = Caixa {
        minimo: [0.0, 0.0, 0.0],
        maximo: [1000.0, 2000.0, 2700.0],
    };
    assert!(diferenca(&[0.0, 0.0, 0.0], &caixa, true) < TOLERANCIA_MM);
    assert!(diferenca(&[0.0, 0.0, 1.0], &caixa, true) > TOLERANCIA_MM);
}
