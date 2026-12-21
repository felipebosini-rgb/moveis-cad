//! Documento local (`DocumentoLocal`) sobre o armazenamento trocável: ida e volta, salvar zera
//! o diário, linha cortada e estragada, diário de outra gravação ou outro projeto, falha de
//! gravação que deixa tudo intacto, exportar/importar (também abrindo com o `Documento` do
//! desktop) e o armazenamento de pasta.

mod comum;

use std::sync::Arc;

use arquivo::*;
use comum::*;
use modelo::Projeto;

const BASE: &str = "cozinha-silva";

/// Os avisos sem os recursos ausentes: o projeto de exemplo cita duas texturas que estes testes
/// não gravam, e o aviso de recurso ausente é o esperado.
fn sem_ausentes(avisos: &[AvisoLocal]) -> Vec<AvisoLocal> {
    avisos
        .iter()
        .filter(|a| !matches!(a, AvisoLocal::RecursosAusentes { .. }))
        .cloned()
        .collect()
}

fn relogio_arc(relogio: &RelogioFalso) -> Arc<dyn Relogio> {
    Arc::new(relogio.clone())
}

fn pronto<A: Armazenamento>(a: AberturaLocal<A>) -> Pronto<A> {
    match a {
        AberturaLocal::Pronto(p) => *p,
        AberturaLocal::Recuperacao(r) => panic!("recuperação com {} passos", r.passos()),
    }
}

fn recuperacao<A: Armazenamento>(a: AberturaLocal<A>) -> RecuperacaoLocal<A> {
    match a {
        AberturaLocal::Recuperacao(r) => *r,
        AberturaLocal::Pronto(_) => panic!("sem recuperação pendente"),
    }
}

fn abrir<A: Armazenamento>(arm: A, base: &str, relogio: &RelogioFalso) -> AberturaLocal<A> {
    DocumentoLocal::abrir(arm, base, relogio_arc(relogio), Limites::default()).unwrap()
}

/// Um documento novo com `projeto` e três transações registradas. Devolve os estados do
/// projeto: o inicial e depois de cada transação.
fn com_tres_passos<A: Armazenamento>(
    arm: A,
    relogio: &RelogioFalso,
) -> (DocumentoLocal<A>, Vec<Projeto>) {
    let inicial = projeto_completo();
    let mut doc = DocumentoLocal::novo(arm, BASE, &inicial, relogio_arc(relogio)).unwrap();
    let mut p = inicial.clone();
    let mut estados = vec![inicial];
    // Uma de cada vez: o estado de cada passo é o projeto logo depois dele.
    let r1 = renomear(&mut p, "um");
    doc.registrar(&r1).unwrap();
    estados.push(p.clone());
    let r2 = novo_desenho(&mut p, "Corte BB");
    doc.registrar(&r2).unwrap();
    estados.push(p.clone());
    let r3 = renomear(&mut p, "final");
    doc.registrar(&r3).unwrap();
    estados.push(p.clone());
    (doc, estados)
}

fn ida_e_volta_com<A: Armazenamento>(arm: A) {
    let relogio = RelogioFalso::novo();
    let (doc, estados) = com_tres_passos(arm, &relogio);
    let b = recuperacao(abrir(doc.into_armazenamento(), BASE, &relogio));
    assert_eq!(b.passos(), 3);
    assert_eq!(b.problema(), None);
    assert!(b.projeto() == &estados[0], "o arquivo não mudou");
    let a = b
        .aplicar()
        .unwrap_or_else(|f| panic!("aplicar: {}", f.erro));
    assert!(
        a.projeto == estados[3],
        "a recuperação reproduz o estado final"
    );
    assert!(a.documento.protegido());
}

#[test]
fn ida_e_volta_sobre_memoria() {
    ida_e_volta_com(ArmazenamentoMemoria::default());
}

