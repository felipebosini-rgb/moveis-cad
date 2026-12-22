//! Os arquivos de exemplo da versão 6 do formato (projeto e registro) continuam abrindo, são
//! iguais ao esperado e fazem ida e volta sem perda.
//!
//! A versão 6 é a da receita com `trechos` (F1): um móvel pode ter vários trechos, e a chave de
//! uma peça gerada traz o `trecho` dela. O exemplo é o `exemplo_v5` (que já está na forma atual)
//! com um segundo trecho no primeiro móvel que tem receita e uma chapa gerada com a chave do
//! trecho 1. O registro é o que faz essa mudança.
//!
//! Para gravar os arquivos (só ao criar o exemplo; nunca regrava um que existe):
//! `GRAVAR_EXEMPLO=1 cargo test -p modelo --test formato_v6 -- --ignored`.

mod comum;

use std::path::PathBuf;

use comum::v5::exemplo_v5;
use comum::*;
use modelo::*;

fn caminho(nome: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/dados")
        .join(nome)
}

fn ler(nome: &str) -> String {
    std::fs::read_to_string(caminho(nome)).expect("arquivo de exemplo v6")
}

const CHAPA_DO_B: u128 = 0x6b0;

/// O [`exemplo_v5`] com um segundo trecho (cópia do primeiro, mais largo, com uma prateleira
/// fixa) e uma chapa gerada com a chave do trecho 1, e o registro dessa mudança.
fn exemplo_e_registro() -> (Projeto, Registro) {
    let mut p = exemplo_v5();
    let (movel, _) = p
        .moveis()
        .iter()
        .find(|(_, m)| m.receita.is_some())
        .expect("o exemplo tem móvel com receita");
    let movel: Id<Movel> = movel;
    let modelo_de_chapa = p
        .chapas_do_movel(movel)
        .next()
        .expect("o móvel tem chapa")
        .1
        .clone();
    let ((), r) = p
        .transacao("segundo trecho", |tx| {
            tx.alterar(movel, |m| {
                let r = m.receita.as_mut().unwrap();
                let mut b = r.trechos[0].clone();
                b.caixa.largura = Medida::de_decimos(9000);
                let no = r.proximo_no;
                b.interior = Vao {
                    no,
                    conteudo: Conteudo::Livre(vec![Item::PrateleiraFixa {
                        no: no + 1,
                        altura: Tamanho::Proporcao(1),
                    }]),
                };
                b.frentes.clear();
                r.proximo_no = no + 2;
                r.trechos.push(b);
                r.cantos.push(modelo::Canto {
                    virada: modelo::Lado::Direita,
                    passa: modelo::Passa::Primeiro,
                    tipo: modelo::TipoDeCanto::Cego,
                    regua: modelo::Medida::ZERO,
                });
            })?;
            let mut chapa = modelo_de_chapa.clone();
            chapa.papel = Papel::PrateleiraFixa;
            chapa.usinagens.clear();
            chapa.origem = Origem::Gerada {
                chave: Chave::no_trecho(1, no_da_prateleira_do_b(), Papel::PrateleiraFixa, 0),
            };
            tx.inserir_com_id(id(CHAPA_DO_B), chapa)?;
            Ok(())
        })
        .expect("o exemplo v6 monta");
    (p, r)
}

/// O nó da prateleira do trecho B: o `proximo_no` do primeiro móvel com receita mais um.
fn no_da_prateleira_do_b() -> u32 {
    let p = exemplo_v5();
    let (_, m) = p
        .moveis()
        .iter()
        .find(|(_, m)| m.receita.is_some())
        .unwrap();
    m.receita.as_ref().unwrap().proximo_no + 1
}

fn exemplo_v6() -> Projeto {
    exemplo_e_registro().0
}

fn registro_v6() -> Registro {
    exemplo_e_registro().1
}

#[test]
fn exemplo_v6_abre_e_e_igual_ao_esperado() {
    let texto = ler("projeto-v6.json");
    let lido = projeto_de_json_v6(&texto);
    assert_igual_com_folga(&lido, &exemplo_v6());
    assert_eq!(lido.meta().versao_formato, VERSAO_FORMATO);

    // A estrutura gravada hoje é a mesma do arquivo (independente de espaços).
    let gravado_hoje = serde_json::to_value(exemplo_v6()).unwrap();
    let do_arquivo: serde_json::Value = serde_json::from_str(&texto).unwrap();
    assert_json_com_folga(&gravado_hoje, &projeto_v6_para_v16(do_arquivo));

    // O que a versão traz: um móvel com dois trechos e a chave com `trecho` 1.
    assert!(
        lido.moveis()
            .iter()
            .any(|(_, m)| m.receita.as_ref().is_some_and(|r| r.trechos.len() == 2))
    );
    assert!(texto.contains("\"trecho\": 1"));
}

#[test]
fn exemplo_v6_faz_ida_e_volta_sem_perda() {
    let p = exemplo_v6();
    let json = serde_json::to_string_pretty(&p).unwrap();
    let relido: Projeto = serde_json::from_str(&json).unwrap();
    assert_eq!(relido, p);
    assert_eq!(serde_json::to_string_pretty(&relido).unwrap(), json);
}

#[test]
fn registro_v6_abre_e_e_igual_ao_esperado() {
    let texto = ler("registro-v6.json");
    let lido = registro_de_json_v6(&texto);
    assert_eq!(lido, registro_v6());
    let gravado_hoje = serde_json::to_value(registro_v6()).unwrap();
    let do_arquivo: serde_json::Value = serde_json::from_str(&texto).unwrap();
    // O registro v6 tem alterações de `meta` só se mexer na versão; a conversão sobe a versão
    // dentro delas, se houver.
    assert_eq!(gravado_hoje, registro_v6_para_v16(do_arquivo));

    // Aplica ao exemplo v5 e dá o exemplo v6; o inverso volta.
    let mut p = exemplo_v5();
    p.aplicar(&lido).unwrap();
    assert_eq!(p, exemplo_v6());
    p.aplicar(&lido.inverso()).unwrap();
    assert_eq!(p, exemplo_v5());
}

/// Grava os exemplos da versão 6 que ainda não existem (nunca regrava um que existe).
#[test]
#[ignore = "grava os exemplos v6 que ainda não existem (nunca regrava)"]
fn gravar_exemplo_v6() {
    if std::env::var_os("GRAVAR_EXEMPLO").is_none() {
        return;
    }
    let gravar = |nome: &str, texto: String| {
        let destino = caminho(nome);
        assert!(!destino.exists(), "{nome} já existe: não se regrava");
        std::fs::write(destino, texto + "\n").unwrap();
    };
    gravar(
        "projeto-v6.json",
        serde_json::to_string_pretty(&exemplo_v6()).unwrap(),
    );
    gravar(
        "registro-v6.json",
        serde_json::to_string_pretty(&registro_v6()).unwrap(),
    );
}
