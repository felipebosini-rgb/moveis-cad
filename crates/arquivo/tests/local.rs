//! Documento local (`DocumentoLocal`) sobre o armazenamento trocável: ida e volta, salvar zera
//! o diário, linha cortada e estragada, diário de outra gravação ou outro projeto, falha de
//! gravação que deixa tudo intacto, exportar/importar (também abrindo com o `Documento` do
//! desktop) e o armazenamento de pasta.

mod comum;

use std::sync::Arc;

use arquivo::*;
use comum::*;
use modelo::{Projeto, Uuid};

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
    let avisos = doc.salvar(&estados[3]).expect("o arquivo novo já vale");
    assert!(
        matches!(avisos.as_slice(), [AvisoLocal::SemProtecao { .. }]),
        "{avisos:?}"
    );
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

// ----- Correções da revisão T0-b: prefixo da recuperação, conferência do .axarq, diário
// alheio sem cópia, versões antigas. -----

const DIARIO: &str = "cozinha-silva.recuperacao";

/// Reescreve só o cabeçalho (a primeira linha do diário): troca `de` por `para` e refaz a soma
/// de verificação da linha, como o programa faria.
fn reescrever_cabecalho(bytes: &[u8], de: &str, para: &str) -> Vec<u8> {
    let texto = std::str::from_utf8(bytes).unwrap();
    let (primeira, resto) = texto.split_once('\n').expect("cabeçalho com fim de linha");
    let (sem, _) = primeira.rsplit_once(",\"crc\":").expect("linha com crc");
    assert!(sem.contains(de), "o cabeçalho não tem {de}: {sem}");
    let novo = sem.replacen(de, para, 1);
    let soma = crc32(format!("{novo}}}").as_bytes());
    format!("{novo},\"crc\":\"{soma:08x}\"}}\n{resto}").into_bytes()
}

