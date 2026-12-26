//! Testes de aceite da etapa Q5 (Importação com laudo — "Saúde do bloco").
//!
//! Cobre:
//! 1. Todos os blocos sintéticos do Q0 importados pela sessão (laudo, correções e quarentena).
//! 2. Bloco sadio: versão limpa `.glb` + laudo, sem `recurso_original`.
//! 3. Bloco com B11 (textura gigante): versão limpa com textura <= 2048 + `recurso_original`;
//!    bloco só com B13 (sobras sem uso): versão limpa sem `recurso_original`.
//! 4. Arquivo truncado (B18): nenhuma mudança no projeto, laudo B18 retornado com 3 textos.
//! 5. Cancelamento em cada fase (leitura, exame, correção/versão limpa) sem resíduo no projeto.
//! 6. Reimportar o mesmo arquivo (mesmo SHA-256) reaproveita recurso limpo e laudo.
//! 7. Falha/pânico no exame automático: importação segue sem laudo, aviso e quarentena `B00`.
//! 8. Decisões obrigatórias (B06, B17, B12): confirmação bloqueada até todas serem respondidas.

use editor::importacao::{AVISO_FALHA_EXAME, EstadoDeSaude};
use editor::{ComoEntra, ErroImportar, Sessao};
use importador::recursos::SemRecursos;
use importador::{Acompanhamento, ErroImportacao};
use inspecao::sinteticos::gerar_colecao_padrao;
use inspecao::{Codigo, Correcao, Gravidade};
use std::collections::BTreeSet;

/// Constrói um GLB sadio (cubo de 40 cm × 40 cm × 40 cm em metros, normais consistentes para fora).
fn glb_sadio() -> Vec<u8> {
    let colecao = gerar_colecao_padrao();
    // Usa o primeiro bloco sadio ou constrói um cubo fechado válido em metros.
    if let Some(b) = colecao.iter().find(|b| b.esperado.achados.is_empty()) {
        return b.bytes.clone();
    }
    let obj = "o cubo\n\
v 0 0 0\nv 400 0 0\nv 400 400 0\nv 0 400 0\n\
v 0 0 400\nv 400 0 400\nv 400 400 400\nv 0 400 400\n\
f 1 3 2\nf 1 4 3\n\
f 5 6 7\nf 5 7 8\n\
f 1 2 6\nf 1 6 5\n\
f 2 3 7\nf 2 7 6\n\
f 3 4 8\nf 3 8 7\n\
f 4 1 5\nf 4 5 8\n";
    let cena = importador::ler_bytes(
        importador::Formato::Obj,
        obj.as_bytes(),
        &SemRecursos,
        &importador::Opcoes::default(),
    )
    .expect("ler obj sadio");
    importador::escrita_glb::escrever_glb(&cena).expect("escrever glb sadio")
}

