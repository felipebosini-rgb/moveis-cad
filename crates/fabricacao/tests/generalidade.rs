//! Generalidade do perfil (revisão do PR 1, itens 9 e 11): ferragens na lista, textos escritos,
//! ciência de aviso pela chapa. Nada aqui é de um fornecedor: cada diferença é campo do perfil.

mod comum;

use std::collections::BTreeSet;

use fabricacao::perfil::FitaComo;
use fabricacao::{ErroExportacao, chave_do_aviso, exportar, pecas_do_projeto, perfis_de_fabrica};
use modelo::*;

const DATA: &str = "2026-12-04";

fn texto(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).expect("utf-8")
}

/// Perfil de fábrica "Lista OpenCutList" (lista, orçamento e etiquetas).
fn perfil() -> fabricacao::Perfil {
    perfis_de_fabrica().remove(0)
}

fn linhas_com<'a>(csv: &'a str, trecho: &str) -> Vec<&'a str> {
    csv.lines().filter(|l| l.contains(trecho)).collect()
}

#[test]
fn ferragens_na_lista_do_fornecedor_sao_campo_do_perfil() {
    let e = comum::exemplo();
    let ligada = exportar(&e.projeto, &perfil(), DATA, &BTreeSet::new()).expect("exporta");
    let lista = texto(&ligada.arquivos["lista.csv"]);
    // Padrão: as cinco linhas de ferragem do exemplo (minifix, dobradiça, puxador e duas corrediças de comprimentos diferentes) saem na lista.
    assert_eq!(linhas_com(&lista, ";Ferragem;").len(), 5, "{lista}");

    let mut p = perfil();
    p.lista.incluir_ferragens = false;
    let desligada = exportar(&e.projeto, &p, DATA, &BTreeSet::new()).expect("exporta");
    let lista = texto(&desligada.arquivos["lista.csv"]);
    assert!(linhas_com(&lista, "Ferragem").is_empty(), "{lista}");
    assert!(!lista.contains("Minifix"));
    // As peças continuam: só as linhas de ferragem saem.
    let antes = texto(&ligada.arquivos["lista.csv"]);
    assert_eq!(lista.lines().count() + 5, antes.lines().count());
    // O resumo conta as linhas da lista sem as ferragens.
    let resumo = texto(&desligada.arquivos["resumo.txt"]);
    let resumo_ligado = texto(&ligada.arquivos["resumo.txt"]);
    let n = |r: &str| -> usize {
        r.lines()
            .find_map(|l| l.strip_prefix("Linhas da lista: "))
            .and_then(|n| n.parse().ok())
            .expect("linhas da lista")
    };
    assert_eq!(n(&resumo) + 5, n(&resumo_ligado));
    // O orçamento é o contrato com o Marcenaria App: sempre leva as ferragens, igual nos dois.
    assert_eq!(
        desligada.arquivos["orcamento.csv"],
        ligada.arquivos["orcamento.csv"]
    );
    let orc = texto(&desligada.arquivos["orcamento.csv"]);
    assert_eq!(linhas_com(&orc, ";Ferragem;").len(), 5, "{orc}");
}

#[test]
fn textos_da_lista_sao_do_perfil_e_o_orcamento_mantem_o_contrato() {
    let e = comum::exemplo();
    let padrao = exportar(&e.projeto, &perfil(), DATA, &BTreeSet::new()).expect("exporta");
    let mut p = perfil();
    p.lista.fita_como = FitaComo::Simbolo;
    p.lista.textos.veio_comprimento = "1".into();
    p.lista.textos.veio_largura = "2".into();
    p.lista.textos.veio_indiferente = "0".into();
    p.lista.textos.tipo_chapa = "CH".into();
    p.lista.textos.tipo_fita = "FT".into();
    p.lista.textos.tipo_ferragem = "FER".into();
    p.lista.textos.simbolo_fita = "S".into();
    assert!(p.validar().is_empty());
    let x = exportar(&e.projeto, &p, DATA, &BTreeSet::new()).expect("exporta");
    let lista = texto(&x.arquivos["lista.csv"]);
    // Porta: veio no comprimento e fita nas quatro bordas (símbolo S, não X).
    let porta = linhas_com(&lista, ";Porta;");
    assert_eq!(porta.len(), 1, "{lista}");
    assert!(porta[0].contains(";CH;"), "{}", porta[0]);
    assert!(porta[0].contains(";S;S;S;S;1;"), "{}", porta[0]);
    // Tampo: veio na largura. Fundo: sem veio.
    assert!(linhas_com(&lista, ";Tampo;")[0].contains(";2;"));
    assert!(linhas_com(&lista, ";Fundo;")[0].contains(";0;"));
    // Linhas de ferragem com o tipo do perfil.
    assert_eq!(linhas_com(&lista, ";FER;").len(), 5, "{lista}");
    assert!(!lista.contains(";Ferragem;") && !lista.contains(";X;") && !lista.contains(";Chapa;"));
    // O padrão continua escrevendo o que o leitor do Marcenaria App conhece.
    let lista_padrao = texto(&padrao.arquivos["lista.csv"]);
    assert!(linhas_com(&lista_padrao, ";Porta;")[0].contains(";Comprimento;"));
    assert_eq!(linhas_com(&lista_padrao, ";Ferragem;").len(), 5);
    // O orçamento não muda com os textos do perfil.
    assert_eq!(
        x.arquivos["orcamento.csv"],
        padrao.arquivos["orcamento.csv"]
    );
    let orc = texto(&x.arquivos["orcamento.csv"]);
    assert_eq!(linhas_com(&orc, ";Ferragem;").len(), 5);
    assert!(orc.contains(";Comprimento;") && orc.contains(";Chapa;"));
}

