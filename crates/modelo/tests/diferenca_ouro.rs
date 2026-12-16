//! O JSON do registro por diferença do desenho 2D (etapa 4A) é **formato em disco** (o diário de
//! recuperação grava `Registro` linha a linha), então tem um arquivo de referência (ouro) fixo:
//! `tests/dados/registro-v3-diferenca-listas.json`. Um renome de campo (`removidos`, `inseridos`,
//! `alterados`, `de`, `em`, `valor`, `delta`, `antes`, `depois`...) quebra este teste, não só a
//! recuperação de diários já gravados.
//!
//! O registro cobre: inserir, remover, alterar e reordenar entidades do modelo, de um bloco e de
//! uma folha; mudar camada, estilo de texto e `camada_atual`; bloco e folha novos e removidos.
//!
//! Para gravar o arquivo (só se ele ainda não existe; nunca se regrava para "consertar" este
//! teste): `GRAVAR_EXEMPLO=1 cargo test -p modelo --test diferenca_ouro -- --ignored`.

use std::path::PathBuf;

use modelo::*;

fn caminho() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/dados/registro-v3-diferenca-listas.json")
}

fn id(n: u128) -> Id<Entidade2D> {
    Id::de_uuid(Uuid::from_u128(n))
}

fn linha(n: u128, x: f64) -> Entidade2D {
    Entidade2D {
        id: id(n),
        comuns: Propriedades::default(),
        forma: Forma2D::Linha(Linha {
            inicio: Vetor3D::novo(x, 0.0, 0.0),
            fim: Vetor3D::novo(x + 1.0, 1.0, 0.0),
        }),
    }
}

fn cota_ligada(n: u128, alvo: Id<Entidade2D>) -> Entidade2D {
    let mut c = Cota::default();
    c.ligacoes[0].entidade = Some(alvo);
    Entidade2D {
        id: id(n),
        comuns: Propriedades::default(),
        forma: Forma2D::Cota(c),
    }
}

fn id_desenho() -> Id<Desenho2D> {
    Id::de_uuid(Uuid::from_u128(9_000))
}

/// O desenho de antes: modelo com 6 linhas e uma cota, dois blocos, duas folhas, camadas e um
/// estilo de texto.
fn antes() -> Desenho2D {
    let mut d = Documento2D::novo();
    d.camadas.push(Camada::nova("Paredes"));
    d.camadas.push(Camada::nova("Cotas"));
    d.estilos_texto.push(EstiloTexto::novo("Fino"));
    for k in 1..=6 {
        d.modelo.push(linha(k, k as f64));
    }
    d.modelo.push(cota_ligada(20, id(2)));
    let mut b = Bloco::novo("Porta");
    b.descricao = "Folha de porta".into();
    b.entidades.push(linha(100, 0.0));
    b.entidades.push(linha(101, 1.0));
    d.blocos.push(b);
    d.blocos.push(Bloco::novo("Velho"));
    let mut f = Folha::nova("A3");
    f.ordem = 1;
    f.entidades.push(linha(200, 0.0));
    f.entidades.push(linha(201, 1.0));
    d.folhas.push(f);
    d.folhas.push(Folha::nova("A4"));
    d.camada_atual = Some("Paredes".into());
    Desenho2D {
        dono: DonoDesenho::Projeto,
        nome: "Planta".into(),
        documento: d,
        origem: modelo::OrigemDesenho::Livre,
    }
}

/// O desenho de depois: a linha 2 movida (alterada), a 3 removida, a 4 levada para o fim
/// (reordenada), uma linha nova (7) no começo, mudanças num bloco e numa folha, camada e estilo
/// alterados, camada nova, bloco novo, bloco removido, folha nova e `camada_atual` trocada.
fn depois() -> Desenho2D {
    let mut d = antes();
    {
        let doc = &mut d.documento;
        if let Forma2D::Linha(l) = &mut doc.modelo[1].forma {
            l.inicio.x += 10.0;
        }
        doc.modelo.remove(2);
        let quatro = doc.modelo.remove(2);
        let cota = doc.modelo.pop().expect("a cota");
        doc.modelo.push(quatro);
        doc.modelo.push(cota);
        doc.modelo.insert(0, linha(7, 7.0));

        doc.camadas[0].congelada = true;
        doc.camadas.push(Camada::nova("Eletrica"));
        doc.estilos_texto[0].altura = 2.5;
        doc.camada_atual = Some("Cotas".into());

        let porta = &mut doc.blocos[0];
        porta.descricao = "Folha de porta, 80 cm".into();
        porta.entidades.remove(0);
        porta.entidades.push(linha(102, 2.0));
        doc.blocos.remove(1);
        let mut novo = Bloco::novo("Janela");
        novo.entidades.push(linha(110, 0.0));
        doc.blocos.push(novo);

        let a3 = &mut doc.folhas[0];
        a3.ordem = 2;
        if let Forma2D::Linha(l) = &mut a3.entidades[1].forma {
            l.fim.y = 5.0;
        }
        a3.entidades.insert(0, linha(202, 3.0));
        let mut a2 = Folha::nova("A2");
        a2.entidades.push(linha(210, 0.0));
        doc.folhas.push(a2);
    }
    d.nome = "Planta baixa".into();
    d
}

