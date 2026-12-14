//! O que a sessão entrega ao pacote `arquivo` (sem depender dele): a fila de registros
//! aplicados, a marca de "alterado", o conteúdo e o hash dos recursos, e a reabertura.

use std::collections::BTreeMap;

use editor::exemplo::projeto_de_exemplo;
use editor::recurso_arquivo::{EXTENSAO_PACOTE, hash_sha256};
use editor::{AvisoAoAbrir, ErroImportar, Sessao};
use importador::recursos::{RecursosEmMemoria, SemRecursos};
use modelo::Projeto;
use vista3d::ReferenciaObjeto;

const OBJ_COM_MTL: &str =
    "mtllib m.mtl\no tri\nv 0 0 0\nv 100 0 0\nv 0 100 0\nusemtl mat\nf 1 2 3\n";
const OBJ_SIMPLES: &str = "o tri\nv 0 0 0\nv 100 0 0\nv 0 100 0\nf 1 2 3\n";

fn mtl(r: u8, g: u8, b: u8) -> Vec<u8> {
    format!("newmtl mat\nKd {r} {g} {b}\n").into_bytes()
}

fn fonte_vermelha() -> RecursosEmMemoria {
    RecursosEmMemoria::novo().com("m.mtl", mtl(1, 0, 0))
}

/// O que o programa faz ao gravar: os recursos do pacote `arquivo`, por nome.
fn recursos_do_arquivo(s: &Sessao) -> BTreeMap<String, Vec<u8>> {
    s.arquivos_dos_recursos()
        .iter()
        .map(|(hash, a)| {
            (
                format!("{hash}.{}", a.extensao_no_arquivo()),
                a.conteudo_no_arquivo().into_owned(),
            )
        })
        .collect()
}

fn cor_da_decoracao(s: &mut Sessao, d: modelo::Id<modelo::ObjetoMalha>) -> [u8; 3] {
    let cena = s.cena();
    let o = cena
        .objetos
        .iter()
        .find(|o| o.referencia == ReferenciaObjeto::Decoracao { malha: d })
        .expect("decoração na cena");
    let c = o.malha.cores[0];
    [c[0], c[1], c[2]]
}

#[test]
fn sessao_nova_nao_esta_alterada_e_nao_tem_registros() {
    let mut s = Sessao::nova();
    assert!(!s.alterado());
    assert!(!s.tem_registros_pendentes());
    assert!(s.tomar_registros().is_empty());
}

#[test]
fn cada_transacao_desfazer_e_refazer_entra_na_fila_na_ordem() {
    let base = projeto_de_exemplo();
    let mut s = Sessao::com_projeto(base.clone());
    s.importar_decoracao(OBJ_SIMPLES.as_bytes(), "tri.obj", &SemRecursos)
        .unwrap();
    s.desfazer().unwrap();
    s.refazer().unwrap();

    assert!(s.tem_registros_pendentes());
    let registros = s.tomar_registros();
    assert_eq!(registros.len(), 3, "transação, desfazer e refazer");
    assert!(registros[0].nome.starts_with("Importar"));
    assert!(
        s.tomar_registros().is_empty(),
        "a fila esvazia ao ser tomada"
    );
    assert!(!s.tem_registros_pendentes());

    // A fila, aplicada a uma cópia do projeto de partida, reproduz o projeto da sessão: é o que
    // o arquivo de recuperação faz depois de uma queda.
    let mut copia: Projeto = base;
    for r in &registros {
        copia.aplicar(r).unwrap();
    }
    assert_eq!(&copia, s.projeto());
}

#[test]
fn desfazer_e_refazer_sem_o_que_desfazer_nao_entram_na_fila() {
    let mut s = Sessao::nova();
    assert_eq!(s.desfazer(), None);
    assert_eq!(s.refazer(), None);
    assert!(s.tomar_registros().is_empty());
    assert!(!s.alterado());
}

#[test]
fn importar_marca_alterado_e_marcar_como_salvo_limpa() {
    let mut s = Sessao::nova();
    s.importar_decoracao(OBJ_SIMPLES.as_bytes(), "tri.obj", &SemRecursos)
        .unwrap();
    assert!(s.alterado());
    s.marcar_como_salvo();
    assert!(!s.alterado());
}

