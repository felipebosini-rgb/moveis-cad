//! R1, recuperação: a desinstalação elevada que morre no meio deixa o `manutencao.exe` numa pasta
//! `.desinstalador-<hex>` irmã da instalação (`processo::mover_imagem`). `recuperar_desinstalador_esquecido`
//! devolve o executável à instalação (caso A: a instalação ainda existe) ou apaga o que sobrou
//! (caso B: a instalação já saiu). Nada que não seja do desinstalador é tocado. Só age na marca
//! `Axiordos`, e nunca com diário pendente: quem recupera antes é `transacao::recuperar_se_preciso`.

mod comum;

use std::fs;
use std::path::{Path, PathBuf};

use comum::{COPIA, Cenario, pacote_v1};
use instalador::Codigo;
use instalador::diario::{Trava, caminho_do_diario};
use instalador::pacote::NOME_INSTALADOR;
use instalador::processo::{
    Imagem, PREFIXO_PASTA_DO_DESINSTALADOR, mover_imagem, recuperar_desinstalador_esquecido,
};
use instalador::transacao::{Injecao, recuperar_se_preciso};

/// O maior número de passos testado: um teto de segurança, o laço para antes disso.
const MAX_PASSOS: usize = 400;

/// A marca `Axiordos`: a pasta do programa fica em `Axiordos\Arq`, como na instalação padrão.
fn cenario_na_marca() -> Cenario {
    let mut c = Cenario::novo();
    c.pasta = c
        .pasta
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("Axiordos")
        .join("Arq");
    c
}

/// Uma instalação pronta na marca `Axiordos`, com a versão 0.1.0.
fn instalado_na_marca() -> Cenario {
    let c = cenario_na_marca();
    c.instalar(&pacote_v1(), Injecao::default())
        .expect("instalação de teste");
    c
}

/// A pasta de cima da instalação (a marca).
fn marca_de(c: &Cenario) -> PathBuf {
    c.pasta.parent().unwrap().to_path_buf()
}

/// Os nomes das pastas `.desinstalador-` que ainda estão na marca (vazio se a marca saiu).
fn orfas_na(marca: &Path) -> Vec<String> {
    let Ok(entradas) = fs::read_dir(marca) else {
        return Vec::new();
    };
    entradas
        .filter_map(Result::ok)
        .map(|entrada| entrada.file_name().to_string_lossy().into_owned())
        .filter(|nome| nome.starts_with(PREFIXO_PASTA_DO_DESINSTALADOR))
        .collect()
}

/// Move o `manutencao.exe` do cenário para `marca\.desinstalador-<semente>`, como a janela faz no
/// começo da desinstalação. Devolve a pasta privada.
fn mover(c: &Cenario, semente: &str) -> PathBuf {
    let mut imagem = Imagem::nova(c.caminho(NOME_INSTALADOR));
    let privada = marca_de(c).join(format!("{PREFIXO_PASTA_DO_DESINSTALADOR}{semente}"));
    mover_imagem(&mut imagem, &privada).unwrap();
    assert!(!c.existe(NOME_INSTALADOR));
    privada
}

fn morte_depois_de(n: usize) -> Injecao {
    Injecao {
        morrer_no_passo: Some(n),
        ..Default::default()
    }
}

/// Morte em cada passo da desinstalação elevada, com o `manutencao.exe` já movido para a pasta
/// privada. Depois, o que o processo novo faz ao abrir: primeiro o diário (`recuperar_se_preciso`),
/// depois o desinstalador esquecido. Em todo passo, e no fim:
/// - se a instalação existe, o `manutencao.exe` está na pasta;
/// - se a instalação não existe, não sobra órfã na marca.
///
/// A ordem importa: sem o diário antes, a órfã é apagada, e o desfazer repõe a instalação sem o
/// desinstalador.
#[test]
fn morte_em_cada_passo_com_o_manutencao_movido_se_recupera_na_ordem_certa() {
    for n in 1..=MAX_PASSOS {
        let c = instalado_na_marca();
        mover(&c, "0000000000000010");
        let marca = marca_de(&c);

        let resultado = c.desinstalar(false, morte_depois_de(n));
        let terminou = resultado.is_ok();
        if let Err(erro) = &resultado {
            assert_eq!(erro.codigo, Codigo::MorteSimulada, "passo {n}: {erro}");
        }

        recuperar_se_preciso(&c.pasta)
            .unwrap_or_else(|erro| panic!("passo {n}: o diário não recuperou: {erro}"));
        assert!(
            !caminho_do_diario(&c.pasta).exists(),
            "passo {n}: o diário saiu"
        );
        let avisos = recuperar_desinstalador_esquecido(&c.pasta, None);
        assert!(avisos.is_empty(), "passo {n}: {avisos:?}");

        if c.existe("instalacao.json") {
            assert!(
                c.existe(NOME_INSTALADOR),
                "passo {n}: a instalação ficou sem o desinstalador"
            );
        } else {
            assert!(
                orfas_na(&marca).is_empty(),
                "passo {n}: sobrou órfã sem instalação: {:?}",
                orfas_na(&marca)
            );
        }
        if terminou {
            assert!(n > 5, "a desinstalação tem poucos passos ({n})");
            return;
        }
    }
    panic!("a desinstalação não terminou em {MAX_PASSOS} passos");
}

