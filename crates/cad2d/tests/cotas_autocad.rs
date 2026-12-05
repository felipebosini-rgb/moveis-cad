//! Cotas refeitas pelo programa iguais às que o AutoCAD 2020 gravou (texto, posição, linhas e
//! setas do bloco `*D`). Portado de `TTesteDxf` do original em Pascal (base 4bdf0eb,
//! dxf16-dimassoc).
//!
//! As listas de cotas "conhecidas" são **fechadas**: uma a mais ou uma a menos faz o teste
//! falhar. A regra de escolha da chamada do DIMTMOVE 1 com DIMGAP 0 (cota 50 do cad10 e o grupo
//! G3 do cad19) o AutoCAD decide num empate numérico que o programa não reproduz.

mod comum;

use cad2d::cotas::{ModoDeMedida, gerar_bloco_cota, texto_da_cota};
use cad2d::documento::{Documento2D, Forma2D};
use comum::cotas::*;
use comum::*;

/// Índices (de 0) das cotas do modelo.
fn posicoes_das_cotas(d: &Documento2D) -> Vec<usize> {
    d.modelo
        .iter()
        .enumerate()
        .filter(|(_, e)| matches!(e.forma, Forma2D::Cota(_)))
        .map(|(i, _)| i)
        .collect()
}

/// Cada cota do arquivo do AutoCAD: o número do programa = o MTEXT que o AutoCAD gravou, e o
/// bloco refeito diz o mesmo.
fn conferir_numeros_do_arquivo(arquivo: &str, minimo: usize) {
    let mut d = doc(arquivo);
    let mut qtd = 0;
    for pos in posicoes_das_cotas(&d) {
        let Forma2D::Cota(c0) = &d.modelo[pos].forma else {
            continue;
        };
        let mut c = c0.clone();
        qtd += 1;
        let original = texto_do_bloco_da_cota(&d, &c);
        assert_eq!(
            original,
            texto_da_cota(&d, &c),
            "{arquivo}, cota {qtd} (medida {}, texto {:?})",
            c.medida,
            c.texto
        );
        // Caminho real: o programa refaz o bloco *D da cota lida e o MTEXT novo é o do AutoCAD.
        gerar_bloco_cota(&mut d, &mut c).expect("refez o bloco");
        assert_eq!(
            original,
            texto_do_bloco_da_cota(&d, &c),
            "{arquivo}, cota {qtd} refeita (texto {:?})",
            c.texto
        );
    }
    assert!(qtd >= minimo, "cotas conferidas: {qtd}, esperava {minimo}");
}

/// Confere o arquivo no modo padrão e exige que as cotas diferentes sejam exatamente as
/// `conhecidas` (lista fechada) e que as conferidas sejam `esperadas`.
fn conferir_arquivo(arquivo: &str, tol_paralela: f64, esperadas: usize, conhecidas: &[usize]) {
    let r = conferir_texto_do_arquivo(arquivo, tol_paralela, ModoDeMedida::CalibradoNoAutoCad);
    let primeira = r
        .diferentes
        .iter()
        .find(|(k, _)| !conhecidas.contains(k))
        .map(|(_, m)| m.clone())
        .unwrap_or_default();
    let novas: Vec<usize> = r
        .indices()
        .into_iter()
        .filter(|k| !conhecidas.contains(k))
        .collect();
    assert!(
        novas.is_empty(),
        "{arquivo}: cotas com diferença que não são conhecidas: {novas:?}; primeira: {primeira}"
    );
    assert_eq!(
        r.indices(),
        conhecidas,
        "{arquivo}: cotas conhecidas diferentes do AutoCAD (lista fechada)"
    );
    assert_eq!(r.conferidas(), esperadas, "{arquivo}: cotas conferidas");
}

// ---- número da cota (gerar-autocad-cad6.scr) ----

// Pascal: TTesteDxf.NumeroDaCotaIgualAoAutoCadR2000
#[test]
fn numero_da_cota_igual_ao_autocad_r2000() {
    conferir_numeros_do_arquivo("autocad-2020-cad6-r2000.dxf", 59);
    conferir_numeros_do_arquivo("autocad-2020-cad4-r2000.dxf", 4);
}

// Pascal: TTesteDxf.NumeroDaCotaIgualAoAutoCadR2018
#[test]
fn numero_da_cota_igual_ao_autocad_r2018() {
    conferir_numeros_do_arquivo("autocad-2020-cad6-r2018.dxf", 59);
    conferir_numeros_do_arquivo("autocad-2020-cad4-r2018.dxf", 4);
    // O estilo Standard do arquivo não diz DIMZIN nem DIMDEC: vale o padrão do AutoCAD, não o
    // do programa.
    let d = doc("autocad-2020-cad6-r2018.dxf");
    let s = d.estilo_cota("Standard").expect("Standard");
    assert!(s.valor(78).is_none(), "Standard sem DIMZIN");
    assert!(s.valor(271).is_none(), "Standard sem DIMDEC");
}

// ---- posição do texto e desenho (cad7, cad8, cad10, cad11, cad19) ----

// Pascal: TTesteDxf.TextoDaCotaIgualAoAutoCadR2000
#[test]
fn texto_da_cota_igual_ao_autocad_r2000() {
    conferir_arquivo("autocad-2020-cad7-r2000.dxf", 1e-3, 682, &[]);
}

// Pascal: TTesteDxf.TextoDaCotaIgualAoAutoCadR2018
#[test]
fn texto_da_cota_igual_ao_autocad_r2018() {
    conferir_arquivo("autocad-2020-cad7-r2018.dxf", 1e-3, 682, &[]);
}

