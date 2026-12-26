//! A licença e o aviso da `rvt` que vão com o programa são os da versão que ele usa.

#[test]
fn a_copia_da_licenca_e_da_versao_que_o_programa_usa() {
    let lock = include_str!("../../../Cargo.lock").replace('\r', "");
    let versao = lock
        .split("[[package]]")
        .find(|p| p.contains("\nname = \"rvt\"\n"))
        .and_then(|p| p.split("version = \"").nth(1)?.split('"').next())
        .expect("a rvt no Cargo.lock");
    let origem = include_str!("../licencas/LEIA-ME.md");
    assert!(
        origem.contains(&format!("`rvt` {versao}, byte a byte")),
        "a rvt está na {versao}: copie de novo o LICENSE e o NOTICE dela para `licencas/`"
    );
    assert!(leitor_rvt::AVISO_DA_RVT.contains("Copyright 2026 Griffin Long"));
    assert!(include_str!("../licencas/LICENSE-rvt.txt").contains("Version 2.0, January 2004"));
}