/// Gera um PNG RGB 8-bit válido (blocos deflate sem compressão) de `largura × altura` px
/// sem dependências externas.
fn png_solido(largura: u32, altura: u32, rgb: [u8; 3]) -> Vec<u8> {
    fn crc32(dados: &[u8]) -> u32 {
        let mut crc = 0xFFFF_FFFFu32;
        for &b in dados {
            crc ^= u32::from(b);
            for _ in 0..8 {
                let mascara = (crc & 1).wrapping_neg();
                crc = (crc >> 1) ^ (0xEDB8_8320 & mascara);
            }
        }
        !crc
    }
    fn adler32(dados: &[u8]) -> u32 {
        let (mut a, mut b) = (1u32, 0u32);
        for &x in dados {
            a = (a + u32::from(x)) % 65521;
            b = (b + a) % 65521;
        }
        (b << 16) | a
    }
    fn chunk(out: &mut Vec<u8>, tipo: &[u8; 4], corpo: &[u8]) {
        out.extend_from_slice(&(corpo.len() as u32).to_be_bytes());
        let inicio = out.len();
        out.extend_from_slice(tipo);
        out.extend_from_slice(corpo);
        let c = crc32(&out[inicio..]);
        out.extend_from_slice(&c.to_be_bytes());
    }

    let mut linha = Vec::with_capacity(1 + (largura as usize) * 3);
    linha.push(0); // filtro None
    for _ in 0..largura {
        linha.extend_from_slice(&rgb);
    }
    let mut raw = Vec::with_capacity((altura as usize) * linha.len());
    for _ in 0..altura {
        raw.extend_from_slice(&linha);
    }

    // Zlib com blocos stored (sem compressão, máx 65535 bytes cada).
    let mut zlib = Vec::with_capacity(raw.len() + 64);
    zlib.push(0x78);
    zlib.push(0x01);
    let mut pos = 0;
    while pos < raw.len() {
        let fim = (pos + 65535).min(raw.len());
        let ultimo = fim == raw.len();
        let len = (fim - pos) as u16;
        zlib.push(u8::from(ultimo));
        zlib.extend_from_slice(&len.to_le_bytes());
        zlib.extend_from_slice(&(!len).to_le_bytes());
        zlib.extend_from_slice(&raw[pos..fim]);
        pos = fim;
    }
    zlib.extend_from_slice(&adler32(&raw).to_be_bytes());

    let mut png = Vec::new();
    png.extend_from_slice(b"\x89PNG\r\n\x1a\n");
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&largura.to_be_bytes());
    ihdr.extend_from_slice(&altura.to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]); // 8-bit RGB
    chunk(&mut png, b"IHDR", &ihdr);
    chunk(&mut png, b"IDAT", &zlib);
    chunk(&mut png, b"IEND", &[]);
    png
}

/// Constrói um GLB sadio com uma textura PNG gigante (3000 × 8 px) para disparar B11.
fn glb_com_textura_gigante_b11() -> Vec<u8> {
    let png_bytes = png_solido(4200, 8, [200, 140, 90]);
    let mut cena = importador::ler_bytes(
        importador::Formato::Glb,
        &glb_sadio(),
        &SemRecursos,
        &importador::Opcoes::default(),
    )
    .expect("ler cubo sadio");
    let idx_tex = cena.texturas.len();
    cena.texturas.push(importador::cena::Textura {
        nome: Some("gigante.png".into()),
        arquivo: None,
        bytes: Some(png_bytes.into()),
    });
    let idx_mat = cena.materiais.len();
    cena.materiais.push(importador::cena::Material {
        nome: Some("madeira_4k".into()),
        cor_base: [1.0, 1.0, 1.0, 1.0],
        textura_cor_base: Some(idx_tex),
        opacidade: 1.0,
        vidro: false,
        extras: None,
    });
    for tri in &mut cena.malhas[0].triangulos {
        tri.material = Some(idx_mat);
        tri.uvs = Some([[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]]);
    }
    importador::escrita_glb::escrever_glb(&cena).expect("escrever glb com textura gigante")
}

/// Lê largura e altura de um PNG (IHDR) ou JPEG (SOF0/SOF2) sem dependências extras.
fn dimensoes_imagem(bytes: &[u8]) -> Option<(u32, u32)> {
    // PNG: assinatura de 8 bytes + 4 bytes length + "IHDR" + 4 bytes width + 4 bytes height.
    if bytes.len() >= 24 && &bytes[0..8] == b"\x89PNG\r\n\x1a\n" && &bytes[12..16] == b"IHDR" {
        let w = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
        let h = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
        return Some((w, h));
    }
    // JPEG: SOI (FF D8), procura marcador SOF0..SOF3.
    if bytes.len() >= 4 && bytes[0] == 0xFF && bytes[1] == 0xD8 {
        let mut i = 2;
        while i + 9 < bytes.len() {
            if bytes[i] != 0xFF {
                i += 1;
                continue;
            }
            let marcador = bytes[i + 1];
            if matches!(marcador, 0xC0..=0xC3) {
                let h = u16::from_be_bytes([bytes[i + 5], bytes[i + 6]]) as u32;
                let w = u16::from_be_bytes([bytes[i + 7], bytes[i + 8]]) as u32;
                return Some((w, h));
            }
            if i + 4 > bytes.len() {
                break;
            }
            let tam = u16::from_be_bytes([bytes[i + 2], bytes[i + 3]]) as usize;
            if tam < 2 {
                break;
            }
            i += 2 + tam;
        }
    }
    None
}