// Pascal: TTesteDxf.CotaQueNaoCabeIgualAoAutoCadR2000
#[test]
fn cota_que_nao_cabe_igual_ao_autocad_r2000() {
    conferir_arquivo("autocad-2020-cad8-r2000.dxf", 2e-3, 907, &[]);
}

// Pascal: TTesteDxf.CotaQueNaoCabeIgualAoAutoCadR2018
#[test]
fn cota_que_nao_cabe_igual_ao_autocad_r2018() {
    conferir_arquivo("autocad-2020-cad8-r2018.dxf", 2e-3, 907, &[]);
}

/// Cotas do cad10 que ainda saem diferentes do AutoCAD (número da cota no arquivo, de 1):
/// a 50 (E2, DIMGAP 0, 30 graus, DIMTMOVE 1): o AutoCAD não desenha a chamada, mas desenha na 49
/// (0 grau, mesmos valores). O cad19 (G3) mostrou que essa escolha não segue um limite.
const CAD10_CONHECIDAS: [usize; 1] = [50];

// Pascal: TTesteDxf.CotaPendenteIgualAoAutoCadR2000
#[test]
fn cota_pendente_igual_ao_autocad_r2000() {
    conferir_arquivo("autocad-2020-cad10-r2000.dxf", 2e-3, 463, &CAD10_CONHECIDAS);
}

// Pascal: TTesteDxf.CotaPendenteIgualAoAutoCadR2018
#[test]
fn cota_pendente_igual_ao_autocad_r2018() {
    conferir_arquivo("autocad-2020-cad10-r2018.dxf", 2e-3, 463, &CAD10_CONHECIDAS);
}

// Pascal: TTesteDxf.CotaDaRevisaoIgualAoAutoCadR2000
#[test]
fn cota_da_revisao_igual_ao_autocad_r2000() {
    conferir_arquivo("autocad-2020-cad11-r2000.dxf", 2e-3, 72, &[]);
}

// Pascal: TTesteDxf.CotaDaRevisaoIgualAoAutoCadR2018
#[test]
fn cota_da_revisao_igual_ao_autocad_r2018() {
    conferir_arquivo("autocad-2020-cad11-r2018.dxf", 2e-3, 72, &[]);
}

/// Conhecidas do cad19 (G3, DIMGAP 0, DIMTOH 0, DIMTMOVE 1): a chamada aparece ou some sem
/// seguir um limite; as que conferem são as que o limite do programa acerta por acaso.
const CAD19_CONHECIDAS: [usize; 20] = [
    155, 156, 157, 158, 159, 160, 161, 162, 165, 166, 167, 169, 172, 174, 176, 177, 178, 180, 183,
    185,
];

// Pascal: TTesteDxf.CotaRestanteIgualAoAutoCadR2000
#[test]
fn cota_restante_igual_ao_autocad_r2000() {
    conferir_arquivo("autocad-2020-cad19-r2000.dxf", 2e-3, 258, &CAD19_CONHECIDAS);
}

// Pascal: TTesteDxf.CotaRestanteIgualAoAutoCadR2018
#[test]
fn cota_restante_igual_ao_autocad_r2018() {
    conferir_arquivo("autocad-2020-cad19-r2018.dxf", 2e-3, 258, &CAD19_CONHECIDAS);
}

// ---- parte de ArredondamentoComNumeroGrande que lê o arquivo inteiro do AutoCAD ----

// Pascal: TTesteDxf.ArredondamentoComNumeroGrande (as 48 cotas do cad9)
#[test]
fn arredondamento_com_numero_grande_no_arquivo_do_autocad() {
    conferir_numeros_do_arquivo("autocad-2020-cad9-r2000.dxf", 48);
    conferir_numeros_do_arquivo("autocad-2020-cad9-r2018.dxf", 48);
}

// ---- Liberation Sans x Arial ----

/// Medida só da fonte embutida (Liberation Sans, sem a tabela calibrada no AutoCAD): quantas
/// cotas de cada arquivo ainda saem iguais ao AutoCAD. As duas fontes têm os mesmos avanços (só
/// o "A" difere, 1366 e 1369 unidades), mas a tinta de cada letra (os limites do desenho) não é
/// a mesma; a posição do texto da cota depende da tinta e o desvio chega a 0,15 mm no texto e,
/// quando a largura muda a decisão de caber ou não, a dezenas de mm (ver `docs/cad2d-rastreio.md`).
/// A contagem é fechada: é o número medido, nem uma a mais nem uma a menos.
// Extra (sem equivalente no Pascal, que usa o Arial do Windows): documenta a diferença.
#[test]
fn medida_so_da_fonte_difere_do_autocad_em_numeros_conhecidos() {
    // (arquivo, cotas, iguais ao AutoCAD só com a fonte).
    let medidas = [
        ("autocad-2020-cad7-r2000.dxf", 682, 5),
        ("autocad-2020-cad8-r2000.dxf", 907, 197),
        ("autocad-2020-cad10-r2000.dxf", 464, 35),
        ("autocad-2020-cad11-r2000.dxf", 72, 2),
        ("autocad-2020-cad19-r2000.dxf", 278, 64),
    ];
    for (arquivo, total, iguais) in medidas {
        let r = conferir_texto_do_arquivo(arquivo, 2e-3, ModoDeMedida::SoDaFonte);
        assert_eq!(r.total, total, "{arquivo}: cotas");
        assert_eq!(
            r.conferidas(),
            iguais,
            "{arquivo}: iguais ao AutoCAD só pela fonte (primeira diferente: {:?})",
            r.diferentes.first()
        );
    }
}
