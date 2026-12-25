//! Projetos reais de Revit, lidos direto da pasta indicada em `LEITOR_RVT_REAIS`. São arquivos de
//! pessoas e de parceiros: nada deles entra no repositório, e a saída traz só números ("arquivo 1",
//! "arquivo 2"), nunca nome de arquivo.
//!
//! `#[ignore]`: só roda quando pedido, por exemplo
//! `LEITOR_RVT_REAIS=/caminho/da/pasta cargo test -p leitor_rvt --release --test reais -- --ignored --nocapture`.
//! Sem a variável, o teste avisa com `println!` que NÃO rodou (passar sem rodar não conta como prova).
//!
//! Cada `.rvt` direto na pasta (em ordem, sem descer em subpastas) roda num **processo filho**, um de
//! cada vez, para o pico de memória não carregar o que ficou retido do arquivo anterior (ver
//! `comum/filhos.rs`). O teste reprova se um filho falhar, não rodar ou não medir; o pico só é medido
//! no Linux, então fora dele o teste reprova. Em cada um:
//! - `ler_arquivo` com os limites do produto. Tem que terminar abaixo de 180 s e ficar abaixo de 2 GB
//!   de pico de memória **da leitura**: o pico é zerado em `/proc/self/clear_refs` antes, e medido antes
//!   de abrir o IFC no `leitor_ifc`. Imprime os sinais de `incompleto` (sem nome de arquivo); a
//!   leitura continua `Ok`;
//! - o IFC gerado passa por `leitor_ifc::ler_bytes` com `gerar_geometria: true`: imprime malhas, falhas
//!   por elemento, aberturas que o `leitor_ifc` não gerou e se bateu em limite. Se o `leitor_ifc`
//!   recusar um IFC, o motivo é impresso, e o teste só falha no fim, listando todos os problemas.
//!
//! Também aqui, `projeto_maior_com_um_segundo_esgota_e_libera_a_conta`: o maior `.rvt` da pasta com
//! tempo máximo de 1 s tem que dar `TempoEsgotado`, e a conta de leituras tem que voltar a zero em
//! menos de 180 s. Os dois testes do binário dividem a conta global de leituras, então rodam um de
//! cada vez (`EXCLUSIVO`).
//!
//! Nenhum arquivo que falhar é consertado aqui: a falha sai com o número do arquivo e o motivo.

mod comum;

use std::path::Path;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use comum::filhos::{
    LIMITE_TEMPO, MB, arquivos_rvt, conferir_filho, ler_medindo, numero_do_filho, rodar_filhos,
    ser_filho,
};
use leitor_ifc::Limite;
use leitor_rvt::{Erro, Opcoes, leituras_em_andamento, ler_arquivo};

/// Os dois testes deste binário não podem correr juntos: a conta de leituras da `rvt` é global.
static EXCLUSIVO: Mutex<()> = Mutex::new(());

/// Texto de um erro do `leitor_ifc` para a saída: o limite estourado, quando é esse o caso.
fn motivo_do_ifc(erro: &leitor_ifc::Erro) -> String {
    match erro {
        leitor_ifc::Erro::LimiteExcedido { qual, .. } => {
            format!("bateu no limite de {}: {erro}", Limite::nome(*qual))
        }
        outro => outro.to_string(),
    }
}