/// Com o diário ainda no disco (morte antes de qualquer recuperação), a recuperação do desinstalador
/// não mexe em nada: a órfã fica, a instalação fica como está, e o diário fica para quem o
/// recupera. Vale em todo passo, inclusive os que já tiraram o `instalacao.json` (a janela em que a
/// órfã seria apagada no caso B).
#[test]
fn com_diario_presente_a_recuperacao_do_desinstalador_nao_mexe_em_nada() {
    for n in 1..=MAX_PASSOS {
        let c = instalado_na_marca();
        let privada = mover(&c, "0000000000000011");
        let marca = marca_de(&c);

        let Err(erro) = c.desinstalar(false, morte_depois_de(n)) else {
            assert!(n > 5, "a desinstalação terminou cedo demais ({n})");
            return;
        };
        assert_eq!(erro.codigo, Codigo::MorteSimulada, "passo {n}: {erro}");
        assert!(
            caminho_do_diario(&c.pasta).exists(),
            "passo {n}: a morte deixa o diário"
        );

        let antes = (
            c.existe("instalacao.json"),
            c.existe(NOME_INSTALADOR),
            orfas_na(&marca),
        );
        let avisos = recuperar_desinstalador_esquecido(&c.pasta, None);
        assert_eq!(avisos.len(), 1, "passo {n}: {avisos:?}");
        assert!(
            avisos[0].contains("diário"),
            "passo {n}: o aviso devia dizer do diário: {avisos:?}"
        );
        let depois = (
            c.existe("instalacao.json"),
            c.existe(NOME_INSTALADOR),
            orfas_na(&marca),
        );
        assert_eq!(depois, antes, "passo {n}: mexeu com diário pendente");
        assert!(
            privada.join(NOME_INSTALADOR).is_file(),
            "passo {n}: a órfã fica"
        );
        assert!(
            caminho_do_diario(&c.pasta).exists(),
            "passo {n}: o diário fica"
        );
    }
    panic!("a desinstalação não terminou em {MAX_PASSOS} passos");
}

/// Caso A: a instalação está de pé e o `manutencao.exe` saiu (a queda foi antes do fim). A
/// recuperação devolve o executável com o mesmo conteúdo, sem avisos, e a órfã sai. Depois disso, a
/// desinstalação normal funciona.
#[test]
fn caso_a_devolve_o_manutencao_e_a_desinstalacao_normal_funciona() {
    let c = instalado_na_marca();
    c.colocar_arquivos_do_usuario();
    let antes = fs::read(c.caminho(NOME_INSTALADOR)).unwrap();
    let privada = mover(&c, "0000000000000001");

    let avisos = recuperar_desinstalador_esquecido(&c.pasta, None);
    assert!(avisos.is_empty(), "{avisos:?}");
    assert_eq!(fs::read(c.caminho(NOME_INSTALADOR)).unwrap(), antes);
    assert!(!privada.exists(), "a órfã saiu");
    assert!(c.existe("instalacao.json"));

    c.desinstalar(true, Injecao::default())
        .expect("desinstalação normal depois da recuperação");
    assert!(!c.existe("instalacao.json"));
    assert!(!privada.exists());
    c.conferir_arquivos_do_usuario();
}

