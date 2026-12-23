//! Testes da biblioteca da empresa: o formato da pasta (uma pasta por item), a gravação atômica e a
//! leitura de dado de fora. Cada teste usa a sua pasta temporária, apagada ao fim.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use acervo::{Apoio, Subcategoria};
use biblioteca::{
    ARQUIVO_DO_ITEM, ARQUIVO_DO_OBJETO, CacheDeLeitura, ErroBiblioteca, FORMATO,
    FORMATO_COM_CREDITO, LIMITE_GLB_BYTES, LIMITE_ITEM_JSON_BYTES, Medida, NovoItem,
    PASTA_DA_LIXEIRA, criar_pasta_padrao, editar, excluir, guardar, ler, ler_com_cache, ler_glb,
};
use std::time::{Duration, SystemTime};

static CONTADOR: AtomicU64 = AtomicU64::new(0);

/// Uma pasta temporária só deste teste; apagada quando sai de escopo.
struct Pasta(PathBuf);

impl Pasta {
    fn nova(nome: &str) -> Pasta {
        let n = CONTADOR.fetch_add(1, Ordering::SeqCst);
        let caminho = std::env::temp_dir().join(format!(
            "biblioteca-teste-{nome}-{}-{n}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&caminho);
        Pasta(caminho)
    }

    fn caminho(&self) -> &Path {
        &self.0
    }
}

impl Drop for Pasta {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn novo(nome: &str) -> NovoItem {
    NovoItem {
        nome: nome.to_owned(),
        subcategoria: Subcategoria::Mesa,
        apoio: Apoio::Chao,
        medida_mm: Medida {
            largura: 1200.0,
            profundidade: 600.0,
            altura: 750.0,
        },
        fonte: Some("Fabricante próprio".to_owned()),
        licenca: None,
        receita: None,
        credito: None,
    }
}

const GLB: &[u8] = b"glTF-binario-de-teste-com-alguns-bytes";

/// Uma pasta de item com um item bom gravado; devolve o id.
fn gravar_um(raiz: &Path, nome: &str) -> String {
    fs::create_dir_all(raiz).expect("criar a pasta de teste");
    guardar(raiz, &novo(nome), GLB, None)
        .expect("gravar o item de teste")
        .id
}

fn caminho_do_item(raiz: &Path, id: &str) -> PathBuf {
    raiz.join(id).join(ARQUIVO_DO_ITEM)
}

// ------------------------------------------------------------------ ida e volta

#[test]
fn ida_e_volta_devolve_o_item_e_o_glb_iguais() {
    let p = Pasta::nova("ida-e-volta");
    criar_pasta_padrao(p.caminho()).unwrap();
    let mut item = novo("Mesa de jantar");
    item.receita = Some(serde_json::json!({"tipo": "fogao", "largura": 60}));
    let miniatura = b"\xFF\xD8\xFF miniatura".to_vec();
    let gravado = guardar(p.caminho(), &item, GLB, Some(&miniatura)).unwrap();

    let lido = ler(p.caminho()).unwrap();
    assert!(lido.problemas.is_empty(), "{:?}", lido.problemas);
    assert_eq!(lido.itens.len(), 1);
    assert_eq!(lido.itens[0].item, gravado);
    assert!(lido.itens[0].tem_miniatura);
    assert_eq!(ler_glb(p.caminho(), &gravado.id).unwrap(), GLB);
    assert_eq!(gravado.nome, "Mesa de jantar");
    assert_eq!(gravado.glb_bytes, GLB.len() as u64);
}

#[test]
fn receita_vai_e_volta_no_item() {
    let p = Pasta::nova("receita");
    criar_pasta_padrao(p.caminho()).unwrap();
    let mut item = novo("Fogão");
    item.subcategoria = Subcategoria::Eletro;
    item.receita = Some(serde_json::json!({"tipo": "fogao", "bocas": 4}));
    let gravado = guardar(p.caminho(), &item, GLB, None).unwrap();
    let lido = ler(p.caminho()).unwrap();
    let voltou = &lido.itens[0].item;
    assert_eq!(voltou.receita, gravado.receita);
    assert_eq!(voltou.receita.as_ref().unwrap()["bocas"], 4);
}

#[test]
fn pasta_do_item_tem_so_os_arquivos_do_formato() {
    let p = Pasta::nova("formato");
    let id = gravar_um(p.caminho(), "Cadeira");
    let mut nomes: Vec<String> = fs::read_dir(p.caminho().join(&id))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    nomes.sort();
    assert_eq!(nomes, vec![ARQUIVO_DO_ITEM, ARQUIVO_DO_OBJETO]);
    assert!(
        id.chars().all(|c| c.is_ascii_alphanumeric()),
        "o id é próprio e só ASCII: {id}"
    );
}

// ------------------------------------------------------------------ item pela metade

#[test]
fn item_pela_metade_e_ignorado_sem_aviso() {
    let p = Pasta::nova("metade");
    gravar_um(p.caminho(), "Bom");
    // Pasta de gravação que parou no meio (sem item.json) e uma temporária com ponto.
    fs::create_dir_all(p.caminho().join("abcdef0123")).unwrap();
    fs::write(p.caminho().join("abcdef0123").join(ARQUIVO_DO_OBJETO), GLB).unwrap();
    fs::create_dir_all(p.caminho().join(".temporario.1-2.parcial")).unwrap();

    let lido = ler(p.caminho()).unwrap();
    assert_eq!(lido.itens.len(), 1);
    assert!(lido.problemas.is_empty(), "{:?}", lido.problemas);
}

// ------------------------------------------------------------------ item estragado

#[test]
fn item_estragado_aparece_com_motivo_e_nao_derruba_os_outros() {
    let p = Pasta::nova("estragado");
    gravar_um(p.caminho(), "Sobrevive");
    let ruim = gravar_um(p.caminho(), "Quebrado");
    fs::write(caminho_do_item(p.caminho(), &ruim), b"{ isto nao e json").unwrap();

    let lido = ler(p.caminho()).unwrap();
    assert_eq!(lido.itens.len(), 1);
    assert_eq!(lido.itens[0].item.nome, "Sobrevive");
    assert_eq!(lido.problemas.len(), 1);
    assert_eq!(lido.problemas[0].pasta, ruim);
    assert!(!lido.problemas[0].motivo.is_empty());
}

#[test]
fn glb_trocado_depois_de_guardado_e_recusado() {
    let p = Pasta::nova("trocado");
    let id = gravar_um(p.caminho(), "Poltrona");
    // Mesmo tamanho, conteúdo diferente: só o sha256 denuncia.
    let trocado: Vec<u8> = GLB.iter().map(|b| b ^ 0x20).collect();
    assert_eq!(trocado.len(), GLB.len());
    fs::write(p.caminho().join(&id).join(ARQUIVO_DO_OBJETO), &trocado).unwrap();

    let lido = ler(p.caminho()).unwrap();
    assert!(lido.itens.is_empty());
    assert_eq!(lido.problemas.len(), 1);
    assert!(
        lido.problemas[0].motivo.contains("sha256"),
        "{:?}",
        lido.problemas
    );
    assert!(ler_glb(p.caminho(), &id).is_err());
}

#[test]
fn glb_de_outro_tamanho_e_recusado() {
    let p = Pasta::nova("tamanho");
    let id = gravar_um(p.caminho(), "Banco");
    fs::write(p.caminho().join(&id).join(ARQUIVO_DO_OBJETO), b"curto").unwrap();
    let lido = ler(p.caminho()).unwrap();
    assert!(lido.itens.is_empty());
    assert_eq!(lido.problemas.len(), 1);
}

#[test]
fn glb_ausente_com_item_presente_e_problema() {
    let p = Pasta::nova("sem-glb");
    let id = gravar_um(p.caminho(), "Sem modelo");
    fs::remove_file(p.caminho().join(&id).join(ARQUIVO_DO_OBJETO)).unwrap();
    let lido = ler(p.caminho()).unwrap();
    assert!(lido.itens.is_empty());
    assert_eq!(lido.problemas.len(), 1);
    assert!(lido.problemas[0].motivo.contains(ARQUIVO_DO_OBJETO));
}

#[test]
fn item_com_id_diferente_do_nome_da_pasta_e_problema() {
    let p = Pasta::nova("id-trocado");
    let id = gravar_um(p.caminho(), "Mesa");
    let outro = "0123456789abcdef0123456789abcdef";
    fs::rename(p.caminho().join(&id), p.caminho().join(outro)).unwrap();
    let lido = ler(p.caminho()).unwrap();
    assert!(lido.itens.is_empty());
    assert_eq!(lido.problemas.len(), 1);
}

#[test]
fn json_tolera_campo_desconhecido() {
    let p = Pasta::nova("tolerante");
    let id = gravar_um(p.caminho(), "Estante");
    let caminho = caminho_do_item(p.caminho(), &id);
    let mut json: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&caminho).unwrap()).unwrap();
    json["campo_de_outra_versao"] = serde_json::json!({"x": [1, 2, 3]});
    fs::write(&caminho, serde_json::to_string(&json).unwrap()).unwrap();

    let lido = ler(p.caminho()).unwrap();
    assert_eq!(lido.itens.len(), 1, "{:?}", lido.problemas);
    assert!(lido.problemas.is_empty());
}

#[test]
fn item_de_versao_mais_nova_e_recusado() {
    let p = Pasta::nova("versao");
    let id = gravar_um(p.caminho(), "Futuro");
    let caminho = caminho_do_item(p.caminho(), &id);
    let mut json: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&caminho).unwrap()).unwrap();
    json["formato"] = serde_json::json!(999);
    fs::write(&caminho, serde_json::to_string(&json).unwrap()).unwrap();
    let lido = ler(p.caminho()).unwrap();
    assert!(lido.itens.is_empty());
    assert_eq!(lido.problemas.len(), 1);
}