/// Lê um arquivo e passa o IFC pelo `leitor_ifc`. Roda no processo filho; devolve os problemas.
fn ler_e_abrir_o_ifc(n: usize, caminho: &Path) -> Vec<String> {
    let opcoes_ifc = leitor_ifc::Opcoes {
        gerar_geometria: true,
        ..leitor_ifc::Opcoes::default()
    };
    let (resultado, medidas) = ler_medindo(caminho, &Opcoes::default());
    let leitura = match resultado {
        Ok(leitura) => leitura,
        Err(erro) => {
            // `Display` é o texto para o usuário. O detalhe técnico pode trazer nomes: não sai.
            println!("arquivo {n}: erro, {erro}, {medidas}");
            return vec![if matches!(erro, Erro::TempoEsgotado { .. }) {
                "passou do tempo máximo".to_string()
            } else {
                format!("não abriu ({erro})")
            }];
        }
    };
    let r = &leitura.relatorio;
    println!(
        "arquivo {n}: ok, ano {}, confiança {:?}, {} elementos, {} com forma, {} níveis, {} aproximados, {} avisos, IFC {:.1} MB, {medidas} (abrir {:.2}, converter {:.2}, malha {:.2}, escrever {:.2})",
        r.ano,
        r.confianca,
        r.elementos,
        r.elementos_com_forma,
        r.niveis,
        r.aproximados.len(),
        r.avisos.len(),
        leitura.ifc.len() as f64 / MB,
        r.tempo_abrir.as_secs_f64(),
        r.tempo_converter.as_secs_f64(),
        r.tempo_malha.as_secs_f64(),
        r.tempo_escrever.as_secs_f64(),
    );
    println!(
        "arquivo {n}: elementos fora do IFC por não terem desenho próprio: {}",
        r.sem_desenho_proprio
    );
    println!(
        "arquivo {n}: sinais de modelo incompleto: {}",
        r.incompleto.len()
    );
    for sinal in &r.incompleto {
        println!("arquivo {n}:   {sinal}");
    }
    // O pico já foi medido acima, antes de o IFC ir para o leitor_ifc.
    let inicio_ifc = Instant::now();
    match leitor_ifc::ler_bytes(leitura.ifc, &opcoes_ifc) {
        Ok(ifc) => {
            let rifc = &ifc.relatorio;
            let falhas: usize = rifc.falhas.values().sum();
            println!(
                "arquivo {n}: IFC no leitor_ifc ok, {} malhas, {} elementos com malha, {} sem malha, {} falhas por elemento (lista omitida: {}), limite global: não, {:.2} s",
                ifc.malhas.len(),
                rifc.elementos_com_malha,
                rifc.elementos_sem_malha,
                falhas,
                rifc.falhas_de_elementos_omitidas,
                inicio_ifc.elapsed().as_secs_f64(),
            );
            println!(
                "arquivo {n}: aberturas que o leitor_ifc não gerou: {}",
                rifc.aberturas_nao_geradas
            );
            Vec::new()
        }
        Err(erro) => vec![format!(
            "IFC recusado pelo leitor_ifc ({})",
            motivo_do_ifc(&erro)
        )],
    }
}

#[test]
#[ignore = "lê arquivos reais; depende de LEITOR_RVT_REAIS"]
fn projetos_reais_abrem_em_menos_de_180_s_e_o_ifc_abre() {
    let _exclusivo = EXCLUSIVO.lock().unwrap_or_else(PoisonError::into_inner);
    let Ok(pasta) = std::env::var("LEITOR_RVT_REAIS") else {
        println!("LEITOR_RVT_REAIS não definida: teste de arquivos reais NÃO rodou.");
        return;
    };
    if let Some(n) = numero_do_filho() {
        return ser_filho(&pasta, n, ler_e_abrir_o_ifc);
    }
    let quantos = arquivos_rvt(&pasta).len();
    println!("{quantos} arquivos .rvt na pasta, cada um num processo filho");
    let mut problemas = rodar_filhos(
        "projetos_reais_abrem_em_menos_de_180_s_e_o_ifc_abre",
        quantos,
        1,
    );
    println!(
        "resumo: {quantos} arquivos, {} problema(s)",
        problemas.len()
    );
    if quantos == 0 {
        problemas.push("nenhum .rvt na pasta de LEITOR_RVT_REAIS".to_string());
    }
    assert!(problemas.is_empty(), "problemas: {problemas:?}");
}