#[test]
fn desfazer_e_refazer_depois_de_salvar_marcam_alterado() {
    let mut s = Sessao::nova();
    s.importar_decoracao(OBJ_SIMPLES.as_bytes(), "tri.obj", &SemRecursos)
        .unwrap();
    s.marcar_como_salvo();
    s.desfazer().unwrap();
    assert!(s.alterado(), "desfazer depois de salvar altera o projeto");
    s.marcar_como_salvo();
    s.refazer().unwrap();
    assert!(s.alterado(), "refazer depois de salvar altera o projeto");
}

#[test]
fn importacao_que_falha_nao_marca_alterado_nem_entra_na_fila() {
    let mut s = Sessao::nova();
    assert!(
        s.importar_decoracao(b"isto nao e um modelo", "x.xyz", &SemRecursos)
            .is_err()
    );
    assert!(!s.alterado());
    assert!(s.tomar_registros().is_empty());
}

#[test]
fn marcar_como_alterado_serve_a_recuperacao() {
    let mut s = Sessao::nova();
    s.marcar_como_alterado();
    assert!(s.alterado());
}

#[test]
fn somente_leitura_recusa_importar_desfazer_e_refazer() {
    let mut s = Sessao::nova();
    s.importar_decoracao(OBJ_SIMPLES.as_bytes(), "tri.obj", &SemRecursos)
        .unwrap();
    s.desfazer().unwrap();
    let _ = s.tomar_registros();
    assert!(s.pode_refazer());
    s.definir_somente_leitura(true);
    assert!(s.somente_leitura());
    assert!(!s.pode_desfazer() && !s.pode_refazer());
    assert!(matches!(
        s.importar_decoracao(OBJ_SIMPLES.as_bytes(), "tri.obj", &SemRecursos),
        Err(ErroImportar::SomenteLeitura)
    ));
    assert_eq!(s.refazer(), None);
    assert_eq!(s.desfazer(), None);
    assert!(s.tomar_registros().is_empty());
}

#[test]
fn o_hash_do_recurso_e_o_sha256_do_conteudo_gravado() {
    let mut s = Sessao::nova();
    s.importar_decoracao(OBJ_SIMPLES.as_bytes(), "tri.obj", &SemRecursos)
        .unwrap();
    s.importar_decoracao(OBJ_COM_MTL.as_bytes(), "com.obj", &fonte_vermelha())
        .unwrap();
    let recursos: Vec<_> = s
        .projeto()
        .recursos()
        .iter()
        .map(|(_, r)| r.clone())
        .collect();
    assert_eq!(recursos.len(), 2);
    for r in recursos {
        let a = &s.arquivos_dos_recursos()[&r.hash];
        assert_eq!(hash_sha256(&a.conteudo_no_arquivo()), r.hash);
        assert_eq!(a.extensao_no_arquivo(), r.extensao);
        assert_eq!(r.hash.len(), 64);
        assert!(
            r.hash
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        );
    }
}

#[test]
fn sem_externos_o_recurso_e_o_proprio_arquivo_e_com_externos_e_um_pacote() {
    let mut s = Sessao::nova();
    s.importar_decoracao(OBJ_SIMPLES.as_bytes(), "tri.obj", &SemRecursos)
        .unwrap();
    s.importar_decoracao(OBJ_COM_MTL.as_bytes(), "com.obj", &fonte_vermelha())
        .unwrap();
    let mut extensoes: Vec<String> = s
        .projeto()
        .recursos()
        .iter()
        .map(|(_, r)| r.extensao.clone())
        .collect();
    extensoes.sort();
    // No Q5, toda importação gera versão limpa .glb autocontida.
    assert_eq!(extensoes, vec!["glb".to_string(), "glb".to_string()]);
    assert_eq!(EXTENSAO_PACOTE, "axmod");
    let simples = s.arquivos_dos_recursos().values().next().unwrap();
    assert!(simples.externos.is_empty());
    assert!(simples.conteudo_no_arquivo().starts_with(b"glTF"));
}

