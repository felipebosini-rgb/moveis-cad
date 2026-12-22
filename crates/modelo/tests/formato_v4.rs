//! Os arquivos de exemplo da versão 4 do formato (vistas nomeadas e pranchas, CAD 2D etapa 6A)
//! continuam abrindo, **pela conversão 4 → 5** (a "conversão do sem fundo, do pistão e da folga
//! de encaixe": só sobe a versão), e são iguais ao esperado: o exemplo de hoje sem o que a
//! versão 5 acrescentou ([`sem_o_que_a_v5_acrescenta`]).
//!
//! Os arquivos da versão 4 são históricos e nunca são regravados (o exemplo da versão atual, com
//! o sem fundo, o pistão e a folga de encaixe, é o de `formato_v5.rs`).

mod comum;

use std::path::PathBuf;

use comum::completo::exemplo_completo;
use comum::v5::*;
use comum::*;
use modelo::*;

fn caminho(nome: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/dados")
        .join(nome)
}

fn ler(nome: &str) -> String {
    std::fs::read_to_string(caminho(nome)).expect("arquivo de exemplo v4")
}

/// O que o arquivo `projeto-v4.json` abre como: o exemplo da versão atual sem o que a versão 5
/// acrescentou.
fn exemplo_v4() -> Projeto {
    projeto_sem_o_que_a_v5_acrescenta(&exemplo_v5())
}

/// O exemplo completo (a base do registro v4) sem o que a versão 5 acrescentou.
fn base_v4() -> Projeto {
    projeto_sem_o_que_a_v5_acrescenta(&exemplo_completo())
}

fn registro_v4() -> Registro {
    registro_sem_o_que_a_v5_acrescenta(&registro_v5())
}

fn registro_v4_edicao() -> Registro {
    registro_sem_o_que_a_v5_acrescenta(&registro_v5_edicao())
}

#[test]
fn exemplo_v4_abre_pela_conversao_e_e_igual_ao_esperado() {
    let texto = ler("projeto-v4.json");
    let v: serde_json::Value = serde_json::from_str(&texto).unwrap();
    assert_eq!(v["meta"]["versao_formato"], 4);
    let lido: Projeto = projeto_de_json_v4(&texto);
    assert_igual_com_folga(&lido, &exemplo_v4());
    assert_eq!(lido.meta().versao_formato, VERSAO_FORMATO);
    assert_eq!(lido.vistas().len(), 4);
    assert_eq!(lido.pranchas().len(), 2);
    // A estrutura gravada hoje é a do arquivo, fora o número da versão (independente de espaços).
    let mut gravado_hoje = serde_json::to_value(exemplo_v5()).unwrap();
    sem_o_que_a_v5_acrescenta(&mut gravado_hoje);
    assert_json_com_folga(&gravado_hoje, &projeto_v4_para_v16(v));
}

/// O modelo só lê a versão atual: o JSON da versão 4, sem a conversão do pacote `arquivo`, é
/// recusado (a receita ainda não tem `trechos`; a versão só é conferida depois).
#[test]
fn exemplo_v4_sem_a_conversao_e_recusado_pelo_modelo() {
    let erro = serde_json::from_str::<Projeto>(&ler("projeto-v4.json"))
        .unwrap_err()
        .to_string();
    assert!(erro.starts_with("missing field `trechos`"), "{erro}");
}

#[test]
fn registro_v4_abre_aplica_e_desfaz() {
    let texto = ler("registro-v4.json");
    let lido: Registro = registro_de_json_v4(&texto);
    assert_eq!(lido, registro_v4());
    let do_arquivo: serde_json::Value = serde_json::from_str(&texto).unwrap();
    let mut gravado_hoje = serde_json::to_value(registro_v5()).unwrap();
    sem_o_que_a_v5_acrescenta(&mut gravado_hoje);
    assert_eq!(gravado_hoje, registro_v4_para_v16(do_arquivo));

    let mut p = base_v4();
    p.aplicar(&lido).unwrap();
    assert_eq!(p, exemplo_v4());
    p.aplicar(&lido.inverso()).unwrap();
    assert_eq!(p, base_v4());
}

#[test]
fn registro_v4_de_edicao_abre_aplica_e_desfaz() {
    let texto = ler("registro-v4-edicao.json");
    let lido: Registro = registro_de_json_v4(&texto);
    assert_eq!(lido, registro_v4_edicao());
    let do_arquivo: serde_json::Value = serde_json::from_str(&texto).unwrap();
    let mut gravado_hoje = serde_json::to_value(registro_v5_edicao()).unwrap();
    sem_o_que_a_v5_acrescenta(&mut gravado_hoje);
    assert_eq!(gravado_hoje, registro_v4_para_v16(do_arquivo));
    // A janela mexida está por diferença, não como o desenho inteiro.
    assert!(texto.contains("\"tabela\": \"diferenca_desenho\""));

    let mut p = exemplo_v4();
    p.aplicar(&lido).unwrap();
    assert_ne!(p, exemplo_v4());
    assert!(p.obter(id::<DefinicaoDeVista>(VISTA_CORTE)).is_none());
    assert!(p.obter(id::<Prancha>(PRANCHA_PERSONALIZADA)).is_none());
    // A janela que mostrava a elevação apagada continua apontando para ela.
    let desenho = p.obter(id::<Desenho2D>(DESENHO_DA_PRANCHA)).unwrap();
    let apontam = desenho.documento.folhas[0]
        .entidades
        .iter()
        .filter(|e| matches!(&e.forma, Forma2D::Janela(j) if j.vista == Some(id(VISTA_ELEVACAO))))
        .count();
    assert_eq!(apontam, 2);
    p.aplicar(&lido.inverso()).unwrap();
    assert_eq!(p, exemplo_v4());
}

/// Versão de formato diferente da atual é recusada (a 15 é mais nova que a do programa).
#[test]
fn versao_diferente_e_recusada() {
    let mut v = projeto_v4_para_v16(serde_json::from_str(&ler("projeto-v4.json")).unwrap());
    v["meta"]["versao_formato"] = serde_json::json!(modelo::VERSAO_FORMATO + 1);
    let erro = serde_json::from_value::<Projeto>(v)
        .unwrap_err()
        .to_string();
    let esperado = format!(
        "versão do formato {} diferente da que este programa abre ({})",
        modelo::VERSAO_FORMATO + 1,
        modelo::VERSAO_FORMATO
    );
    assert!(erro.starts_with(&esperado), "{erro}");
}
