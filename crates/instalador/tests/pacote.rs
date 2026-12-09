//! Os testes do pacote (`pacote`) com entradas hostis: caminhos perigosos, nomes reservados,
//! duplicados, hashes e tamanhos errados, manifesto faltando e formato desconhecido.

mod comum;

use comum::{Cenario, Foto, montar, pacote, zip_bruto};
use instalador::erro::Codigo;
use instalador::pacote::{Pacote, sha256_hex, validar_caminho_relativo};
use instalador::transacao::Injecao;
use serde_json::json;

fn recusado(c: Codigo) -> bool {
    matches!(c, Codigo::PacoteInvalido | Codigo::CaminhoNaoPermitido)
}

/// Um pacote válido em tudo, exceto que um arquivo extra tem o nome dado.
fn pacote_com_nome(nome: &str) -> Vec<u8> {
    pacote(
        "0.1.0",
        &[(
            "programa",
            true,
            &[("axiordos-arq.exe", "EXE"), (nome, "extra")],
        )],
    )
}

#[test]
fn caminhos_hostis_sao_recusados_na_abertura() {
    let hostis = [
        "../fora.txt",
        "dados/../../fora.txt",
        "dados/./x.txt",
        "/etc/passwd",
        "\\absoluto.txt",
        "C:/Windows/x.dll",
        "C:x.dll",
        "//servidor/compartilhado/x.dll",
        "\\\\servidor\\compartilhado\\x.dll",
        "axiordos-arq.exe:fluxo",
        "dados/meu.txt:Zone.Identifier",
        "dados\\x.txt",
        "dados//x.txt",
        "CON",
        "nul.txt",
        "dados/COM1",
        "dados/lpt9.log",
        "dados/aux.dll",
        "dados/prn.txt",
        "com¹.txt",
        "dados/x.",
        "dados/x ",
        "instalacao.json",
        "manutencao.exe",
        ".instalador-diario.json",
        "dados/.instalador-novo/x",
    ];
    for caminho in hostis {
        let e = match Pacote::abrir(pacote_com_nome(caminho)) {
            Ok(_) => panic!("devia recusar {caminho:?}"),
            Err(e) => e,
        };
        assert!(recusado(e.codigo), "{caminho:?}: {e}");
        // `manutencao.exe` na raiz é proibido só no pacote (o registro de instalação o lista).
        if caminho != "manutencao.exe" {
            assert!(validar_caminho_relativo(caminho).is_err(), "{caminho:?}");
        }
    }
}

/// Os reservados que faltavam (COM0, LPT0, CONIN$, CONOUT$, CLOCK$, superescritos) e os nomes curtos
/// 8.3 (`PROJET~1.AXA`) são recusados.
#[test]
fn nomes_reservados_que_faltavam_e_nome_curto_8_3_sao_recusados() {
    let recusados = [
        "dados/COM0.txt",
        "dados/lpt0",
        "dados/CONIN$.txt",
        "dados/CONOUT$",
        "dados/CLOCK$.x",
        "dados/COM¹.txt",
        "dados/LPT³",
        "dados/PROJET~1.AXA",
        "dados/ARQUIV~2.TXT",
    ];
    for caminho in recusados {
        assert!(
            validar_caminho_relativo(caminho).is_err(),
            "devia recusar {caminho:?}"
        );
    }
}

#[test]
fn nomes_parecidos_com_reservados_sao_aceitos() {
    let aceitos = [
        "dados/comentarios.txt",
        "dados/com.txt",
        "dados/console.txt",
        "dados/nul-x.txt",
        "dados/lpt.txt",
        "dados/a b.txt",
        "dados/instalador.txt",
    ];
    for caminho in aceitos {
        let pac = Pacote::abrir(pacote_com_nome(caminho))
            .unwrap_or_else(|e| panic!("devia aceitar {caminho:?}: {e}"));
        assert!(
            pac.componentes()[0]
                .arquivos
                .iter()
                .any(|a| a.caminho == caminho)
        );
    }
}

