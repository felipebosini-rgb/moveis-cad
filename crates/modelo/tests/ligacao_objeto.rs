//! A ligação de uma ponta de cota a um ponto de um objeto do projeto (etapa 4B do CAD 2D): o
//! formato continua v3, o campo só aparece no JSON quando existe e os exemplos antigos não mudam.
//!
//! Para gravar o ouro (uma vez, nunca regravar para "consertar" o teste):
//! `GRAVAR_EXEMPLO=1 cargo test -p modelo --test ligacao_objeto -- --ignored`.

mod comum;

use std::path::PathBuf;

use comum::completo::exemplo_completo;
use comum::*;
use modelo::*;

fn caminho(nome: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/dados")
        .join(nome)
}

fn ler(nome: &str) -> String {
    std::fs::read_to_string(caminho(nome)).expect("arquivo de exemplo")
}

/// Uma cota linear cujas duas pontas seguem pontos de objetos do projeto: a ponta 0 o canto
/// externo (face 1, ponta final, no piso) de uma parede; a ponta 1 o canto de um móvel, na
/// vista lateral do detalhe.
fn entidades_esperadas() -> Vec<Entidade2D> {
    let mut cota = Cota {
        tipo: TipoCota::Linear,
        estilo: "AX-COTA".into(),
        ponto13: Vetor3D::novo(0.0, 0.0, 0.0),
        ponto14: Vetor3D::novo(1500.0, 0.0, 0.0),
        ..Cota::default()
    };
    cota.ligacoes[0].objeto = Some(LigacaoObjeto {
        objeto: IdQualquer {
            tabela: NomeTabela::Paredes,
            id: Uuid::from_u128(0xb1),
        },
        referencia: ReferenciaObjeto::Parede {
            fim: true,
            face: 1,
            topo: false,
        },
        vista: 0,
    });
    cota.ligacoes[1].objeto = Some(LigacaoObjeto {
        objeto: IdQualquer {
            tabela: NomeTabela::Moveis,
            id: Uuid::from_u128(0xb2),
        },
        referencia: ReferenciaObjeto::Movel {
            x_max: true,
            y_max: false,
            z_max: true,
        },
        vista: 2,
    });
    let mut e = Entidade2D::nova(Forma2D::Cota(cota));
    e.id = id(0xc1);
    e.comuns.camada = "AX-COTA".into();
    vec![e]
}

#[test]
fn ouro_da_ligacao_a_objeto_abre_e_faz_ida_e_volta() {
    let texto = ler("cota-ligada-a-objeto-v3.json");
    let lido: Vec<Entidade2D> = serde_json::from_str(&texto).expect("o ouro abre");
    assert_eq!(lido, entidades_esperadas());
    let Forma2D::Cota(c) = &lido[0].forma else {
        panic!("era para ser cota")
    };
    assert!(
        !c.ligada(),
        "ligada a objeto não é ligada a entidade (DIMASSOC)"
    );
    assert!(c.ligacoes[0].objeto.is_some() && c.ligacoes[1].objeto.is_some());
    assert!(c.ligacoes[2].objeto.is_none());
    // Gravar de novo reproduz o arquivo byte a byte (menos a quebra de linha final).
    let gravado = serde_json::to_string_pretty(&lido).unwrap();
    assert_eq!(gravado, texto.trim_end());
    let estrutura: serde_json::Value = serde_json::from_str(&texto).unwrap();
    let primeira = &estrutura[0]["ligacoes"][0]["objeto"];
    assert_eq!(primeira["referencia"]["tipo"], "parede");
    assert_eq!(primeira["objeto"]["tabela"], "paredes");
    assert!(primeira.get("vista").is_none(), "vista 0 não é gravada");
    assert_eq!(estrutura[0]["ligacoes"][1]["objeto"]["vista"], 2);
}