/// Caso A com a cópia da órfã adulterada: ela não confere com o registro, então não volta e nenhuma
/// pasta é apagada (pode ser a única cópia do desinstalador). Há um aviso.
#[test]
fn caso_a_com_copia_adulterada_nao_devolve_nem_apaga() {
    let c = instalado_na_marca();
    c.colocar_arquivos_do_usuario();
    let privada = mover(&c, "0000000000000002");
    fs::write(privada.join(NOME_INSTALADOR), "adulterado").unwrap();

    let avisos = recuperar_desinstalador_esquecido(&c.pasta, None);
    assert_eq!(avisos.len(), 1, "{avisos:?}");
    assert!(!c.existe(NOME_INSTALADOR), "nada volta à instalação");
    assert_eq!(
        fs::read_to_string(privada.join(NOME_INSTALADOR)).unwrap(),
        "adulterado",
        "a órfã fica como está"
    );
    assert!(c.existe("instalacao.json"));
    c.conferir_arquivos_do_usuario();
}

/// Caso B: a desinstalação terminou (o registro saiu) e a cópia ficou para trás. A recuperação apaga
/// a órfã, e a marca `Axiordos`, que ficou vazia, sai junto.
#[test]
fn caso_b_apaga_a_orfa_e_tira_a_marca_vazia() {
    let c = instalado_na_marca();
    let marca = marca_de(&c);
    let privada = mover(&c, "0000000000000003");
    c.desinstalar(false, Injecao::default())
        .expect("desinstalação com sucesso");
    assert!(privada.join(NOME_INSTALADOR).is_file(), "a cópia ficou");
    assert!(marca.is_dir(), "a marca ainda tem a órfã");

    let avisos = recuperar_desinstalador_esquecido(&c.pasta, None);
    assert!(avisos.is_empty(), "{avisos:?}");
    assert!(!privada.exists(), "a órfã saiu");
    assert!(!marca.exists(), "a marca Axiordos ficou vazia e saiu");
}

/// Fora da marca `Axiordos` nada é tocado: a órfã fica, e a pasta de cima (que não se chama
/// `Axiordos`) também.
#[test]
fn caso_b_fora_da_marca_nao_toca_em_nada() {
    let c = Cenario::instalado();
    let marca = marca_de(&c);
    let privada = mover(&c, "0000000000000004");
    c.desinstalar(false, Injecao::default())
        .expect("desinstalação com sucesso");

    let avisos = recuperar_desinstalador_esquecido(&c.pasta, None);
    assert!(avisos.is_empty(), "{avisos:?}");
    assert!(
        privada.join(NOME_INSTALADOR).is_file(),
        "a órfã fica fora da marca"
    );
    assert!(marca.is_dir(), "a pasta de cima não é a marca e fica");
}

/// `pasta` com `.` no fim tem a mesma pasta de cima que `pasta` sem o ponto: fora da marca, nada é
/// tocado, nem a órfã nem a pasta de cima.
#[test]
fn pasta_terminando_em_ponto_nao_toca_na_pasta_de_cima() {
    let c = Cenario::instalado();
    let privada = mover(&c, "0000000000000012");
    let marca = marca_de(&c);

    let avisos = recuperar_desinstalador_esquecido(&c.pasta.join("."), None);
    assert!(avisos.is_empty(), "{avisos:?}");
    assert!(privada.join(NOME_INSTALADOR).is_file(), "a órfã fica");
    assert!(!c.existe(NOME_INSTALADOR), "nada volta à instalação");
    assert!(marca.is_dir(), "a pasta de cima fica");
}

/// O nome da marca não diferencia maiúsculas: `AXIORDOS` é a marca, e a órfã sai como no caso B.
#[test]
fn marca_com_outras_maiusculas_tambem_e_a_marca() {
    let mut c = Cenario::novo();
    c.pasta = c
        .pasta
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("AXIORDOS")
        .join("Arq");
    c.instalar(&pacote_v1(), Injecao::default())
        .expect("instalação de teste");
    let privada = mover(&c, "0000000000000017");
    c.desinstalar(false, Injecao::default())
        .expect("desinstalação com sucesso");

    let avisos = recuperar_desinstalador_esquecido(&c.pasta, None);
    assert!(avisos.is_empty(), "{avisos:?}");
    assert!(!privada.exists(), "a órfã saiu");
}

/// A pasta privada do próprio processo nunca é tocada: no caso A ela não volta à instalação (e o
/// aviso diz que não há cópia), e no caso B ela não é apagada.
#[test]
fn a_propria_pasta_nunca_e_tocada() {
    let c = instalado_na_marca();
    let privada = mover(&c, "0000000000000005");

    let avisos = recuperar_desinstalador_esquecido(&c.pasta, Some(&privada));
    assert_eq!(avisos.len(), 1, "{avisos:?}");
    assert!(!c.existe(NOME_INSTALADOR), "a própria cópia não volta");
    assert_eq!(
        fs::read_to_string(privada.join(NOME_INSTALADOR)).unwrap(),
        COPIA
    );

    c.desinstalar(false, Injecao::default())
        .expect("desinstalação com sucesso");
    let avisos = recuperar_desinstalador_esquecido(&c.pasta, Some(&privada));
    assert!(avisos.is_empty(), "{avisos:?}");
    assert!(
        privada.join(NOME_INSTALADOR).is_file(),
        "no caso B a própria cópia também fica"
    );
}