#[test]
fn item_json_grande_demais_e_recusado_sem_ler_tudo() {
    let p = Pasta::nova("json-grande");
    let id = gravar_um(p.caminho(), "Gigante");
    let caminho = caminho_do_item(p.caminho(), &id);
    let grande = vec![b' '; (LIMITE_ITEM_JSON_BYTES + 1) as usize];
    fs::write(&caminho, grande).unwrap();
    let lido = ler(p.caminho()).unwrap();
    assert!(lido.itens.is_empty());
    assert_eq!(lido.problemas.len(), 1);
}

#[cfg(unix)]
#[test]
fn link_simbolico_no_item_e_recusado() {
    let p = Pasta::nova("link");
    let fora = Pasta::nova("link-fora");
    fs::create_dir_all(p.caminho()).unwrap();
    fs::create_dir_all(fora.caminho()).unwrap();
    fs::write(fora.caminho().join("segredo.txt"), b"nao deve ser lido").unwrap();
    // Uma pasta de item que é um link para fora da biblioteca.
    std::os::unix::fs::symlink(
        fora.caminho(),
        p.caminho().join("0123456789abcdef0123456789abcdef"),
    )
    .unwrap();
    // Um objeto.glb que é um link para um arquivo de fora.
    let id = gravar_um(p.caminho(), "Com link");
    let glb = p.caminho().join(&id).join(ARQUIVO_DO_OBJETO);
    fs::remove_file(&glb).unwrap();
    std::os::unix::fs::symlink(fora.caminho().join("segredo.txt"), &glb).unwrap();

    let lido = ler(p.caminho()).unwrap();
    assert!(lido.itens.is_empty());
    assert_eq!(lido.problemas.len(), 2, "{:?}", lido.problemas);
    assert!(lido.problemas.iter().all(|x| x.motivo.contains("link")));
}

// ------------------------------------------------------------------ pastas e rede

#[test]
fn pasta_ausente_diz_que_nao_existe() {
    let p = Pasta::nova("ausente");
    let inexistente = p.caminho().join("nao-existe");
    assert_eq!(ler(&inexistente).unwrap_err(), ErroBiblioteca::PastaAusente);
}