#[test]
fn objeto_so_aparece_no_json_quando_existe() {
    // A ligação sem objeto grava como antes: nenhuma chave nova.
    let l = serde_json::to_value(LigacaoCota::default()).unwrap();
    assert!(l.get("objeto").is_none());
    // Os exemplos antigos abrem sem o campo, sem mudar, e gravam sem ele.
    for nome in ["projeto-v3.json", "projeto-v3-antes-da-numeracao-fixa.json"] {
        let texto = ler(nome);
        assert!(!texto.contains("\"objeto\""), "{nome}");
        let p: Projeto = comum::projeto_de_json_v3(&texto);
        for (_, d) in p.desenhos().iter() {
            for e in d.documento.modelo.iter() {
                if let Forma2D::Cota(c) = &e.forma {
                    assert!(c.ligacoes.iter().all(|l| l.objeto.is_none()));
                }
            }
        }
    }
    assert!(
        !serde_json::to_string(&exemplo_completo())
            .unwrap()
            .contains("\"objeto\":{")
    );
    // O arquivo v3, convertido, é o exemplo de hoje sem o que a v5 acrescentou.
    let do_arquivo: serde_json::Value =
        comum::projeto_v3_para_v16(serde_json::from_str(&ler("projeto-v3.json")).unwrap());
    let mut de_hoje = serde_json::to_value(exemplo_completo()).unwrap();
    comum::sem_o_que_a_v5_acrescenta(&mut de_hoje);
    comum::assert_json_com_folga(&de_hoje, &do_arquivo);
}

#[test]
fn ligacao_a_objeto_que_nao_existe_e_aceita_pelo_modelo() {
    // O objeto pode sumir do projeto: o desenho não é recusado (quem gera as vistas solta a
    // ligação com aviso). Também no desenho dentro de um projeto.
    let mut p = Projeto::novo("t");
    let mut doc = Documento2D::novo();
    doc.modelo.extend(entidades_esperadas());
    p.transacao("desenho com ligação a objeto que não existe", |tx| {
        tx.inserir(Desenho2D {
            dono: DonoDesenho::Projeto,
            nome: "Planta".into(),
            documento: doc,
            origem: modelo::OrigemDesenho::Livre,
        });
        Ok(())
    })
    .expect("o modelo aceita a ligação a objeto ausente");
    assert!(p.validar().is_ok());
}

#[test]
#[ignore = "grava o ouro da ligação a objeto se ele ainda não existe"]
fn gravar_ouro_da_ligacao_a_objeto() {
    if std::env::var_os("GRAVAR_EXEMPLO").is_none() {
        return;
    }
    let destino = caminho("cota-ligada-a-objeto-v3.json");
    assert!(!destino.exists(), "o ouro já existe: não se regrava");
    let mut texto = serde_json::to_string_pretty(&entidades_esperadas()).unwrap();
    texto.push('\n');
    std::fs::write(destino, texto).unwrap();
}

/// As referências de nível, laje, forro e cobertura (formato 22, item 2 do D7) vão e voltam pelo
/// JSON como as de parede, abertura e móvel, com o nome da tabela do objeto.
#[test]
fn referencias_de_nivel_laje_forro_e_cobertura_vao_e_voltam_pelo_json() {
    let casos = [
        (
            NomeTabela::Niveis,
            ReferenciaObjeto::Nivel {
                topo: true,
                fim: false,
            },
            "nivel",
        ),
        (
            NomeTabela::Lajes,
            ReferenciaObjeto::Laje {
                topo: false,
                fim: true,
            },
            "laje",
        ),
        (
            NomeTabela::Forros,
            ReferenciaObjeto::Forro {
                topo: true,
                fim: true,
            },
            "forro",
        ),
        (
            NomeTabela::Coberturas,
            ReferenciaObjeto::Cobertura {
                topo: true,
                fim: false,
            },
            "cobertura",
        ),
    ];
    for (tabela, referencia, tipo) in casos {
        let ligacao = LigacaoObjeto {
            objeto: IdQualquer {
                tabela,
                id: Uuid::from_u128(0xc1),
            },
            referencia,
            vista: 0,
        };
        let texto = serde_json::to_string(&ligacao).expect("ligação grava");
        assert!(
            texto.contains(&format!("\"tipo\":\"{tipo}\"")),
            "{tipo}: {texto}"
        );
        let volta: LigacaoObjeto = serde_json::from_str(&texto).expect("ligação lê");
        assert_eq!(volta, ligacao, "{tipo} não voltou igual: {texto}");
    }
}
