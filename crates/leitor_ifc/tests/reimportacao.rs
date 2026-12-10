//! Reimportação (etapa 2 do leitor de IFC): a comparação por Id (GlobalId) e a aplicação sobre um
//! projeto que já tem o arquivo. O que se confere: a prévia não muda o projeto; reimportar o mesmo
//! arquivo não cria objetos nem avisos; uma mudança do projeto volta ao que o arquivo diz; o que a
//! pessoa reagrupou (ambiente) e etiquetou fica; e o filtro de níveis mantém o que está ligado a eles.

mod comum;

use comum::{aplicar_e_validar, exportar_exemplo, opcoes};
use leitor_ifc::{Conversao, OpcoesConversao, TipoObjeto, converter_bytes};
use modelo::{Ambiente, Id, Parede, Projeto};

/// Converte o IFC do exportador (perfil `indice`) e devolve a conversão com o projeto de origem.
fn converter_exemplo(indice: usize) -> (Conversao, Projeto) {
    let (ifc, projeto, _perfil, _exportacao) = exportar_exemplo(indice);
    let conversao = converter_bytes(
        ifc,
        &opcoes(false),
        &OpcoesConversao {
            leituras_simultaneas_maximas: usize::MAX,
            ..OpcoesConversao::default()
        },
    )
    .expect("converter o IFC do exportador");
    (conversao, projeto)
}

/// Aplica a conversão como reimportação no `projeto` e valida o resultado.
fn reimportar(projeto: &mut Projeto, conversao: &Conversao) -> leitor_ifc::ResumoAplicacao {
    let (resumo, _) = projeto
        .transacao("reimportar IFC", |tx| {
            conversao
                .aplicar_reimportacao(tx, &mut |bytes, nome| {
                    comum::registrar_em_memoria(bytes, nome)
                })
                .map_err(|e| match e {
                    leitor_ifc::ErroAplicacao::Modelo(m) => m,
                    leitor_ifc::ErroAplicacao::Registro(nunca) => match nunca {},
                })
        })
        .expect("reimportar numa transação");
    projeto
        .validar()
        .expect("o projeto reimportado passa na validação");
    resumo
}

fn total_de_objetos(conversao: &Conversao) -> usize {
    conversao.niveis.len()
        + conversao.ambientes.len()
        + conversao.comodos.len()
        + conversao.paredes.len()
        + conversao.aberturas.len()
        + conversao.pisos.len()
        + conversao.forros.len()
        + conversao.referencias.len()
}

#[test]
fn comparacao_com_projeto_vazio_so_tem_entradas_e_a_aplicacao_passa() {
    let (conversao, _) = converter_exemplo(0);
    let comparacao = conversao.comparar(&modelo::Projeto::novo("vazio"));
    assert_eq!(comparacao.total_mudam(), 0);
    assert_eq!(comparacao.mantidos, 0);
    assert_eq!(comparacao.total_entram(), total_de_objetos(&conversao));
    assert!(!comparacao.nada_a_aplicar());
    aplicar_e_validar("perfil 0", &conversao).expect("aplicar sobre o projeto vazio");
}

#[test]
fn reimportar_o_mesmo_arquivo_nao_muda_nem_duplica_nada() {
    let (conversao, _) = converter_exemplo(0);
    let mut projeto = Projeto::novo("teste");
    projeto
        .transacao("importar", |tx| {
            conversao
                .aplicar(tx, &mut |bytes, nome| {
                    comum::registrar_em_memoria(bytes, nome)
                })
                .map_err(|e| match e {
                    leitor_ifc::ErroAplicacao::Modelo(m) => m,
                    leitor_ifc::ErroAplicacao::Registro(nunca) => match nunca {},
                })
        })
        .expect("primeira importação");
    let paredes_antes = projeto.paredes().len();
    let objetos_antes = projeto.niveis().len() + projeto.comodos().len() + projeto.malhas().len();

    let comparacao = conversao.comparar(&projeto);
    assert!(comparacao.nada_a_aplicar(), "{comparacao:?}");
    assert_eq!(comparacao.mantidos, total_de_objetos(&conversao));

    let resumo = reimportar(&mut projeto, &conversao);
    assert_eq!(resumo.atualizados, 0);
    assert_eq!(resumo.reatribuidos, 0);
    assert!(resumo.avisos.is_empty(), "nenhum IR012 na reimportação");
    assert_eq!(projeto.paredes().len(), paredes_antes);
    assert_eq!(
        projeto.niveis().len() + projeto.comodos().len() + projeto.malhas().len(),
        objetos_antes
    );
}

