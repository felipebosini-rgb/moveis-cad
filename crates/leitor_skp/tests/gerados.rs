//! Arquivos .skp gerados pelo escritor da OpenSKP, lidos de volta. Os números abaixo são fixados: se
//! mudarem, ou a leitura ou a contagem mudou, e isso merece olhar.
//!
//! Também é o controle positivo do veio: uma chapa texturizada gerada com UV explícito tem de chegar
//! ao importador com UV e com veio deduzido, na direção do comprimento da chapa.

mod comum;

use std::time::Duration;

use comum::{gerar_chapa_texturizada, gerar_skp, opcoes_padrao};
use leitor_skp::{ler_arquivo, ler_bytes, ler_como_cena};

#[test]
fn le_de_volta_o_que_o_escritor_gravou() {
    let leitura = ler_bytes(gerar_skp(), &opcoes_padrao()).expect("leitura");
    let r = &leitura.relatorio;
    assert_eq!(r.definicoes, 2, "a raiz e a definição Caixa");
    assert_eq!(r.instancias, 2, "duas instâncias da Caixa na raiz");
    assert_eq!(
        r.triangulos, 8,
        "duas faces de 2 triângulos, cada uma com frente e verso"
    );
    assert_eq!(r.triangulos_verso, 4, "as cópias do verso");
    assert_eq!(
        r.triangulos_expandidos, 12,
        "a raiz (4) mais as duas instâncias da Caixa (2 x 4)"
    );
    assert!(
        r.classico,
        "o escritor da OpenSKP grava o formato clássico (v17)"
    );
    assert!(r.versao.starts_with("clássico"), "{}", r.versao);
    assert!(
        !r.versao.contains('{'),
        "a versão sai sem chaves: {}",
        r.versao
    );
    assert!(r.tempo_disco.is_none(), "ler_bytes não lê disco");
    assert!(r.tempo_conversao.is_none(), "ler_bytes não converte");
    assert!(r.avisos.is_empty());
}

#[test]
fn ler_como_cena_leva_o_modelo_ao_importador() {
    let saida = ler_como_cena(gerar_skp(), &opcoes_padrao()).expect("leitura e cena");
    let r = &saida.leitura.relatorio;
    assert_eq!(
        r.triangulos_importador, 8,
        "o importador vê os mesmos 8 triângulos (frente e verso) pelo GLB"
    );
    assert!(r.tempo_conversao.is_some(), "a conversão foi medida");
    assert!(!saida.cena.malhas.is_empty(), "o importador montou malhas");
}

#[test]
fn chapa_texturizada_chega_ao_importador_com_uv_e_veio() {
    let saida = ler_como_cena(gerar_chapa_texturizada(), &opcoes_padrao()).expect("cena");
    let r = &saida.leitura.relatorio;
    assert_eq!(r.texturas, 1);
    assert_eq!(r.primitivas_texturizadas, 1);
    assert_eq!(
        r.triangulos_importador_com_uv, 8,
        "as duas faces grandes (frente e verso) chegam com UV ao importador"
    );
    assert_eq!(r.chapas_candidatas, 1, "a chapa de 6 faces é uma candidata");
    assert_eq!(
        r.chapas_com_veio, 1,
        "e tem veio, porque as faces texturizadas dão a direção de U"
    );

    // O veio segue o comprimento da chapa (o eixo X do desenho, que é onde o UV cresce).
    let no = saida
        .cena
        .nos
        .iter()
        .find(|n| n.candidata.is_some())
        .expect("nó com a chapa");
    let candidata = no.candidata.as_ref().expect("candidata");
    let veio = candidata.veio.expect("veio");
    let produto: f64 = veio
        .direcao
        .iter()
        .zip(candidata.eixo_comprimento.iter())
        .map(|(a, b)| a * b)
        .sum();
    assert!(
        produto.abs() > 0.999,
        "o veio {:?} deveria seguir o comprimento {:?}",
        veio.direcao,
        candidata.eixo_comprimento
    );
    let comprimento = candidata.comprimento_mm.max(candidata.largura_mm);
    assert!(
        (comprimento - 609.6).abs() < 0.5,
        "24 polegadas = 609,6 mm, deu {comprimento}"
    );
    assert!(
        (candidata.espessura_mm - 19.05).abs() < 0.05,
        "0,75 polegada = 19,05 mm"
    );
}

#[test]
fn arquivo_em_disco_da_o_mesmo_relatorio_que_os_bytes() {
    let pasta = std::env::temp_dir().join(format!("leitor_skp_gerados_{}", std::process::id()));
    std::fs::create_dir_all(&pasta).expect("pasta temporária");
    let caminho = pasta.join("caixa.skp");
    std::fs::write(&caminho, gerar_skp()).expect("gravar o .skp");

    let do_disco = ler_arquivo(&caminho, &opcoes_padrao()).expect("leitura do disco");
    let dos_bytes = ler_bytes(gerar_skp(), &opcoes_padrao()).expect("leitura dos bytes");
    assert!(
        do_disco.relatorio.tempo_disco.is_some(),
        "o tempo do disco foi medido"
    );
    let (a, b) = (&do_disco.relatorio, &dos_bytes.relatorio);
    assert_eq!(a.definicoes, b.definicoes);
    assert_eq!(a.instancias, b.instancias);
    assert_eq!(a.triangulos, b.triangulos);
    assert_eq!(a.tamanho_arquivo, b.tamanho_arquivo);

    let _ = std::fs::remove_dir_all(&pasta);
}

#[test]
fn tempos_sao_de_leitura_e_nao_zero() {
    let leitura = ler_bytes(gerar_skp(), &opcoes_padrao()).expect("leitura");
    assert!(leitura.relatorio.tempo_leitura < Duration::from_secs(10));
    assert!(leitura.relatorio.tempo_leitura > Duration::ZERO);
}