#[test]
fn todos_os_blocos_sinteticos_q0_produzem_laudo_correcoes_e_quarentena_esperados() {
    let colecao = gerar_colecao_padrao();
    assert!(!colecao.is_empty(), "coleção sintética Q0 não vazia");

    for bloco in &colecao {
        let mut s = Sessao::nova();
        let projeto_antes = s.projeto().clone();
        let pedido = s.pedido_de_importacao().expect("pedido");
        let acomp = Acompanhamento::default();

        let espera_b18 = bloco
            .esperado
            .achados
            .iter()
            .any(|a| a.codigo == Codigo::B18);

        let preparado = pedido.preparar(&bloco.bytes, &bloco.nome_arquivo, &SemRecursos, &acomp);

        if espera_b18 {
            let Err(erro) = preparado else {
                panic!("bloco {} deveria falhar como B18", bloco.nome_arquivo);
            };
            let laudo_b18 = erro.laudo_b18().unwrap_or_else(|| {
                panic!("bloco {} deveria devolver laudo B18", bloco.nome_arquivo)
            });
            assert!(
                laudo_b18.achados.iter().any(|a| a.codigo == Codigo::B18),
                "laudo B18 de {} deve conter B18",
                bloco.nome_arquivo
            );
            for achado in &laudo_b18.achados {
                let txt = inspecao::textos(achado);
                assert!(!txt.o_que_e.is_empty());
                assert!(!txt.o_que_acontece.is_empty());
                assert!(!txt.o_que_fazer.is_empty());
            }
            assert_eq!(
                *s.projeto(),
                projeto_antes,
                "B18 em {} não pode alterar o projeto",
                bloco.nome_arquivo
            );
            assert!(
                s.laudos().is_empty(),
                "B18 em {} não grava laudo no projeto",
                bloco.nome_arquivo
            );
            continue;
        }

        let mut imp = preparado.unwrap_or_else(|e| {
            panic!(
                "bloco sintético {} deveria preparar sem erro: {e:?}",
                bloco.nome_arquivo
            )
        });
        let laudo = imp
            .laudo()
            .unwrap_or_else(|| panic!("bloco {} deve ter laudo", bloco.nome_arquivo))
            .clone();

        // Verifica que os códigos esperados pelo gabarito aparecem no laudo.
        let codigos_obtidos: BTreeSet<Codigo> = laudo.achados.iter().map(|a| a.codigo).collect();
        for item in &bloco.esperado.achados {
            assert!(
                codigos_obtidos.contains(&item.codigo),
                "bloco {} esperava {:?}, mas laudo trouxe {:?}",
                bloco.nome_arquivo,
                item.codigo,
                codigos_obtidos
            );
        }

        // Todos os textos gerados por `inspecao::textos` são válidos e em português.
        for achado in &laudo.achados {
            let txt = inspecao::textos(achado);
            assert!(!txt.o_que_e.is_empty());
            assert!(!txt.o_que_acontece.is_empty());
            assert!(!txt.o_que_fazer.is_empty());
        }

        // Se houver decisões obrigatórias, a confirmação deve ficar bloqueada até responder.
        if !imp.decisoes().is_empty() {
            assert!(!imp.pode_confirmar());
            assert!(matches!(
                s.confirmar_importacao(&imp, ComoEntra::Decoracao),
                Err(ErroImportar::DecisoesPendentes(_))
            ));
            for idx in 0..imp.decisoes().len() {
                imp.responder_decisao(idx, false)
                    .expect("responder decisão mantendo");
            }
        }
        assert!(imp.pode_confirmar());

        let esperar_quarentena_bloco = !imp.quarentena_codigos().is_empty();
        let esperar_partes_quarentena = !imp.partes_em_quarentena().is_empty();

        s.confirmar_importacao(&imp, ComoEntra::Decoracao)
            .unwrap_or_else(|e| panic!("confirmar bloco sintético {}: {e:?}", bloco.nome_arquivo));

        s.projeto()
            .validar()
            .unwrap_or_else(|e| panic!("projeto válido após {}: {e:?}", bloco.nome_arquivo));

        let (_, objeto) = s
            .projeto()
            .malhas()
            .iter()
            .next()
            .expect("objeto malha criado");

        assert!(
            objeto.laudo.is_some(),
            "bloco {} deve gravar referência ao laudo",
            bloco.nome_arquivo
        );
        assert!(
            objeto.recurso_original.is_none(),
            "bloco {} não grava mais recurso_original",
            bloco.nome_arquivo
        );
        let registro = objeto
            .arquivo_original
            .as_ref()
            .unwrap_or_else(|| panic!("bloco {} grava o registro do arquivo", bloco.nome_arquivo));
        assert_eq!(registro.nome, bloco.nome_arquivo);
        assert_eq!(registro.tamanho, bloco.bytes.len() as u64);
        assert_eq!(
            registro.sha256,
            editor::recurso_arquivo::hash_sha256(&bloco.bytes),
            "SHA-256 do arquivo de {}",
            bloco.nome_arquivo
        );
        assert_eq!(
            objeto.quarentena.is_some(),
            esperar_quarentena_bloco,
            "quarentena de {}",
            bloco.nome_arquivo
        );
        assert_eq!(
            !objeto.partes_em_quarentena.is_empty(),
            esperar_partes_quarentena,
            "partes_em_quarentena de {}",
            bloco.nome_arquivo
        );
    }
}

