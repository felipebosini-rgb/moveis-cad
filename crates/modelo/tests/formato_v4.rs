//! Os arquivos de exemplo da versão 4 do formato (vistas nomeadas e pranchas, CAD 2D etapa 6A)
//! abrem, são iguais ao esperado e fazem ida e volta sem perda.
//!
//! Para gravar os arquivos (só ao criar o exemplo; nunca regrava um que existe):
//! `GRAVAR_EXEMPLO=1 cargo test -p modelo --test formato_v4 -- --ignored`.

mod comum;

use std::path::PathBuf;

use comum::completo::exemplo_completo;
use comum::v4::*;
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

#[test]
fn exemplo_v4_abre_e_e_igual_ao_esperado() {
    let texto = ler("projeto-v4.json");
    let lido: Projeto = serde_json::from_str(&texto).expect("o exemplo v4 abre");
    assert_eq!(lido, exemplo_v4());
    assert_eq!(lido.meta().versao_formato, 4);
    assert_eq!(lido.vistas().len(), 4);
    assert_eq!(lido.pranchas().len(), 2);
    // A estrutura gravada hoje é a mesma do arquivo (independente de espaços).
    let gravado_hoje = serde_json::to_value(exemplo_v4()).unwrap();
    let do_arquivo: serde_json::Value = serde_json::from_str(&texto).unwrap();
    assert_eq!(gravado_hoje, do_arquivo);
}

#[test]
fn exemplo_v4_faz_ida_e_volta_sem_perda() {
    let p = exemplo_v4();
    p.validar().unwrap();
    let texto = serde_json::to_string_pretty(&p).unwrap();
    let de_novo: Projeto = serde_json::from_str(&texto).unwrap();
    assert_eq!(de_novo, p);
    assert_eq!(serde_json::to_string_pretty(&de_novo).unwrap(), texto);
}

#[test]
fn exemplo_v4_mostra_so_o_que_existe_no_json() {
    let v = serde_json::to_value(exemplo_v4()).unwrap();
    // Escala é número; tipo é objeto com etiqueta; referências são UUIDs em texto.
    let vista = &v["vistas"][format!("{}", id::<DefinicaoDeVista>(VISTA_ELEVACAO))];
    assert_eq!(vista["escala"], 25);
    assert_eq!(vista["tipo"]["tipo"], "elevacao");
    assert_eq!(vista["tipo"]["olhando_para"], "sul");
    let corte = &v["vistas"][format!("{}", id::<DefinicaoDeVista>(VISTA_CORTE))];
    assert_eq!(corte["tipo"]["escopo"]["tipo"], "ambiente");
    assert_eq!(corte["tipo"]["olhar"], "para_esquerda");
    let prancha = &v["pranchas"][format!("{}", id::<Prancha>(PRANCHA_A3))];
    assert_eq!(prancha["numero"], 1);
    assert_eq!(prancha["formato"]["tipo"], "normalizado");
    assert_eq!(prancha["formato"]["serie"], "a3");
    assert_eq!(prancha["formato"]["orientacao"], "paisagem");
    assert_eq!(prancha["margens"]["esquerda"], 25.0);
    assert_eq!(prancha["carimbo"]["modelo"]["tipo"], "axiordos_padrao");
    assert_eq!(prancha["tabela_de_penas"], "padrao-axiordos");
    // Donos de desenho.
    let d = &v["desenhos"][format!("{}", id::<Desenho2D>(DESENHO_DA_PRANCHA))];
    assert_eq!(d["dono"]["tipo"], "prancha");
    let d = &v["desenhos"][format!("{}", id::<Desenho2D>(DESENHO_DA_VISTA))];
    assert_eq!(d["dono"]["tipo"], "vista");
    // Os dados gerais.
    assert_eq!(v["meta"]["endereco"], "Rua das Flores, 100, ap. 101");
}

