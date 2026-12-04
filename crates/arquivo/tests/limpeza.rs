//! Limpeza de órfãos ao abrir (observação 18 da revisão final): o que uma queda largou há mais
//! de um dia sai; o que é recente, de outro projeto, ou de uma sessão viva, fica.

mod comum;

use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use arquivo::*;
use comum::*;
use modelo::{Projeto, Uuid};

const HEX_A: &str = "0123456789abcdef0123456789abcdef";
const HEX_B: &str = "fedcba9876543210fedcba9876543210";

fn envelhecer(caminho: &Path, dias: u64) {
    let antes = SystemTime::now() - Duration::from_secs(dias * 86_400);
    fs::File::options()
        .write(true)
        .open(caminho)
        .unwrap()
        .set_modified(antes)
        .unwrap();
}

/// Configuração com o relógio do sistema (a data de modificação dos arquivos vem dele).
fn cfg_sistema(relogio: &RelogioFalso) -> Configuracao {
    let mut cfg = configuracao(relogio);
    cfg.relogio = Arc::new(RelogioSistema);
    cfg
}

fn preparar(nome: &str) -> (PastaTemp, Configuracao) {
    let pasta = PastaTemp::nova(nome);
    let relogio = RelogioFalso::novo();
    criar_arquivo(
        &pasta.caminho("obra.axarq"),
        &Projeto::novo("Original"),
        configuracao(&relogio),
    );
    (pasta, cfg_sistema(&relogio))
}

fn abrir_e_fechar(pasta: &PastaTemp, cfg: Configuracao) {
    let a = aberto(Documento::abrir(&pasta.caminho("obra.axarq"), cfg).unwrap());
    a.documento.fechar().unwrap();
}

#[test]
fn temporarios_da_trava_largados_por_queda_sao_limpos() {
    let (pasta, cfg) = preparar("limpa-trava");
    let velhos: Vec<_> = ["tmp", "antiga", "sonda"]
        .iter()
        .map(|ext| pasta.caminho(&format!("obra.axarq.trava.{HEX_A}.{ext}")))
        .collect();
    let ficam = [
        pasta.caminho(&format!("obra.axarq.trava.{HEX_B}.antiga")), // recente: tomada em curso
        pasta.caminho(&format!("outra.axarq.trava.{HEX_A}.antiga")), // de outro projeto
        pasta.caminho(&format!("obra.axarq.trava.{HEX_A}.outra")),  // não é temporário nosso
    ];
    for v in &velhos {
        fs::write(v, b"x").unwrap();
        envelhecer(v, 2);
    }
    for f in &ficam {
        fs::write(f, b"x").unwrap();
    }
    envelhecer(&ficam[1], 2);
    envelhecer(&ficam[2], 2);
    abrir_e_fechar(&pasta, cfg);
    for v in &velhos {
        assert!(!v.exists(), "{v:?}: {:?}", pasta.listar());
    }
    for f in &ficam {
        assert!(f.exists(), "{f:?}");
    }
}

#[test]
fn arquivo_de_vida_morto_com_mais_de_um_dia_e_limpo_mas_o_de_sessao_viva_fica() {
    let (pasta, cfg) = preparar("limpa-vida");
    let caminho = pasta.caminho("obra.axarq");
    let vida = |n: u128| caminho_da_vida(&caminho, Uuid::from_u128(n));
    let morto_velho = vida(1);
    let morto_recente = vida(2);
    let vivo_velho = vida(3);
    let de_outro_projeto = caminho_da_vida(&pasta.caminho("outra.axarq"), Uuid::from_u128(4));
    for f in [&morto_velho, &morto_recente, &vivo_velho, &de_outro_projeto] {
        fs::write(f, b"").unwrap();
    }
    for f in [&morto_velho, &vivo_velho, &de_outro_projeto] {
        envelhecer(f, 2);
    }
    // Uma sessão viva (outro processo, no teste um descritor aberto) segura o bloqueio.
    let segura = fs::File::open(&vivo_velho).unwrap();
    segura.try_lock().unwrap();

    abrir_e_fechar(&pasta, cfg);
    assert!(!morto_velho.exists(), "{:?}", pasta.listar());
    assert!(
        morto_recente.exists(),
        "recente: pode ser de uma sessão em início"
    );
    assert!(vivo_velho.exists(), "bloqueio ocupado: a sessão vive");
    assert!(de_outro_projeto.exists());
    drop(segura);
}

#[test]
fn temporario_dentro_da_pasta_de_recursos_da_recuperacao_e_limpo() {
    let (pasta, cfg) = preparar("limpa-recursos");
    let recursos = pasta.caminho("obra.axarq.recuperacao.recursos");
    fs::create_dir(&recursos).unwrap();
    let hash = "a".repeat(64);
    let velho = recursos.join(format!(".{hash}.png.{HEX_A}.tmp"));
    let recente = recursos.join(format!(".{hash}.png.{HEX_B}.tmp"));
    let recurso = recursos.join(format!("{hash}.png"));
    for f in [&velho, &recente, &recurso] {
        fs::write(f, b"x").unwrap();
    }
    envelhecer(&velho, 2);
    envelhecer(&recurso, 2);
    // Sem arquivo de recuperação, a pasta de recursos é apagada no fechamento limpo: o teste
    // confere logo depois de abrir.
    let a = aberto(Documento::abrir(&pasta.caminho("obra.axarq"), cfg).unwrap());
    assert!(!velho.exists(), "{:?}", listar(&recursos));
    assert!(recente.exists());
    assert!(recurso.exists(), "recurso guardado não é temporário");
    drop(a);
}

#[test]
fn pasta_de_projetos_sem_arquivo_limpa_temporarios_e_vida_morta_velhos() {
    let rec = PastaTemp::nova("limpa-sem-arquivo");
    let relogio = RelogioFalso::novo();
    let mut cfg = configuracao_com_pasta(&relogio, &rec);
    cfg.relogio = Arc::new(RelogioSistema);
    let (id_a, id_b) = (Uuid::from_u128(0xA), Uuid::from_u128(0xB));
    let tmp_velho = rec.caminho(&format!("{id_a}.recuperacao.{HEX_A}.tmp"));
    let tmp_recente = rec.caminho(&format!("{id_b}.recuperacao.{HEX_B}.tmp"));
    let vida_morta = rec.caminho(&format!("{id_a}.recuperacao.viva"));
    let vida_recente = rec.caminho(&format!("{id_b}.recuperacao.viva"));
    let diario = rec.caminho(&format!("{id_a}.recuperacao"));
    for f in [
        &tmp_velho,
        &tmp_recente,
        &vida_morta,
        &vida_recente,
        &diario,
    ] {
        fs::write(f, b"x").unwrap();
    }
    for f in [&tmp_velho, &vida_morta, &diario] {
        envelhecer(f, 2);
    }
    let doc = Documento::novo(&Projeto::novo("Novo"), cfg).unwrap();
    assert!(
        !tmp_velho.exists() && !vida_morta.exists(),
        "{:?}",
        rec.listar()
    );
    assert!(tmp_recente.exists() && vida_recente.exists());
    assert!(
        diario.exists(),
        "a recuperação em si nunca é apagada por esta limpeza"
    );
    drop(doc);
}