#[test]
fn caminho_pasta_vazia_e_arquivo_com_nome_de_pasta_sao_recusados() {
    // Uma entrada que termina com `/` é uma pasta vazia no ZIP.
    let entradas = zip_bruto(&[("manifesto.json", b"{}"), ("dados/", b"")]);
    assert!(Pacote::abrir(entradas).is_err());

    // Um arquivo `dados` e um arquivo `dados/x` não podem existir juntos.
    let e = Pacote::abrir(pacote(
        "0.1.0",
        &[(
            "programa",
            true,
            &[
                ("axiordos-arq.exe", "EXE"),
                ("dados", "um arquivo"),
                ("dados/x.txt", "outro"),
            ],
        )],
    ))
    .unwrap_err();
    assert_eq!(e.codigo, Codigo::PacoteInvalido);
}

#[test]
fn duplicados_sem_diferenciar_maiusculas_sao_recusados() {
    // No manifesto.
    let e = Pacote::abrir(pacote(
        "0.1.0",
        &[(
            "programa",
            true,
            &[
                ("axiordos-arq.exe", "EXE"),
                ("dados/a.txt", "um"),
                ("Dados/A.TXT", "dois"),
            ],
        )],
    ))
    .unwrap_err();
    assert_eq!(e.codigo, Codigo::PacoteInvalido);

    // No ZIP, com o mesmo nome em maiúsculas e minúsculas (o manifesto lista só um deles).
    let json = serde_json::to_vec(&comum::manifesto(
        "0.1.0",
        &[("programa", true, &[("axiordos-arq.exe", "EXE")])],
    ))
    .unwrap();
    let zip = zip_bruto(&[
        ("manifesto.json", &json),
        ("axiordos-arq.exe", b"EXE"),
        ("Axiordos-Arq.exe", b"EXE"),
    ]);
    let e = Pacote::abrir(zip).unwrap_err();
    assert!(recusado(e.codigo), "{e}");
}

#[test]
fn hash_errado_so_aparece_na_leitura_e_nao_sai_conteudo() {
    let mut m = comum::manifesto(
        "0.1.0",
        &[("programa", true, &[("axiordos-arq.exe", "EXE")])],
    );
    m.componentes[0].arquivos[0].sha256 = sha256_hex(b"outro conteudo");
    let json = serde_json::to_vec(&m).unwrap();
    let zip = montar(&json, &[("programa", true, &[("axiordos-arq.exe", "EXE")])]);
    let mut pac = Pacote::abrir(zip).expect("a abertura não confere o hash");
    let e = pac.ler("axiordos-arq.exe").unwrap_err();
    assert_eq!(e.codigo, Codigo::PacoteInvalido);
    assert!(e.mensagem.contains("SHA-256"), "{e}");
}

#[test]
fn tamanho_errado_e_recusado_na_abertura() {
    let mut m = comum::manifesto(
        "0.1.0",
        &[("programa", true, &[("axiordos-arq.exe", "EXE")])],
    );
    m.componentes[0].arquivos[0].tamanho += 1;
    let json = serde_json::to_vec(&m).unwrap();
    let zip = montar(&json, &[("programa", true, &[("axiordos-arq.exe", "EXE")])]);
    let e = Pacote::abrir(zip).unwrap_err();
    assert_eq!(e.codigo, Codigo::PacoteInvalido);
    assert!(e.mensagem.contains("tamanho"), "{e}");
}

#[test]
fn manifesto_faltando_e_recusado() {
    let zip = zip_bruto(&[("axiordos-arq.exe", b"EXE")]);
    let e = Pacote::abrir(zip).unwrap_err();
    assert_eq!(e.codigo, Codigo::PacoteInvalido);
    assert!(e.mensagem.contains("manifesto"), "{e}");
}

#[test]
fn formato_ou_produto_desconhecido_e_recusado() {
    let base = |m: serde_json::Value| {
        let json = serde_json::to_vec(&m).unwrap();
        montar(&json, &[("programa", true, &[("axiordos-arq.exe", "EXE")])])
    };
    let arquivo =
        json!({"caminho": "axiordos-arq.exe", "tamanho": 3, "sha256": sha256_hex(b"EXE")});
    let componente = json!({"id": "programa", "obrigatorio": true, "arquivos": [arquivo]});

    let formato_novo = base(json!({
        "formato": 2, "produto": "Axiordos Arq", "versao": "0.1.0", "componentes": [componente]
    }));
    assert_eq!(
        Pacote::abrir(formato_novo).unwrap_err().codigo,
        Codigo::PacoteInvalido
    );

    let produto = base(json!({
        "formato": 1, "produto": "Outro programa", "versao": "0.1.0", "componentes": [componente]
    }));
    assert_eq!(
        Pacote::abrir(produto).unwrap_err().codigo,
        Codigo::PacoteInvalido
    );

    let campo_extra = base(json!({
        "formato": 1, "produto": "Axiordos Arq", "versao": "0.1.0", "componentes": [componente],
        "assinado_por": "alguem"
    }));
    assert_eq!(
        Pacote::abrir(campo_extra).unwrap_err().codigo,
        Codigo::PacoteInvalido
    );
}

