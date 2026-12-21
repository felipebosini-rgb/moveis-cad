//! Os arquivos de exemplo da versão 3 do formato (projeto e registro) continuam abrindo (pela
//! conversão, até a versão atual) e são iguais ao esperado: o exemplo de hoje sem o que as
//! versões 4 e 5 acrescentaram ([`sem_o_que_a_v5_acrescenta`] e as tabelas de vistas e de
//! pranchas, que a conversão traz vazias).
//!
//! Os arquivos da versão 3 são históricos e nunca são regravados. A cobertura de toda variante
//! gravável de todo enum é do exemplo da versão atual (`formato_v5.rs`).

mod comum;

use std::path::PathBuf;

use comum::completo::{exemplo_completo, registro_completo, registro_completo_com_diferenca};
use comum::*;
use modelo::*;

/// O que o arquivo v3 abre como: o exemplo de hoje, sem o que a versão 5 acrescentou. O exemplo
/// completo não tem vistas nem pranchas (são da versão 4, e o exemplo da v4 vem do registro de
/// `comum::v5`).
fn esperado() -> Projeto {
    projeto_sem_o_que_a_v5_acrescenta(&exemplo_completo())
}

/// O JSON de hoje sem o que a versão 5 acrescentou.
fn sem_v5(mut v: serde_json::Value) -> serde_json::Value {
    sem_o_que_a_v5_acrescenta(&mut v);
    v
}

/// O registro de hoje, sem o que a versão 5 acrescentou.
fn registro_esperado() -> Registro {
    registro_sem_o_que_a_v5_acrescenta(&registro_completo())
}

/// O registro por diferença de hoje, sem o que a versão 5 acrescentou.
fn registro_com_diferenca_esperado() -> Registro {
    registro_sem_o_que_a_v5_acrescenta(&registro_completo_com_diferenca())
}

fn caminho(nome: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/dados")
        .join(nome)
}

fn ler(nome: &str) -> String {
    std::fs::read_to_string(caminho(nome)).expect("arquivo de exemplo v3")
}

#[test]
fn exemplo_v3_abre_e_e_igual_ao_esperado() {
    let texto = ler("projeto-v3.json");
    let lido: Projeto = projeto_de_json_v3(&texto);
    assert_igual_com_folga(&lido, &esperado());
    assert_eq!(lido.meta().versao_formato, VERSAO_FORMATO);

    // A estrutura gravada hoje é a mesma do arquivo (independente de espaços).
    let gravado_hoje = sem_v5(serde_json::to_value(exemplo_completo()).unwrap());
    let do_arquivo: serde_json::Value = projeto_v3_para_v16(serde_json::from_str(&texto).unwrap());
    assert_json_com_folga(&gravado_hoje, &do_arquivo);
}

#[test]
fn registro_v3_abre_e_e_igual_ao_esperado() {
    let texto = ler("registro-v3.json");
    let lido: Registro = registro_de_json_v3(&texto);
    assert_igual_com_folga(&lido, &registro_esperado());
    let gravado_hoje = sem_v5(serde_json::to_value(registro_completo()).unwrap());
    let do_arquivo: serde_json::Value = registro_v3_para_v16(serde_json::from_str(&texto).unwrap());
    assert_json_com_folga(&gravado_hoje, &do_arquivo);

    // O registro lido se aplica ao exemplo e o inverso volta (exato: os dois vêm dos arquivos).
    let original: Projeto = projeto_de_json_v3(&ler("projeto-v3.json"));
    let mut p = original.clone();
    p.aplicar(&lido).unwrap();
    assert_ne!(p, original);
    p.aplicar(&lido.inverso()).unwrap();
    assert_eq!(p, original);
}

/// A forma nova do registro (etapa 4A): o desenho 2D alterado por diferença, não o desenho
/// inteiro. O arquivo de exemplo é novo (os anteriores não mudam) e o registro de hoje é igual a
/// ele. Aplica ao exemplo, o inverso volta, e o resultado é o mesmo da forma antiga.
#[test]
fn registro_v3_por_diferenca_abre_e_e_igual_ao_esperado() {
    let texto = ler("registro-v3-desenho-por-diferenca.json");
    let lido: Registro = registro_de_json_v3(&texto);
    assert_igual_com_folga(&lido, &registro_com_diferenca_esperado());
    let gravado_hoje = sem_v5(serde_json::to_value(registro_completo_com_diferenca()).unwrap());
    let do_arquivo: serde_json::Value = registro_v3_para_v16(serde_json::from_str(&texto).unwrap());
    assert_json_com_folga(&gravado_hoje, &do_arquivo);
    assert!(
        texto.contains("\"tabela\": \"diferenca_desenho\""),
        "o desenho 2D tem de estar por diferença"
    );

    let original: Projeto = projeto_de_json_v3(&ler("projeto-v3.json"));
    let mut p = original.clone();
    p.aplicar(&lido).unwrap();
    // O mesmo projeto que a forma antiga dá. O registro antigo vem do arquivo, como o projeto: o
    // calculado pode ter 1 ulp de diferença no Windows e não conferir com o que o projeto guarda.
    let mut q: Projeto = projeto_de_json_v3(&ler("projeto-v3.json"));
    q.aplicar(&registro_de_json_v3(&ler("registro-v3.json")))
        .unwrap();
    assert_eq!(p, q);
    assert_ne!(p, original);
    p.aplicar(&lido.inverso()).unwrap();
    assert_eq!(p, original);
}