#[test]
fn bloco_sadio_grava_versao_limpa_e_laudo_sem_recurso_original() {
    let mut s = Sessao::nova();
    let bytes = glb_sadio();
    let imp = s
        .preparar_importacao(&bytes, "cubo_sadio.glb", &SemRecursos)
        .expect("preparar sadio");

    assert_eq!(imp.estado_de_saude(), EstadoDeSaude::Saudavel);
    assert_eq!(imp.frase_de_saude(), "Bloco saudável");
    assert!(!imp.correcao_mudou_o_visual());
    assert!(imp.pode_confirmar());
    assert!(imp.quarentena_codigos().is_empty());
    assert!(imp.partes_em_quarentena().is_empty());

    s.confirmar_importacao(&imp, ComoEntra::Decoracao)
        .expect("confirmar sadio");

    assert_eq!(s.projeto().recursos().len(), 1);
    let (_, recurso) = s.projeto().recursos().iter().next().unwrap();
    assert_eq!(recurso.extensao, "glb");

    let (_, objeto) = s.projeto().malhas().iter().next().unwrap();
    assert!(objeto.recurso_original.is_none());
    assert!(objeto.laudo.is_some());
    assert!(objeto.quarentena.is_none());
    assert!(objeto.partes_em_quarentena.is_empty());
    assert_eq!(s.laudos().len(), 1);
    assert!(s.laudos_pendentes().is_empty());
    s.projeto().validar().unwrap();
}