/// O pai não pode dar por bom um filho que falhou, que não rodou ou que não mediu.
#[test]
fn filho_que_falha_nao_roda_ou_nao_mede_reprova() {
    let conferir = |saiu_bem: bool, saida: &str| conferir_filho(saiu_bem, "situação", saida, 1);
    let bom = "\ntest x ... \n#medida 1500 1000\narquivo 1: ok\n#fim\ntest x ... ok\n";
    assert_eq!(conferir(true, bom), Vec::<String>::new());

    let um_so = |saiu_bem: bool, saida: &str, trecho: &str| {
        let problemas = conferir(saiu_bem, saida);
        assert_eq!(problemas.len(), 1, "{problemas:?}");
        assert!(problemas[0].contains(trecho), "{problemas:?}");
    };
    um_so(false, bom, "filho falhou");
    um_so(false, "#medida 1 1\n", "não rodou até o fim");
    um_so(
        false,
        "#medida 1 1\narquivo 1: PROBLEMA: não abriu\n#fim\n",
        "não abriu",
    );
    um_so(true, "arquivo 1: ok\n#fim\n", "mediu 0 de 1");
    um_so(true, "#medida 180000 1\n#fim\n", "demorou 180.0 s");
    um_so(true, "#medida 1 2147483648\n#fim\n", "acima de 2 GB");
    assert!(conferir(true, "#medida 179999 2147483647\n#fim\n").is_empty());

    // Filho de verdade que não acha o teste: o binário sai com 0 sem ter lido nada.
    let problemas = rodar_filhos("teste_que_nao_existe", 1, 1);
    assert_eq!(problemas.len(), 2, "{problemas:?}");
    assert!(problemas[0].contains("não rodou até o fim"));
    assert!(problemas[1].contains("mediu 0 de 1"));
}

/// O maior `.rvt` da pasta com tempo máximo de 1 s: tem que dar `TempoEsgotado`, e a conta de
/// leituras (com a thread solta, se houver) tem que voltar a zero em menos de 180 s.
#[test]
#[ignore = "lê arquivos reais; depende de LEITOR_RVT_REAIS"]
fn projeto_maior_com_um_segundo_esgota_e_libera_a_conta() {
    let _exclusivo = EXCLUSIVO.lock().unwrap_or_else(PoisonError::into_inner);
    let Ok(pasta) = std::env::var("LEITOR_RVT_REAIS") else {
        println!("LEITOR_RVT_REAIS não definida: teste de tempo esgotado NÃO rodou.");
        return;
    };
    let arquivos = arquivos_rvt(&pasta);
    let Some(caminho) = arquivos
        .iter()
        .max_by_key(|p| std::fs::metadata(p).map_or(0, |m| m.len()))
    else {
        panic!("nenhum .rvt direto na pasta de LEITOR_RVT_REAIS");
    };
    let opcoes = Opcoes {
        tempo_maximo: Duration::from_secs(1),
        ..Opcoes::default()
    };
    let inicio = Instant::now();
    let resultado = ler_arquivo(caminho, &opcoes);
    let retornou = inicio.elapsed();
    let texto = match &resultado {
        Ok(_) => "a leitura terminou dentro de 1 s".to_string(),
        Err(erro) => erro.to_string(),
    };
    let esgotou = matches!(resultado, Err(Erro::TempoEsgotado { .. }));
    drop(resultado);
    println!(
        "arquivo maior: {texto}, devolveu em {:.2} s",
        retornou.as_secs_f64()
    );

    while leituras_em_andamento() > 0 && inicio.elapsed() < LIMITE_TEMPO {
        std::thread::sleep(Duration::from_millis(50));
    }
    let soltas = leituras_em_andamento();
    println!(
        "conta de leituras: {soltas} ativa(s); voltou a zero em {:.2} s desde o começo",
        inicio.elapsed().as_secs_f64()
    );
    assert!(esgotou, "o maior arquivo tinha que passar de 1 s: {texto}");
    assert_eq!(
        soltas, 0,
        "a conta de leituras não voltou a zero em 180 s depois do tempo esgotado"
    );
}