#[test]
fn pasta_que_some_no_meio_nao_derruba_a_leitura() {
    let p = Pasta::nova("sumiu");
    let id = gravar_um(p.caminho(), "Some");
    gravar_um(p.caminho(), "Fica");
    fs::remove_dir_all(p.caminho().join(&id)).unwrap();
    let lido = ler(p.caminho()).unwrap();
    assert_eq!(lido.itens.len(), 1);
    assert_eq!(lido.itens[0].item.nome, "Fica");
}

#[test]
fn dois_gravando_ao_mesmo_tempo_nao_se_atrapalham() {
    let p = Pasta::nova("paralelo");
    criar_pasta_padrao(p.caminho()).unwrap();
    std::thread::scope(|s| {
        for t in 0..4 {
            let raiz = p.caminho().to_path_buf();
            s.spawn(move || {
                for i in 0..6 {
                    guardar(&raiz, &novo(&format!("Item {t}-{i}")), GLB, None).unwrap();
                }
            });
        }
    });
    let lido = ler(p.caminho()).unwrap();
    assert!(lido.problemas.is_empty(), "{:?}", lido.problemas);
    assert_eq!(lido.itens.len(), 24);
    let sobrou: Vec<_> = fs::read_dir(p.caminho())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with('.'))
        .collect();
    assert!(sobrou.is_empty(), "temporários que sobraram: {sobrou:?}");
}

// ------------------------------------------------------------------ nomes e campos

#[test]
fn nome_com_acento_barra_e_muito_longo_nao_vira_caminho() {
    let p = Pasta::nova("nomes");
    let com_acento = "Poltrona de canto (couro) / veludo \"especial\" — ç ã";
    let id = gravar_um(p.caminho(), com_acento);
    let lido = ler(p.caminho()).unwrap();
    assert_eq!(lido.itens[0].item.nome, com_acento);
    assert!(p.caminho().join(&id).is_dir());

    let longo = "x".repeat(121);
    assert!(matches!(
        guardar(p.caminho(), &novo(&longo), GLB, None),
        Err(ErroBiblioteca::Invalido(_))
    ));
    let no_limite = "á".repeat(120);
    assert!(guardar(p.caminho(), &novo(&no_limite), GLB, None).is_ok());
}

#[test]
fn fonte_e_licenca_vao_ate_300_caracteres_e_passam_de_300_sao_recusadas() {
    // D2: o teto do item é o do acervo (300 caracteres, não bytes). Acento conta como um caractere.
    let p = Pasta::nova("texto-limite");
    fs::create_dir_all(p.caminho()).expect("criar a pasta de teste");
    let mut no_limite = novo("Mesa no limite");
    no_limite.fonte = Some("á".repeat(300));
    no_limite.licenca = Some("ç".repeat(300));
    assert!(guardar(p.caminho(), &no_limite, GLB, None).is_ok());

    let mut fonte_longa = novo("Mesa com fonte longa");
    fonte_longa.fonte = Some("x".repeat(301));
    assert!(matches!(
        guardar(p.caminho(), &fonte_longa, GLB, None),
        Err(ErroBiblioteca::Invalido(_))
    ));

    let mut licenca_longa = novo("Mesa com licença longa");
    licenca_longa.licenca = Some("x".repeat(301));
    assert!(matches!(
        guardar(p.caminho(), &licenca_longa, GLB, None),
        Err(ErroBiblioteca::Invalido(_))
    ));
}

#[test]
fn nome_vazio_ou_com_controle_e_recusado() {
    let p = Pasta::nova("nome-ruim");
    assert!(matches!(
        guardar(p.caminho(), &novo("   "), GLB, None),
        Err(ErroBiblioteca::Invalido(_))
    ));
    assert!(matches!(
        guardar(p.caminho(), &novo("Mesa\u{0007}"), GLB, None),
        Err(ErroBiblioteca::Invalido(_))
    ));
}

#[test]
fn medida_absurda_e_recusada() {
    let p = Pasta::nova("medida");
    for ruim in [f64::NAN, f64::INFINITY, -5.0, 1.0e9] {
        let mut item = novo("Mesa");
        item.medida_mm.altura = ruim;
        assert!(
            matches!(
                guardar(p.caminho(), &item, GLB, None),
                Err(ErroBiblioteca::Invalido(_))
            ),
            "medida {ruim} devia ser recusada"
        );
    }
}

#[test]
fn glb_vazio_ou_grande_demais_e_recusado() {
    let p = Pasta::nova("glb-limites");
    assert!(matches!(
        guardar(p.caminho(), &novo("Vazio"), &[], None),
        Err(ErroBiblioteca::Invalido(_))
    ));
    let grande = vec![0u8; LIMITE_GLB_BYTES as usize + 1];
    assert!(matches!(
        guardar(p.caminho(), &novo("Grande"), &grande, None),
        Err(ErroBiblioteca::Invalido(_))
    ));
}

#[test]
fn receita_que_nao_e_objeto_e_recusada() {
    let p = Pasta::nova("receita-ruim");
    let mut item = novo("Fogão");
    item.receita = Some(serde_json::json!([1, 2, 3]));
    assert!(matches!(
        guardar(p.caminho(), &item, GLB, None),
        Err(ErroBiblioteca::Invalido(_))
    ));
}

#[test]
fn raiz_que_nao_e_pasta_nao_quebra_a_gravacao() {
    let p = Pasta::nova("raiz-arquivo");
    fs::create_dir_all(p.caminho()).unwrap();
    let arquivo = p.caminho().join("nao-e-pasta");
    fs::write(&arquivo, b"x").unwrap();
    assert!(guardar(&arquivo, &novo("Mesa"), GLB, None).is_err());
}

// ------------------------------------------------------------------ editar, excluir