#[test]
fn manifesto_que_nao_e_json_e_zip_que_nao_e_zip_sao_recusados() {
    let ruim = montar(
        b"{ nao e json",
        &[("programa", true, &[("axiordos-arq.exe", "EXE")])],
    );
    assert_eq!(
        Pacote::abrir(ruim).unwrap_err().codigo,
        Codigo::PacoteInvalido
    );
    let nao_zip = b"isto nao e um zip".to_vec();
    assert_eq!(
        Pacote::abrir(nao_zip).unwrap_err().codigo,
        Codigo::PacoteInvalido
    );
    assert!(Pacote::abrir(Vec::new()).is_err());
}

#[test]
fn entrada_que_o_manifesto_nao_lista_e_recusada() {
    let json = serde_json::to_vec(&comum::manifesto(
        "0.1.0",
        &[("programa", true, &[("axiordos-arq.exe", "EXE")])],
    ))
    .unwrap();
    let zip = zip_bruto(&[
        ("manifesto.json", &json),
        ("axiordos-arq.exe", b"EXE"),
        ("sobra.txt", b"sobra"),
    ]);
    assert_eq!(
        Pacote::abrir(zip).unwrap_err().codigo,
        Codigo::PacoteInvalido
    );
}

#[test]
fn programa_sem_o_executavel_e_recusado() {
    let p = pacote("0.1.0", &[("programa", true, &[("outro.txt", "x")])]);
    assert_eq!(Pacote::abrir(p).unwrap_err().codigo, Codigo::PacoteInvalido);
}

#[test]
fn hash_em_maiusculas_ou_curto_e_recusado() {
    let mut m = comum::manifesto(
        "0.1.0",
        &[("programa", true, &[("axiordos-arq.exe", "EXE")])],
    );
    m.componentes[0].arquivos[0].sha256 = m.componentes[0].arquivos[0].sha256.to_uppercase();
    let json = serde_json::to_vec(&m).unwrap();
    let zip = montar(&json, &[("programa", true, &[("axiordos-arq.exe", "EXE")])]);
    assert_eq!(
        Pacote::abrir(zip).unwrap_err().codigo,
        Codigo::PacoteInvalido
    );
}

#[test]
fn componente_obrigatorio_so_pode_ser_o_programa() {
    let p = pacote(
        "0.1.0",
        &[
            ("programa", true, &[("axiordos-arq.exe", "EXE")]),
            ("cycles", true, &[("cycles/motor.dll", "x")]),
        ],
    );
    assert_eq!(Pacote::abrir(p).unwrap_err().codigo, Codigo::PacoteInvalido);
}

#[test]
fn pacote_valido_abre_e_le_com_conferencia() {
    let mut pac = Pacote::abrir(pacote(
        "0.1.0",
        &[
            (
                "programa",
                true,
                &[("axiordos-arq.exe", "EXE"), ("dados/t.bin", "tabela")],
            ),
            ("cycles", false, &[("cycles/motor.dll", "motor")]),
        ],
    ))
    .unwrap();
    assert_eq!(pac.manifesto.versao, "0.1.0");
    assert_eq!(pac.ler("dados/t.bin").unwrap(), b"tabela");
    assert_eq!(pac.ler("cycles/motor.dll").unwrap(), b"motor");
    assert!(pac.ler("nao-esta.txt").is_err());
}

#[test]
fn pacote_hostil_nao_deixa_rastro_numa_instalacao() {
    // Um caminho `..` no pacote: a instalação recusa e a pasta não é criada.
    let c = Cenario::novo();
    let antes = Foto::de(&c);
    let e = c
        .instalar(&pacote_com_nome("../fora.txt"), Injecao::default())
        .unwrap_err();
    assert!(recusado(e.codigo));
    assert_eq!(Foto::de(&c), antes);
    assert!(!c.raiz.path().join("fora.txt").exists());
}