#[test]
fn numero_do_grupo_so_o_primeiro_e_campo_do_perfil() {
    let e = comum::exemplo();
    let todos = exportar(&e.projeto, &perfil(), DATA, &BTreeSet::new()).expect("exporta");
    assert!(texto(&todos.arquivos["lista.csv"]).contains("A-01-04 A-01-05;Prateleira;2;"));
    let mut p = perfil();
    p.lista.numero_do_grupo = fabricacao::NumeroDoGrupo::Primeiro;
    let x = exportar(&e.projeto, &p, DATA, &BTreeSet::new()).expect("exporta");
    let lista = texto(&x.arquivos["lista.csv"]);
    assert!(lista.contains("A-01-04;Prateleira;2;"), "{lista}");
    assert!(!lista.contains("A-01-05"), "{lista}");
    // O orçamento ignora o campo e continua escrevendo todos os números.
    assert_eq!(x.arquivos["orcamento.csv"], todos.arquivos["orcamento.csv"]);
}

fn chapa_id(n: u128) -> Id<Chapa> {
    Id::de_uuid(Uuid::from_u128(n))
}

#[test]
fn ciencia_do_aviso_segue_a_chapa_e_nao_o_numero_da_peca() {
    let mut e = comum::exemplo();
    // A máquina só usina o verso: os furos da face principal viram aviso FB006 por peça.
    let mut p = perfis_de_fabrica().remove(2);
    p.usinagem.faces_usinadas = vec![Face::Verso];
    let Err(ErroExportacao::Bloqueada {
        avisos_pendentes, ..
    }) = exportar(&e.projeto, &p, DATA, &BTreeSet::new())
    else {
        panic!("devia pedir ciência dos avisos");
    };
    assert!(avisos_pendentes.iter().any(|v| v.codigo == "FB006"));
    let chaves: BTreeSet<String> = avisos_pendentes.iter().map(chave_do_aviso).collect();
    // A chave não carrega o número da peça (`A-01-01`).
    assert!(chaves.iter().all(|c| !c.contains("A-0")), "{chaves:?}");
    exportar(&e.projeto, &p, DATA, &chaves).expect("com ciência, exporta");

    // Uma peça nova com chave menor no mesmo móvel NÃO renumera as outras: o número é fixo e a
    // nova ganha o próximo.
    let antes_da_nova = pecas_do_projeto(&e.projeto, &p);
    let mut nova = e
        .projeto
        .chapas()
        .obter(chapa_id(1))
        .expect("chapa 1")
        .clone();
    nova.nome = Some("Peça nova".into());
    nova.usinagens.clear();
    nova.posicao = Transformacao::translacao(-5000.0, 0.0, 0.0);
    e.projeto
        .transacao("peça nova", |tx| {
            tx.inserir_com_id(chapa_id(0), nova).map(|_| ())
        })
        .expect("transação");
    let depois = pecas_do_projeto(&e.projeto, &p);
    assert_eq!(depois.len(), antes_da_nova.len() + 1);
    for antes in &antes_da_nova {
        let agora = depois
            .iter()
            .find(|x| x.chapa == antes.chapa)
            .expect("segue");
        assert_eq!(agora.numero, antes.numero, "o número da peça não muda");
    }
    let da_nova = depois
        .iter()
        .find(|x| x.chapa == chapa_id(0))
        .expect("nova");
    assert!(
        antes_da_nova.iter().all(|x| x.numero != da_nova.numero),
        "a nova tem número próprio: {}",
        da_nova.numero
    );
    // A ciência continua valendo para as mesmas chapas, com os números novos.
    exportar(&e.projeto, &p, DATA, &chaves).expect("a ciência segue a chapa");
    // E não vale para outra peça: sem a chave da chapa 5, o aviso volta.
    let sem_a_5: BTreeSet<String> = chaves
        .iter()
        .filter(|c| !c.ends_with(&chapa_id(5).to_string()))
        .cloned()
        .collect();
    assert!(
        sem_a_5.len() < chaves.len(),
        "a chapa 5 tem aviso: {chaves:?}"
    );
    assert!(exportar(&e.projeto, &p, DATA, &sem_a_5).is_err());
}