#[test]
fn versao_diferente_e_recusada() {
    let mut v: serde_json::Value =
        projeto_v3_para_v16(serde_json::from_str(&ler("projeto-v3.json")).unwrap());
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
    // O JSON da versão 3, sem a conversão do pacote `arquivo`, é recusado pelo modelo.
    let v3: serde_json::Value = serde_json::from_str(&ler("projeto-v3.json")).unwrap();
    assert!(
        serde_json::from_value::<Projeto>(v3).is_err(),
        "o modelo só lê a versão atual"
    );
}

/// Os exemplos das versões 1 e 2 continuam guardados (quem os abre é a conversão em cadeia do
/// pacote `arquivo`), mas o modelo, que só lê a versão atual, os recusa: o desenho 2D de antes
/// tem `conteudo` em vez de `documento`, e o da versão 1 não tem as tabelas da versão 2.
#[test]
fn exemplos_v1_e_v2_antigos_sao_recusados_pelo_modelo() {
    for (nome, versao) in [("projeto-v1.json", 1), ("projeto-v2.json", 2)] {
        let texto = std::fs::read_to_string(caminho(nome)).expect("exemplo antigo guardado");
        let erro = serde_json::from_str::<Projeto>(&texto)
            .unwrap_err()
            .to_string();
        assert!(
            erro.starts_with("missing field") || erro.contains("versão do formato"),
            "versão {versao}: {erro}"
        );
    }
}

#[test]
fn arquivo_invalido_e_recusado_ao_abrir() {
    let mut v: serde_json::Value =
        projeto_v3_para_v16(serde_json::from_str(&ler("projeto-v3.json")).unwrap());
    // A janela passa a apontar para uma parede que não existe.
    v["aberturas"]["00000000-0000-0000-0000-000000000020"]["parede"] =
        serde_json::json!("00000000-0000-0000-0000-0000000000ff");
    let erro = serde_json::from_value::<Projeto>(v)
        .unwrap_err()
        .to_string();
    assert!(
        erro.starts_with(
            "abertura 00000000-0000-0000-0000-000000000020: o campo parede aponta para parede \
             00000000-0000-0000-0000-0000000000ff, que não existe"
        ),
        "{erro}"
    );
}

/// A chamada (LEADER) é uma variante acrescentada à `Forma2D` depois do exemplo v3: o exemplo
/// (que não é regravado) continua abrindo e igual, um documento com chamada vai e volta pelo
/// JSON, e o JSON de um documento sem chamada não muda.
#[test]
fn chamada_e_variante_acrescentada_sem_mudar_o_exemplo_v3() {
    let lido: Projeto = projeto_de_json_v3(&ler("projeto-v3.json"));
    assert_igual_com_folga(&lido, &esperado());
    assert!(!ler("projeto-v3.json").contains("chamada"));

    let mut c = Chamada::default();
    c.vertices.push(Vetor3D::novo(1.0, 2.0, 0.0));
    c.anotacao = Some(id(7));
    let e = Entidade2D::nova(Forma2D::Chamada(c));
    let json = serde_json::to_value(&e).unwrap();
    assert_eq!(json["forma"], "chamada");
    assert_eq!(serde_json::from_value::<Entidade2D>(json).unwrap(), e);
}

/// Ouro fixo de uma chamada (LEADER) e da anotação ligada a ela. O arquivo foi gravado uma vez
/// e é independente de `projeto-v3.json` e do `exemplo-v3.axarq`, que seguem como estavam
/// (decisão "manter v3": a chamada é variante acrescentada, não muda a versão do formato).
/// Não é regravado ao subir a versão do formato.
fn entidades_com_chamada_esperadas() -> Vec<Entidade2D> {
    let mut texto = Entidade2D::nova(Forma2D::TextoMultilinha(TextoMultilinha {
        valor: "Furo passante".into(),
        altura: 2.5,
        posicao: Vetor3D::novo(36.0, 15.0, 0.0),
        ..TextoMultilinha::default()
    }));
    texto.id = id(0xa1);
    let chamada = Chamada {
        estilo: "Standard".into(),
        seta: true,
        caminho: 1,
        tipo_anotacao: 0,
        direcao_gancho: 1,
        com_gancho: true,
        altura_anotacao: 2.5,
        largura_anotacao: 12.25,
        vertices: vec![
            Vetor3D::novo(0.0, 0.0, 0.0),
            Vetor3D::novo(20.0, 15.0, 0.0),
            Vetor3D::novo(35.0, 15.0, 0.0),
        ],
        cor_da_chamada: 3,
        anotacao: Some(id(0xa1)),
        direcao_horizontal: Vetor3D::novo(-1.0, 0.0, 0.0),
        deslocamento_do_bloco: Vetor3D::novo(4.5, -2.0, 0.0),
        deslocamento_da_anotacao: Vetor3D::novo(5.25, 1.5, 0.0),
    };
    let mut e = Entidade2D::nova(Forma2D::Chamada(chamada));
    e.id = id(0xa2);
    e.comuns.camada = "COTAS".into();
    vec![texto, e]
}