/// Duas órfãs no caso A: volta a que confere com o registro, mesmo sendo a segunda pela ordem, e a
/// outra (que não confere) é apagada junto.
#[test]
fn duas_orfas_no_caso_a_volta_a_que_confere_e_apaga_a_outra() {
    let c = instalado_na_marca();
    let privada = mover(&c, "0000000000000007");
    let outra = marca_de(&c).join(".desinstalador-0000000000000006");
    fs::create_dir_all(&outra).unwrap();
    fs::write(outra.join(NOME_INSTALADOR), "outra versão").unwrap();

    let avisos = recuperar_desinstalador_esquecido(&c.pasta, None);
    assert!(avisos.is_empty(), "{avisos:?}");
    assert_eq!(c.texto(NOME_INSTALADOR), COPIA, "volta a cópia que confere");
    assert!(!privada.exists(), "a que voltou saiu da marca");
    assert!(!outra.exists(), "a outra órfã é apagada");
}

/// Com a trava da pasta tomada por outra operação, nada muda: nada volta, nada é apagado, e há um
/// aviso. Quando a trava é solta, a recuperação funciona.
#[test]
fn trava_tomada_por_outra_operacao_nao_deixa_mexer() {
    let c = instalado_na_marca();
    let privada = mover(&c, "0000000000000008");

    let trava = Trava::tomar(&c.pasta).expect("trava de teste");
    let avisos = recuperar_desinstalador_esquecido(&c.pasta, None);
    assert_eq!(avisos.len(), 1, "{avisos:?}");
    assert!(
        !c.existe(NOME_INSTALADOR),
        "nada volta com a trava de outro"
    );
    assert!(privada.join(NOME_INSTALADOR).is_file(), "a órfã fica");

    drop(trava);
    let avisos = recuperar_desinstalador_esquecido(&c.pasta, None);
    assert!(avisos.is_empty(), "{avisos:?}");
    assert_eq!(c.texto(NOME_INSTALADOR), COPIA);
    assert!(!privada.exists());
}