#[test]
fn salvar_zera_o_diario() {
    let relogio = RelogioFalso::novo();
    let (mut doc, estados) = com_tres_passos(ArmazenamentoMemoria::default(), &relogio);
    doc.salvar(&estados[3]).unwrap();
    assert!(doc.protegido());
    let a = pronto(abrir(doc.into_armazenamento(), BASE, &relogio));
    assert!(a.projeto == estados[3], "projeto diferente");
    assert!(sem_ausentes(&a.avisos).is_empty(), "{:?}", a.avisos);
}

#[test]
fn diario_com_ultima_linha_cortada_vale_os_passos_anteriores() {
    let relogio = RelogioFalso::novo();
    let (doc, estados) = com_tres_passos(ArmazenamentoMemoria::default(), &relogio);
    let mut arm = doc.into_armazenamento();
    let mut bytes = arm.ler("cozinha-silva.recuperacao").unwrap().unwrap();
    bytes.truncate(bytes.len() - 10);
    arm.gravar("cozinha-silva.recuperacao", &bytes).unwrap();

    let b = recuperacao(abrir(arm, BASE, &relogio));
    assert_eq!(b.passos(), 2);
    assert_eq!(b.problema(), Some(ProblemaRecuperacao::UltimaLinhaCortada));
    let a = b.aplicar().unwrap();
    assert!(a.projeto == estados[2], "projeto diferente");

    // Depois de aplicar, o diário volta limpo: sem a linha cortada.
    let arm = a.documento.into_armazenamento();
    let c = recuperacao(abrir(arm, BASE, &relogio));
    assert_eq!(c.passos(), 2);
    assert_eq!(c.problema(), None);
}

#[test]
fn linha_estragada_no_meio_para_ali_e_guarda_o_original() {
    let relogio = RelogioFalso::novo();
    let (doc, estados) = com_tres_passos(ArmazenamentoMemoria::default(), &relogio);
    let mut arm = doc.into_armazenamento();
    let original = arm.ler("cozinha-silva.recuperacao").unwrap().unwrap();
    // Estraga a linha do segundo passo (a terceira do arquivo): a soma não confere mais.
    let mut bytes = original.clone();
    let inicio_linha2 = original
        .iter()
        .enumerate()
        .filter(|(_, b)| **b == b'\n')
        .nth(1)
        .unwrap()
        .0
        + 1;
    bytes[inicio_linha2 + 10] ^= 0x01;
    arm.gravar("cozinha-silva.recuperacao", &bytes).unwrap();

    let b = recuperacao(abrir(arm, BASE, &relogio));
    assert_eq!(b.passos(), 1);
    assert_eq!(
        b.problema(),
        Some(ProblemaRecuperacao::LinhaEstragada { linha: 3 })
    );
    let a = b.aplicar().unwrap();
    assert!(a.projeto == estados[1], "projeto diferente");
    let guardado = a
        .avisos
        .iter()
        .find_map(|av| match av {
            AvisoLocal::DiarioComDefeito { guardado } => Some(guardado.clone()),
            _ => None,
        })
        .expect("aviso de diário com defeito");
    let arm = a.documento.into_armazenamento();
    assert_eq!(
        arm.ler(&guardado).unwrap().unwrap(),
        bytes,
        "o diário com defeito fica guardado inteiro"
    );
}

/// Troca o `.axarq` de `base` pelos bytes dados, abre e devolve o resultado com o diário
/// original (antes da troca) para conferir o que foi guardado.
fn trocar_axarq_e_abrir(
    doc: DocumentoLocal<ArmazenamentoMemoria>,
    novo_axarq: &[u8],
    relogio: &RelogioFalso,
) -> (Pronto<ArmazenamentoMemoria>, Vec<u8>) {
    let mut arm = doc.into_armazenamento();
    let diario_antes = arm.ler("cozinha-silva.recuperacao").unwrap().unwrap();
    arm.gravar("cozinha-silva.axarq", novo_axarq).unwrap();
    (pronto(abrir(arm, BASE, relogio)), diario_antes)
}