#[test]
fn editar_muda_nome_e_subcategoria_sem_mexer_no_glb() {
    let p = Pasta::nova("editar");
    let id = gravar_um(p.caminho(), "Mesa antiga");
    let antes = fs::read(p.caminho().join(&id).join(ARQUIVO_DO_OBJETO)).unwrap();
    let editado = editar(p.caminho(), &id, "Mesa nova", Subcategoria::Cadeira).unwrap();
    assert_eq!(editado.nome, "Mesa nova");
    assert_eq!(editado.subcategoria, Subcategoria::Cadeira);
    assert_eq!(
        fs::read(p.caminho().join(&id).join(ARQUIVO_DO_OBJETO)).unwrap(),
        antes
    );
    let lido = ler(p.caminho()).unwrap();
    assert_eq!(lido.itens[0].item.nome, "Mesa nova");
    assert!(lido.problemas.is_empty());
}

#[test]
fn editar_guarda_campo_que_a_versao_nova_trouxe() {
    let p = Pasta::nova("editar-campo");
    let id = gravar_um(p.caminho(), "Mesa");
    let caminho = caminho_do_item(p.caminho(), &id);
    let mut json: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&caminho).unwrap()).unwrap();
    json["campo_futuro"] = serde_json::json!("preservar");
    fs::write(&caminho, serde_json::to_string(&json).unwrap()).unwrap();

    editar(p.caminho(), &id, "Mesa renomeada", Subcategoria::Mesa).unwrap();
    let depois: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&caminho).unwrap()).unwrap();
    assert_eq!(depois["campo_futuro"], "preservar");
    assert_eq!(depois["nome"], "Mesa renomeada");
}

#[test]
fn editar_item_estragado_e_recusado() {
    let p = Pasta::nova("editar-ruim");
    let id = gravar_um(p.caminho(), "Mesa");
    fs::write(caminho_do_item(p.caminho(), &id), b"nao e json").unwrap();
    assert!(matches!(
        editar(p.caminho(), &id, "Outro", Subcategoria::Mesa),
        Err(ErroBiblioteca::Estragado(_))
    ));
}

#[test]
fn editar_id_que_nao_existe_ou_que_sai_do_padrao() {
    let p = Pasta::nova("editar-id");
    assert!(matches!(
        editar(p.caminho(), "nao-existe", "X", Subcategoria::Mesa),
        Err(ErroBiblioteca::ItemAusente)
    ));
    assert!(matches!(
        editar(p.caminho(), "../fora", "X", Subcategoria::Mesa),
        Err(ErroBiblioteca::Invalido(_))
    ));
}

#[test]
fn excluir_move_para_lixeira_e_sai_da_lista() {
    let p = Pasta::nova("excluir");
    let id = gravar_um(p.caminho(), "Vai embora");
    gravar_um(p.caminho(), "Fica");
    let destino = excluir(p.caminho(), &id).unwrap();
    assert!(destino.starts_with(p.caminho().join(PASTA_DA_LIXEIRA)));
    assert!(destino.join(ARQUIVO_DO_OBJETO).is_file());
    assert!(!p.caminho().join(&id).exists());

    let lido = ler(p.caminho()).unwrap();
    assert_eq!(lido.itens.len(), 1);
    assert_eq!(lido.itens[0].item.nome, "Fica");
    assert!(lido.problemas.is_empty());
}

#[test]
fn excluir_duas_vezes_nao_apaga_a_primeira_da_lixeira() {
    let p = Pasta::nova("excluir-duas");
    let id = gravar_um(p.caminho(), "Repetido");
    let primeiro = excluir(p.caminho(), &id).unwrap();
    // Outro item com o mesmo id aparece de novo na biblioteca (outro computador gravou, por exemplo).
    fs::create_dir(p.caminho().join(&id)).unwrap();
    let segundo = excluir(p.caminho(), &id).unwrap();
    assert_ne!(primeiro, segundo);
    assert!(primeiro.is_dir() && segundo.is_dir());
}

#[test]
fn excluir_item_estragado_continua_possivel() {
    let p = Pasta::nova("excluir-ruim");
    let id = gravar_um(p.caminho(), "Quebrado");
    fs::write(caminho_do_item(p.caminho(), &id), b"lixo").unwrap();
    assert!(excluir(p.caminho(), &id).is_ok());
}

#[test]
fn ler_glb_de_item_inexistente_e_erro_de_item_ausente() {
    let p = Pasta::nova("glb-ausente");
    assert_eq!(
        ler_glb(p.caminho(), "0123456789abcdef0123456789abcdef").unwrap_err(),
        ErroBiblioteca::ItemAusente
    );
}

// ------------------------------------------------------------------ cache da leitura

#[test]
fn cache_nao_relê_o_item_que_nao_mudou() {
    let p = Pasta::nova("cache-igual");
    gravar_um(p.caminho(), "Um");
    gravar_um(p.caminho(), "Dois");
    let mut cache = CacheDeLeitura::default();
    let primeira = ler_com_cache(p.caminho(), &mut cache).unwrap();
    assert_eq!(cache.leituras_completas(), 2);
    let segunda = ler_com_cache(p.caminho(), &mut cache).unwrap();
    assert_eq!(
        cache.leituras_completas(),
        2,
        "nada mudou: nenhum item foi lido de novo"
    );
    assert_eq!(primeira, segunda);
}

#[test]
fn cache_relê_so_o_item_cujo_glb_mudou_de_tamanho() {
    let p = Pasta::nova("cache-mudou");
    let id = gravar_um(p.caminho(), "Mudou");
    gravar_um(p.caminho(), "Parado");
    let mut cache = CacheDeLeitura::default();
    ler_com_cache(p.caminho(), &mut cache).unwrap();
    // O GLB de outro tamanho: a assinatura muda e o item é lido de novo (e recusado, pelo sha256).
    fs::write(
        p.caminho().join(&id).join(ARQUIVO_DO_OBJETO),
        b"outro tamanho de GLB",
    )
    .unwrap();
    let lido = ler_com_cache(p.caminho(), &mut cache).unwrap();
    assert_eq!(cache.leituras_completas(), 3);
    assert_eq!(lido.itens.len(), 1);
    assert_eq!(lido.itens[0].item.nome, "Parado");
    assert_eq!(lido.problemas.len(), 1);
}