/// O que a versão 4 acrescenta não aparece no JSON de quem não usa: um projeto sem vistas e
/// pranchas grava as duas tabelas vazias e nenhum dos campos novos opcionais.
#[test]
fn campos_novos_so_aparecem_quando_usados() {
    let v = serde_json::to_value(exemplo_completo()).unwrap();
    assert_eq!(v["vistas"], serde_json::json!({}));
    assert_eq!(v["pranchas"], serde_json::json!({}));
    assert!(v["meta"].get("endereco").is_none());
    assert!(v["meta"].get("responsavel").is_none());
    let texto = serde_json::to_string(&v).unwrap();
    // Nenhuma janela do exemplo v3 ganha `vista` ou `travada` (a camada tem um `travada` dela).
    assert!(!texto.contains("\"vista\""));
    let mut janelas = 0;
    for (_, d) in exemplo_completo().desenhos().iter() {
        for f in &d.documento.folhas {
            for e in &f.entidades {
                if let Forma2D::Janela(j) = &e.forma {
                    janelas += 1;
                    let json = serde_json::to_value(j).unwrap();
                    assert!(json.get("vista").is_none() && json.get("travada").is_none());
                }
            }
        }
    }
    assert!(janelas > 0, "o exemplo precisa ter janela para provar isto");

    let j = serde_json::to_value(Janela::default()).unwrap();
    assert!(j.get("vista").is_none());
    assert!(j.get("travada").is_none());
    let com = Janela {
        vista: Some(id(1)),
        travada: true,
        ..Janela::default()
    };
    let j = serde_json::to_value(&com).unwrap();
    assert!(j["vista"].is_string());
    assert_eq!(j["travada"], true);
    assert_eq!(serde_json::from_value::<Janela>(j).unwrap(), com);
}

#[test]
fn registro_v4_abre_aplica_e_desfaz() {
    let texto = ler("registro-v4.json");
    let lido: Registro = serde_json::from_str(&texto).expect("o registro v4 abre");
    assert_eq!(lido, registro_v4());
    let do_arquivo: serde_json::Value = serde_json::from_str(&texto).unwrap();
    assert_eq!(serde_json::to_value(registro_v4()).unwrap(), do_arquivo);

    let mut p = exemplo_completo();
    p.aplicar(&lido).unwrap();
    assert_eq!(p, exemplo_v4());
    p.aplicar(&lido.inverso()).unwrap();
    assert_eq!(p, exemplo_completo());
}