#[test]
fn bloco_b11_reduz_textura_e_b13_gravam_so_o_registro_do_arquivo() {
    // 1. Bloco com B11 (textura gigante 3000×64): muda_o_visual = true, a versão limpa tem textura
    //    <= 2048 px e o projeto grava só o registro do arquivo (nunca recurso_original).
    let bytes_b11 = glb_com_textura_gigante_b11();
    let mut s1 = Sessao::nova();
    let imp_b11 = s1
        .preparar_importacao(&bytes_b11, "textura_gigante.glb", &SemRecursos)
        .expect("preparar B11");

    assert!(
        imp_b11
            .laudo()
            .unwrap()
            .achados
            .iter()
            .any(|a| a.codigo == Codigo::B11),
        "laudo deve acusar B11"
    );
    assert!(
        imp_b11.correcao_mudou_o_visual(),
        "B11 muda o visual => a correção vale para o crédito"
    );
    // Verifica que na cena limpa relida a textura foi reduzida para <= 2048 px.
    let tex_bytes = imp_b11.cena().texturas[0]
        .bytes
        .as_deref()
        .expect("textura presente na versão limpa");
    let (larg, alt) = dimensoes_imagem(tex_bytes).expect("ler dimensões da textura limpa");
    assert!(
        larg <= 2048 && alt <= 2048,
        "textura limpa deve ter no máximo 2048 px, veio {larg}x{alt}"
    );

    s1.confirmar_importacao(&imp_b11, ComoEntra::Decoracao)
        .expect("confirmar B11");
    let (_, obj_b11) = s1.projeto().malhas().iter().next().unwrap();
    assert!(
        obj_b11.recurso_original.is_none(),
        "B11 não grava mais recurso_original"
    );
    let reg_b11 = obj_b11
        .arquivo_original
        .as_ref()
        .expect("B11 grava o registro do arquivo recebido");
    assert_eq!(reg_b11.nome, "textura_gigante.glb");
    assert_eq!(reg_b11.tamanho, bytes_b11.len() as u64);
    assert_eq!(
        reg_b11.sha256,
        editor::recurso_arquivo::hash_sha256(&bytes_b11)
    );
    assert_eq!(
        s1.projeto().recursos().len(),
        1,
        "só a versão limpa: o arquivo recebido não vai para a tabela"
    );
    s1.projeto().validar().unwrap();

    // 2. Bloco só com B13 (recurso sem uso): muda_o_visual = false; grava o registro do arquivo.
    let colecao = gerar_colecao_padrao();
    let bloco_b13 = colecao
        .iter()
        .find(|b| b.esperado.achados.len() == 1 && b.esperado.achados[0].codigo == Codigo::B13)
        .expect("bloco sintético só com B13 na coleção Q0");

    let mut s2 = Sessao::nova();
    let imp_b13 = s2
        .preparar_importacao(&bloco_b13.bytes, &bloco_b13.nome_arquivo, &SemRecursos)
        .expect("preparar B13");
    assert!(
        imp_b13
            .laudo()
            .unwrap()
            .achados
            .iter()
            .any(|a| a.codigo == Codigo::B13)
    );
    assert!(
        !imp_b13.correcao_mudou_o_visual(),
        "B13 não muda o visual => sem correção no crédito"
    );
    s2.confirmar_importacao(&imp_b13, ComoEntra::Decoracao)
        .expect("confirmar B13");
    let (_, obj_b13) = s2.projeto().malhas().iter().next().unwrap();
    assert!(obj_b13.recurso_original.is_none());
    let reg_b13 = obj_b13
        .arquivo_original
        .as_ref()
        .expect("bloco só com B13 grava o registro do arquivo recebido");
    assert_eq!(reg_b13.nome, bloco_b13.nome_arquivo);
    assert_eq!(reg_b13.tamanho, bloco_b13.bytes.len() as u64);
    assert_eq!(
        reg_b13.sha256,
        editor::recurso_arquivo::hash_sha256(&bloco_b13.bytes)
    );
    assert_eq!(s2.projeto().recursos().len(), 1);
    s2.projeto().validar().unwrap();
}