#[test]
fn cache_de_item_que_sumiu_sai_e_a_leitura_segue() {
    let p = Pasta::nova("cache-sumiu");
    let id = gravar_um(p.caminho(), "Some");
    gravar_um(p.caminho(), "Fica");
    let mut cache = CacheDeLeitura::default();
    assert_eq!(
        ler_com_cache(p.caminho(), &mut cache).unwrap().itens.len(),
        2
    );
    fs::remove_dir_all(p.caminho().join(&id)).unwrap();
    let lido = ler_com_cache(p.caminho(), &mut cache).unwrap();
    assert_eq!(lido.itens.len(), 1);
    assert!(lido.problemas.is_empty());
    // Voltou com o mesmo nome (cópia da rede): é lido de novo, não reaproveita o que sumiu.
    let antes = cache.leituras_completas();
    gravar_um(p.caminho(), "Fica");
    ler_com_cache(p.caminho(), &mut cache).unwrap();
    assert_eq!(cache.leituras_completas(), antes + 1);
}

#[test]
fn pasta_da_biblioteca_que_some_entre_duas_leituras_diz_que_nao_existe_e_se_recupera() {
    let p = Pasta::nova("raiz-some");
    let raiz = p.caminho().join("biblioteca");
    gravar_um(&raiz, "Mesa");
    let mut cache = CacheDeLeitura::default();
    assert_eq!(ler_com_cache(&raiz, &mut cache).unwrap().itens.len(), 1);
    fs::remove_dir_all(&raiz).unwrap();
    assert_eq!(
        ler_com_cache(&raiz, &mut cache).unwrap_err(),
        ErroBiblioteca::PastaAusente
    );
    // A rede volta: o cache não atrapalha, e o item volta a aparecer.
    gravar_um(&raiz, "Mesa");
    assert_eq!(ler_com_cache(&raiz, &mut cache).unwrap().itens.len(), 1);
}

#[test]
fn glb_trocado_com_mesmo_tamanho_e_recusado_ao_inserir_mesmo_com_cache() {
    let p = Pasta::nova("cache-troca");
    let id = gravar_um(p.caminho(), "Troca");
    let mut cache = CacheDeLeitura::default();
    ler_com_cache(p.caminho(), &mut cache).unwrap();
    // Mesmo tamanho: o cache não percebe, mas a inserção confere o sha256 de novo.
    let trocado = vec![b'x'; GLB.len()];
    fs::write(p.caminho().join(&id).join(ARQUIVO_DO_OBJETO), &trocado).unwrap();
    assert!(matches!(
        ler_glb(p.caminho(), &id),
        Err(ErroBiblioteca::Estragado(_))
    ));
}

#[test]
fn item_json_que_nao_e_arquivo_vira_problema_sem_derrubar_os_outros() {
    // Simula um arquivo que não se consegue ler (aqui, uma pasta no lugar do item.json): a leitura
    // mostra o motivo e segue. Não depende de permissão, que o root não respeita.
    let p = Pasta::nova("item-ilegivel");
    let id = gravar_um(p.caminho(), "Ilegivel");
    gravar_um(p.caminho(), "Boa");
    let json = p.caminho().join(&id).join(ARQUIVO_DO_ITEM);
    fs::remove_file(&json).unwrap();
    fs::create_dir(&json).unwrap();
    let lido = ler(p.caminho()).unwrap();
    assert_eq!(lido.itens.len(), 1);
    assert_eq!(lido.itens[0].item.nome, "Boa");
    assert_eq!(lido.problemas.len(), 1);
    assert_eq!(lido.problemas[0].pasta, id);
    assert!(lido.problemas[0].motivo.contains("item.json"));
}

#[test]
fn item_sem_permissao_de_leitura_vira_problema() {
    // Só vale quando o sistema recusa a leitura: o root lê qualquer arquivo, com ou sem permissão, e aí o
    // teste diz que foi pulado (não passa por engano).
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let p = Pasta::nova("sem-permissao");
        let id = gravar_um(p.caminho(), "Trancado");
        gravar_um(p.caminho(), "Boa");
        let json = p.caminho().join(&id).join(ARQUIVO_DO_ITEM);
        fs::set_permissions(&json, fs::Permissions::from_mode(0o000)).unwrap();
        if fs::File::open(&json).is_ok() {
            fs::set_permissions(&json, fs::Permissions::from_mode(0o600)).unwrap();
            eprintln!("teste de permissão pulado: o sistema lê o arquivo sem permissão (root)");
            return;
        }
        let lido = ler(p.caminho()).unwrap();
        fs::set_permissions(&json, fs::Permissions::from_mode(0o600)).unwrap();
        assert_eq!(lido.itens.len(), 1);
        assert_eq!(lido.itens[0].item.nome, "Boa");
        assert_eq!(lido.problemas.len(), 1);
        assert_eq!(lido.problemas[0].pasta, id);
    }
}

// ------------------------------------------------------------------ I4, I5, I6, I7, menores 2, 6 e 7

/// Copia os arquivos de `origem` para `destino` com a mesma data de modificação (uma cópia da biblioteca feita
/// com as datas preservadas, como um copiar de pasta na rede).
fn copiar_com_datas(origem: &Path, destino: &Path) {
    fs::create_dir_all(destino).unwrap();
    for entrada in fs::read_dir(origem).unwrap() {
        let entrada = entrada.unwrap();
        let de = entrada.path();
        let para = destino.join(entrada.file_name());
        if de.is_dir() {
            copiar_com_datas(&de, &para);
            continue;
        }
        fs::copy(&de, &para).unwrap();
        let data = fs::metadata(&de).unwrap().modified().unwrap();
        fs::File::options()
            .write(true)
            .open(&para)
            .unwrap()
            .set_modified(data)
            .unwrap();
    }
}