#[test]
fn diario_de_outra_gravacao_nunca_e_aplicado() {
    let relogio = RelogioFalso::novo();
    let (doc, estados) = com_tres_passos(ArmazenamentoMemoria::default(), &relogio);
    // Outra gravação do mesmo projeto (mesmo id_projeto, outro id_gravacao).
    let outra = doc.exportar(&estados[3]).unwrap();
    let (a, diario_antes) = trocar_axarq_e_abrir(doc, &outra, &relogio);
    assert!(
        a.projeto == estados[3],
        "o projeto é o do arquivo, sem os passos"
    );
    let guardado = match sem_ausentes(&a.avisos).as_slice() {
        [AvisoLocal::DiarioDeOutraGravacao { guardado }] => guardado.clone(),
        outros => panic!("avisos inesperados: {outros:?}"),
    };
    assert_eq!(
        a.documento.armazenamento().ler(&guardado).unwrap().unwrap(),
        diario_antes,
        "o diário alheio fica guardado de lado, intacto"
    );
    assert!(guardado.starts_with("cozinha-silva.recuperacao.outra-gravacao."));
}

#[test]
fn diario_de_outro_projeto_nunca_e_aplicado() {
    let relogio = RelogioFalso::novo();
    let (doc, estados) = com_tres_passos(ArmazenamentoMemoria::default(), &relogio);
    let outro = DocumentoLocal::novo(
        ArmazenamentoMemoria::default(),
        "outra",
        &Projeto::novo("Outro"),
        relogio_arc(&relogio),
    )
    .unwrap();
    let do_outro = outro.exportar(&Projeto::novo("Outro")).unwrap();
    let (a, _) = trocar_axarq_e_abrir(doc, &do_outro, &relogio);
    assert!(a.projeto == Projeto::novo("Outro"), "projeto diferente");
    assert!(matches!(
        sem_ausentes(&a.avisos).as_slice(),
        [AvisoLocal::DiarioDeOutraGravacao { .. }]
    ));
    assert_ne!(estados[0], a.projeto);
}

#[test]
fn falha_ao_gravar_o_axarq_deixa_arquivo_e_diario_intactos() {
    let relogio = RelogioFalso::novo();
    let (mut doc, estados) = com_tres_passos(ArmazenamentoMemoria::default(), &relogio);
    let arquivo_antes = doc.armazenamento().ler("cozinha-silva.axarq").unwrap();
    let diario_antes = doc
        .armazenamento()
        .ler("cozinha-silva.recuperacao")
        .unwrap();

    doc.armazenamento_mut()
        .falhar_em(OperacaoArmazenamento::Gravar, "cozinha-silva.axarq");
    let erro = doc.salvar(&estados[3]).unwrap_err();
    assert!(
        matches!(
            erro,
            Erro::Armazenamento {
                operacao: OperacaoArmazenamento::Gravar,
                ..
            }
        ),
        "{erro}"
    );
    let arm = doc.into_armazenamento();
    assert_eq!(arm.ler("cozinha-silva.axarq").unwrap(), arquivo_antes);
    assert_eq!(arm.ler("cozinha-silva.recuperacao").unwrap(), diario_antes);
    let b = recuperacao(abrir(arm, BASE, &relogio));
    assert_eq!(b.passos(), 3);
    assert!(*b.projeto() == estados[0], "projeto diferente");
}

#[test]
fn falha_ao_acrescentar_e_recuperada_pelo_proximo_registro() {
    let relogio = RelogioFalso::novo();
    let inicial = projeto_completo();
    let mut doc = DocumentoLocal::novo(
        ArmazenamentoMemoria::default(),
        BASE,
        &inicial,
        relogio_arc(&relogio),
    )
    .unwrap();
    let mut p = inicial.clone();
    let r1 = renomear(&mut p, "um");
    doc.registrar(&r1).unwrap();
    doc.armazenamento_mut().falhar_em(
        OperacaoArmazenamento::Acrescentar,
        "cozinha-silva.recuperacao",
    );
    let r2 = renomear(&mut p, "dois");
    assert!(doc.registrar(&r2).is_err());
    assert!(!doc.protegido());
    let r3 = renomear(&mut p, "tres");
    doc.registrar(&r3).unwrap();
    assert!(doc.protegido());

    let b = recuperacao(abrir(doc.into_armazenamento(), BASE, &relogio));
    assert_eq!(b.passos(), 3, "o diário foi recriado com os três passos");
    assert!(
        b.aplicar().unwrap_or_else(|f| panic!("{}", f.erro)).projeto == p,
        "projeto diferente"
    );
}