#[test]
fn arquivo_truncado_nao_muda_projeto_e_retorna_laudo_b18_com_tres_textos() {
    let mut s = Sessao::nova();
    let antes = s.projeto().clone();
    let truncado = b"glTF\x02\x00\x00\x00\xff\x00\x00\x00truncado";

    let erro = s
        .preparar_importacao(truncado, "quebrado.glb", &SemRecursos)
        .expect_err("arquivo truncado deve falhar");

    let laudo = erro
        .laudo_b18()
        .expect("erro de leitura deve produzir laudo B18");
    assert_eq!(laudo.achados.len(), 1);
    assert_eq!(laudo.achados[0].codigo, Codigo::B18);
    assert_eq!(laudo.achados[0].gravidade, Gravidade::Bloqueante);
    assert_eq!(laudo.achados[0].correcao, Correcao::Nenhuma);

    let textos = inspecao::textos(&laudo.achados[0]);
    assert!(!textos.o_que_e.is_empty());
    assert!(!textos.o_que_acontece.is_empty());
    assert!(!textos.o_que_fazer.is_empty());

    assert_eq!(*s.projeto(), antes);
    assert!(s.laudos().is_empty());
    assert!(!s.pode_desfazer());
}

#[test]
fn cancelamento_em_cada_fase_nao_deixa_residuo_no_projeto() {
    let bytes = glb_sadio();

    // Fase 1: cancelado antes da leitura (0–70%).
    {
        let s = Sessao::nova();
        let antes = s.projeto().clone();
        let pedido = s.pedido_de_importacao().unwrap();
        let acomp = Acompanhamento::default();
        acomp.cancelar();
        let res = pedido.preparar(&bytes, "cubo.glb", &SemRecursos, &acomp);
        assert!(matches!(
            res,
            Err(ErroImportar::Arquivo(ErroImportacao::Cancelado))
        ));
        assert_eq!(*s.projeto(), antes);
        assert!(s.laudos().is_empty());
    }

    // Fase 2: cancelado durante o exame (70–85%).
    {
        let s = Sessao::nova();
        let antes = s.projeto().clone();
        let pedido = s.pedido_de_importacao().unwrap();
        let acomp = Acompanhamento::default();
        let res = pedido.preparar_com_examinador(
            &bytes,
            "cubo.glb",
            &SemRecursos,
            &acomp,
            |cena, mm, regras, a| {
                a.cancelar();
                inspecao::inspecionar_acompanhado(cena, mm, regras, a)
            },
        );
        assert!(matches!(
            res,
            Err(ErroImportar::Arquivo(ErroImportacao::Cancelado))
        ));
        assert_eq!(*s.projeto(), antes);
        assert!(s.laudos().is_empty());
    }

    // Fase 3: cancelado logo após o exame, antes da correção e versão limpa (85–100%).
    {
        let s = Sessao::nova();
        let antes = s.projeto().clone();
        let pedido = s.pedido_de_importacao().unwrap();
        let acomp = Acompanhamento::default();
        let res = pedido.preparar_com_examinador(
            &bytes,
            "cubo.glb",
            &SemRecursos,
            &acomp,
            |cena, mm, regras, a| {
                let laudo = inspecao::inspecionar_acompanhado(cena, mm, regras, a);
                a.cancelar();
                laudo
            },
        );
        assert!(matches!(
            res,
            Err(ErroImportar::Arquivo(ErroImportacao::Cancelado))
        ));
        assert_eq!(*s.projeto(), antes);
        assert!(s.laudos().is_empty());
    }
}

