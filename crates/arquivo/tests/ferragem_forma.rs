//! Forma da ferragem (medidas só para o desenho 3D) no `.axarq`: um projeto sem forma grava
//! como antes (a chave não aparece e o exemplo versionado não muda), e uma forma faz ida e
//! volta pelo arquivo.

mod comum;

use std::fs;
use std::io::Cursor;

use arquivo::*;
use comum::*;
use modelo::{FormaFerragem, Id, ItemFerragem, Medida, PerfilPuxador, Projeto, RegraFuracao, Uuid};

fn item(nome: &str, codigo: &str, forma: FormaFerragem) -> ItemFerragem {
    ItemFerragem {
        forma,
        nome: nome.into(),
        codigo: codigo.into(),
        revisao: 1,
        tipo: "puxador".into(),
        unidade: "un".into(),
        pecas_por_unidade: 1,
        codigos_externos: Default::default(),
        regra: RegraFuracao::puxador(),
        conferido_em: None,
    }
}

fn fixo<T>(n: u128) -> Id<T> {
    Id::de_uuid(Uuid::from_u128(n))
}

/// Lê o `projeto.json` de dentro do `.axarq` gravado, como texto, pelo contêiner da
/// configuração usada para gravar (nos testes, o de comum, não o ZIP).
fn projeto_json(caminho: &std::path::Path, cfg: &Configuracao) -> String {
    let bytes = fs::read(caminho).unwrap();
    let entradas = cfg
        .conteiner
        .ler(&mut Cursor::new(&bytes[..]), &Limites::default())
        .expect("o ZIP abre");
    let entrada = entradas
        .iter()
        .find(|e| e.nome == "projeto.json")
        .expect("há projeto.json");
    String::from_utf8(entrada.bytes.clone()).unwrap()
}

#[test]
fn exemplo_v16_nao_tem_a_chave_forma() {
    // O exemplo versionado é anterior à forma: nada nele pode mudar por causa dela.
    let bytes = fs::read(dados("exemplo-v16.axarq")).unwrap();
    let entradas = ConteinerZip
        .ler(&mut Cursor::new(&bytes[..]), &Limites::default())
        .unwrap();
    let projeto = entradas.iter().find(|e| e.nome == "projeto.json").unwrap();
    let texto = String::from_utf8(projeto.bytes.clone()).unwrap();
    assert!(!texto.contains("\"forma\""), "a versão 16 não tem forma");
}

#[test]
fn projeto_sem_forma_grava_sem_a_chave_forma() {
    let pasta = PastaTemp::nova("sem-forma");
    let relogio = RelogioFalso::novo();
    let mut p = Projeto::novo("Sem forma");
    p.transacao("itens", |tx| {
        tx.inserir_com_id(
            fixo::<ItemFerragem>(0x50),
            item("Puxador comum", "PUX1", FormaFerragem::default()),
        )
    })
    .unwrap();
    let caminho = pasta.caminho("obra.axarq");
    let cfg = configuracao(&relogio);
    criar_e_abrir(&caminho, &p, cfg.clone())
        .documento
        .fechar()
        .unwrap();

    let texto = projeto_json(&caminho, &cfg);
    assert!(!texto.contains("\"forma\""), "{texto}");

    let a = aberto(Documento::abrir(&caminho, configuracao(&relogio)).unwrap());
    assert_eq!(a.projeto, p);
    assert_eq!(
        a.projeto.obter(fixo::<ItemFerragem>(0x50)).unwrap().forma,
        FormaFerragem::default()
    );
}

#[test]
fn item_com_forma_faz_ida_e_volta_pelo_axarq() {
    let pasta = PastaTemp::nova("com-forma");
    let relogio = RelogioFalso::novo();
    let forma = FormaFerragem {
        perfil: Some(PerfilPuxador::Concha),
        comprimento: Some(Medida::de_mm(200.0).unwrap()),
        secao: Some(Medida::de_mm(50.0).unwrap()),
        afastamento: Some(Medida::de_mm(13.0).unwrap()),
        ..Default::default()
    };
    let mut p = Projeto::novo("Com forma");
    p.transacao("itens", |tx| {
        tx.inserir_com_id(
            fixo::<ItemFerragem>(0x60),
            item("Puxador concha", "PUX2", forma.clone()),
        )?;
        tx.inserir_com_id(
            fixo::<ItemFerragem>(0x61),
            item("Puxador comum", "PUX3", FormaFerragem::default()),
        )
    })
    .unwrap();
    let caminho = pasta.caminho("obra.axarq");
    let cfg = configuracao(&relogio);
    criar_e_abrir(&caminho, &p, cfg.clone())
        .documento
        .fechar()
        .unwrap();

    // Só o item com forma escreve a chave: o outro segue sem ela.
    let texto = projeto_json(&caminho, &cfg);
    assert_eq!(texto.matches("\"forma\"").count(), 1, "{texto}");
    let json: serde_json::Value = serde_json::from_str(&texto).unwrap();
    let no_arquivo = &json["itens_ferragem"]["00000000-0000-0000-0000-000000000060"]["forma"];
    assert_eq!(no_arquivo["perfil"], "concha", "{texto}");
    assert_eq!(
        no_arquivo["comprimento"],
        serde_json::to_value(Medida::de_mm(200.0).unwrap()).unwrap()
    );

    let a = aberto(Documento::abrir(&caminho, configuracao(&relogio)).unwrap());
    assert_eq!(a.projeto, p);
    assert_eq!(
        a.projeto.obter(fixo::<ItemFerragem>(0x60)).unwrap().forma,
        forma
    );
    assert_eq!(
        a.projeto.obter(fixo::<ItemFerragem>(0x61)).unwrap().forma,
        FormaFerragem::default()
    );
}
