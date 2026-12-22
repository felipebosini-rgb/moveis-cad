//! Trazer materiais do acervo para o projeto: as imagens (cor, relevo e rugosidade) viram recursos do
//! projeto e a foto de cor aparece em `imagens_dos_materiais`. Acervo de teste montado numa pasta
//! temporária, com PNGs pequenos gerados aqui e os textos de licença do próprio `acervo/LICENCAS`.

use std::fs;
use std::path::{Path, PathBuf};

use acervo::{Acervos, sha256_hex};
use catalogo::CatalogoDaEmpresa;
use editor::movel::ErroEdicao;
use editor::{Sessao, materiais_do_acervo};
use modelo::{AparenciaMaterial, Material, OrigemAcervo, Projeto, Recurso, TipoMaterial};
use serde_json::json;

/// Pasta temporária apagada ao sair do teste.
struct Pasta(PathBuf);

impl Pasta {
    fn nova(nome: &str) -> Pasta {
        let caminho =
            std::env::temp_dir().join(format!("axiordos-acervo-{}-{nome}", std::process::id()));
        let _ = fs::remove_dir_all(&caminho);
        fs::create_dir_all(&caminho).expect("cria a pasta temporária");
        Pasta(caminho)
    }
}

impl Drop for Pasta {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// PNG de 1 x 1 pixel com a cor `valor` em cinza (válido para qualquer leitor, e distinto por `valor`).
fn png(valor: u8) -> Vec<u8> {
    fn crc32(bytes: &[u8]) -> u32 {
        let mut crc = 0xffff_ffffu32;
        for &b in bytes {
            crc ^= u32::from(b);
            for _ in 0..8 {
                let mascara = (crc & 1).wrapping_neg();
                crc = (crc >> 1) ^ (0xedb8_8320 & mascara);
            }
        }
        !crc
    }
    fn adler32(bytes: &[u8]) -> u32 {
        let (mut a, mut b) = (1u32, 0u32);
        for &x in bytes {
            a = (a + u32::from(x)) % 65521;
            b = (b + a) % 65521;
        }
        (b << 16) | a
    }
    fn bloco(saida: &mut Vec<u8>, tipo: &[u8; 4], dados: &[u8]) {
        saida.extend_from_slice(&(dados.len() as u32).to_be_bytes());
        let mut com_tipo = tipo.to_vec();
        com_tipo.extend_from_slice(dados);
        saida.extend_from_slice(&com_tipo);
        saida.extend_from_slice(&crc32(&com_tipo).to_be_bytes());
    }
    // Linha de filtro (0) e um pixel RGB; zlib com um bloco "stored".
    let bruto = [0u8, valor, valor, valor];
    let tamanho = bruto.len() as u16;
    let mut zlib = vec![0x78, 0x01, 0x01];
    zlib.extend_from_slice(&tamanho.to_le_bytes());
    zlib.extend_from_slice(&(!tamanho).to_le_bytes());
    zlib.extend_from_slice(&bruto);
    zlib.extend_from_slice(&adler32(&bruto).to_be_bytes());
    let mut saida = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    bloco(
        &mut saida,
        b"IHDR",
        &[0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0, 0, 0],
    );
    bloco(&mut saida, b"IDAT", &zlib);
    bloco(&mut saida, b"IEND", &[]);
    saida
}

/// Monta o acervo de teste: `Wood049` (cor, relevo, rugosidade; revisão 2) e `Stone001` (cor igual à
/// de `Wood049`, relevo e rugosidade próprios). O manifesto passa na validação do pacote `acervo`.
fn montar_acervo(pasta: &Path) -> Acervos {
    fs::create_dir_all(pasta.join("materiais")).unwrap();
    fs::create_dir_all(pasta.join("LICENCAS")).unwrap();
    fs::write(
        pasta.join("LICENCAS/CC0-1.0.txt"),
        include_bytes!("../../../acervo/LICENCAS/CC0-1.0.txt"),
    )
    .unwrap();
    fs::write(
        pasta.join("LICENCAS/Apache-2.0.txt"),
        include_bytes!("../../../acervo/LICENCAS/Apache-2.0.txt"),
    )
    .unwrap();
    let cor_wood = png(40);
    let arquivos = [
        ("materiais/Wood049_cor.png", "cor", cor_wood.clone()),
        ("materiais/Wood049_relevo.png", "relevo", png(120)),
        ("materiais/Wood049_rugosidade.png", "rugosidade", png(200)),
        ("materiais/Stone001_cor.png", "cor", cor_wood),
        ("materiais/Stone001_relevo.png", "relevo", png(60)),
        ("materiais/Stone001_rugosidade.png", "rugosidade", png(90)),
    ];
    let mut registros = Vec::new();
    for (caminho, papel, bytes) in &arquivos {
        fs::write(pasta.join(caminho), bytes).unwrap();
        registros.push(json!({
            "caminho": caminho,
            "papel": papel,
            "sha256": sha256_hex(bytes),
            "bytes": bytes.len(),
        }));
    }
    let manifesto = json!({
        "formato": 1,
        "versao": "acervo-v1",
        "itens": [
            {
                "id": "ambientcg/Wood049",
                "revisao": 2,
                "nome": "Carvalho de teste",
                "categoria": "madeira",
                "fonte": "ambientCG",
                "url": "https://ambientcg.com/view?id=Wood049",
                "autor": "ambientCG",
                "licenca": "CC0-1.0",
                "obtido_em": "2026-12-05",
                "arquivos": &registros[0..3],
                "tamanho_mm": [2750.0, 1850.0],
                "valores": { "rugosidade": 0.4, "metal": 0.0 },
                "alterado": "sem alteração"
            },
            {
                "id": "ambientcg/Stone001",
                "revisao": 1,
                "nome": "Pedra de teste",
                "categoria": "pedra",
                "fonte": "ambientCG",
                "url": "https://ambientcg.com/view?id=Stone001",
                "autor": "ambientCG",
                "licenca": "CC0-1.0",
                "obtido_em": "2026-12-05",
                "arquivos": &registros[3..6],
                "tamanho_mm": [600.0, 600.0],
                "alterado": "sem alteração"
            }
        ]
    });
    fs::write(
        pasta.join("acervo.json"),
        serde_json::to_vec_pretty(&manifesto).unwrap(),
    )
    .unwrap();
    Acervos::abrir_um(pasta).expect("o acervo de teste abre")
}

/// Cópia de catálogo de um material com origem no acervo (sem textura, como o catálogo grava).
fn copia_do_catalogo(nome: &str, codigo: &str, id: &str, revisao: u32) -> Material {
    Material {
        nome: nome.into(),
        codigo: codigo.into(),
        revisao: 1,
        codigos_externos: Default::default(),
        tipo: TipoMaterial::Outro,
        cor: None,
        textura: None,
        aparencia: Some(AparenciaMaterial {
            acervo: Some(OrigemAcervo {
                id: id.into(),
                revisao,
                licenca: "CC0-1.0".into(),
            }),
            ..AparenciaMaterial::default()
        }),
    }
}

fn catalogo(materiais: Vec<Material>) -> CatalogoDaEmpresa {
    CatalogoDaEmpresa {
        materiais,
        ..CatalogoDaEmpresa::default()
    }
}

/// Os hashes dos recursos do projeto, em ordem.
fn hashes(projeto: &Projeto) -> Vec<String> {
    let mut v: Vec<String> = projeto
        .recursos()
        .iter()
        .map(|(_, r): (_, &Recurso)| r.hash.clone())
        .collect();
    v.sort();
    v
}

#[test]
fn trazer_com_acervo_poe_as_tres_imagens_e_o_material_as_referencia() {
    let pasta = Pasta::nova("tres-imagens");
    let acervo = montar_acervo(&pasta.0.join("acervo"));
    let c = catalogo(vec![copia_do_catalogo(
        "Carvalho",
        "CARV",
        "ambientcg/Wood049",
        2,
    )]);
    let mut s = Sessao::nova();

    let (id, avisos) = s
        .trazer_material_do_catalogo(&c, "CARV", Some(&acervo))
        .expect("traz o material");
    assert!(avisos.is_empty(), "{avisos:?}");
    assert_eq!(s.projeto().recursos().len(), 3);
    let m = s.projeto().obter(id).expect("o material");
    let textura = m.textura.expect("a cor vira textura");
    let mapas = m
        .aparencia
        .as_ref()
        .and_then(|a| a.mapas.clone())
        .expect("mapas");
    let relevo = mapas.relevo.expect("relevo");
    let rugosidade = mapas.rugosidade.expect("rugosidade");
    // As fotos da sessão são os bytes conferidos do acervo.
    let imagens = s.imagens_dos_materiais();
    assert_eq!(imagens.len(), 3);
    let cor = acervo
        .ler_arquivo("ambientcg/Wood049", acervo::Papel::Cor)
        .unwrap();
    assert_eq!(imagens[&textura].as_ref(), cor.as_slice());
    assert!(imagens.contains_key(&relevo) && imagens.contains_key(&rugosidade));
    // O recurso da cor é a linha com o hash do conteúdo e o nome de origem do acervo.
    let linha = s.projeto().obter(textura).expect("a linha");
    assert_eq!(linha.hash, sha256_hex(&cor));
    assert_eq!(linha.extensao, "png");
    assert_eq!(linha.nome_original, "ambientcg/Wood049/cor.png");
    s.projeto().validar().expect("o projeto confere");
}

#[test]
fn trazer_de_novo_reaproveita_o_material_e_os_recursos() {
    let pasta = Pasta::nova("de-novo");
    let acervo = montar_acervo(&pasta.0.join("acervo"));
    let c = catalogo(vec![copia_do_catalogo(
        "Carvalho",
        "CARV",
        "ambientcg/Wood049",
        2,
    )]);
    let mut s = Sessao::nova();
    let (primeiro, _) = s
        .trazer_material_do_catalogo(&c, "CARV", Some(&acervo))
        .unwrap();
    let recursos_antes = hashes(s.projeto());
    let materiais_antes = s.projeto().materiais().len();

    let (segundo, avisos) = s
        .trazer_material_do_catalogo(&c, "CARV", Some(&acervo))
        .unwrap();
    assert_eq!(segundo, primeiro);
    assert!(avisos.is_empty());
    assert_eq!(hashes(s.projeto()), recursos_antes);
    assert_eq!(s.projeto().materiais().len(), materiais_antes);
}

#[test]
fn dois_materiais_com_a_mesma_imagem_guardam_um_recurso_so() {
    let pasta = Pasta::nova("mesma-imagem");
    let acervo = montar_acervo(&pasta.0.join("acervo"));
    let c = catalogo(vec![
        copia_do_catalogo("Carvalho", "CARV", "ambientcg/Wood049", 2),
        copia_do_catalogo("Pedra", "PEDRA", "ambientcg/Stone001", 1),
    ]);
    let mut s = Sessao::nova();
    let (carvalho, _) = s
        .trazer_material_do_catalogo(&c, "CARV", Some(&acervo))
        .unwrap();
    let (pedra, _) = s
        .trazer_material_do_catalogo(&c, "PEDRA", Some(&acervo))
        .unwrap();
    // Cor igual nos dois: um recurso só. Seis imagens no acervo de teste, cinco conteúdos distintos.
    assert_eq!(s.projeto().recursos().len(), 5);
    let textura_carvalho = s.projeto().obter(carvalho).unwrap().textura;
    let textura_pedra = s.projeto().obter(pedra).unwrap().textura;
    assert_eq!(textura_carvalho, textura_pedra);
    assert_eq!(s.imagens_dos_materiais().len(), 5);
    s.projeto().validar().expect("o projeto confere");
}

#[test]
fn sem_acervo_o_material_vai_sem_imagens_e_com_aviso() {
    let pasta = Pasta::nova("sem-acervo");
    let _acervo = montar_acervo(&pasta.0.join("acervo"));
    let c = catalogo(vec![copia_do_catalogo(
        "Carvalho",
        "CARV",
        "ambientcg/Wood049",
        2,
    )]);
    let mut s = Sessao::nova();

    let (id, avisos) = s.trazer_material_do_catalogo(&c, "CARV", None).unwrap();
    assert_eq!(avisos.len(), 1, "{avisos:?}");
    assert!(
        avisos[0].contains("acervo não está instalado"),
        "{avisos:?}"
    );
    let m = s.projeto().obter(id).unwrap();
    assert_eq!(m.textura, None);
    assert!(m.aparencia.as_ref().is_some_and(|a| a.mapas.is_none()));
    // A origem fica, para a cópia dar o crédito e avisar uma revisão nova depois.
    assert!(m.aparencia.as_ref().is_some_and(|a| a.acervo.is_some()));
    assert_eq!(s.projeto().recursos().len(), 0);
    assert!(s.imagens_dos_materiais().is_empty());
}

#[test]
fn revisao_diferente_no_acervo_vai_sem_imagens_e_com_aviso() {
    let pasta = Pasta::nova("revisao");
    let acervo = montar_acervo(&pasta.0.join("acervo"));
    // O acervo tem o Wood049 na revisão 2; a cópia pede a revisão 1.
    let c = catalogo(vec![copia_do_catalogo(
        "Carvalho",
        "CARV",
        "ambientcg/Wood049",
        1,
    )]);
    let mut s = Sessao::nova();

    let (id, avisos) = s
        .trazer_material_do_catalogo(&c, "CARV", Some(&acervo))
        .unwrap();
    assert_eq!(avisos.len(), 1, "{avisos:?}");
    assert!(avisos[0].contains("revisão"), "{avisos:?}");
    assert_eq!(s.projeto().obter(id).unwrap().textura, None);
    assert_eq!(s.projeto().recursos().len(), 0);
}

#[test]
fn material_do_acervo_cria_e_reaproveita_sem_catalogo() {
    let pasta = Pasta::nova("direto");
    let acervo = montar_acervo(&pasta.0.join("acervo"));
    let mut s = Sessao::nova();

    let id = s
        .material_do_acervo(&acervo, "ambientcg/Wood049")
        .expect("cria");
    let m = s.projeto().obter(id).unwrap();
    assert_eq!(m.codigo, "acervo:ambientcg/Wood049");
    assert_eq!(m.nome, "Carvalho de teste");
    assert_eq!(m.revisao, 2);
    assert_eq!(m.tipo, TipoMaterial::Outro);
    assert!(m.textura.is_some());
    let a = m.aparencia.as_ref().unwrap();
    assert_eq!(a.tamanho_mm, Some([2750.0, 1850.0]));
    assert_eq!(a.rugosidade, Some(0.4));
    assert_eq!(a.metalico, Some(0.0));
    assert_eq!(a.acervo.as_ref().unwrap().licenca, "CC0-1.0");
    let mapas = a.mapas.as_ref().expect("mapas");
    assert!(mapas.relevo.is_some() && mapas.rugosidade.is_some());
    assert_eq!(s.projeto().recursos().len(), 3);

    // Pedir de novo devolve o mesmo material, sem recurso nem material novo.
    let de_novo = s.material_do_acervo(&acervo, "ambientcg/Wood049").unwrap();
    assert_eq!(de_novo, id);
    assert_eq!(s.projeto().materiais().len(), 1);
    assert_eq!(s.projeto().recursos().len(), 3);
}

#[test]
fn material_do_acervo_recusa_item_que_nao_existe() {
    let pasta = Pasta::nova("ausente");
    let acervo = montar_acervo(&pasta.0.join("acervo"));
    let mut s = Sessao::nova();
    let erro = s
        .material_do_acervo(&acervo, "ambientcg/NaoExiste")
        .unwrap_err();
    assert!(matches!(erro, ErroEdicao::Acervo(_)), "{erro:?}");
    assert!(s.projeto().materiais().is_empty());
}

#[test]
fn ler_imagens_confere_o_que_o_manifesto_diz() {
    let pasta = Pasta::nova("ler");
    let acervo = montar_acervo(&pasta.0.join("acervo"));
    let imagens = materiais_do_acervo::ler_imagens(&acervo, "ambientcg/Wood049").unwrap();
    assert_eq!(imagens.extensao_cor, "png");
    assert!(imagens.relevo.is_some() && imagens.rugosidade.is_some());
    // Um arquivo trocado depois do manifesto não passa.
    fs::write(pasta.0.join("acervo/materiais/Wood049_cor.png"), png(7)).unwrap();
    assert!(materiais_do_acervo::ler_imagens(&acervo, "ambientcg/Wood049").is_err());
}

/// Trazer com o acervo e depois sem ele (outra máquina, acervo removido): a cópia que já tem as
/// imagens é reaproveitada. Não nasce um segundo material com o mesmo código e revisão.
#[test]
fn trazer_sem_acervo_depois_de_com_acervo_reaproveita_a_copia() {
    let pasta = Pasta::nova("reaproveita");
    let acervo = montar_acervo(&pasta.0.join("acervo"));
    let c = catalogo(vec![copia_do_catalogo(
        "Carvalho",
        "CARV",
        "ambientcg/Wood049",
        2,
    )]);
    let mut s = Sessao::nova();
    let (a, _) = s
        .trazer_material_do_catalogo(&c, "CARV", Some(&acervo))
        .unwrap();
    let (b, avisos) = s.trazer_material_do_catalogo(&c, "CARV", None).unwrap();
    assert_eq!(a, b, "devia reaproveitar a cópia que já tem as imagens");
    assert!(avisos.is_empty(), "{avisos:?}");
    let copias = s
        .projeto()
        .materiais()
        .iter()
        .filter(|(_, m)| m.codigo == "CARV")
        .count();
    assert_eq!(copias, 1);
    assert_eq!(s.projeto().recursos().len(), 3);
    s.projeto().validar().expect("o projeto valida");
}

/// Uma ação recusada (o painel do móvel: trazer a cópia e depois editar) não deixa a cópia nem as três
/// imagens no projeto, nem passo no histórico: a ação inteira é um passo único, e a recusa o descarta.
#[test]
fn edicao_recusada_depois_de_trazer_do_acervo_nao_deixa_copia_nem_imagens() {
    let pasta = Pasta::nova("recusa");
    let acervo = montar_acervo(&pasta.0.join("acervo"));
    let c = catalogo(vec![copia_do_catalogo(
        "Carvalho",
        "CARV",
        "ambientcg/Wood049",
        2,
    )]);
    let mut s = Sessao::nova();
    let passos = s.historico().passos_desfazer();
    let _ = s.desfazendo_copias_se_falhar(|sessao| -> Result<(), String> {
        sessao.passo_unico(|sessao| {
            sessao
                .trazer_material_do_catalogo(&c, "CARV", Some(&acervo))
                .unwrap();
            Err("recusada".into())
        })
    });
    assert_eq!(s.projeto().materiais().iter().count(), 0, "a cópia ficou");
    assert_eq!(s.projeto().recursos().len(), 0, "as imagens ficaram");
    assert_eq!(s.historico().passos_desfazer(), passos, "um passo ficou");
    assert!(!s.tem_registros_pendentes());
}

/// Fora de um passo único, trazer a cópia do acervo é um passo do histórico ("Trazer … do catálogo"):
/// uma falha depois dela não a tira, e desfazer tira a cópia com as imagens.
#[test]
fn trazer_do_acervo_fora_de_passo_entra_no_historico() {
    let pasta = Pasta::nova("fora-do-passo");
    let acervo = montar_acervo(&pasta.0.join("acervo"));
    let c = catalogo(vec![copia_do_catalogo(
        "Carvalho",
        "CARV",
        "ambientcg/Wood049",
        2,
    )]);
    let mut s = Sessao::nova();
    let _ = s.desfazendo_copias_se_falhar(|sessao| -> Result<(), String> {
        sessao
            .trazer_material_do_catalogo(&c, "CARV", Some(&acervo))
            .unwrap();
        Err("recusada".into())
    });
    assert_eq!(s.projeto().materiais().iter().count(), 1, "a cópia fica");
    assert_eq!(s.historico().passos_desfazer(), 1);

    assert_eq!(s.desfazer().as_deref(), Some("Trazer Carvalho do catálogo"));
    assert_eq!(s.projeto().materiais().iter().count(), 0);
    assert_eq!(s.projeto().recursos().len(), 0, "as imagens saem com ela");
    s.projeto().validar().expect("o projeto confere");
}

/// Duas cópias trazidas numa ação só (`passo_unico`) são um passo de desfazer, com o nome da última.
#[test]
fn passo_unico_junta_os_trazeres_num_passo_so() {
    let pasta = Pasta::nova("passo-unico");
    let acervo = montar_acervo(&pasta.0.join("acervo"));
    let c = catalogo(vec![
        copia_do_catalogo("Carvalho", "CARV", "ambientcg/Wood049", 2),
        copia_do_catalogo("Pedra", "PEDRA", "ambientcg/Stone001", 1),
    ]);
    let mut s = Sessao::nova();
    let passos = s.historico().passos_desfazer();
    let r: Result<(), String> = s.passo_unico(|sessao| {
        sessao
            .trazer_material_do_catalogo(&c, "CARV", Some(&acervo))
            .map_err(|e| e.to_string())?;
        sessao
            .trazer_material_do_catalogo(&c, "PEDRA", Some(&acervo))
            .map_err(|e| e.to_string())?;
        Ok(())
    });
    assert!(r.is_ok());
    assert_eq!(s.historico().passos_desfazer(), passos + 1, "um passo só");

    assert_eq!(s.desfazer().as_deref(), Some("Trazer Pedra do catálogo"));
    assert_eq!(s.projeto().materiais().iter().count(), 0, "as duas saem");
    assert_eq!(s.projeto().recursos().len(), 0);
    assert!(s.desfazer().is_none(), "não sobra passo");
    s.projeto().validar().expect("o projeto confere");
}