#[test]
fn mudanca_do_projeto_volta_ao_que_o_arquivo_diz_e_o_reagrupamento_fica() {
    let (conversao, _) = converter_exemplo(0);
    let mut projeto = Projeto::novo("teste");
    projeto
        .transacao("importar", |tx| {
            conversao
                .aplicar(tx, &mut |bytes, nome| {
                    comum::registrar_em_memoria(bytes, nome)
                })
                .map_err(|e| match e {
                    leitor_ifc::ErroAplicacao::Modelo(m) => m,
                    leitor_ifc::ErroAplicacao::Registro(nunca) => match nunca {},
                })
        })
        .expect("primeira importação");

    // A pessoa cria outro ambiente e leva uma parede para ele; e muda a espessura de outra.
    let ids_paredes: Vec<Id<Parede>> = projeto.paredes().iter().map(|(id, _)| id).collect();
    let (parede_reagrupada, parede_editada) = (ids_paredes[0], ids_paredes[1]);
    let (novo_ambiente, _) = projeto
        .transacao("reagrupar", |tx| {
            let novo = tx.inserir(Ambiente {
                codigo: 0,
                nome: "Reagrupado".into(),
                pe_direito: 2700.0,
                ordem: 0,
                nivel: None,
                etiquetas: vec![],
            });
            tx.alterar(parede_reagrupada, |p| p.ambiente = novo)?;
            tx.alterar(parede_editada, |p| p.espessura += 37.0)?;
            Ok(novo)
        })
        .expect("editar o projeto");

    // O arquivo não mudou: só a parede editada aparece como mudança; a reagrupada fica igual.
    let comparacao = conversao.comparar(&projeto);
    assert_eq!(comparacao.total_entram(), 0);
    assert_eq!(comparacao.total_mudam(), 1, "{comparacao:?}");
    assert_eq!(comparacao.mudam.get(&TipoObjeto::Parede), Some(&1));

    let resumo = reimportar(&mut projeto, &conversao);
    assert_eq!(resumo.atualizados, 1);
    assert_eq!(resumo.reatribuidos, 0);
    // A parede editada volta ao valor do arquivo; a reagrupada continua no ambiente novo.
    let original = conversao
        .paredes
        .iter()
        .find(|(id, _)| *id == parede_editada)
        .map(|(_, p)| p.espessura)
        .expect("a parede está no arquivo");
    assert_eq!(
        projeto.paredes().obter(parede_editada).map(|p| p.espessura),
        Some(original)
    );
    assert_eq!(
        projeto
            .paredes()
            .obter(parede_reagrupada)
            .map(|p| p.ambiente),
        Some(novo_ambiente)
    );
}

#[test]
fn so_niveis_mantem_so_o_que_esta_nos_niveis_escolhidos() {
    let (conversao, _) = converter_exemplo(0);
    let Some((nivel, _)) = conversao.niveis.first() else {
        panic!("o exemplo tem pelo menos um nível");
    };
    let filtrada = conversao.so_niveis(&[*nivel]);
    assert_eq!(filtrada.niveis.len(), 1);
    let ambientes: Vec<Id<Ambiente>> = filtrada.ambientes.iter().map(|(id, _)| *id).collect();
    assert!(
        filtrada
            .paredes
            .iter()
            .all(|(_, p)| ambientes.contains(&p.ambiente))
    );
    assert!(filtrada.comodos.iter().all(|(_, c)| c.nivel == *nivel));
    assert!(filtrada.paredes.len() <= conversao.paredes.len());
    // O filtro, sozinho, fica válido na aplicação.
    let mut projeto = Projeto::novo("teste");
    projeto
        .transacao("importar", |tx| {
            filtrada
                .aplicar(tx, &mut |bytes, nome| {
                    comum::registrar_em_memoria(bytes, nome)
                })
                .map_err(|e| match e {
                    leitor_ifc::ErroAplicacao::Modelo(m) => m,
                    leitor_ifc::ErroAplicacao::Registro(nunca) => match nunca {},
                })
        })
        .expect("aplicar o filtro");
    projeto.validar().expect("o filtro passa na validação");
}

/// O mesmo IFC com todos os números express somados a 1000 (o programa renumerou o arquivo): o
/// conteúdo é o mesmo, então a reimportação não pode criar nada novo.
fn renumerar(ifc: &[u8]) -> Vec<u8> {
    let texto = String::from_utf8(ifc.to_vec()).expect("IFC em texto");
    let mut saida = String::with_capacity(texto.len() + 1024);
    let mut digitos = String::new();
    let mut apos_hash = false;
    for c in texto.chars() {
        if apos_hash && c.is_ascii_digit() {
            digitos.push(c);
            continue;
        }
        if apos_hash {
            let n: u64 = digitos.parse().expect("número express");
            saida.push_str(&(n + 1000).to_string());
            digitos.clear();
            apos_hash = false;
        }
        if c == '#' {
            apos_hash = true;
            saida.push('#');
            continue;
        }
        saida.push(c);
    }
    saida.into_bytes()
}

#[test]
fn renumerar_o_arquivo_nao_cria_objetos_novos_na_reimportacao() {
    let (ifc, _, _, _) = exportar_exemplo(0);
    let original = converter_bytes(
        ifc.clone(),
        &opcoes(false),
        &OpcoesConversao {
            leituras_simultaneas_maximas: usize::MAX,
            ..OpcoesConversao::default()
        },
    )
    .expect("converter o original");
    let renumerado = converter_bytes(
        renumerar(&ifc),
        &opcoes(false),
        &OpcoesConversao {
            leituras_simultaneas_maximas: usize::MAX,
            ..OpcoesConversao::default()
        },
    )
    .expect("converter o renumerado");
    let mut projeto = Projeto::novo("teste");
    projeto
        .transacao("importar", |tx| {
            original
                .aplicar(tx, &mut |bytes, nome| {
                    comum::registrar_em_memoria(bytes, nome)
                })
                .map_err(|e| match e {
                    leitor_ifc::ErroAplicacao::Modelo(m) => m,
                    leitor_ifc::ErroAplicacao::Registro(nunca) => match nunca {},
                })
        })
        .expect("primeira importação");
    let ambientes_antes = projeto.ambientes().len();
    let comparacao = renumerado.comparar(&projeto);
    assert_eq!(comparacao.total_entram(), 0, "{comparacao:?}");
    assert_eq!(comparacao.total_mudam(), 0, "{comparacao:?}");
    reimportar(&mut projeto, &renumerado);
    assert_eq!(projeto.ambientes().len(), ambientes_antes);
}