#[test]
fn ouro_da_chamada_abre_e_e_igual_ao_esperado() {
    let texto = ler("entidades-com-chamada-v3.json");
    let lido: Vec<Entidade2D> = serde_json::from_str(&texto).expect("o ouro da chamada abre");
    assert_eq!(lido, entidades_com_chamada_esperadas());
    assert!(matches!(&lido[1].forma, Forma2D::Chamada(c) if c.anotacao == Some(lido[0].id)));

    // A estrutura gravada hoje é a mesma do arquivo (independente de espaços).
    let gravado_hoje = serde_json::to_value(entidades_com_chamada_esperadas()).unwrap();
    let do_arquivo: serde_json::Value = serde_json::from_str(&texto).unwrap();
    assert_eq!(gravado_hoje, do_arquivo);
}

#[test]
fn ouro_da_chamada_faz_ida_e_volta() {
    let lido: Vec<Entidade2D> =
        serde_json::from_str(&ler("entidades-com-chamada-v3.json")).unwrap();
    let gravado = serde_json::to_string_pretty(&lido).unwrap();
    let de_novo: Vec<Entidade2D> = serde_json::from_str(&gravado).unwrap();
    assert_eq!(de_novo, lido);
    // Gravar de novo reproduz o arquivo byte a byte (menos a quebra de linha final).
    assert_eq!(gravado, ler("entidades-com-chamada-v3.json").trim_end());
}

/// Ouro fixo de um documento com a camada atual escolhida (campo acrescentado na etapa 3B do CAD
/// 2D). O campo só aparece no JSON quando existe: documento sem ele grava igual a antes (os
/// outros exemplos v3 seguem como estavam, sem `camada_atual`). Não é regravado ao subir a
/// versão do formato.
fn documento_com_camada_atual_esperado() -> Documento2D {
    let mut d = Documento2D::novo();
    d.camadas.push(Camada::nova("PAREDE"));
    d.camada_atual = Some("PAREDE".into());
    d
}

#[test]
fn ouro_da_camada_atual_abre_e_faz_ida_e_volta() {
    let texto = ler("documento-camada-atual-v3.json");
    let lido: Documento2D = serde_json::from_str(&texto).expect("o ouro da camada atual abre");
    assert_eq!(lido, documento_com_camada_atual_esperado());
    assert_eq!(lido.nome_da_camada_atual(), "PAREDE");
    let gravado = serde_json::to_string_pretty(&lido).unwrap();
    assert_eq!(gravado, texto.trim_end());
}

#[test]
fn camada_atual_so_aparece_no_json_quando_existe() {
    let d = Documento2D::novo();
    assert_eq!(d.nome_da_camada_atual(), "0");
    let v = serde_json::to_value(&d).unwrap();
    assert!(v.get("camada_atual").is_none());
    // Os exemplos v3 de antes abrem sem o campo e gravam sem ele.
    let p: Projeto = projeto_de_json_v3(&ler("projeto-v3.json"));
    for (_, desenho) in p.desenhos().iter() {
        assert_eq!(desenho.documento.camada_atual, None);
    }
    assert!(!ler("projeto-v3.json").contains("camada_atual"));
    assert!(
        !serde_json::to_string(&exemplo_completo())
            .unwrap()
            .contains("camada_atual")
    );
}

/// Os arquivos de ouro `projeto-v3.json` e `registro-v3.json` **não são mais regravados**: o
/// `exemplo_completo()` agora é da versão 5 e não seria mais o v3 (o exemplo da versão 5 tem o
/// teste `gravar_exemplo_v5`, em `formato_v5.rs`). Só o documento da camada atual, que não
/// carrega versão, ainda se grava aqui, e nunca por cima de um que existe.
#[test]
#[ignore = "grava o exemplo do documento da camada atual se ele ainda não existe"]
fn gravar_exemplo_v3() {
    if std::env::var_os("GRAVAR_EXEMPLO").is_none() {
        return;
    }
    let destino = caminho("documento-camada-atual-v3.json");
    assert!(!destino.exists(), "o exemplo já existe: não se regrava");
    let mut texto = serde_json::to_string_pretty(&documento_com_camada_atual_esperado()).unwrap();
    texto.push('\n');
    std::fs::write(destino, texto).unwrap();
}