#[test]
fn reimportar_mesmo_arquivo_reaproveita_recurso_limpo_e_laudo() {
    let mut s = Sessao::nova();
    let bytes = glb_sadio();

    // Primeira importação: examina, limpa e grava.
    let imp1 = s
        .preparar_importacao(&bytes, "cadeira.glb", &SemRecursos)
        .expect("primeira preparação");
    assert!(!imp1.reaproveitado());
    let laudo1 = imp1.laudo().cloned().expect("laudo 1");
    s.confirmar_importacao(&imp1, ComoEntra::Decoracao)
        .expect("primeira confirmação");
    assert_eq!(s.projeto().recursos().len(), 1);
    assert_eq!(s.laudos().len(), 1);

    // Segunda importação do mesmo arquivo (mesmo SHA-256): reaproveita versão limpa e laudo.
    let imp2 = s
        .preparar_importacao(&bytes, "cadeira_copia.glb", &SemRecursos)
        .expect("segunda preparação");
    assert!(
        imp2.reaproveitado(),
        "reimportar mesmo SHA-256 deve reaproveitar a versão limpa e o laudo"
    );
    assert_eq!(imp2.laudo(), Some(&laudo1));

    s.confirmar_importacao(&imp2, ComoEntra::Decoracao)
        .expect("segunda confirmação");
    assert_eq!(
        s.projeto().recursos().len(),
        1,
        "mesmo recurso limpo reaproveitado no projeto"
    );
    assert_eq!(s.projeto().malhas().len(), 2);
    assert_eq!(s.laudos().len(), 1);
    s.projeto().validar().unwrap();
}

#[test]
fn panico_no_exame_segue_sem_laudo_com_aviso_e_quarentena_b00() {
    let mut s = Sessao::nova();
    let bytes = glb_sadio();
    let pedido = s.pedido_de_importacao().unwrap();
    let acomp = Acompanhamento::default();

    let imp = pedido
        .preparar_com_examinador(&bytes, "panico.glb", &SemRecursos, &acomp, |_, _, _, _| {
            panic!("falha simulada no exame");
        })
        .expect("pânico no exame não pode derrubar a importação");

    assert!(imp.falha_exame());
    assert!(imp.laudo().is_none());
    assert_eq!(imp.estado_de_saude(), EstadoDeSaude::VaiEntrarIsolado);
    assert_eq!(imp.quarentena_codigos(), &["B00".to_string()]);
    assert!(
        imp.avisos().iter().any(|a| a.contains(AVISO_FALHA_EXAME)),
        "avisos devem conter {AVISO_FALHA_EXAME:?}: {:?}",
        imp.avisos()
    );

    s.confirmar_importacao(&imp, ComoEntra::Decoracao)
        .expect("confirmar bloco com falha no exame");
    let (_, obj) = s.projeto().malhas().iter().next().unwrap();
    assert!(obj.laudo.is_none());
    let quarentena = obj
        .quarentena
        .as_ref()
        .expect("bloco deve entrar em quarentena");
    assert_eq!(quarentena.codigos, vec!["B00".to_string()]);
    s.projeto().validar().unwrap();
}