#[test]
fn reabrir_recria_a_cena_das_decoracoes_com_os_externos() {
    let mut s = Sessao::nova();
    let simples = s
        .importar_decoracao(OBJ_SIMPLES.as_bytes(), "tri.obj", &SemRecursos)
        .unwrap();
    let colorida = s
        .importar_decoracao(OBJ_COM_MTL.as_bytes(), "col.obj", &fonte_vermelha())
        .unwrap();
    let cor_antes = cor_da_decoracao(&mut s, colorida);
    assert_eq!(cor_antes, [255, 0, 0]);
    let projeto = s.projeto().clone();
    let recursos = recursos_do_arquivo(&s);

    let (mut s2, avisos) = Sessao::de_arquivo(projeto, &recursos);
    assert!(avisos.is_empty(), "{avisos:?}");
    assert!(!s2.alterado());
    assert_eq!(s2.cenas_importadas().len(), 2);
    assert_eq!(cor_da_decoracao(&mut s2, colorida), [255, 0, 0]);
    assert!(
        s2.cena()
            .objetos
            .iter()
            .any(|o| { o.referencia == ReferenciaObjeto::Decoracao { malha: simples } })
    );
    // Os bytes voltam à sessão (salvar de novo não perde a decoração), com o mesmo hash.
    assert_eq!(recursos_do_arquivo(&s2), recursos);
}

/// Uma imagem de teste (assinatura de JPEG): o importador só confere o formato.
const IMAGEM_JPEG: &[u8] = b"\xFF\xD8\xFF\xE0imagem de teste";

#[test]
fn textura_externa_do_obj_vai_ao_pacote_e_reabrir_mostra_a_mesma_imagem() {
    // O .obj cita um .mtl, que cita a textura; os três vão para o pacote e a textura volta à
    // cena importada ao reabrir.
    let mtl_textura = b"newmtl mat\nKd 1 1 1\nmap_Kd madeira.jpg\n".to_vec();
    let fonte = RecursosEmMemoria::novo()
        .com("m.mtl", mtl_textura)
        .com("madeira.jpg", IMAGEM_JPEG);
    let mut s = Sessao::nova();
    s.importar_decoracao(OBJ_COM_MTL.as_bytes(), "com.obj", &fonte)
        .unwrap();
    // Na versão limpa .glb, a textura externa é embutida no próprio GLB (sem externos soltos).
    let arq = s
        .arquivos_dos_recursos()
        .values()
        .next()
        .expect("um recurso");
    assert!(arq.externos.is_empty());
    assert!(arq.conteudo_no_arquivo().starts_with(b"glTF"));

    let projeto = s.projeto().clone();
    let recursos = recursos_do_arquivo(&s);
    let (s2, avisos) = Sessao::de_arquivo(projeto, &recursos);
    assert!(avisos.is_empty(), "{avisos:?}");
    let cena = s2
        .cenas_importadas()
        .values()
        .next()
        .expect("cena importada");
    assert_eq!(cena.texturas.len(), 1);
    assert_eq!(cena.texturas[0].bytes.as_deref(), Some(IMAGEM_JPEG));
}

#[test]
fn reabrir_com_decoracao_ilegivel_avisa_e_abre_o_resto() {
    let mut s = Sessao::nova();
    s.importar_decoracao(OBJ_COM_MTL.as_bytes(), "col.obj", &fonte_vermelha())
        .unwrap();
    let projeto = s.projeto().clone();
    let mut recursos = recursos_do_arquivo(&s);
    for v in recursos.values_mut() {
        *v = b"lixo".to_vec();
    }
    let (s2, avisos) = Sessao::de_arquivo(projeto, &recursos);
    assert_eq!(s2.cenas_importadas().len(), 0);
    assert_eq!(avisos.len(), 1);
    assert!(
        matches!(&avisos[0], AvisoAoAbrir::DecoracaoIlegivel { nome, .. } if nome == "col.obj")
    );
    assert!(
        s2.arquivos_dos_recursos().is_empty(),
        "o ilegível não é regravado"
    );
}

#[test]
fn recurso_ausente_no_arquivo_nao_gera_aviso_do_editor() {
    // Quem avisa de recurso ausente é o pacote `arquivo` (Aviso::RecursosAusentes).
    let mut s = Sessao::nova();
    s.importar_decoracao(OBJ_SIMPLES.as_bytes(), "tri.obj", &SemRecursos)
        .unwrap();
    let (s2, avisos) = Sessao::de_arquivo(s.projeto().clone(), &BTreeMap::new());
    assert!(avisos.is_empty());
    assert_eq!(s2.cenas_importadas().len(), 0);
}