#[test]
fn registro_v4_de_edicao_abre_aplica_e_desfaz() {
    let texto = ler("registro-v4-edicao.json");
    let lido: Registro = serde_json::from_str(&texto).expect("o registro de edição abre");
    assert_eq!(lido, registro_v4_edicao());
    let do_arquivo: serde_json::Value = serde_json::from_str(&texto).unwrap();
    assert_eq!(
        serde_json::to_value(registro_v4_edicao()).unwrap(),
        do_arquivo
    );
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

/// Toda variante dos tipos novos vai e volta pelo JSON; o `match` não compila se faltar uma
/// variante (acrescentar variante obriga a acrescentá-la aqui).
#[test]
fn toda_variante_dos_tipos_novos_faz_ida_e_volta() {
    fn volta<T: serde::Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug>(
        v: T,
    ) -> serde_json::Value {
        let json = serde_json::to_value(&v).unwrap();
        assert_eq!(
            serde_json::from_value::<T>(json.clone()).unwrap(),
            v,
            "{json}"
        );
        json
    }
    for d in [
        DirecaoCardeal::Norte,
        DirecaoCardeal::Sul,
        DirecaoCardeal::Leste,
        DirecaoCardeal::Oeste,
    ] {
        let esperado = match d {
            DirecaoCardeal::Norte => "norte",
            DirecaoCardeal::Sul => "sul",
            DirecaoCardeal::Leste => "leste",
            DirecaoCardeal::Oeste => "oeste",
        };
        assert_eq!(volta(d), esperado);
    }
    for l in [LadoDoOlhar::ParaEsquerda, LadoDoOlhar::ParaDireita] {
        let esperado = match l {
            LadoDoOlhar::ParaEsquerda => "para_esquerda",
            LadoDoOlhar::ParaDireita => "para_direita",
        };
        assert_eq!(volta(l), esperado);
    }
    for s in SerieDePapel::TODAS {
        let esperado = match s {
            SerieDePapel::A0 => "a0",
            SerieDePapel::A1 => "a1",
            SerieDePapel::A2 => "a2",
            SerieDePapel::A3 => "a3",
            SerieDePapel::A4 => "a4",
        };
        assert_eq!(volta(s), esperado);
    }
    for o in [Orientacao::Paisagem, Orientacao::Retrato] {
        let esperado = match o {
            Orientacao::Paisagem => "paisagem",
            Orientacao::Retrato => "retrato",
        };
        assert_eq!(volta(o), esperado);
    }
    for e in [
        EscopoDaVista::Ambiente { ambiente: id(1) },
        EscopoDaVista::Nivel { nivel: None },
        EscopoDaVista::Nivel { nivel: Some(id(2)) },
    ] {
        let json = volta(e);
        let esperado = match e {
            EscopoDaVista::Ambiente { .. } => "ambiente",
            EscopoDaVista::Nivel { .. } => "nivel",
        };
        assert_eq!(json["tipo"], esperado);
    }
    let ponto = PontoPlanta::novo(1.5, -2.5);
    for t in [
        TipoDaVista::Planta {
            escopo: EscopoDaVista::Nivel { nivel: None },
        },
        TipoDaVista::Elevacao {
            parede: id(1),
            olhando_para: DirecaoCardeal::Leste,
        },
        TipoDaVista::Corte {
            escopo: EscopoDaVista::Nivel { nivel: Some(id(3)) },
            de: ponto,
            ate: PontoPlanta::novo(100.0, 0.0),
            olhar: LadoDoOlhar::ParaDireita,
        },
        TipoDaVista::Detalhe { movel: id(4) },
    ] {
        let json = volta(t);
        let esperado = match t {
            TipoDaVista::Planta { .. } => "planta",
            TipoDaVista::Elevacao { .. } => "elevacao",
            TipoDaVista::Corte { .. } => "corte",
            TipoDaVista::Detalhe { .. } => "detalhe",
        };
        assert_eq!(json["tipo"], esperado);
    }
    for f in [
        FormatoDaPrancha::Normalizado {
            serie: SerieDePapel::A0,
            orientacao: Orientacao::Retrato,
        },
        FormatoDaPrancha::Personalizado {
            largura: 123.5,
            altura: 4999.0,
        },
    ] {
        let json = volta(f);
        let esperado = match f {
            FormatoDaPrancha::Normalizado { .. } => "normalizado",
            FormatoDaPrancha::Personalizado { .. } => "personalizado",
        };
        assert_eq!(json["tipo"], esperado);
    }
    for m in [
        ModeloDoCarimbo::AxiordosPadrao,
        ModeloDoCarimbo::Bloco { nome: "X".into() },
    ] {
        let json = volta(m.clone());
        let esperado = match m {
            ModeloDoCarimbo::AxiordosPadrao => "axiordos_padrao",
            ModeloDoCarimbo::Bloco { .. } => "bloco",
        };
        assert_eq!(json["tipo"], esperado);
    }
    for d in [
        DonoDesenho::Projeto,
        DonoDesenho::Ambiente { ambiente: id(1) },
        DonoDesenho::Vista { vista: id(2) },
        DonoDesenho::Prancha { prancha: id(3) },
    ] {
        let json = volta(d);
        let esperado = match d {
            DonoDesenho::Projeto => "projeto",
            DonoDesenho::Ambiente { .. } => "ambiente",
            DonoDesenho::Vista { .. } => "vista",
            DonoDesenho::Prancha { .. } => "prancha",
        };
        assert_eq!(json["tipo"], esperado);
    }
}

#[test]
#[ignore = "grava os exemplos v4 que ainda não existem (nunca regrava)"]
fn gravar_exemplo_v4() {
    if std::env::var_os("GRAVAR_EXEMPLO").is_none() {
        return;
    }
    let gravar = |nome: &str, texto: String| {
        let destino = caminho(nome);
        assert!(!destino.exists(), "{nome} já existe: não se regrava");
        std::fs::write(destino, texto + "\n").unwrap();
    };
    gravar(
        "projeto-v4.json",
        serde_json::to_string_pretty(&exemplo_v4()).unwrap(),
    );
    gravar(
        "registro-v4.json",
        serde_json::to_string_pretty(&registro_v4()).unwrap(),
    );
    gravar(
        "registro-v4-edicao.json",
        serde_json::to_string_pretty(&registro_v4_edicao()).unwrap(),
    );
}