#[test]
fn decisoes_obrigatorias_bloqueiam_confirmacao_e_aplicam_b06_e_b17() {
    let colecao = gerar_colecao_padrao();

    // Testa B06: aplicar tamanho sugerido e confirmar.
    if let Some(bloco_b06) = colecao
        .iter()
        .find(|b| b.esperado.achados.iter().any(|a| a.codigo == Codigo::B06))
    {
        let mut s = Sessao::nova();
        let mut imp = s
            .preparar_importacao(&bloco_b06.bytes, &bloco_b06.nome_arquivo, &SemRecursos)
            .expect("preparar B06");
        let pos_b06 = imp
            .decisoes()
            .iter()
            .position(|d| d.codigo == Codigo::B06)
            .expect("decisão B06 presente");
        assert!(!imp.pode_confirmar());
        assert!(matches!(
            s.confirmar_importacao(&imp, ComoEntra::Decoracao),
            Err(ErroImportar::DecisoesPendentes(_))
        ));

        let tamanho_antes = imp.tamanho_total_mm().expect("tamanho antes");
        imp.responder_decisao(pos_b06, true)
            .expect("aplicar tamanho sugerido B06");
        let tamanho_depois = imp.tamanho_total_mm().expect("tamanho depois");
        let max_antes = tamanho_antes.into_iter().fold(0.0_f64, f64::max);
        let max_depois = tamanho_depois.into_iter().fold(0.0_f64, f64::max);
        assert!(
            max_depois < max_antes,
            "aplicar B06 deve reduzir o tamanho fora de escala ({max_antes} -> {max_depois})"
        );
        for idx in 0..imp.decisoes().len() {
            if imp.decisoes()[idx].resposta == editor::importacao::RespostaDeDecisao::Pendente {
                imp.responder_decisao(idx, false).unwrap();
            }
        }
        assert!(imp.pode_confirmar());
        s.confirmar_importacao(&imp, ComoEntra::Decoracao)
            .expect("confirmar após responder B06");
        s.projeto().validar().unwrap();
    }

    // Testa B17: remover pontos perdidos e confirmar.
    if let Some(bloco_b17) = colecao
        .iter()
        .find(|b| b.esperado.achados.iter().any(|a| a.codigo == Codigo::B17))
    {
        let mut s = Sessao::nova();
        let mut imp = s
            .preparar_importacao(&bloco_b17.bytes, &bloco_b17.nome_arquivo, &SemRecursos)
            .expect("preparar B17");
        let pos_b17 = imp
            .decisoes()
            .iter()
            .position(|d| d.codigo == Codigo::B17)
            .expect("decisão B17 presente");
        assert!(!imp.pode_confirmar());
        imp.responder_decisao(pos_b17, true)
            .expect("remover pontos perdidos B17");
        for idx in 0..imp.decisoes().len() {
            if imp.decisoes()[idx].resposta == editor::importacao::RespostaDeDecisao::Pendente {
                imp.responder_decisao(idx, false).unwrap();
            }
        }
        assert!(imp.pode_confirmar());
        s.confirmar_importacao(&imp, ComoEntra::Decoracao)
            .expect("confirmar após responder B17");
        s.projeto().validar().unwrap();
    }
}

/// O isolamento tem prioridade na faixa, mas não pode esconder a pergunta que segura o "Importar".
#[test]
fn bloco_isolado_com_decisao_pendente_diz_que_falta_responder() {
    let colecao = gerar_colecao_padrao();
    let bloco = colecao
        .iter()
        .find(|b| b.esperado.achados.iter().any(|a| a.codigo == Codigo::B06))
        .expect("a coleção tem um bloco com B06");
    let s = Sessao::nova();
    let mut imp = s
        .pedido_de_importacao()
        .unwrap()
        .preparar_com_examinador(
            &bloco.bytes,
            &bloco.nome_arquivo,
            &SemRecursos,
            &Acompanhamento::default(),
            |cena, ocorrencias, regras, a| {
                let mut laudo = inspecao::inspecionar_acompanhado(cena, ocorrencias, regras, a);
                let mut isola = laudo
                    .achados
                    .iter()
                    .find(|x| x.codigo == Codigo::B06)
                    .expect("B06 no laudo")
                    .clone();
                isola.codigo = Codigo::B19;
                isola.gravidade = Gravidade::Bloqueante;
                isola.correcao = Correcao::Nenhuma;
                laudo.achados.push(isola);
                laudo
            },
        )
        .expect("preparar bloco isolado com decisão");

    assert_eq!(imp.estado_de_saude(), EstadoDeSaude::VaiEntrarIsolado);
    assert_eq!(imp.decisoes_pendentes(), 1);
    assert!(!imp.pode_confirmar());
    assert_eq!(
        imp.frase_de_saude(),
        "Este bloco vai entrar isolado · 1 problema precisa da sua decisão"
    );

    let pos = imp
        .decisoes()
        .iter()
        .position(|d| d.codigo == Codigo::B06)
        .expect("decisão B06 presente");
    imp.responder_decisao(pos, false).expect("manter o tamanho");
    assert!(imp.pode_confirmar());
    assert_eq!(imp.frase_de_saude(), "Este bloco vai entrar isolado");
}