#[test]
fn medida_com_zero_em_um_eixo_vai_e_volta() {
    // Quadro, tapete, figura 2D: a profundidade é zero. Guarda, e a leitura devolve a mesma medida.
    let p = Pasta::nova("medida-plana");
    criar_pasta_padrao(p.caminho()).unwrap();
    let mut item = novo("Quadro");
    item.medida_mm.profundidade = 0.0;
    let guardado =
        guardar(p.caminho(), &item, GLB, None).expect("objeto plano entra na biblioteca");
    let lido = ler(p.caminho()).unwrap();
    assert_eq!(lido.itens.len(), 1);
    assert_eq!(lido.itens[0].item.medida_mm.profundidade, 0.0);
    assert_eq!(lido.itens[0].item.medida_mm.largura, 1200.0);
    assert_eq!(lido.itens[0].item.id, guardado.id);
}

#[test]
fn medida_com_dois_eixos_zerados_e_recusada() {
    let p = Pasta::nova("medida-dois-zeros");
    let mut item = novo("Ponto");
    item.medida_mm.largura = 0.0;
    item.medida_mm.profundidade = 0.0;
    assert!(matches!(
        guardar(p.caminho(), &item, GLB, None),
        Err(ErroBiblioteca::Invalido(_))
    ));
}

#[test]
fn item_json_como_lista_vira_problema_e_editar_recusa_sem_entrar_em_panico() {
    // Um `item.json` escrito como lista, com os campos na ordem da struct, passa no serde como item. A leitura
    // recusa (não é objeto) e a edição, que mexe por nome de campo, também. Na ordem alfabética o serde já recusaria,
    // e o teste não provaria nada; por isso a ordem é a da declaração.
    const ORDEM_DA_STRUCT: [&str; 11] = [
        "formato",
        "id",
        "nome",
        "subcategoria",
        "apoio",
        "medida_mm",
        "glb_sha256",
        "glb_bytes",
        "fonte",
        "licenca",
        "receita",
    ];
    let p = Pasta::nova("json-lista");
    let id = gravar_um(p.caminho(), "Lista");
    let json = caminho_do_item(p.caminho(), &id);
    let texto: serde_json::Value = serde_json::from_slice(&fs::read(&json).unwrap()).unwrap();
    let campos = texto.as_object().unwrap();
    let lista: Vec<serde_json::Value> = ORDEM_DA_STRUCT
        .iter()
        .map(|c| campos.get(*c).cloned().unwrap_or(serde_json::Value::Null))
        .collect();
    fs::write(&json, serde_json::to_vec(&lista).unwrap()).unwrap();
    let lido = ler(p.caminho()).unwrap();
    assert!(lido.itens.is_empty(), "lista não é item");
    assert_eq!(lido.problemas.len(), 1);
    assert!(editar(p.caminho(), &id, "Outro", Subcategoria::Mesa).is_err());
}

#[test]
fn cache_de_outra_raiz_nao_reaproveita_os_itens() {
    // Cópia da biblioteca com as datas preservadas: mesmo nome, tamanho e data. O item tem de vir da pasta
    // escolhida agora, não da antiga (a miniatura e o GLB seguem o caminho do item).
    let a = Pasta::nova("cache-raiz-a");
    let b = Pasta::nova("cache-raiz-b");
    let id = gravar_um(a.caminho(), "Mesa");
    copiar_com_datas(a.caminho(), b.caminho());
    let mut cache = CacheDeLeitura::default();
    ler_com_cache(a.caminho(), &mut cache).unwrap();
    let lido = ler_com_cache(b.caminho(), &mut cache).unwrap();
    assert_eq!(lido.itens.len(), 1);
    assert_eq!(lido.itens[0].item.id, id);
    assert!(
        lido.itens[0].pasta.starts_with(b.caminho()),
        "o item veio da pasta antiga: {:?}",
        lido.itens[0].pasta
    );
}

#[test]
fn guardar_em_pasta_escolhida_ausente_da_erro_e_nao_cria_a_pasta() {
    let p = Pasta::nova("pasta-ausente-guardar");
    assert_eq!(
        guardar(p.caminho(), &novo("Mesa"), GLB, None),
        Err(ErroBiblioteca::PastaAusente)
    );
    assert!(
        !p.caminho().exists(),
        "a pasta escolhida não pode ser criada sem pedido"
    );
}

#[test]
fn pasta_padrao_e_criada_so_por_pedido_e_depois_guarda() {
    let p = Pasta::nova("pasta-padrao-criar");
    criar_pasta_padrao(p.caminho()).unwrap();
    assert!(guardar(p.caminho(), &novo("Mesa"), GLB, None).is_ok());
}

#[cfg(unix)]
#[test]
fn lixeira_que_e_link_simbolico_recusa_a_exclusao() {
    // A lixeira apontando para fora: o item não pode sair da biblioteca por ali.
    use std::os::unix::fs::symlink;
    let p = Pasta::nova("lixeira-link");
    let id = gravar_um(p.caminho(), "Mesa");
    let fora = Pasta::nova("lixeira-link-fora");
    fs::create_dir_all(fora.caminho()).unwrap();
    symlink(fora.caminho(), p.caminho().join(PASTA_DA_LIXEIRA)).unwrap();
    assert!(excluir(p.caminho(), &id).is_err());
    assert!(p.caminho().join(&id).is_dir(), "o item saiu da biblioteca");
    assert_eq!(fs::read_dir(fora.caminho()).unwrap().count(), 0);
}

/// Um nome de pasta temporária como o de [`guardar`]: código do item em 32 hex, pid e sequência.
const PARCIAL_DE_GUARDAR: &str = ".0123456789abcdef0123456789abcdef.4242-7.parcial";

/// Põe a data de modificação de uma pasta. No Windows, abrir pasta como arquivo só dá certo com a opção de
/// backup (FILE_FLAG_BACKUP_SEMANTICS) e o acesso de escrever atributos (FILE_WRITE_ATTRIBUTES); sem eles
/// o sistema responde "Access is denied".
fn mudar_data(pasta: &Path, data: SystemTime) {
    #[cfg(windows)]
    let aberta = {
        use std::os::windows::fs::OpenOptionsExt;
        fs::OpenOptions::new()
            .access_mode(0x0100)
            .custom_flags(0x0200_0000)
            .open(pasta)
    };
    #[cfg(not(windows))]
    let aberta = fs::File::open(pasta);
    aberta.unwrap().set_modified(data).unwrap();
}