#[test]
fn salvar_com_falha_no_diario_nao_e_erro_e_o_proximo_registro_tenta_de_novo() {
    let relogio = RelogioFalso::novo();
    let (mut doc, estados) = com_tres_passos(ArmazenamentoMemoria::default(), &relogio);
    doc.armazenamento_mut()
        .falhar_em(OperacaoArmazenamento::Gravar, "cozinha-silva.recuperacao");
    doc.salvar(&estados[3]).expect("o arquivo novo já vale");
    assert!(!doc.protegido());

    let mut p = estados[3].clone();
    doc.registrar(&renomear(&mut p, "depois")).unwrap();
    assert!(doc.protegido());

    let b = recuperacao(abrir(doc.into_armazenamento(), BASE, &relogio));
    assert_eq!(b.passos(), 1);
    assert!(
        b.aplicar().unwrap_or_else(|f| panic!("{}", f.erro)).projeto == p,
        "projeto diferente"
    );
}

#[test]
fn descartar_guarda_o_diario_e_volta_ao_projeto_gravado() {
    let relogio = RelogioFalso::novo();
    let (doc, estados) = com_tres_passos(ArmazenamentoMemoria::default(), &relogio);
    let b = recuperacao(abrir(doc.into_armazenamento(), BASE, &relogio));
    let a = b.descartar().unwrap_or_else(|f| panic!("{}", f.erro));
    assert!(a.projeto == estados[0], "projeto diferente");
    let nomes = a.documento.armazenamento().listar().unwrap();
    assert!(
        nomes
            .iter()
            .any(|n| n.starts_with("cozinha-silva.recuperacao.descartada.")),
        "{nomes:?}"
    );
    let c = recuperacao_ou_pronto(a.documento.into_armazenamento(), &relogio);
    assert!(c.is_none(), "o diário novo está vazio");
}

fn recuperacao_ou_pronto(
    arm: ArmazenamentoMemoria,
    relogio: &RelogioFalso,
) -> Option<RecuperacaoLocal<ArmazenamentoMemoria>> {
    match abrir(arm, BASE, relogio) {
        AberturaLocal::Recuperacao(r) => Some(*r),
        AberturaLocal::Pronto(_) => None,
    }
}

#[test]
fn abrir_sem_diario_cria_um_novo() {
    let relogio = RelogioFalso::novo();
    let inicial = projeto_completo();
    let doc = DocumentoLocal::novo(
        ArmazenamentoMemoria::default(),
        BASE,
        &inicial,
        relogio_arc(&relogio),
    )
    .unwrap();
    let mut arm = doc.into_armazenamento();
    arm.apagar("cozinha-silva.recuperacao").unwrap();
    let a = pronto(abrir(arm, BASE, &relogio));
    assert!(a.projeto == inicial, "projeto diferente");
    let arm = a.documento.into_armazenamento();
    assert!(arm.ler("cozinha-silva.recuperacao").unwrap().is_some());
}

#[test]
fn novo_recusa_nome_existente_e_nome_perigoso() {
    let relogio = RelogioFalso::novo();
    let inicial = projeto_completo();
    let doc = DocumentoLocal::novo(
        ArmazenamentoMemoria::default(),
        BASE,
        &inicial,
        relogio_arc(&relogio),
    )
    .unwrap();
    let arm = doc.into_armazenamento();
    let erro = DocumentoLocal::novo(arm, BASE, &inicial, relogio_arc(&relogio)).unwrap_err();
    assert!(matches!(erro, Erro::JaExiste { .. }), "{erro}");
    let erro = DocumentoLocal::novo(
        ArmazenamentoMemoria::default(),
        "../fora",
        &inicial,
        relogio_arc(&relogio),
    )
    .unwrap_err();
    assert!(matches!(erro, Erro::Armazenamento { .. }), "{erro}");
}