/// Uma pasta `.desinstalador-` que é link não é seguida nem apagada, mesmo que o alvo tenha um
/// `manutencao.exe` que confere com o registro. Caso A, sem outra cópia.
#[cfg(unix)]
#[test]
fn orfa_que_e_link_nao_e_seguida_nem_apagada_no_caso_a() {
    use std::os::unix::fs::symlink;

    let c = instalado_na_marca();
    fs::remove_file(c.caminho(NOME_INSTALADOR)).unwrap();
    let alvo = c.raiz.path().join("alvo");
    fs::create_dir_all(&alvo).unwrap();
    fs::write(alvo.join(NOME_INSTALADOR), COPIA).unwrap();
    let link = marca_de(&c).join(".desinstalador-0000000000000009");
    symlink(&alvo, &link).unwrap();

    let avisos = recuperar_desinstalador_esquecido(&c.pasta, None);
    assert_eq!(avisos.len(), 1, "{avisos:?}");
    assert!(!c.existe(NOME_INSTALADOR), "o link não é seguido");
    assert!(
        fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(
        fs::read_to_string(alvo.join(NOME_INSTALADOR)).unwrap(),
        COPIA
    );
}

/// Uma pasta `.desinstalador-` que é link não é apagada no caso B, e o alvo fica intacto.
#[cfg(unix)]
#[test]
fn orfa_que_e_link_nao_e_apagada_no_caso_b() {
    use std::os::unix::fs::symlink;

    let c = instalado_na_marca();
    c.desinstalar(false, Injecao::default())
        .expect("desinstalação com sucesso");
    // A desinstalação já tirou a marca (ficou vazia): ela volta para receber o link.
    fs::create_dir_all(marca_de(&c)).unwrap();
    let alvo = c.raiz.path().join("alvo");
    fs::create_dir_all(&alvo).unwrap();
    fs::write(alvo.join(NOME_INSTALADOR), COPIA).unwrap();
    let link = marca_de(&c).join(".desinstalador-000000000000000a");
    symlink(&alvo, &link).unwrap();

    let avisos = recuperar_desinstalador_esquecido(&c.pasta, None);
    assert!(avisos.is_empty(), "{avisos:?}");
    assert!(
        fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(
        fs::read_to_string(alvo.join(NOME_INSTALADOR)).unwrap(),
        COPIA
    );
}

/// O `manutencao.exe` dentro da órfã que é link não conta como órfã: no caso B a pasta e o link
/// ficam, e o alvo do link fica intacto.
#[cfg(unix)]
#[test]
fn exe_da_orfa_que_e_link_nao_conta_e_nao_e_apagado() {
    use std::os::unix::fs::symlink;

    let c = instalado_na_marca();
    let privada = marca_de(&c).join(format!("{PREFIXO_PASTA_DO_DESINSTALADOR}0000000000000013"));
    fs::create_dir_all(&privada).unwrap();
    let alvo = c.raiz.path().join("alvo.exe");
    fs::write(&alvo, COPIA).unwrap();
    symlink(&alvo, privada.join(NOME_INSTALADOR)).unwrap();
    c.desinstalar(false, Injecao::default())
        .expect("desinstalação com sucesso");

    let avisos = recuperar_desinstalador_esquecido(&c.pasta, None);
    assert!(avisos.is_empty(), "{avisos:?}");
    assert!(
        fs::symlink_metadata(privada.join(NOME_INSTALADOR))
            .unwrap()
            .file_type()
            .is_symlink(),
        "o link fica"
    );
    assert_eq!(fs::read_to_string(&alvo).unwrap(), COPIA);
    assert!(privada.is_dir(), "a pasta com o link fica");
}

/// Marca que é link: a recuperação não mexe em nada, e a órfã (dentro da marca de verdade) fica.
#[cfg(unix)]
#[test]
fn marca_que_e_link_nao_e_mexida() {
    use std::os::unix::fs::symlink;

    let c = instalado_na_marca();
    mover(&c, "0000000000000014");
    let marca = marca_de(&c);
    let real = c.raiz.path().join("marca_de_verdade");
    fs::rename(&marca, &real).unwrap();
    symlink(&real, &marca).unwrap();

    let avisos = recuperar_desinstalador_esquecido(&c.pasta, None);
    assert!(avisos.is_empty(), "{avisos:?}");
    assert!(
        real.join(".desinstalador-0000000000000014")
            .join(NOME_INSTALADOR)
            .is_file(),
        "a órfã fica"
    );
    assert!(!c.existe(NOME_INSTALADOR), "nada volta à instalação");
}

/// Pasta da instalação que é link: a recuperação não mexe, a órfã fica, e nada volta pelo link.
#[cfg(unix)]
#[test]
fn pasta_que_e_link_nao_e_mexida() {
    use std::os::unix::fs::symlink;

    let c = instalado_na_marca();
    let privada = mover(&c, "0000000000000015");
    let de_verdade = c.raiz.path().join("arq_de_verdade");
    fs::rename(&c.pasta, &de_verdade).unwrap();
    symlink(&de_verdade, &c.pasta).unwrap();

    let avisos = recuperar_desinstalador_esquecido(&c.pasta, None);
    assert_eq!(avisos.len(), 1, "{avisos:?}");
    assert!(privada.join(NOME_INSTALADOR).is_file(), "a órfã fica");
    assert!(
        !de_verdade.join(NOME_INSTALADOR).exists(),
        "nada volta pelo link"
    );
}

/// Órfã com um arquivo extra além do executável (caso B): o executável sai, e o arquivo extra e a
/// pasta ficam, com um aviso.
#[test]
fn orfa_com_arquivo_extra_perde_so_o_executavel() {
    let c = instalado_na_marca();
    let privada = mover(&c, "0000000000000016");
    c.desinstalar(false, Injecao::default())
        .expect("desinstalação com sucesso");
    fs::write(privada.join("extra.txt"), "do usuário").unwrap();

    let avisos = recuperar_desinstalador_esquecido(&c.pasta, None);
    assert_eq!(avisos.len(), 1, "{avisos:?}");
    assert!(!privada.join(NOME_INSTALADOR).exists(), "o executável sai");
    assert_eq!(
        fs::read_to_string(privada.join("extra.txt")).unwrap(),
        "do usuário"
    );
    assert!(privada.is_dir(), "a pasta fica com o arquivo extra");
    assert!(marca_de(&c).is_dir(), "a marca fica com a pasta");
}