/// O valor do aviso `DiarioDeOutraVersao` com a versão dada.
fn guardado_de_versao(avisos: &[AvisoLocal], versao: u32) -> String {
    avisos
        .iter()
        .find_map(|av| match av {
            AvisoLocal::DiarioDeOutraVersao {
                versao: v,
                guardado,
            } if *v == versao => Some(guardado.clone()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("aviso de diário da versão {versao}: {avisos:?}"))
}

#[test]
fn passo_invalido_no_meio_deixa_o_prefixo_aplicado() {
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
    let r2 = novo_desenho(&mut p, "Corte BB");
    doc.registrar(&r2).unwrap();
    let no_prefixo = p.clone();
    // O passo 3 repete o desenho: ele já existe, então não aplica.
    doc.registrar(&r2).unwrap();
    let original = doc.armazenamento().ler(DIARIO).unwrap().unwrap();

    let b = recuperacao(abrir(doc.into_armazenamento(), BASE, &relogio));
    assert_eq!(b.passos(), 3);
    let a = b
        .aplicar()
        .unwrap_or_else(|f| panic!("aplicar: {}", f.erro));
    assert!(
        a.projeto == no_prefixo,
        "os dois primeiros passos ficam aplicados"
    );
    let (passo, aplicados, guardado) = a
        .avisos
        .iter()
        .find_map(|av| match av {
            AvisoLocal::RecuperacaoParcial {
                passo,
                aplicados,
                guardado,
                ..
            } => Some((*passo, *aplicados, guardado.clone())),
            _ => None,
        })
        .unwrap_or_else(|| panic!("aviso de recuperação parcial: {:?}", a.avisos));
    assert_eq!((passo, aplicados), (3, 2));
    assert!(guardado.starts_with("cozinha-silva.recuperacao.nao-aplicada."));
    assert_eq!(
        a.documento.armazenamento().ler(&guardado).unwrap().unwrap(),
        original,
        "o diário original fica guardado inteiro"
    );
    assert!(a.documento.protegido());

    // O diário regravado tem só os dois passos aplicados: reabrir oferece esses dois.
    let c = recuperacao(abrir(a.documento.into_armazenamento(), BASE, &relogio));
    assert_eq!(c.passos(), 2);
    let d = c
        .aplicar()
        .unwrap_or_else(|f| panic!("aplicar: {}", f.erro));
    assert!(d.projeto == no_prefixo, "projeto diferente");
}

#[test]
fn gravar_que_grava_e_devolve_erro_conta_como_salvo() {
    let relogio = RelogioFalso::novo();
    let (mut doc, estados) = com_tres_passos(ArmazenamentoMemoria::default(), &relogio);
    let id_antes = doc.id_gravacao();
    doc.armazenamento_mut()
        .falhar_depois_de(OperacaoArmazenamento::Gravar, "cozinha-silva.axarq");
    let avisos = doc
        .salvar(&estados[3])
        .expect("a troca valeu, mesmo com erro na resposta do gravar");
    assert!(avisos.is_empty(), "{avisos:?}");
    assert!(doc.protegido());
    assert_ne!(doc.id_gravacao(), id_antes, "a gravação nova é a base");
    let a = pronto(abrir(doc.into_armazenamento(), BASE, &relogio));
    assert!(a.projeto == estados[3], "projeto diferente");
    assert!(sem_ausentes(&a.avisos).is_empty(), "{:?}", a.avisos);
}

#[test]
fn salvar_sem_conseguir_reler_o_axarq_erra_e_nao_protege() {
    let relogio = RelogioFalso::novo();
    let (mut doc, estados) = com_tres_passos(ArmazenamentoMemoria::default(), &relogio);
    let id_antes = doc.id_gravacao();
    doc.armazenamento_mut()
        .falhar_em(OperacaoArmazenamento::Ler, "cozinha-silva.axarq");
    let erro = doc.salvar(&estados[3]).unwrap_err();
    assert!(
        matches!(
            erro,
            Erro::Armazenamento {
                operacao: OperacaoArmazenamento::Ler,
                ..
            }
        ),
        "{erro}"
    );
    assert!(
        !doc.protegido(),
        "não dá para saber o que ficou: sem proteção"
    );
    assert_eq!(
        doc.id_gravacao(),
        id_antes,
        "a base não muda sem confirmação"
    );
}

#[test]
fn abrir_com_diario_alheio_sem_copia_nao_falha_e_nao_sobrescreve() {
    let relogio = RelogioFalso::novo();
    let (doc, estados) = com_tres_passos(ArmazenamentoMemoria::default(), &relogio);
    let outra = doc.exportar(&estados[3]).unwrap();
    let mut arm = doc.into_armazenamento();
    let diario_antes = arm.ler(DIARIO).unwrap().unwrap();
    arm.gravar("cozinha-silva.axarq", &outra).unwrap();
    // A cópia de lado falha (sem espaço): ela lista os nomes antes de gravar.
    arm.falhar_em(OperacaoArmazenamento::Listar, "");

    let mut a = pronto(abrir(arm, BASE, &relogio));
    assert!(a.projeto == estados[3], "o projeto é o do arquivo");
    assert!(!a.documento.protegido());
    assert!(
        a.avisos
            .iter()
            .any(|av| matches!(av, AvisoLocal::SemProtecao { .. })),
        "{:?}",
        a.avisos
    );
    assert_eq!(
        a.documento.armazenamento().ler(DIARIO).unwrap().unwrap(),
        diario_antes,
        "o diário alheio não foi sobrescrito"
    );

    // O próximo registro tenta a cópia de novo (sem a falha agora) e protege o documento.
    let mut p = estados[3].clone();
    a.documento.registrar(&renomear(&mut p, "depois")).unwrap();
    assert!(a.documento.protegido());
    let arm = a.documento.armazenamento();
    let copia = arm
        .listar()
        .unwrap()
        .into_iter()
        .find(|n| n.starts_with("cozinha-silva.recuperacao.outra-gravacao."))
        .expect("a cópia do diário alheio foi feita");
    assert_eq!(arm.ler(&copia).unwrap().unwrap(), diario_antes);
}

/// Com a cópia pendente, um diário que existe mas não pôde ser lido não é "diário ausente": nem o
/// registrar nem o salvar o sobrescrevem.
#[test]
fn leitura_que_falha_com_copia_pendente_nao_sobrescreve_o_diario() {
    let relogio = RelogioFalso::novo();
    let (doc, estados) = com_tres_passos(ArmazenamentoMemoria::default(), &relogio);
    let bytes = doc.exportar(&estados[3]).unwrap();
    let mut arm = doc.into_armazenamento();
    let orfao = arm.ler(DIARIO).unwrap().unwrap();
    arm.apagar(AXARQ).unwrap();
    arm.falhar_em(OperacaoArmazenamento::Listar, "");
    let mut imp =
        DocumentoLocal::importar(arm, BASE, &bytes, relogio_arc(&relogio), Limites::default())
            .unwrap();
    let mut p = estados[3].clone();
    imp.armazenamento_mut()
        .falhar_em(OperacaoArmazenamento::Ler, DIARIO);
    assert!(imp.registrar(&renomear(&mut p, "a")).is_err());
    assert_eq!(imp.armazenamento().ler(DIARIO).unwrap().unwrap(), orfao);
    imp.armazenamento_mut()
        .falhar_em(OperacaoArmazenamento::Ler, DIARIO);
    let avisos = imp.salvar(&p).unwrap();
    assert!(matches!(
        avisos.as_slice(),
        [AvisoLocal::SemProtecao { .. }]
    ));
    assert_eq!(imp.armazenamento().ler(DIARIO).unwrap().unwrap(), orfao);
}

#[test]
fn diario_de_outro_projeto_com_o_mesmo_id_de_gravacao_nunca_e_aplicado() {
    let relogio = RelogioFalso::novo();
    let (doc, estados) = com_tres_passos(ArmazenamentoMemoria::default(), &relogio);
    let id_projeto = doc.id_projeto().to_string();
    let mut arm = doc.into_armazenamento();
    let diario = arm.ler(DIARIO).unwrap().unwrap();
    // Só o id_projeto muda; o id_gravacao é o do arquivo. A soma é refeita, então o cabeçalho
    // lê como se fosse um diário legítimo: só a comparação de projeto o recusa.
    let forjado = reescrever_cabecalho(&diario, &id_projeto, &Uuid::new_v4().to_string());
    arm.gravar(DIARIO, &forjado).unwrap();

    let a = pronto(abrir(arm, BASE, &relogio));
    assert!(
        a.projeto == estados[0],
        "o projeto é o do arquivo, sem os passos"
    );
    let guardado = match sem_ausentes(&a.avisos).as_slice() {
        [AvisoLocal::DiarioDeOutraGravacao { guardado }] => guardado.clone(),
        outros => panic!("avisos inesperados: {outros:?}"),
    };
    assert_eq!(
        a.documento.armazenamento().ler(&guardado).unwrap().unwrap(),
        forjado
    );
}

#[test]
fn diario_de_versao_sem_conversao_e_guardado_e_nao_aplicado() {
    let relogio = RelogioFalso::novo();
    let (doc, estados) = com_tres_passos(ArmazenamentoMemoria::default(), &relogio);
    let mut arm = doc.into_armazenamento();
    let diario = arm.ler(DIARIO).unwrap().unwrap();
    let de_outra = reescrever_cabecalho(
        &diario,
        &format!("\"versao_formato\":{}", modelo::VERSAO_FORMATO),
        "\"versao_formato\":99",
    );
    arm.gravar(DIARIO, &de_outra).unwrap();

    let a = pronto(abrir(arm, BASE, &relogio));
    assert!(a.projeto == estados[0], "projeto diferente");
    let guardado = guardado_de_versao(&a.avisos, 99);
    assert_eq!(
        a.documento.armazenamento().ler(&guardado).unwrap().unwrap(),
        de_outra,
        "guardado intacto"
    );
}

#[test]
fn diario_v3_de_arquivo_importado_e_convertido_aplicado_e_guardado() {
    let relogio = RelogioFalso::novo();
    let exemplo = std::fs::read(dados("exemplo-v3.axarq")).unwrap();
    let diario = std::fs::read(dados("diario-v3.recuperacao")).unwrap();
    let doc = DocumentoLocal::importar(
        ArmazenamentoMemoria::default(),
        BASE,
        &exemplo,
        relogio_arc(&relogio),
        Limites::default(),
    )
    .unwrap();
    let mut arm = doc.into_armazenamento();
    arm.gravar(DIARIO, &diario).unwrap();

    let b = recuperacao(abrir(arm, BASE, &relogio));
    assert_eq!(b.passos(), 2);
    assert!(
        b.avisos()
            .iter()
            .any(|av| matches!(av, AvisoLocal::ArquivoDeVersaoAnterior { arquivo: 3, .. })),
        "{:?}",
        b.avisos()
    );
    let a = b
        .aplicar()
        .unwrap_or_else(|f| panic!("aplicar: {}", f.erro));
    assert_eq!(a.projeto.meta().nome, "Cozinha da Dona Maria (rev. 2)");
    let guardado = guardado_de_versao(&a.avisos, 3);
    assert_eq!(
        a.documento.armazenamento().ler(&guardado).unwrap().unwrap(),
        diario,
        "o diário da versão 3 fica guardado intacto"
    );
    assert!(a.documento.protegido());
}

#[test]
fn arquivo_de_versao_1_importado_abre_com_aviso_e_sem_recuperacao() {
    let relogio = RelogioFalso::novo();
    let bytes = std::fs::read(dados("exemplo-v1.axarq")).unwrap();
    let doc = DocumentoLocal::importar(
        ArmazenamentoMemoria::default(),
        "antigo",
        &bytes,
        relogio_arc(&relogio),
        Limites::default(),
    )
    .unwrap();
    let a = pronto(abrir(doc.into_armazenamento(), "antigo", &relogio));
    assert!(
        a.avisos
            .iter()
            .any(|av| matches!(av, AvisoLocal::ArquivoDeVersaoAnterior { arquivo: 1, .. })),
        "{:?}",
        a.avisos
    );
    assert!(a.documento.protegido());
    assert_eq!(
        a.documento
            .armazenamento()
            .ler("antigo.axarq")
            .unwrap()
            .unwrap(),
        bytes,
        "o arquivo importado não é regravado na abertura"
    );
    // O mesmo projeto que o `Documento` do desktop abre desse arquivo.
    let pasta = PastaTemp::nova("local-v1");
    let caminho = pasta.caminho("antigo.axarq");
    std::fs::write(&caminho, &bytes).unwrap();
    let desktop = aberto(Documento::abrir(&caminho, Configuracao::padrao()).unwrap());
    assert!(a.projeto == desktop.projeto, "projeto diferente do desktop");
}

// ----- Segunda rodada: troca do `.axarq` que não pôde ser confirmada, e diário alheio que
// precisa ser copiado antes de o salvar recriar o diário. -----

const AXARQ: &str = "cozinha-silva.axarq";

#[test]
fn troca_incerta_com_arquivo_novo_adota_a_base_e_oferece_o_passo_depois_da_queda() {
    let relogio = RelogioFalso::novo();
    let (mut doc, estados) = com_tres_passos(ArmazenamentoMemoria::default(), &relogio);
    let id_antes = doc.id_gravacao();
    // O gravar do salvar faz a troca, mas a releitura falha: a troca fica pendente.
    doc.armazenamento_mut()
        .falhar_em(OperacaoArmazenamento::Ler, AXARQ);
    let erro = doc.salvar(&estados[3]).unwrap_err();
    assert!(
        matches!(
            erro,
            Erro::Armazenamento {
                operacao: OperacaoArmazenamento::Ler,
                ..
            }
        ),
        "{erro}"
    );
    assert!(!doc.protegido());

    // A releitura agora é boa: o passo feito depois do salvar é registrado e a pendência resolve
    // para a gravação nova, que passa a ser a base.
    let mut p = estados[3].clone();
    doc.registrar(&renomear(&mut p, "depois"))
        .expect("com a releitura boa, o registrar resolve a troca");
    assert!(doc.protegido());
    assert_ne!(doc.id_gravacao(), id_antes, "a gravação nova é a base");

    // Queda: reabrir oferece o passo feito depois do salvar, sobre o projeto gravado.
    let b = recuperacao(abrir(doc.into_armazenamento(), BASE, &relogio));
    assert_eq!(b.passos(), 1, "só o passo feito depois do salvar");
    let a = b
        .aplicar()
        .unwrap_or_else(|f| panic!("aplicar: {}", f.erro));
    assert!(a.projeto == p, "o passo depois do salvar é oferecido");
}

#[test]
fn troca_incerta_com_arquivo_antigo_segue_com_a_base_antiga() {
    let relogio = RelogioFalso::novo();
    let (mut doc, estados) = com_tres_passos(ArmazenamentoMemoria::default(), &relogio);
    let id_antes = doc.id_gravacao();
    let antigo = doc.armazenamento().ler(AXARQ).unwrap().unwrap();
    doc.armazenamento_mut()
        .falhar_em(OperacaoArmazenamento::Ler, AXARQ);
    assert!(doc.salvar(&estados[3]).is_err());
    // Simula o gravar que não chegou: o arquivo continua o antigo.
    doc.armazenamento_mut().gravar(AXARQ, &antigo).unwrap();

    let mut p = estados[3].clone();
    doc.registrar(&renomear(&mut p, "depois"))
        .expect("a releitura mostra a gravação antiga e a base continua a mesma");
    assert!(doc.protegido());
    assert_eq!(doc.id_gravacao(), id_antes, "a base continua a antiga");

    // O diário tem todos os passos desde a base antiga, e é ele que a abertura oferece.
    let b = recuperacao(abrir(doc.into_armazenamento(), BASE, &relogio));
    assert_eq!(b.passos(), 4, "os três passos e o feito depois do salvar");
    let a = b
        .aplicar()
        .unwrap_or_else(|f| panic!("aplicar: {}", f.erro));
    assert!(a.projeto == p, "projeto diferente");
}

#[test]
fn troca_incerta_que_segue_incerta_devolve_erro_e_o_salvar_seguinte_resolve() {
    let relogio = RelogioFalso::novo();
    let (mut doc, estados) = com_tres_passos(ArmazenamentoMemoria::default(), &relogio);
    doc.armazenamento_mut()
        .falhar_em(OperacaoArmazenamento::Ler, AXARQ);
    assert!(doc.salvar(&estados[3]).is_err());

    // A releitura continua falhando no registrar: o passo fica aplicado, mas não protegido.
    doc.armazenamento_mut()
        .falhar_em(OperacaoArmazenamento::Ler, AXARQ);
    let mut p = estados[3].clone();
    let erro = doc.registrar(&renomear(&mut p, "depois")).unwrap_err();
    assert!(
        matches!(
            erro,
            Erro::Armazenamento {
                operacao: OperacaoArmazenamento::Ler,
                ..
            }
        ),
        "{erro}"
    );
    assert!(!doc.protegido(), "com a troca incerta, nada é protegido");

    // O salvar seguinte grava de novo e confere: o projeto com o passo fica gravado.
    let avisos = doc.salvar(&p).expect("sem falha, o salvar resolve");
    assert!(avisos.is_empty(), "{avisos:?}");
    assert!(doc.protegido());
    let a = pronto(abrir(doc.into_armazenamento(), BASE, &relogio));
    assert!(a.projeto == p, "o projeto gravado tem o passo");
    assert!(sem_ausentes(&a.avisos).is_empty(), "{:?}", a.avisos);
}

#[test]
fn salvar_nao_sobrescreve_diario_alheio_que_nao_pode_ser_copiado() {
    let relogio = RelogioFalso::novo();
    let (doc, estados) = com_tres_passos(ArmazenamentoMemoria::default(), &relogio);
    let outra = doc.exportar(&estados[3]).unwrap();
    let mut arm = doc.into_armazenamento();
    let diario_antes = arm.ler(DIARIO).unwrap().unwrap();
    arm.gravar(AXARQ, &outra).unwrap();
    // A cópia de lado da abertura falha: o diário alheio fica no lugar, sem proteção.
    arm.falhar_em(OperacaoArmazenamento::Listar, "");
    let mut a = pronto(abrir(arm, BASE, &relogio));
    assert!(!a.documento.protegido());

    // O salvar troca a base, mas a cópia do diário alheio falha de novo: ele não é recriado.
    a.documento
        .armazenamento_mut()
        .falhar_em(OperacaoArmazenamento::Listar, "");
    let avisos = a
        .documento
        .salvar(&estados[3])
        .expect("o arquivo novo já vale");
    assert!(
        matches!(avisos.as_slice(), [AvisoLocal::SemProtecao { .. }]),
        "{avisos:?}"
    );
    assert!(!a.documento.protegido());
    assert_eq!(
        a.documento.armazenamento().ler(DIARIO).unwrap().unwrap(),
        diario_antes,
        "o diário alheio não foi sobrescrito"
    );

    // Sem a falha, o salvar seguinte copia o diário alheio antes de recriar o diário.
    let avisos = a.documento.salvar(&estados[3]).unwrap();
    assert!(avisos.is_empty(), "{avisos:?}");
    assert!(a.documento.protegido());
    let arm = a.documento.armazenamento();
    let copia = arm
        .listar()
        .unwrap()
        .into_iter()
        .find(|n| n.starts_with("cozinha-silva.recuperacao.outra-gravacao."))
        .expect("a cópia do diário alheio foi feita");
    assert_eq!(arm.ler(&copia).unwrap().unwrap(), diario_antes);
}

/// M3: um diário que sobrou sem o `.axarq` (a gravação se perdeu) é de trabalho que ainda não
/// foi recuperado. `novo` guarda esse diário de lado antes de criar o diário novo.
#[test]
fn novo_com_diario_orfao_guarda_o_diario_antes_de_criar_o_arquivo() {
    let relogio = RelogioFalso::novo();
    let (doc, _) = com_tres_passos(ArmazenamentoMemoria::default(), &relogio);
    let mut arm = doc.into_armazenamento();
    let orfao = arm.ler(DIARIO).unwrap().unwrap();
    arm.apagar(AXARQ).unwrap();

    let novo = DocumentoLocal::novo(arm, BASE, &projeto_completo(), relogio_arc(&relogio))
        .expect("o arquivo novo é criado");
    assert!(novo.protegido());
    let arm = novo.into_armazenamento();
    let copia = arm
        .listar()
        .unwrap()
        .into_iter()
        .find(|n| n.starts_with("cozinha-silva.recuperacao.orfao."))
        .expect("o diário órfão foi guardado de lado");
    assert_eq!(arm.ler(&copia).unwrap().unwrap(), orfao);
    assert!(arm.ler(AXARQ).unwrap().is_some());
}

/// M3, falha injetada: se o diário órfão não pode ser guardado de lado, `importar` não o
/// sobrescreve. O próximo registro tenta a cópia de novo e só então protege o documento.
#[test]
fn importar_com_diario_orfao_sem_copia_nao_sobrescreve_ate_copiar() {
    let relogio = RelogioFalso::novo();
    let (doc, estados) = com_tres_passos(ArmazenamentoMemoria::default(), &relogio);
    let bytes = doc.exportar(&estados[3]).unwrap();
    let mut arm = doc.into_armazenamento();
    let orfao = arm.ler(DIARIO).unwrap().unwrap();
    arm.apagar(AXARQ).unwrap();
    arm.falhar_em(OperacaoArmazenamento::Listar, "");

    let mut imp =
        DocumentoLocal::importar(arm, BASE, &bytes, relogio_arc(&relogio), Limites::default())
            .expect("o arquivo importado é gravado");
    assert!(!imp.protegido());
    assert_eq!(
        imp.armazenamento().ler(DIARIO).unwrap().unwrap(),
        orfao,
        "o diário órfão não foi sobrescrito"
    );

    let mut p = estados[3].clone();
    imp.registrar(&renomear(&mut p, "depois")).unwrap();
    assert!(imp.protegido());
    let arm = imp.armazenamento();
    let copia = arm
        .listar()
        .unwrap()
        .into_iter()
        .find(|n| n.starts_with("cozinha-silva.recuperacao.orfao."))
        .expect("a cópia do diário órfão foi feita");
    assert_eq!(arm.ler(&copia).unwrap().unwrap(), orfao);
}

/// MEN-1: a primeira leitura do diário de um `novo` falha, sem diário nenhum no lugar. Sem saber
/// se havia trabalho, a criação trata como se houvesse, mas não há diário para copiar: a
/// pendência de copiar não pode durar (antes, todo registro falhava e o documento ficava sem
/// diário).
#[test]
fn novo_com_leitura_do_diario_que_falha_nao_deixa_o_documento_sem_diario() {
    let relogio = RelogioFalso::novo();
    let mut arm = ArmazenamentoMemoria::default();
    arm.falhar_em(OperacaoArmazenamento::Ler, DIARIO);
    let mut novo = DocumentoLocal::novo(arm, BASE, &projeto_completo(), relogio_arc(&relogio))
        .expect("o arquivo novo é criado");
    // Sem diário para copiar, a pendência sai e o diário novo é recriado na própria criação.
    assert!(novo.protegido(), "o diário novo já está protegido");

    let mut p = projeto_completo();
    for nome in ["um", "dois", "tres"] {
        novo.registrar(&renomear(&mut p, nome))
            .expect("o registro segue");
    }
    assert!(novo.protegido());
    assert!(
        novo.armazenamento().ler(DIARIO).unwrap().is_some(),
        "o diário foi gravado"
    );

    let avisos = novo.salvar(&p).expect("salvar");
    assert!(avisos.is_empty(), "{avisos:?}");
    novo.registrar(&renomear(&mut p, "quatro"))
        .expect("o registro segue");
    assert!(novo.protegido());
    let arm = novo.into_armazenamento();
    assert!(
        !arm.listar()
            .unwrap()
            .iter()
            .any(|n| n.contains(".recuperacao.orfao.")),
        "não havia diário para guardar de lado"
    );
}

/// M3: diário que só tem o cabeçalho (sem passo nem linha estragada) não tem o que recuperar e
/// é substituído direto, sem cópia.
#[test]
fn novo_com_diario_so_de_cabecalho_substitui_sem_copia() {
    let relogio = RelogioFalso::novo();
    let doc = DocumentoLocal::novo(
        ArmazenamentoMemoria::default(),
        BASE,
        &projeto_completo(),
        relogio_arc(&relogio),
    )
    .unwrap();
    let mut arm = doc.into_armazenamento();
    arm.apagar(AXARQ).unwrap();

    let novo = DocumentoLocal::novo(arm, BASE, &projeto_completo(), relogio_arc(&relogio)).unwrap();
    assert!(novo.protegido());
    let arm = novo.into_armazenamento();
    assert!(
        !arm.listar()
            .unwrap()
            .iter()
            .any(|n| n.contains(".recuperacao.orfao.")),
        "sem passos não há cópia"
    );
}