#[test]
fn exportar_importar_com_outro_nome_e_abrir_no_desktop() {
    let relogio = RelogioFalso::novo();
    let (doc, estados) = com_tres_passos(ArmazenamentoMemoria::default(), &relogio);
    let bytes = doc.exportar(&estados[3]).unwrap();

    // Importar com outro nome e abrir: o mesmo projeto, sem recuperação.
    let importado = DocumentoLocal::importar(
        ArmazenamentoMemoria::default(),
        "copia",
        &bytes,
        relogio_arc(&relogio),
        Limites::default(),
    )
    .unwrap();
    assert!(importado.protegido());
    let a = pronto(abrir(importado.into_armazenamento(), "copia", &relogio));
    assert!(a.projeto == estados[3], "projeto diferente");
    assert!(sem_ausentes(&a.avisos).is_empty(), "{:?}", a.avisos);

    // Importar não sobrescreve um arquivo que já existe.
    let mut ocupado = ArmazenamentoMemoria::default();
    ocupado.gravar("copia.axarq", b"outro").unwrap();
    let erro = DocumentoLocal::importar(
        ocupado,
        "copia",
        &bytes,
        relogio_arc(&relogio),
        Limites::default(),
    )
    .unwrap_err();
    assert!(matches!(erro, Erro::JaExiste { .. }), "{erro}");

    // Os bytes exportados abrem também no `Documento` do desktop.
    let pasta = PastaTemp::nova("local-desktop");
    let caminho = pasta.caminho("obra.axarq");
    std::fs::write(&caminho, &bytes).unwrap();
    let desktop = aberto(Documento::abrir(&caminho, Configuracao::padrao()).unwrap());
    assert!(desktop.projeto == estados[3], "projeto diferente");
}

// ----- Armazenamento de pasta: o mesmo documento local sobre o disco. -----

#[test]
fn ida_e_volta_sobre_pasta() {
    let pasta = PastaTemp::nova("local-ida-volta-pasta");
    ida_e_volta_com(ArmazenamentoPasta::abrir(pasta.0.clone()).unwrap());
}

#[test]
fn pasta_gravar_acrescentar_ler_apagar_listar_e_recusar_nomes_perigosos() {
    let pasta = PastaTemp::nova("armazenamento-pasta");
    let mut a = ArmazenamentoPasta::abrir(pasta.0.clone()).unwrap();
    assert_eq!(a.ler("x").unwrap(), None);
    a.gravar("x", b"um").unwrap();
    a.acrescentar("x", b"+dois").unwrap();
    assert_eq!(a.ler("x").unwrap(), Some(b"um+dois".to_vec()));
    a.gravar("x", b"novo").unwrap();
    assert_eq!(a.ler("x").unwrap(), Some(b"novo".to_vec()));
    a.acrescentar("y", b"y").unwrap();
    assert_eq!(a.listar().unwrap(), vec!["x".to_owned(), "y".to_owned()]);
    a.apagar("x").unwrap();
    a.apagar("x").unwrap();
    assert_eq!(a.listar().unwrap(), vec!["y".to_owned()]);
    // Sem temporário sobrando na pasta.
    assert_eq!(pasta.listar(), vec!["y".to_owned()]);

    for ruim in ["", ".", "..", "a/b", "a\\b", "a\0b", "../fora", "c:x"] {
        let erros = [
            a.ler(ruim).unwrap_err(),
            a.gravar(ruim, b"z").unwrap_err(),
            a.acrescentar(ruim, b"z").unwrap_err(),
            a.apagar(ruim).unwrap_err(),
        ];
        for e in erros {
            assert_eq!(e.kind(), std::io::ErrorKind::InvalidInput, "{ruim:?}");
        }
    }
    assert_eq!(
        pasta.listar(),
        vec!["y".to_owned()],
        "nada foi escrito fora"
    );
}