#[test]
fn importar_o_que_passa_dos_limites_e_recusado_sem_mexer_no_projeto() {
    use editor::LimitesDeDecoracao;
    let mut s = Sessao::nova();
    let um = {
        s.importar_decoracao(OBJ_SIMPLES.as_bytes(), "a.obj", &SemRecursos)
            .unwrap();
        s.arquivos_dos_recursos()
            .values()
            .map(|a| a.conteudo_no_arquivo().len() as u64)
            .sum::<u64>()
    };
    let _ = s.tomar_registros();
    // Um modelo com .mtl vira pacote e passa do teto por decoração.
    s.definir_limites_de_decoracao(Some(LimitesDeDecoracao {
        por_decoracao: um + 10,
        total: 10_000,
    }));
    let versao = s.alterado();
    let erro = s
        .importar_decoracao(OBJ_COM_MTL.as_bytes(), "c.obj", &fonte_vermelha())
        .unwrap_err();
    assert!(
        matches!(erro, ErroImportar::DecoracaoGrande { .. }),
        "{erro}"
    );
    assert!(erro.to_string().contains("c.obj"), "{erro}");
    assert!(s.mensagem().contains("c.obj"));
    // Nada mudou: sem registro novo, o recurso não entrou, o estado de alterado é o mesmo.
    assert!(!s.tem_registros_pendentes());
    assert_eq!(s.alterado(), versao);
    assert_eq!(s.projeto().recursos().len(), 1);
    assert_eq!(s.arquivos_dos_recursos().len(), 1);
}

#[test]
fn pular_um_modelo_ao_abrir_mantem_os_demais_e_gera_aviso() {
    use editor::PuloDeModelo;
    use importador::Acompanhamento;
    use std::fmt::Write as _;
    use std::time::{Duration, Instant};

    // Modelo grande e válido: 80 mil triângulos distintos. Com as 80 mil faces repetidas
    // ("f 1 2 3"), a limpeza automática reduz o modelo a um só triângulo, igual ao do modelo
    // pequeno; os dois ficam com o mesmo recurso e pular o grande pularia o pequeno também.
    let mut obj_grande = String::from("o grande\n");
    for i in 0..80_000u64 {
        let x = (i % 300) as f64 * 10.0;
        let y = (i / 300) as f64 * 10.0;
        let _ = writeln!(
            obj_grande,
            "v {x} {y} 0\nv {} {y} 0\nv {x} {} 0",
            x + 5.0,
            y + 5.0
        );
    }
    for i in 0..80_000u64 {
        let _ = writeln!(obj_grande, "f {} {} {}", 3 * i + 1, 3 * i + 2, 3 * i + 3);
    }

    let mut s = Sessao::nova();
    s.importar_decoracao(obj_grande.as_bytes(), "grande.obj", &SemRecursos)
        .unwrap();
    s.importar_decoracao(OBJ_SIMPLES.as_bytes(), "pequeno.obj", &SemRecursos)
        .unwrap();
    let projeto = s.projeto().clone();
    let recursos = recursos_do_arquivo(&s);

    let acomp = Acompanhamento::default();
    let pular = PuloDeModelo::novo();
    let acomp_t = acomp.clone();
    let pular_t = pular.clone();
    let handle = std::thread::spawn(move || {
        Sessao::de_arquivo_com_pulo(projeto, &recursos, &acomp_t, Some(&pular_t))
    });

    let limite = Instant::now() + Duration::from_secs(10);
    let mut pulou = false;
    while Instant::now() < limite {
        let rotulo = acomp.progresso().rotulo;
        if rotulo.contains("grande.obj") {
            pular.pular_atual();
            pulou = true;
            break;
        }
        if handle.is_finished() {
            break;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(pulou, "não pegou o modelo grande durante a leitura");

    let (s2, avisos) = handle.join().unwrap().expect("não foi cancelado");
    assert_eq!(s2.cenas_importadas().len(), 1, "só o pequeno deve abrir");
    assert!(
        avisos
            .iter()
            .any(|a| matches!(a, AvisoAoAbrir::DecoracaoPulada { nome } if nome == "grande.obj")),
        "esperava DecoracaoPulada para grande.obj, veio {avisos:?}"
    );
}