/// Põe a data de modificação de uma pasta há `dias` dias (a idade que a limpeza confere).
fn envelhecer(pasta: &Path, dias: u64) {
    mudar_data(
        pasta,
        SystemTime::now() - Duration::from_secs(dias * 24 * 3600),
    );
}

#[test]
fn leitura_nao_apaga_gravacao_interrompida_antiga() {
    // Ler é só ler: a pasta `.parcial` antiga fica até a próxima gravação, que é quem limpa.
    let p = Pasta::nova("parcial-ler");
    fs::create_dir_all(p.caminho()).unwrap();
    let velha = p.caminho().join(PARCIAL_DE_GUARDAR);
    fs::create_dir(&velha).unwrap();
    envelhecer(&velha, 3);
    ler(p.caminho()).unwrap();
    assert!(velha.exists(), "a leitura não pode apagar a pasta parcial");
}

#[test]
fn guardar_limpa_so_a_parcial_antiga_do_formato_de_guardar() {
    // Gravação interrompida de mais de um dia sai ao guardar; a recente fica (outro computador pode estar
    // gravando); e pasta com ponto e `.parcial` que não é deste formato fica, mesmo velha.
    let p = Pasta::nova("parcial-guardar");
    fs::create_dir_all(p.caminho()).unwrap();
    let velha = p.caminho().join(PARCIAL_DE_GUARDAR);
    let recente = p
        .caminho()
        .join(".fedcba9876543210fedcba9876543210.1-1.parcial");
    let estranha = p.caminho().join(".minha-pasta.parcial");
    for pasta in [&velha, &recente, &estranha] {
        fs::create_dir(pasta).unwrap();
    }
    envelhecer(&velha, 2);
    envelhecer(&estranha, 2);
    guardar(p.caminho(), &novo("Mesa"), GLB, None).unwrap();
    assert!(!velha.exists(), "a gravação interrompida antiga devia sair");
    assert!(recente.exists(), "a gravação recente não pode sair");
    assert!(estranha.exists(), "pasta que não é de guardar não se apaga");
}

#[cfg(unix)]
#[test]
fn erro_passageiro_de_leitura_nao_fica_no_cache() {
    // Um GLB que não abre numa leitura (rede caiu, antivírus segurando) e abre na seguinte não pode continuar
    // recusado. Só vale quando o sistema recusa a leitura: o root lê qualquer arquivo, e aí o teste é pulado.
    use std::os::unix::fs::PermissionsExt;
    let p = Pasta::nova("io-passageiro");
    let id = gravar_um(p.caminho(), "Mesa");
    let glb = p.caminho().join(&id).join(ARQUIVO_DO_OBJETO);
    fs::set_permissions(&glb, fs::Permissions::from_mode(0o000)).unwrap();
    if fs::File::open(&glb).is_ok() {
        fs::set_permissions(&glb, fs::Permissions::from_mode(0o600)).unwrap();
        eprintln!("teste de erro passageiro pulado: o sistema lê o arquivo sem permissão (root)");
        return;
    }
    let mut cache = CacheDeLeitura::default();
    let com_falha = ler_com_cache(p.caminho(), &mut cache).unwrap();
    fs::set_permissions(&glb, fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(com_falha.problemas.len(), 1);
    let depois = ler_com_cache(p.caminho(), &mut cache).unwrap();
    assert_eq!(depois.itens.len(), 1, "o erro passageiro ficou no cache");
    assert!(depois.problemas.is_empty());
}

#[test]
fn erro_de_leitura_nao_fica_no_cache_sem_depender_de_permissao() {
    // I4: um leitor que falha uma vez ao ler o item.json (a rede caiu) não pode deixar o item recusado no cache.
    // Sem permissão de arquivo, então vale também como root.
    use std::cell::Cell;
    use std::io::{self, Read};
    let p = Pasta::nova("io-leitor-injetado");
    gravar_um(p.caminho(), "Mesa");
    let falhas = Cell::new(1u32);
    let leitor = |caminho: &Path, limite: u64| -> io::Result<Vec<u8>> {
        if falhas.get() > 0 && caminho.ends_with(ARQUIVO_DO_ITEM) {
            falhas.set(falhas.get() - 1);
            return Err(io::Error::other("a rede caiu"));
        }
        let mut bytes = Vec::new();
        fs::File::open(caminho)?
            .take(limite.saturating_add(1))
            .read_to_end(&mut bytes)?;
        Ok(bytes)
    };
    let mut cache = CacheDeLeitura::default();
    let com_falha = biblioteca::ler_com_cache_com_leitor(p.caminho(), &mut cache, &leitor).unwrap();
    assert!(com_falha.itens.is_empty());
    assert_eq!(
        com_falha.problemas.len(),
        1,
        "a falha de leitura aparece como problema"
    );
    let depois = biblioteca::ler_com_cache_com_leitor(p.caminho(), &mut cache, &leitor).unwrap();
    assert_eq!(
        depois.itens.len(),
        1,
        "a falha passageira não pode ficar no cache"
    );
    assert!(depois.problemas.is_empty());
    assert_eq!(
        cache.leituras_completas(),
        2,
        "a segunda leitura refez o item, não usou o cache"
    );
}

// ------------------------------------------------------------------ crédito do objeto

fn credito_de_teste() -> serde_json::Value {
    serde_json::json!({
        "titulo": "Cadeira (original)",
        "autor": "Maria de Teste",
        "url": "https://exemplo.org/cadeira",
        "licenca": "CC-BY-4.0",
        "alterado": "malha simplificada no Axiordos Arq",
        "fonte": "Exemplo",
        "aviso": "Copyright Maria de Teste",
    })
}

#[test]
fn credito_vai_e_volta_no_item_com_todos_os_campos() {
    let p = Pasta::nova("credito-ida");
    criar_pasta_padrao(p.caminho()).unwrap();
    let mut item = novo("Cadeira CC");
    item.credito = Some(credito_de_teste());
    let gravado = guardar(p.caminho(), &item, GLB, None).unwrap();
    assert_eq!(gravado.credito, Some(credito_de_teste()));
    assert_eq!(
        gravado.formato, FORMATO_COM_CREDITO,
        "item com crédito grava a versão 2"
    );
    let lido = ler(p.caminho()).unwrap();
    assert!(lido.problemas.is_empty(), "{:?}", lido.problemas);
    assert_eq!(lido.itens[0].item.credito, Some(credito_de_teste()));
    // Gravado no arquivo, em campo que o item antigo não tem.
    let texto = fs::read_to_string(caminho_do_item(p.caminho(), &gravado.id)).unwrap();
    assert!(texto.contains("\"aviso\""), "{texto}");
}

#[test]
fn item_sem_credito_nao_grava_a_chave_e_le_sem_credito() {
    let p = Pasta::nova("credito-antigo");
    let id = gravar_um(p.caminho(), "Mesa antiga");
    let texto = fs::read_to_string(caminho_do_item(p.caminho(), &id)).unwrap();
    assert!(!texto.contains("credito"), "{texto}");
    let lido = ler(p.caminho()).unwrap();
    assert!(lido.problemas.is_empty(), "{:?}", lido.problemas);
    assert_eq!(lido.itens[0].item.credito, None);
}

#[test]
fn item_sem_credito_grava_formato_1_byte_a_byte_como_antes() {
    // Sem crédito, o arquivo é exatamente a serialização do item de versão 1: o programa de teto 1 o lê e o
    // regrava igual.
    let p = Pasta::nova("formato-sem-credito");
    criar_pasta_padrao(p.caminho()).unwrap();
    let gravado = guardar(p.caminho(), &novo("Mesa"), GLB, None).unwrap();
    assert_eq!(gravado.formato, FORMATO);
    let bytes = fs::read(caminho_do_item(p.caminho(), &gravado.id)).unwrap();
    assert_eq!(bytes, serde_json::to_vec_pretty(&gravado).unwrap());
    assert!(!String::from_utf8(bytes).unwrap().contains("credito"));
}

#[test]
fn item_com_credito_editado_continua_na_versao_2() {
    let p = Pasta::nova("formato-editar");
    criar_pasta_padrao(p.caminho()).unwrap();
    let mut item = novo("Cadeira");
    item.credito = Some(credito_de_teste());
    let gravado = guardar(p.caminho(), &item, GLB, None).unwrap();
    editar(p.caminho(), &gravado.id, "Cadeira nova", Subcategoria::Mesa).unwrap();
    let texto = fs::read_to_string(caminho_do_item(p.caminho(), &gravado.id)).unwrap();
    let json: serde_json::Value = serde_json::from_str(&texto).unwrap();
    assert_eq!(json["formato"], serde_json::json!(FORMATO_COM_CREDITO));
}

#[test]
fn item_de_versao_3_e_recusado_com_mensagem_de_programa_mais_novo() {
    let p = Pasta::nova("formato-3");
    let id = gravar_um(p.caminho(), "Futuro");
    let caminho = caminho_do_item(p.caminho(), &id);
    let mut json: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&caminho).unwrap()).unwrap();
    json["formato"] = serde_json::json!(3);
    fs::write(&caminho, serde_json::to_string(&json).unwrap()).unwrap();
    let lido = ler(p.caminho()).unwrap();
    assert!(lido.itens.is_empty());
    assert_eq!(lido.problemas.len(), 1);
    assert!(
        lido.problemas[0].motivo.contains("programa mais novo"),
        "{:?}",
        lido.problemas
    );
}