/// O registro como o `Historico` o guarda: uma transação com a alteração por diferença.
fn registro() -> Registro {
    let (antes, depois) = (antes(), depois());
    Registro {
        nome: "diferença do desenho 2D".into(),
        alteracoes: vec![Alteracao::DiferencaDesenho(Box::new(
            AlteracaoDesenho::calcular(id_desenho(), &antes, &depois),
        ))],
    }
}

fn projeto_de_antes() -> Projeto {
    let mut p = Projeto::novo("ouro");
    p.transacao("novo", |tx| {
        tx.inserir_com_id(id_desenho(), antes())?;
        Ok(())
    })
    .expect("o desenho de antes é válido");
    p
}

#[test]
fn registro_por_diferenca_de_listas_e_igual_ao_ouro() {
    let texto = std::fs::read_to_string(caminho()).expect("arquivo de referência");
    let lido: Registro = serde_json::from_str(&texto).expect("o registro de referência abre");
    assert_eq!(lido, registro());
    // A estrutura gravada hoje é a do arquivo (independente de espaços).
    let gravado_hoje = serde_json::to_value(registro()).unwrap();
    let do_arquivo: serde_json::Value = serde_json::from_str(&texto).unwrap();
    assert_eq!(gravado_hoje, do_arquivo);

    // Cobre o que o arquivo promete (senão um ouro vazio passaria).
    for campo in [
        "\"removidos\"",
        "\"inseridos\"",
        "\"alterados\"",
        "\"blocos\"",
        "\"folhas\"",
        "\"camadas\"",
        "\"estilos_texto\"",
        "\"camada_atual\"",
        "\"modelo\"",
        "\"delta\"",
    ] {
        assert!(texto.contains(campo), "o ouro não tem {campo}");
    }
}

/// O registro lido do ouro aplica ao projeto de antes e dá o de depois; o inverso volta; e o
/// resultado é o mesmo da forma antiga (o desenho inteiro antes e depois).
#[test]
fn ouro_aplica_desfaz_e_e_igual_a_forma_antiga() {
    let texto = std::fs::read_to_string(caminho()).unwrap();
    let lido: Registro = serde_json::from_str(&texto).unwrap();

    let original = projeto_de_antes();
    let mut p = original.clone();
    p.aplicar(&lido).expect("o registro do ouro se aplica");
    assert_eq!(p.obter(id_desenho()).unwrap(), &depois());
    assert_eq!(p.validar(), Ok(()));

    let antiga = Registro {
        nome: "forma antiga".into(),
        alteracoes: vec![Alteracao::Desenhos(Box::new(Entrada {
            id: id_desenho(),
            antes: Some(antes()),
            depois: Some(depois()),
        }))],
    };
    let mut q = original.clone();
    q.aplicar(&antiga).unwrap();
    assert_eq!(p, q);

    p.aplicar(&lido.inverso()).expect("desfaz");
    assert!(p == original);
}

/// Grava o arquivo de referência (nunca regrava um que já existe).
#[test]
#[ignore = "grava o ouro do registro por diferença de listas se ele ainda não existe"]
fn gravar_ouro_da_diferenca_de_listas() {
    if std::env::var_os("GRAVAR_EXEMPLO").is_none() {
        return;
    }
    let destino = caminho();
    assert!(!destino.exists(), "o ouro já existe: não se regrava");
    let mut texto = serde_json::to_string_pretty(&registro()).unwrap();
    texto.push('\n');
    std::fs::write(destino, texto).unwrap();
}