#[test]
fn credito_com_tipo_errado_no_item_json_nao_impede_ler_o_item() {
    let p = Pasta::nova("credito-hostil");
    let id = gravar_um(p.caminho(), "Mesa");
    let caminho = caminho_do_item(p.caminho(), &id);
    for hostil in [
        serde_json::json!(42),
        serde_json::json!("texto solto"),
        serde_json::json!([1, 2, {"titulo": "x"}]),
        serde_json::json!({"titulo": {"aninhado": [null, true]}}),
    ] {
        let mut json: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&caminho).unwrap()).unwrap();
        json["credito"] = hostil.clone();
        fs::write(&caminho, serde_json::to_string(&json).unwrap()).unwrap();
        let lido = ler(p.caminho()).unwrap();
        assert!(lido.problemas.is_empty(), "{hostil}: {:?}", lido.problemas);
        assert_eq!(lido.itens.len(), 1, "{hostil}");
        assert_eq!(
            lido.itens[0].item.credito,
            Some(hostil),
            "o valor sai como veio"
        );
    }
}

#[test]
fn credito_grande_demais_e_recusado_ao_guardar() {
    let p = Pasta::nova("credito-grande");
    criar_pasta_padrao(p.caminho()).unwrap();
    let mut item = novo("Cadeira");
    item.credito = Some(serde_json::json!({ "alterado": "x".repeat(20_000) }));
    assert!(matches!(
        guardar(p.caminho(), &item, GLB, None),
        Err(ErroBiblioteca::Invalido(_))
    ));
    let mut nao_mapa = novo("Cadeira");
    nao_mapa.credito = Some(serde_json::json!([1]));
    assert!(matches!(
        guardar(p.caminho(), &nao_mapa, GLB, None),
        Err(ErroBiblioteca::Invalido(_))
    ));
}

#[test]
fn editar_nome_nao_toca_no_credito() {
    let p = Pasta::nova("credito-editar");
    criar_pasta_padrao(p.caminho()).unwrap();
    let mut item = novo("Cadeira");
    item.credito = Some(credito_de_teste());
    let gravado = guardar(p.caminho(), &item, GLB, None).unwrap();
    editar(p.caminho(), &gravado.id, "Cadeira nova", Subcategoria::Mesa).unwrap();
    let lido = ler(p.caminho()).unwrap();
    assert_eq!(lido.itens[0].item.nome, "Cadeira nova");
    assert_eq!(lido.itens[0].item.credito, Some(credito_de_teste()));
}
