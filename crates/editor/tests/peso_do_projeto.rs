//! Testes de aceite da etapa Q8a: cálculo puro `peso_do_projeto`, cache por geração,
//! alinhamento exato com `ExcessoDeMalha`, exclusão/redução de texturas com desfazer e
//! comparação do peso estimado com o tamanho real do `.axarq` gravado (±15%).

use std::collections::BTreeMap;
use std::io::Cursor;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use arquivo::{
    Conteiner, ConteinerZip, DataHora, Manifesto, NOME_FORMATO, Pacote, nome_do_recurso,
};
use editor::exemplo::{projeto_de_exemplo, projeto_de_exemplo_com_obra};
use editor::peso::peso_do_projeto_com_teto;
use editor::recurso_arquivo::hash_sha256;
use editor::{
    FaixaDePeso, Item, PesoDoBloco, PesoDoProjeto, Sessao, TETO_TOTAL_TRIANGULOS, peso_do_projeto,
};
use importador::Formato;
use importador::candidatas::Triangulo;
use importador::cena::{Cena, Eixo, Malha, Material, No, Textura};
use importador::escrita_glb::escrever_glb;

const IDENTIDADE: [f64; 16] = [
    1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
];
use modelo::{Id, ObjetoMalha, ParteDaMalha, Projeto, Recurso, Transformacao, Uuid};
use vista3d::limite_de_malha::ajustar_ao_teto_de_triangulos;
use vista3d::{ChaveCena, ReferenciaObjeto};

/// Teto pequeno dos testes que comparam com o peso ou com a vista: mil vezes menor que o de 8 milhões.
const TETO_PEQUENO: u64 = 8_000;

/// Os testes que montam cena de 1 milhão de triângulos ou mais rodam um de cada vez. O pico de memória de
/// uma cena dessas passa de 2 GB (cada triângulo ocupa uns 150 bytes), e com os testes em paralelo o total
/// passava de 12 GB; a máquina de CI tem 16 GB. Quem entra primeiro segura a guarda até o fim do teto.
static VEZ_DOS_PESADOS: Mutex<()> = Mutex::new(());

fn vez_dos_pesados() -> MutexGuard<'static, ()> {
    VEZ_DOS_PESADOS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

/// Cria uma cena sintética válida com `n_triangulos` distintos (em uma malha) e opcionalmente
/// uma textura PNG embutida.
fn cena_sintetica(n_triangulos: usize, textura_png: Option<Vec<u8>>) -> Cena {
    let mut triangulos = Vec::with_capacity(n_triangulos);
    let com_uv = textura_png.is_some();
    for i in 0..n_triangulos {
        let x = (i % 1000) as f64 * 0.01;
        let y = (i / 1000) as f64 * 0.01;
        triangulos.push(Triangulo {
            posicoes: [[x, y, 0.0], [x + 0.008, y, 0.0], [x, y + 0.008, 0.0]],
            material: Some(0),
            uvs: com_uv.then_some([[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]]),
            uv_para_veio: true,
        });
    }
    let texturas = match textura_png {
        Some(bytes) => vec![Textura {
            nome: Some("textura.png".to_owned()),
            arquivo: None,
            bytes: Some(Arc::from(bytes)),
        }],
        None => Vec::new(),
    };
    let material = Material {
        nome: Some("Padrao".to_owned()),
        cor_base: [0.8, 0.8, 0.8, 1.0],
        opacidade: 1.0,
        vidro: false,
        textura_cor_base: if texturas.is_empty() { None } else { Some(0) },
        extras: None,
    };
    Cena {
        formato: Formato::Glb,
        mm_por_unidade: 1000.0,
        unidade_informada: true,
        eixo_para_cima: Eixo::Y,
        gerador: None,
        medicao_incompleta: None,
        malhas: vec![Malha {
            nome: Some("Malha".to_owned()),
            triangulos,
            extras: None,
        }],
        nos: vec![No {
            nome: Some("Bloco".to_owned()),
            pai: None,
            filhos: Vec::new(),
            malha: Some(0),
            candidata: None,
            corpos: Vec::new(),
            matriz_local: IDENTIDADE,
            matriz_global: IDENTIDADE,
            indice_origem: 0,
            extras: None,
        }],
        raizes: vec![0],
        materiais: vec![material],
        texturas,
        avisos: Vec::new(),
        ocorrencias: Vec::new(),
        extras: None,
    }
}

/// Gera um PNG válido mínimo (sem dependência externa) com dimensões `largura x altura` e
/// dados de pixels não-triviais (para não comprimir a quase zero no ZIP/PNG).
fn png_sintetico(largura: u32, altura: u32) -> Vec<u8> {
    // Usa o encoder PNG já disponível via `inspecao`? Não precisamos: montamos um PNG RGB
    // uncompressed (zlib stored blocks) válido conforme RFC 1950 / ISO 15948.
    let mut raw = Vec::with_capacity((altura as usize) * (1 + largura as usize * 3));
    let mut estado: u32 = 0x1234_5678;
    for y in 0..altura {
        raw.push(0); // filtro None
        for x in 0..largura {
            estado = estado.wrapping_mul(1664525).wrapping_add(1013904223);
            let r = ((estado >> 16) ^ x) as u8;
            let g = ((estado >> 8) ^ y) as u8;
            let b = (estado ^ (x.wrapping_add(y))) as u8;
            raw.push(r);
            raw.push(g);
            raw.push(b);
        }
    }

    // Zlib stream com blocos não comprimidos (BTYPE=00), válido para qualquer decoder PNG.
    let mut zlib = Vec::with_capacity(raw.len() + (raw.len() / 65535 + 1) * 5 + 6);
    zlib.push(0x78);
    zlib.push(0x01);
    let mut pos = 0usize;
    while pos < raw.len() {
        let fim = (pos + 65535).min(raw.len());
        let len = (fim - pos) as u16;
        let ultimo = u8::from(fim == raw.len());
        zlib.push(ultimo);
        zlib.extend_from_slice(&len.to_le_bytes());
        zlib.extend_from_slice(&(!len).to_le_bytes());
        zlib.extend_from_slice(&raw[pos..fim]);
        pos = fim;
    }
    // Adler-32
    let mut s1: u32 = 1;
    let mut s2: u32 = 0;
    for &b in &raw {
        s1 = (s1 + u32::from(b)) % 65521;
        s2 = (s2 + s1) % 65521;
    }
    let adler = (s2 << 16) | s1;
    zlib.extend_from_slice(&adler.to_be_bytes());

    let mut out = Vec::new();
    out.extend_from_slice(b"\x89PNG\r\n\x1a\n");

    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&largura.to_be_bytes());
    ihdr.extend_from_slice(&altura.to_be_bytes());
    ihdr.push(8); // bit depth
    ihdr.push(2); // color type RGB
    ihdr.push(0); // compression
    ihdr.push(0); // filter
    ihdr.push(0); // interlace
    escrever_chunk_png(&mut out, *b"IHDR", &ihdr);
    escrever_chunk_png(&mut out, *b"IDAT", &zlib);
    escrever_chunk_png(&mut out, *b"IEND", &[]);
    out
}

fn escrever_chunk_png(out: &mut Vec<u8>, tipo: [u8; 4], dados: &[u8]) {
    out.extend_from_slice(&(dados.len() as u32).to_be_bytes());
    out.extend_from_slice(&tipo);
    out.extend_from_slice(dados);
    let crc = crc32_png(&tipo, dados);
    out.extend_from_slice(&crc.to_be_bytes());
}

fn crc32_png(tipo: &[u8; 4], dados: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for &b in tipo.iter().chain(dados.iter()) {
        crc ^= u32::from(b);
        for _ in 0..8 {
            if crc & 1 != 0 {
                crc = (crc >> 1) ^ 0xEDB8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    !crc
}

/// Adiciona um recurso GLB e `copias` instâncias de `ObjetoMalha` ao projeto, devolvendo o mapa
/// de recursos do pacote e os IDs criados.
fn adicionar_bloco_glb(
    projeto: &mut Projeto,
    recursos_pacote: &mut BTreeMap<String, Vec<u8>>,
    nome_arquivo: &str,
    nome_bloco: &str,
    glb_bytes: Vec<u8>,
    copias: usize,
) -> (Id<Recurso>, Vec<Id<ObjetoMalha>>) {
    let hash = hash_sha256(&glb_bytes);
    let nome_entrada = format!("{hash}.glb");
    recursos_pacote.insert(nome_entrada, glb_bytes);

    let ambiente = projeto
        .ambientes()
        .iter()
        .next()
        .expect("projeto de exemplo tem ambiente")
        .0;
    let (resultado, _) = projeto
        .transacao("Inserir bloco de teste", |tx| {
            let id_rec = tx.inserir(Recurso {
                nome_original: nome_arquivo.to_owned(),
                extensao: "glb".to_owned(),
                hash: hash.clone(),
            });
            let mut ids = Vec::with_capacity(copias);
            for k in 0..copias {
                let id_obj = tx.inserir(ObjetoMalha {
                    credito: None,
                    parametrico: None,
                    nome: nome_bloco.to_owned(),
                    recurso: id_rec,
                    posicao: Transformacao::translacao(k as f64 * 500.0, 0.0, 0.0),
                    ambiente,
                    etiquetas: Vec::new(),
                    dicas: None,
                    mm_por_unidade: None,
                    partes_ocultas: Vec::new(),
                    impressoes_das_partes: Vec::new(),
                    quarentena: None,
                    partes_em_quarentena: Vec::new(),
                    impressoes_das_partes_em_quarentena: Vec::new(),
                    liberado_pela_pessoa: false,
                    recurso_original: None,
                    arquivo_original: None,
                    laudo: None,
                });
                ids.push(id_obj);
            }
            Ok((id_rec, ids))
        })
        .expect("transação válida");
    resultado
}

/// Grava `sessao` em um `.axarq` real em memória via `arquivo::Pacote` + `ConteinerZip` e
/// devolve o tamanho em bytes do arquivo gravado.
fn gravar_axarq_em_memoria(sessao: &Sessao) -> u64 {
    let projeto = sessao.projeto().clone();
    let mut recursos = BTreeMap::new();
    for (_, rec) in projeto.recursos().iter() {
        if let Some(arqs) = sessao.arquivos_dos_recursos().get(&rec.hash) {
            recursos.insert(
                nome_do_recurso(rec),
                arqs.conteudo_no_arquivo().into_owned(),
            );
        }
    }
    let pacote = Pacote {
        manifesto: Manifesto {
            formato: NOME_FORMATO.to_owned(),
            versao_formato: modelo::VERSAO_FORMATO,
            versao_programa: "0.1.0".to_owned(),
            criado_em: DataHora::de_iso("2026-12-11T12:00:00Z").expect("data válida"),
            gravado_em: DataHora::de_iso("2026-12-11T12:00:00Z").expect("data válida"),
            id_projeto: Uuid::new_v4(),
            id_gravacao: Uuid::new_v4(),
        },
        projeto,
        miniatura: None,
        recursos,
        recursos_corrompidos: Vec::new(),
        laudos: sessao.laudos().clone(),
    };
    let entradas = pacote.para_entradas().expect("montar entradas");
    let mut buf = Cursor::new(Vec::new());
    ConteinerZip
        .escrever(&entradas, &mut buf)
        .expect("escrever ZIP");
    buf.into_inner().len() as u64
}

#[test]
fn aceite_1_vinte_copias_do_mesmo_bloco_contam_bytes_uma_vez_e_triangulos_vinte_vezes() {
    let mut projeto = projeto_de_exemplo();
    let mut recursos = BTreeMap::new();

    let cena_bloco = cena_sintetica(120, None);
    let glb = escrever_glb(&cena_bloco).expect("escrever GLB");
    let tamanho_glb = glb.len() as u64;

    let (id_rec, ids) = adicionar_bloco_glb(
        &mut projeto,
        &mut recursos,
        "cadeira.glb",
        "Cadeira jantar",
        glb,
        20,
    );
    assert_eq!(ids.len(), 20);

    let (sessao, avisos) = Sessao::de_arquivo(projeto, &recursos);
    assert!(avisos.is_empty(), "avisos inesperados: {avisos:?}");

    let peso = peso_do_projeto(&sessao);
    assert_eq!(
        peso.blocos.len(),
        1,
        "20 cópias devem virar 1 linha agrupada"
    );
    let bloco = &peso.blocos[0];
    assert_eq!(bloco.recurso, id_rec);
    assert_eq!(bloco.copias, 20);
    assert_eq!(bloco.objetos.len(), 20);
    assert_eq!(bloco.bytes_malha, tamanho_glb, "bytes contados 1 vez");
    assert_eq!(bloco.triangulos, 120 * 20, "triângulos contados 20 vezes");
    assert_eq!(
        peso.bytes_recursos, tamanho_glb,
        "recurso no arquivo contado 1 vez"
    );
    assert!(!bloco.fora_do_desenho);
    assert!(!bloco.em_quarentena);
    assert_eq!(peso.faixa, FaixaDePeso::Normal);
    assert!(peso.texto_aviso_status().is_none());
    assert_eq!(peso.teto_triangulos, TETO_TOTAL_TRIANGULOS);
    assert_eq!(TETO_TOTAL_TRIANGULOS, 8_000_000);
    assert!(
        peso.texto_resumo_topo()
            .contains("milhões de triângulos de 8")
    );

    // Linha única para móveis: "Móveis (N chapas)".
    assert!(peso.moveis.quantidade_chapas > 0);
    assert!(peso.moveis.triangulos > 0);
    assert_eq!(
        peso.moveis.rotulo,
        format!("Móveis ({} chapas)", peso.moveis.quantidade_chapas)
    );

    // Determinismo e cache por geração do histórico.
    let peso2 = peso_do_projeto(&sessao);
    assert_eq!(peso, peso2);
}

#[test]
#[cfg_attr(debug_assertions, ignore = "rodada diária: 9,5 milhões de triângulos")]
fn aceite_2_cena_acima_de_8m_bate_exatamente_com_excesso_de_malha() {
    let _vez = vez_dos_pesados();
    confere_excesso(
        [5_000_000, 3_500_000, 1_000_000],
        TETO_TOTAL_TRIANGULOS,
        peso_do_projeto,
    );
}

#[test]
fn aceite_2_em_escala_pequena_bate_com_o_excesso() {
    confere_excesso([5_000, 3_500, 1_000], TETO_PEQUENO, |s| {
        peso_do_projeto_com_teto(s, TETO_PEQUENO)
    });
}

/// Conta do aceite 2 com três blocos de `tamanhos` triângulos e o `teto` do desenho. `peso` é a conta testada
/// (a real, ou a de teto pequeno): o bloco A sai da vista, e o peso tem de bater com `ExcessoDeMalha`.
fn confere_excesso(tamanhos: [usize; 3], teto: u64, peso: fn(&Sessao) -> PesoDoProjeto) {
    // Monta um projeto com chapas + os blocos A, B e C, cuja soma passa do teto:
    // - Bloco A: o maior, deve sair primeiro
    // - Bloco B: com A fora, B e C com as chapas cabem no teto, então B fica
    // - Bloco C: fica
    // Total = A + B + C + chapas passa do teto.
    let mut projeto = projeto_de_exemplo();
    let ambiente = projeto
        .ambientes()
        .iter()
        .next()
        .expect("projeto de exemplo tem ambiente")
        .0;
    let (ids_e_recs, _) = projeto
        .transacao("Inserir 3 blocos pesados", |tx| {
            let mut lista = Vec::new();
            for (nome, hash) in [
                ("Sofá pesado", "a".repeat(64)),
                ("Estante detalhada", "b".repeat(64)),
                ("Mesa média", "c".repeat(64)),
            ] {
                let id_rec = tx.inserir(Recurso {
                    nome_original: format!("{nome}.glb"),
                    extensao: "glb".to_owned(),
                    hash,
                });
                let id_obj = tx.inserir(ObjetoMalha {
                    credito: None,
                    parametrico: None,
                    nome: nome.to_owned(),
                    recurso: id_rec,
                    posicao: Transformacao::identidade(),
                    ambiente,
                    etiquetas: Vec::new(),
                    dicas: None,
                    mm_por_unidade: None,
                    partes_ocultas: Vec::new(),
                    impressoes_das_partes: Vec::new(),
                    quarentena: None,
                    partes_em_quarentena: Vec::new(),
                    impressoes_das_partes_em_quarentena: Vec::new(),
                    liberado_pela_pessoa: false,
                    recurso_original: None,
                    arquivo_original: None,
                    laudo: None,
                });
                lista.push((id_rec, id_obj));
            }
            Ok(lista)
        })
        .expect("transação");

    let mut sessao = Sessao::com_projeto(projeto);
    // Registra cenas sintéticas diretamente (sem gastar tempo escrevendo/lendo GLB do tamanho real).
    for ((id_rec, _), &n) in ids_e_recs.iter().zip(&tamanhos) {
        sessao.registrar_cena_importada(ChaveCena::nova(*id_rec, None), cena_sintetica(n, None));
    }

    // 1. Calcula o peso ANTES de montar a cena completa (caminho rápido sem CenaVista).
    let peso_sem_cena = peso(&sessao);
    assert_eq!(peso_sem_cena.faixa, FaixaDePeso::Excesso);
    assert!(peso_sem_cena.total_triangulos > teto);
    assert!(peso_sem_cena.percentual_do_teto > 100.0);
    assert_eq!(peso_sem_cena.blocos_fora_do_desenho, 1);
    assert_eq!(peso_sem_cena.objetos_fora_do_desenho, vec![ids_e_recs[0].1]);
    assert_eq!(
        peso_sem_cena.texto_aviso_status().as_deref(),
        Some("1 bloco não aparece: projeto pesado demais")
    );
    assert_eq!(
        PesoDoBloco::AVISO_FORA_DO_DESENHO,
        "Não aparece na vista: o projeto passou do limite de triângulos"
    );

    // Verifica que apenas o bloco A está marcado como `fora_do_desenho`.
    assert_eq!(peso_sem_cena.blocos[0].nome, "Sofá pesado");
    assert!(peso_sem_cena.blocos[0].fora_do_desenho);
    assert!(!peso_sem_cena.blocos[1].fora_do_desenho);
    assert!(!peso_sem_cena.blocos[2].fora_do_desenho);

    // 2. Compara diretamente com `vista3d::limite_de_malha::ajustar_ao_teto_de_triangulos`.
    let cena = sessao.cena();
    let (_, excesso) = ajustar_ao_teto_de_triangulos(Arc::clone(&cena), teto);
    let excesso = excesso.expect("cena acima do teto precisa gerar ExcessoDeMalha");

    let omitidos_excesso: Vec<Id<ObjetoMalha>> = excesso
        .omitidos
        .iter()
        .filter_map(|&id_vista| {
            cena.objetos
                .iter()
                .find(|o| o.id == id_vista)
                .and_then(|o| match o.referencia {
                    ReferenciaObjeto::Decoracao { malha } => Some(malha),
                    _ => None,
                })
        })
        .collect();

    assert_eq!(
        peso_sem_cena.objetos_fora_do_desenho, omitidos_excesso,
        "fora_do_desenho deve bater exatamente com ExcessoDeMalha"
    );
    assert_eq!(peso_sem_cena.total_triangulos, excesso.triangulos);

    // 3. Recalcula com cena já montada em cache e confirma igualdade exata.
    let peso_com_cena = peso(&sessao);
    assert_eq!(peso_sem_cena, peso_com_cena);
}

#[test]
fn aceite_3_excluir_e_desfazer_volta_ao_estado_anterior() {
    let mut projeto = projeto_de_exemplo();
    let mut recursos = BTreeMap::new();

    let glb_a = escrever_glb(&cena_sintetica(300, None)).expect("GLB A");
    let glb_b = escrever_glb(&cena_sintetica(100, None)).expect("GLB B");
    let (_, ids_a) = adicionar_bloco_glb(&mut projeto, &mut recursos, "a.glb", "Bloco A", glb_a, 3);
    let (_, ids_b) = adicionar_bloco_glb(&mut projeto, &mut recursos, "b.glb", "Bloco B", glb_b, 1);

    let (mut sessao, _) = Sessao::de_arquivo(projeto, &recursos);
    let peso_antes = peso_do_projeto(&sessao);
    assert_eq!(peso_antes.blocos.len(), 2);
    assert_eq!(peso_antes.blocos[0].nome, "Bloco A");
    assert_eq!(peso_antes.blocos[0].copias, 3);
    assert_eq!(peso_antes.blocos[0].triangulos, 900);

    // Selecionar no projeto.
    let selecionados = sessao.selecionar_blocos(&ids_a);
    assert_eq!(selecionados, 3);
    assert!(sessao.selecao().contem(Item::Decoracao(ids_a[0])));

    // Excluir todas as cópias do Bloco A.
    let excluidos = sessao.excluir_blocos(&ids_a).expect("excluir");
    assert_eq!(excluidos, 3);
    let peso_depois = peso_do_projeto(&sessao);
    assert_ne!(peso_depois.geracao, peso_antes.geracao);
    assert_eq!(peso_depois.blocos.len(), 1);
    assert_eq!(peso_depois.blocos[0].nome, "Bloco B");
    assert_eq!(peso_depois.blocos[0].objetos, ids_b);
    assert!(peso_depois.bytes_do_arquivo_estimado < peso_antes.bytes_do_arquivo_estimado);

    // Desfazer volta exatamente ao estado anterior.
    assert!(sessao.desfazer().is_some());
    let peso_desfeito = peso_do_projeto(&sessao);
    assert_eq!(peso_desfeito.blocos, peso_antes.blocos);
    assert_eq!(peso_desfeito.total_triangulos, peso_antes.total_triangulos);
    assert_eq!(
        peso_desfeito.bytes_do_arquivo_estimado,
        peso_antes.bytes_do_arquivo_estimado
    );
}

#[test]
fn reduzir_texturas_aplica_b11_sem_guardar_original_e_desfaz() {
    // Textura PNG 4100x8 (> 4096 px -> dispara B11 padrão) embutida num GLB.
    let png_gigante = png_sintetico(4100, 8);
    let cena_grande = cena_sintetica(24, Some(png_gigante));
    let glb = escrever_glb(&cena_grande).expect("GLB com textura gigante");

    let mut projeto = projeto_de_exemplo();
    let mut recursos = BTreeMap::new();
    let (id_rec_orig, ids) = adicionar_bloco_glb(
        &mut projeto,
        &mut recursos,
        "quadro.glb",
        "Quadro 4K",
        glb,
        2,
    );
    // As cópias levam crédito do acervo: a redução de texturas tem de dizer isso no `alterado`.
    projeto
        .transacao("Crédito de teste", |tx| {
            for &id in &ids {
                tx.alterar(id, |m| {
                    m.credito = Some(modelo::CreditoDoObjeto {
                        titulo: "Quadro original".into(),
                        autor: "Maria de Teste".into(),
                        url: "https://exemplo.org/quadro".into(),
                        licenca: "CC-BY-4.0".into(),
                        alterado: "malha sem mudança; cor ajustada".into(),
                        fonte: "Exemplo".into(),
                        aviso: None,
                    });
                })?;
            }
            Ok(())
        })
        .expect("crédito de teste");

    let (mut sessao, avisos) = Sessao::de_arquivo(projeto, &recursos);
    assert!(avisos.is_empty(), "avisos: {avisos:?}");

    let peso_antes = peso_do_projeto(&sessao);
    assert_eq!(peso_antes.blocos.len(), 1);
    assert!(peso_antes.blocos[0].tem_textura_reduzivel);
    assert!(peso_antes.blocos[0].bytes_textura > 0);

    // Aplica redução de texturas em todas as cópias do recurso.
    let res = sessao
        .reduzir_texturas_do_recurso(id_rec_orig)
        .expect("redução B11");
    assert_eq!(res.texturas_reduzidas, 1);
    assert_eq!(res.copias_atualizadas, 2);
    for &id_obj in &ids {
        let alterado = sessao
            .projeto()
            .obter(id_obj)
            .and_then(|o| o.credito.as_ref().map(|c| c.alterado.clone()));
        assert_eq!(
            alterado.as_deref(),
            Some("cor ajustada; texturas reduzidas no Axiordos Arq"),
            "a redução de texturas muda a malha: o crédito diz isso uma vez"
        );
    }
    assert!(res.bytes_textura_depois < res.bytes_textura_antes);
    assert_ne!(res.novo_recurso, id_rec_orig);

    // O recurso anterior era `.glb` (versão limpa feita por nós): nenhuma cópia guarda
    // `recurso_original` nem `arquivo_original`, e o recurso anterior sai da tabela (já não é usado).
    for &id_obj in &ids {
        let obj = sessao.projeto().obter(id_obj).expect("objeto existe");
        assert_eq!(obj.recurso, res.novo_recurso);
        assert_eq!(obj.recurso_original, None);
        assert_eq!(obj.arquivo_original, None);
    }
    assert!(!sessao.projeto().recursos().contem(id_rec_orig));

    let peso_depois = peso_do_projeto(&sessao);
    assert!(!peso_depois.blocos[0].tem_textura_reduzivel);
    assert!(peso_depois.blocos[0].bytes_textura < peso_antes.blocos[0].bytes_textura);

    // 1 único Desfazer volta ambas as cópias para o recurso original, que volta à tabela (e o
    // crédito volta ao texto antigo).
    assert!(sessao.desfazer().is_some());
    assert!(sessao.projeto().recursos().contem(id_rec_orig));
    for &id_obj in &ids {
        let obj = sessao.projeto().obter(id_obj).expect("objeto existe");
        assert_eq!(obj.recurso, id_rec_orig);
        assert_eq!(obj.recurso_original, None);
        assert_eq!(obj.arquivo_original, None);
        assert_eq!(
            obj.credito.as_ref().map(|c| c.alterado.as_str()),
            Some("malha sem mudança; cor ajustada")
        );
    }
    let peso_desfeito = peso_do_projeto(&sessao);
    assert_eq!(
        peso_desfeito.blocos[0].bytes_textura,
        peso_antes.blocos[0].bytes_textura
    );
}

#[test]
fn aceite_4_peso_estimado_de_3_projetos_dentro_de_15_porcento_do_axarq_real() {
    // Projeto 1: exemplo base + 1 bloco GLB médio com textura (cerca de ~250 KB).
    let (sessao1, nome1) = {
        let mut p = projeto_de_exemplo();
        let mut recs = BTreeMap::new();
        let glb =
            escrever_glb(&cena_sintetica(2_500, Some(png_sintetico(256, 256)))).expect("GLB P1");
        adicionar_bloco_glb(&mut p, &mut recs, "poltrona.glb", "Poltrona", glb, 1);
        let (s, _) = Sessao::de_arquivo(p, &recs);
        (s, "Projeto 1 (Exemplo + 1 bloco texturizado)")
    };

    // Projeto 2: exemplo com obra + 2 blocos GLB diferentes (cerca de ~850 KB).
    let (sessao2, nome2) = {
        let mut p = projeto_de_exemplo_com_obra();
        let mut recs = BTreeMap::new();
        let glb1 =
            escrever_glb(&cena_sintetica(6_000, Some(png_sintetico(384, 384)))).expect("GLB P2-A");
        let glb2 =
            escrever_glb(&cena_sintetica(4_000, Some(png_sintetico(256, 256)))).expect("GLB P2-B");
        adicionar_bloco_glb(&mut p, &mut recs, "sofa.glb", "Sofá sala", glb1, 2);
        adicionar_bloco_glb(&mut p, &mut recs, "mesa.glb", "Mesa centro", glb2, 1);
        let (s, _) = Sessao::de_arquivo(p, &recs);
        (s, "Projeto 2 (Obra + 2 blocos com texturas)")
    };

    // Projeto 3: exemplo com obra + 3 blocos sendo 10 cópias compartilhadas (~1,8 MB).
    let (sessao3, nome3) = {
        let mut p = projeto_de_exemplo_com_obra();
        let mut recs = BTreeMap::new();
        let glb1 =
            escrever_glb(&cena_sintetica(8_000, Some(png_sintetico(512, 512)))).expect("GLB P3-A");
        let glb2 =
            escrever_glb(&cena_sintetica(5_000, Some(png_sintetico(320, 320)))).expect("GLB P3-B");
        let glb3 =
            escrever_glb(&cena_sintetica(3_000, Some(png_sintetico(256, 256)))).expect("GLB P3-C");
        adicionar_bloco_glb(&mut p, &mut recs, "cadeira.glb", "Cadeira", glb1, 10);
        adicionar_bloco_glb(&mut p, &mut recs, "luminaria.glb", "Luminária", glb2, 4);
        adicionar_bloco_glb(&mut p, &mut recs, "planta.glb", "Planta", glb3, 3);
        let (s, _) = Sessao::de_arquivo(p, &recs);
        (s, "Projeto 3 (Obra + 3 blocos e 17 instâncias)")
    };

    for (sessao, rotulo) in [(sessao1, nome1), (sessao2, nome2), (sessao3, nome3)] {
        let peso = peso_do_projeto(&sessao);
        let real = gravar_axarq_em_memoria(&sessao);
        let estimado = peso.bytes_do_arquivo_estimado;
        let erro_pct = ((estimado as f64 - real as f64) / real as f64) * 100.0;
        println!(
            "{rotulo}: estimado = {estimado} B ({:.2} MB) | real .axarq = {real} B ({:.2} MB) | diferença = {erro_pct:+.2}%",
            estimado as f64 / (1024.0 * 1024.0),
            real as f64 / (1024.0 * 1024.0),
        );
        assert!(
            erro_pct.abs() <= 15.0,
            "{rotulo}: diferença {erro_pct:+.2}% passou de ±15% (estimado={estimado}, real={real})"
        );
    }
}

#[test]
#[cfg_attr(debug_assertions, ignore = "rodada diária: 6,4 milhões de triângulos")]
fn faixas_de_peso_e_partes_ocultas_e_quarentena() {
    let _vez = vez_dos_pesados();
    let peso = confere_faixas(6_400_000, peso_do_projeto);
    assert!(
        peso.texto_resumo_topo()
            .contains("milhões de triângulos de 8")
    );
}

#[test]
fn faixas_de_peso_em_escala_pequena() {
    confere_faixas(6_400, |s| peso_do_projeto_com_teto(s, TETO_PEQUENO));
}

/// Faixa amarela (80% do teto) e quarentena de uma parte, com a conta `peso` (a real, ou a de teto pequeno).
/// Devolve o peso antes da quarentena, para o teste do tamanho real conferir o texto do resumo.
fn confere_faixas(triangulos: usize, peso: fn(&Sessao) -> PesoDoProjeto) -> PesoDoProjeto {
    let mut projeto = projeto_de_exemplo();
    let ambiente = projeto
        .ambientes()
        .iter()
        .next()
        .expect("projeto de exemplo tem ambiente")
        .0;
    let (id_rec, id_obj) = projeto
        .transacao("Inserir bloco faixa amarela", |tx| {
            let id_rec = tx.inserir(Recurso {
                nome_original: "escultura.glb".to_owned(),
                extensao: "glb".to_owned(),
                hash: "d".repeat(64),
            });
            let id_obj = tx.inserir(ObjetoMalha {
                credito: None,
                parametrico: None,
                nome: "Escultura".to_owned(),
                recurso: id_rec,
                posicao: Transformacao::identidade(),
                ambiente,
                etiquetas: Vec::new(),
                dicas: None,
                mm_por_unidade: None,
                partes_ocultas: Vec::new(),
                impressoes_das_partes: Vec::new(),
                quarentena: None,
                partes_em_quarentena: Vec::new(),
                impressoes_das_partes_em_quarentena: Vec::new(),
                liberado_pela_pessoa: false,
                recurso_original: None,
                arquivo_original: None,
                laudo: None,
            });
            Ok((id_rec, id_obj))
        })
        .expect("transação")
        .0;

    let mut sessao = Sessao::com_projeto(projeto);
    // 80% do teto (8 milhões ou 8 mil) -> FaixaDePeso::Atencao (amarela > 75%).
    sessao.registrar_cena_importada(
        ChaveCena::nova(id_rec, None),
        cena_sintetica(triangulos, None),
    );
    let peso_antes = peso(&sessao);
    assert_eq!(peso_antes.faixa, FaixaDePeso::Atencao);
    assert!(peso_antes.percentual_do_teto > 75.0 && peso_antes.percentual_do_teto <= 100.0);
    assert!(!peso_antes.blocos[0].fora_do_desenho);

    // Põe a parte única (nó 0) em quarentena: triângulos desenhados caem para 0 e flag em_quarentena = true.
    sessao
        .por_partes_em_quarentena(id_obj, vec![ParteDaMalha { no: 0, corpo: None }])
        .expect("quarentena parcial");
    let peso_quar = peso(&sessao);
    assert!(peso_quar.blocos[0].em_quarentena);
    assert_eq!(peso_quar.blocos[0].triangulos, 0);
    assert_eq!(peso_quar.faixa, FaixaDePeso::Normal);
    peso_antes
}

#[test]
fn bloco_inteiro_em_quarentena_nao_pesa_mesmo_sem_cena_montada() {
    let mut projeto = projeto_de_exemplo();
    let ambiente = projeto
        .ambientes()
        .iter()
        .next()
        .expect("projeto de exemplo tem ambiente")
        .0;
    let (id_rec, id_obj) = projeto
        .transacao("Inserir bloco isolado", |tx| {
            let id_rec = tx.inserir(Recurso {
                nome_original: "isolado.glb".to_owned(),
                extensao: "glb".to_owned(),
                hash: "e".repeat(64),
            });
            let id_obj = tx.inserir(ObjetoMalha {
                credito: None,
                parametrico: None,
                nome: "Isolado".to_owned(),
                recurso: id_rec,
                posicao: Transformacao::identidade(),
                ambiente,
                etiquetas: Vec::new(),
                dicas: None,
                mm_por_unidade: None,
                partes_ocultas: Vec::new(),
                impressoes_das_partes: Vec::new(),
                quarentena: None,
                partes_em_quarentena: Vec::new(),
                impressoes_das_partes_em_quarentena: Vec::new(),
                liberado_pela_pessoa: false,
                recurso_original: None,
                arquivo_original: None,
                laudo: None,
            });
            Ok((id_rec, id_obj))
        })
        .expect("transação")
        .0;

    let mut sessao = Sessao::com_projeto(projeto);
    sessao.registrar_cena_importada(ChaveCena::nova(id_rec, None), cena_sintetica(1_000, None));
    let com_bloco = peso_do_projeto(&sessao).total_triangulos;

    sessao
        .por_em_quarentena(id_obj, vec!["B16".to_owned()])
        .expect("quarentena");

    // Sem cena montada (caminho do cache frio): o bloco inteiro em quarentena não é desenhado,
    // então seus 1000 triângulos saem do peso.
    let antes = peso_do_projeto(&sessao);
    assert!(antes.blocos[0].em_quarentena);
    assert_eq!(com_bloco - antes.total_triangulos, 1_000);

    // O peso bate com o que a cena desenha, e montar a cena não muda o número.
    let desenhados: u64 = sessao
        .cena()
        .objetos
        .iter()
        .map(|o| o.malha.triangulos.len() as u64)
        .sum();
    assert_eq!(desenhados, antes.total_triangulos);
    assert_eq!(
        peso_do_projeto(&sessao).total_triangulos,
        antes.total_triangulos
    );
}

/// A redução de texturas calculada em segundo plano não é aplicada se um bloco mudou no meio do
/// cálculo: a edição da pessoa fica e nenhuma cópia troca de recurso.
#[test]
fn reducao_de_texturas_recusa_bloco_que_mudou_durante_o_calculo() {
    let png_gigante = png_sintetico(4100, 8);
    let cena_grande = cena_sintetica(24, Some(png_gigante));
    let glb = escrever_glb(&cena_grande).expect("GLB com textura gigante");

    let mut projeto = projeto_de_exemplo();
    let mut recursos = BTreeMap::new();
    let (id_rec_orig, ids) = adicionar_bloco_glb(
        &mut projeto,
        &mut recursos,
        "quadro.glb",
        "Quadro 4K",
        glb,
        2,
    );
    let (mut sessao, _avisos) = Sessao::de_arquivo(projeto, &recursos);

    let pedido = sessao
        .pedido_de_reducao_de_texturas_do_recurso(id_rec_orig)
        .expect("pedido");
    let versao = pedido.calcular().expect("versão reduzida");

    // A pessoa põe uma cópia em quarentena enquanto o cálculo estaria rodando.
    sessao
        .por_em_quarentena(ids[0], vec!["B19".into()])
        .expect("edição do usuário");

    let r = sessao.aplicar_reducao_de_texturas(pedido, versao);
    assert!(
        r.is_err(),
        "a redução calculada sobre outra versão foi aplicada"
    );
    for &id_obj in &ids {
        let obj = sessao.projeto().obter(id_obj).expect("objeto existe");
        assert_eq!(
            obj.recurso, id_rec_orig,
            "um recurso trocou apesar da recusa"
        );
    }
    assert!(
        sessao
            .projeto()
            .obter(ids[0])
            .expect("objeto")
            .quarentena
            .is_some(),
        "a edição feita durante o cálculo foi sobrescrita"
    );
}

/// Cena de um bloco com um nó por `tamanhos[k]` triângulos: o nó `k` é a peça `Peça {k + 1}`, com a
/// própria malha dele.
fn cena_de_nos(tamanhos: &[usize]) -> Cena {
    let mut cena = cena_sintetica(1, None);
    let modelo_no = cena.nos[0].clone();
    cena.malhas = tamanhos
        .iter()
        .map(|&n| cena_sintetica(n, None).malhas.remove(0))
        .collect();
    cena.nos = (0..tamanhos.len())
        .map(|k| {
            let mut no = modelo_no.clone();
            no.nome = Some(format!("Peça {}", k + 1));
            no.malha = Some(k);
            no.indice_origem = k;
            no
        })
        .collect();
    cena.raizes = (0..tamanhos.len()).collect();
    cena
}

#[test]
fn um_bloco_com_peca_fora_do_desenho_aparece_em_parte_e_bate_com_o_excesso() {
    // Um bloco de três peças (4.000, 3.000 e 2.000 triângulos: 9.000 ao todo, com o teto de 8.000). Sai só a peça
    // de 4.000, e o bloco continua aparecendo em parte. Calculado sem cena montada e com a cena em cache.
    let mut projeto = projeto_de_exemplo();
    let ambiente = projeto
        .ambientes()
        .iter()
        .next()
        .expect("projeto de exemplo tem ambiente")
        .0;
    let ((id_rec, _), _) = projeto
        .transacao("Inserir bloco de três peças", |tx| {
            let id_rec = tx.inserir(Recurso {
                nome_original: "Armário.glb".to_owned(),
                extensao: "glb".to_owned(),
                hash: "d".repeat(64),
            });
            let id_obj = tx.inserir(ObjetoMalha {
                credito: None,
                parametrico: None,
                nome: "Armário".to_owned(),
                recurso: id_rec,
                posicao: Transformacao::identidade(),
                ambiente,
                etiquetas: Vec::new(),
                dicas: None,
                mm_por_unidade: None,
                partes_ocultas: Vec::new(),
                impressoes_das_partes: Vec::new(),
                quarentena: None,
                partes_em_quarentena: Vec::new(),
                impressoes_das_partes_em_quarentena: Vec::new(),
                liberado_pela_pessoa: false,
                recurso_original: None,
                arquivo_original: None,
                laudo: None,
            });
            Ok((id_rec, id_obj))
        })
        .expect("transação");

    let tamanhos = [4_000usize, 3_000, 2_000];

    // Sem cena montada: o caminho rápido conta as peças pelos nós.
    let mut sem_cena = Sessao::com_projeto(projeto.clone());
    sem_cena.registrar_cena_importada(ChaveCena::nova(id_rec, None), cena_de_nos(&tamanhos));
    let peso_sem_cena = peso_do_projeto_com_teto(&sem_cena, TETO_PEQUENO);

    // Com a cena montada em cache (sessão nova, para o cache do peso não responder por ela).
    let mut com_cena = Sessao::com_projeto(projeto);
    com_cena.registrar_cena_importada(ChaveCena::nova(id_rec, None), cena_de_nos(&tamanhos));
    let cena = com_cena.cena();
    let peso_com_cena = peso_do_projeto_com_teto(&com_cena, TETO_PEQUENO);

    assert_eq!(peso_sem_cena, peso_com_cena, "os dois cálculos devem bater");
    for peso in [&peso_sem_cena, &peso_com_cena] {
        // O bloco tem 9.000; o total do projeto soma também os móveis do exemplo.
        assert_eq!(peso.blocos[0].triangulos, 9_000);
        assert_eq!(peso.blocos_fora_do_desenho, 0);
        assert!(peso.objetos_fora_do_desenho.is_empty());
        assert_eq!(peso.pecas_fora_do_desenho, 1);
        assert_eq!(peso.blocos.len(), 1);
        assert!(!peso.blocos[0].fora_do_desenho);
        assert_eq!(peso.blocos[0].pecas_fora_do_desenho, 1);
        assert_eq!(
            peso.blocos[0].aviso_do_desenho(),
            Some(PesoDoBloco::AVISO_PARTE_FORA_DO_DESENHO)
        );
        assert_eq!(
            peso.texto_aviso_status().as_deref(),
            Some("1 peça de bloco importado não aparece: projeto pesado demais")
        );
    }

    // O mesmo que a vista 3D tira: uma peça de 4.000, nenhum objeto inteiro.
    let (_, excesso) = ajustar_ao_teto_de_triangulos(Arc::clone(&cena), TETO_PEQUENO);
    let excesso = excesso.expect("cena acima de 8M precisa gerar ExcessoDeMalha");
    assert!(excesso.omitidos.is_empty());
    assert_eq!(excesso.pecas.len(), 1);
    assert_eq!(excesso.pecas[0].nome, "Peça 1");
    assert_eq!(excesso.triangulos_omitidos, 4_000);
    assert_eq!(excesso.triangulos, peso_com_cena.total_triangulos);
    assert!(excesso.triangulos > TETO_PEQUENO);
}

/// Insere um bloco (um objeto de malha com recurso próprio) no projeto de exemplo e devolve o id do recurso.
fn inserir_bloco(projeto: &mut Projeto, nome: &str, hash: String) -> Id<Recurso> {
    let ambiente = projeto
        .ambientes()
        .iter()
        .next()
        .expect("projeto de exemplo tem ambiente")
        .0;
    let ((id_rec, _), _) = projeto
        .transacao(&format!("Inserir {nome}"), |tx| {
            let id_rec = tx.inserir(Recurso {
                nome_original: format!("{nome}.glb"),
                extensao: "glb".to_owned(),
                hash,
            });
            let id_obj = tx.inserir(ObjetoMalha {
                credito: None,
                parametrico: None,
                nome: nome.to_owned(),
                recurso: id_rec,
                posicao: Transformacao::identidade(),
                ambiente,
                etiquetas: Vec::new(),
                dicas: None,
                mm_por_unidade: None,
                partes_ocultas: Vec::new(),
                impressoes_das_partes: Vec::new(),
                quarentena: None,
                partes_em_quarentena: Vec::new(),
                impressoes_das_partes_em_quarentena: Vec::new(),
                liberado_pela_pessoa: false,
                recurso_original: None,
                arquivo_original: None,
                laudo: None,
            });
            Ok((id_rec, id_obj))
        })
        .expect("transação");
    id_rec
}

#[test]
fn peso_sem_cena_conta_o_degenerado_e_some_quando_a_cena_e_montada_na_mesma_sessao() {
    // Dez triângulos bons e um degenerado (dois cantos iguais). Sem cena, o peso conta os onze (a conta por
    // nó não desconta o degenerado); depois de montar a cena, na mesma sessão, conta os dez que a vista desenha.
    let mut projeto = projeto_de_exemplo();
    let id_rec = inserir_bloco(&mut projeto, "Degenerado", "9".repeat(64));
    let mut cena = cena_sintetica(10, None);
    cena.malhas[0].triangulos.push(Triangulo {
        posicoes: [[0.0; 3], [0.0; 3], [1.0, 0.0, 0.0]],
        material: Some(0),
        uvs: None,
        uv_para_veio: true,
    });
    let mut sessao = Sessao::com_projeto(projeto);
    sessao.registrar_cena_importada(ChaveCena::nova(id_rec, None), cena);
    let sem_cena = peso_do_projeto(&sessao);
    assert_eq!(sem_cena.blocos[0].triangulos, 11);
    let _ = sessao.cena();
    let com_cena = peso_do_projeto(&sessao);
    assert_eq!(com_cena.blocos[0].triangulos, 10);
}

#[test]
fn um_bloco_de_5_mil_sai_inteiro_e_o_de_tres_pecas_perde_a_de_4_mil() {
    // Total de 14.000 triângulos de bloco: sai o bloco de 5.000 inteiro (o mais pesado) e depois a peça de 4.000,
    // e ficam 5.000. O resultado é o mesmo sem cena e com ela.
    let mut projeto = projeto_de_exemplo();
    let grande = inserir_bloco(&mut projeto, "Guarda-roupa", "e".repeat(64));
    let tres = inserir_bloco(&mut projeto, "Armário", "f".repeat(64));
    let mut sessao = Sessao::com_projeto(projeto);
    sessao.registrar_cena_importada(ChaveCena::nova(grande, None), cena_sintetica(5_000, None));
    sessao.registrar_cena_importada(
        ChaveCena::nova(tres, None),
        cena_de_nos(&[4_000, 3_000, 2_000]),
    );
    let sem_cena = peso_do_projeto_com_teto(&sessao, TETO_PEQUENO);
    assert_eq!(sem_cena.blocos_fora_do_desenho, 1);
    assert_eq!(sem_cena.pecas_fora_do_desenho, 1);
    assert_eq!(
        sem_cena.texto_aviso_status().as_deref(),
        Some("1 bloco e 1 peça de bloco importado não aparecem: projeto pesado demais")
    );
    let _ = sessao.cena();
    let com_cena = peso_do_projeto_com_teto(&sessao, TETO_PEQUENO);
    assert_eq!(sem_cena, com_cena, "a cena montada não muda o que sai");
}

/// Previsão ao importar: o projeto de hoje mais a cena importada, sem o bloco que a troca substitui.
mod previsao_do_teto {
    use super::*;
    use editor::ComoEntra;
    use editor::peso::{
        PrevisaoDoTeto, previsao_do_teto_ao_importar_com_teto, previsao_do_teto_com_partes,
    };
    use importador::recursos::SemRecursos;

    /// O objeto de malha que usa o recurso `recurso` (a troca de bloco é por objeto).
    fn objeto_do_recurso(projeto: &Projeto, recurso: Id<Recurso>) -> Id<ObjetoMalha> {
        projeto
            .malhas()
            .iter()
            .find(|(_, o)| o.recurso == recurso)
            .map(|(id, _)| id)
            .expect("o bloco existe no projeto")
    }

    /// Uma sessão com o projeto de exemplo e um bloco de `triangulos` triângulos já no projeto.
    fn sessao_com_bloco_de(triangulos: usize) -> (Sessao, Id<ObjetoMalha>) {
        let mut projeto = projeto_de_exemplo();
        let recurso = inserir_bloco(&mut projeto, "Pesado", "a".repeat(64));
        let objeto = objeto_do_recurso(&projeto, recurso);
        let mut sessao = Sessao::com_projeto(projeto);
        sessao.registrar_cena_importada(
            ChaveCena::nova(recurso, None),
            cena_sintetica(triangulos, None),
        );
        (sessao, objeto)
    }

    #[test]
    fn projeto_vazio_com_o_teto_exato_cabe_e_da_none() {
        // Exatamente no teto: cabe, então não há previsão.
        let sessao = Sessao::nova();
        let importada = cena_de_nos(&[TETO_PEQUENO as usize]);
        assert_eq!(
            previsao_do_teto_com_partes(&sessao, &importada, false, &[], TETO_PEQUENO, None),
            None
        );
    }

    #[test]
    fn duas_pecas_que_passam_do_teto_tiram_so_a_de_5_mil() {
        // 8.001 triângulos em duas peças (5.000 e 3.001): sai a de 5.000, e o bloco continua em parte.
        let sessao = Sessao::nova();
        let importada = cena_de_nos(&[5_000, 3_001]);
        let previsao =
            previsao_do_teto_com_partes(&sessao, &importada, false, &[], TETO_PEQUENO, None)
                .expect("8.001 passa do teto");
        assert_eq!(
            previsao,
            PrevisaoDoTeto {
                triangulos: 8_001,
                teto: TETO_PEQUENO,
                blocos_fora: 0,
                pecas_fora: 1,
            }
        );
    }

    #[test]
    fn bloco_de_5_mil_no_projeto_sai_inteiro_com_o_arquivo_de_4_mil() {
        // 5.000 no projeto + 4.000 da importação passam do teto: sai o bloco de 5.000 inteiro (é o mais
        // pesado), e a importação de 4.000 cabe. A previsão conta o bloco que já está no projeto.
        let (sessao, _) = sessao_com_bloco_de(5_000);
        // O projeto de exemplo tem os seus móveis (216 triângulos): a soma é o que a cena tem hoje mais 4.000.
        let hoje = peso_do_projeto(&sessao).total_triangulos;
        let previsao = previsao_do_teto_com_partes(
            &sessao,
            &cena_sintetica(4_000, None),
            false,
            &[],
            TETO_PEQUENO,
            None,
        )
        .expect("passa do teto");
        assert_eq!(previsao.blocos_fora, 1);
        assert_eq!(previsao.pecas_fora, 0);
        assert_eq!(previsao.triangulos, hoje + 4_000);
        assert!(hoje + 5_000 > TETO_PEQUENO);
    }

    #[test]
    fn trocar_o_bloco_de_5_mil_pelo_de_4_mil_cabe() {
        // O mesmo caso, agora como troca do bloco de 5.000: ele sai da conta, e 4.000 cabem.
        let (sessao, objeto) = sessao_com_bloco_de(5_000);
        assert_eq!(
            previsao_do_teto_com_partes(
                &sessao,
                &cena_sintetica(4_000, None),
                false,
                &[],
                TETO_PEQUENO,
                Some(objeto)
            ),
            None
        );
    }

    #[test]
    fn bloco_inteiro_isolado_nao_entra_na_conta() {
        // Projeto com 7.500 triângulos (mais os móveis, 7.716): um arquivo de 500 que entra isolado não soma
        // nada (cabe), e o mesmo arquivo entrando no desenho passa do teto.
        let (sessao, _) = sessao_com_bloco_de(7_500);
        let importada = cena_de_nos(&[500]);
        assert_eq!(
            previsao_do_teto_com_partes(&sessao, &importada, true, &[], TETO_PEQUENO, None),
            None
        );
        assert!(
            previsao_do_teto_com_partes(&sessao, &importada, false, &[], TETO_PEQUENO, None)
                .is_some()
        );
    }

    #[test]
    fn parte_isolada_fica_fora_da_conta() {
        // A parte isolada (nó 0, de 1.000) não entra na previsão: sobra só o nó 1, de 1.000.
        let (sessao, _) = sessao_com_bloco_de(7_500);
        let base = peso_do_projeto(&sessao).total_triangulos;
        let importada = cena_de_nos(&[1_000, 1_000]);
        let isolada = [ParteDaMalha { no: 0, corpo: None }];
        let previsao =
            previsao_do_teto_com_partes(&sessao, &importada, false, &isolada, TETO_PEQUENO, None)
                .expect("passa do teto");
        assert_eq!(previsao.triangulos, base + 1_000);
    }

    #[test]
    fn previsao_com_a_cena_montada_bate_com_a_sem_cena_novo_e_troca() {
        // Sem cena montada e com ela (na mesma sessão), a previsão é a mesma: nova e como troca.
        let (mut sessao, objeto) = sessao_com_bloco_de(7_000);
        let nova = cena_de_nos(&[5_000, 3_001]);
        let novo_antes =
            previsao_do_teto_com_partes(&sessao, &nova, false, &[], TETO_PEQUENO, None);
        let troca_antes =
            previsao_do_teto_com_partes(&sessao, &nova, false, &[], TETO_PEQUENO, Some(objeto));
        assert!(novo_antes.is_some() && troca_antes.is_some());
        let _ = sessao.cena();
        assert_eq!(
            previsao_do_teto_com_partes(&sessao, &nova, false, &[], TETO_PEQUENO, None),
            novo_antes
        );
        assert_eq!(
            previsao_do_teto_com_partes(&sessao, &nova, false, &[], TETO_PEQUENO, Some(objeto)),
            troca_antes
        );
    }

    /// A matriz achatada (escala zero em Z): o nó fica com determinante zero, como no B05a.
    const ACHATADA: [f64; 16] = [
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ];

    /// Um GLB com dois blocos de 100 triângulos: o primeiro normal (vai para o desenho) e o segundo achatado
    /// (o B05a: a parte fica isolada por segurança).
    fn glb_com_parte_achatada() -> Vec<u8> {
        let mut cena = cena_de_nos(&[100, 100]);
        cena.nos[1].matriz_local = ACHATADA;
        cena.nos[1].matriz_global = ACHATADA;
        escrever_glb(&cena).expect("o GLB de teste escreve")
    }

    #[test]
    fn bloco_inteiro_isolado_com_o_projeto_ja_acima_do_limite_nao_avisa() {
        // O arquivo entra isolado inteiro (B16, sem geometria) e não soma nada: com o projeto já acima do
        // teto, não há o que avisar.
        let (mut sessao, _) = sessao_com_bloco_de(8_000);
        let bloco = inspecao::sinteticos::gerar_colecao_padrao()
            .into_iter()
            .find(|b| b.nome_arquivo == "b16_bloco_vazio.glb")
            .expect("a coleção tem o B16");
        let importacao = sessao
            .preparar_importacao(&bloco.bytes, &bloco.nome_arquivo, &SemRecursos)
            .expect("o B16 prepara");
        assert!(
            !importacao.quarentena_codigos().is_empty(),
            "o B16 isola o bloco inteiro"
        );
        assert_eq!(
            previsao_do_teto_ao_importar_com_teto(&sessao, &importacao, None, TETO_PEQUENO),
            None
        );
    }

    #[test]
    fn previsao_com_parte_achatada_bate_com_o_peso_depois_de_confirmar() {
        // Um arquivo com uma parte achatada (B05a) entra com essa parte isolada: a previsão de antes da
        // confirmação é a mesma que o peso mostra depois. O projeto já passa do teto (8.216 com os móveis).
        let (mut sessao, _) = sessao_com_bloco_de(8_000);
        let importacao = sessao
            .preparar_importacao(&glb_com_parte_achatada(), "misto.glb", &SemRecursos)
            .expect("o arquivo prepara");
        assert!(
            !importacao.partes_em_quarentena().is_empty(),
            "a parte achatada fica isolada"
        );
        let previsao =
            previsao_do_teto_ao_importar_com_teto(&sessao, &importacao, None, TETO_PEQUENO)
                .expect("o projeto já passa do teto");
        sessao
            .confirmar_importacao(&importacao, ComoEntra::Decoracao)
            .expect("o arquivo confirma");
        let peso = peso_do_projeto_com_teto(&sessao, TETO_PEQUENO);
        assert_eq!(previsao.triangulos, peso.total_triangulos);
        assert_eq!(previsao.blocos_fora, peso.blocos_fora_do_desenho);
        assert_eq!(previsao.pecas_fora, peso.pecas_fora_do_desenho);
    }

    #[test]
    fn previsao_bate_com_o_peso_depois_que_o_bloco_entra() {
        // As duas peças (5 M e 3.000.001) entram de fato: o peso do projeto mostra o mesmo que a previsão.
        // Compara com o peso no teto pequeno.
        let mut projeto = projeto_de_exemplo();
        let id_rec = inserir_bloco(&mut projeto, "Armário", "f".repeat(64));
        let sessao_antes = Sessao::com_projeto(projeto.clone());
        let importada = cena_de_nos(&[5_000, 3_001]);
        let previsao =
            previsao_do_teto_com_partes(&sessao_antes, &importada, false, &[], TETO_PEQUENO, None)
                .expect("a previsão existe");

        let mut sessao = Sessao::com_projeto(projeto);
        sessao.registrar_cena_importada(ChaveCena::nova(id_rec, None), importada);
        let peso = peso_do_projeto_com_teto(&sessao, TETO_PEQUENO);
        assert_eq!(previsao.triangulos, peso.total_triangulos);
        assert_eq!(previsao.blocos_fora, peso.blocos_fora_do_desenho);
        assert_eq!(previsao.pecas_fora, peso.pecas_fora_do_desenho);
    }

    #[test]
    fn texto_do_que_some_tem_os_tres_casos() {
        let so_pecas = PrevisaoDoTeto {
            triangulos: 9_000_000,
            teto: TETO_TOTAL_TRIANGULOS,
            blocos_fora: 0,
            pecas_fora: 12,
        };
        assert_eq!(
            so_pecas.texto_do_que_some(),
            "12 peças de blocos importados"
        );
        let so_bloco = PrevisaoDoTeto {
            blocos_fora: 1,
            pecas_fora: 0,
            ..so_pecas.clone()
        };
        assert_eq!(so_bloco.texto_do_que_some(), "1 bloco");
        let os_dois = PrevisaoDoTeto {
            blocos_fora: 1,
            ..so_pecas
        };
        assert_eq!(
            os_dois.texto_do_que_some(),
            "1 bloco e 12 peças de blocos importados"
        );
    }
}

/// Põe `malha` como a referência do arquiteto: uma remessa sem encaixe e sem travar, com um índice de
/// blocos inventado. O objeto da malha não muda; só passa a ser do arquiteto.
fn virar_referencia(s: &mut Sessao, malha: Id<ObjetoMalha>) {
    s.aplicar_no_projeto(|p| {
        p.transacao("Remessa de teste", move |tx| {
            let indice = tx.inserir(Recurso {
                nome_original: "indice.json".into(),
                extensao: "json".into(),
                hash: "a".repeat(64),
            });
            tx.inserir(modelo::Remessa {
                arquivo: modelo::ArquivoRecebido::novo("arquiteto.obj", 2048, "b".repeat(64)),
                data: "2026-12-31".into(),
                de_quem: "Escritório Exemplo".into(),
                observacao: String::new(),
                substitui: None,
                malha: Some(malha),
                deslocamento: modelo::Vetor3D::novo(0.0, 0.0, 0.0),
                encaixe: None,
                travada: false,
                indice,
                quantidade_de_blocos: 1,
                blocos_da_marcenaria: Vec::new(),
            });
            Ok(())
        })
    })
    .expect("remessa do arquiteto");
}

/// A faxina não conta economia de textura de um recurso que a referência do arquiteto usa: a referência
/// fica no projeto de qualquer jeito.
#[test]
fn faxina_nao_conta_economia_de_textura_de_recurso_que_a_referencia_usa() {
    let png_gigante = png_sintetico(4100, 8);
    let cena_grande = cena_sintetica(24, Some(png_gigante));
    let glb = escrever_glb(&cena_grande).expect("GLB com textura gigante");

    let mut projeto = projeto_de_exemplo();
    let mut recursos = BTreeMap::new();
    let (_id_rec, ids) = adicionar_bloco_glb(
        &mut projeto,
        &mut recursos,
        "quadro.glb",
        "Quadro 4K",
        glb,
        2,
    );
    let (mut sessao, _avisos) = Sessao::de_arquivo(projeto, &recursos);

    assert!(
        sessao.estimar_faxina().economia_estimada_bytes > 0,
        "sem referência, a textura gigante conta economia"
    );
    virar_referencia(&mut sessao, ids[0]);
    assert_eq!(
        sessao.estimar_faxina().economia_estimada_bytes,
        0,
        "o recurso que a referência usa não conta economia"
    );
}

/// Uma redução calculada antes de a cópia virar a referência do arquiteto é recusada, sem gravar nada.
#[test]
fn aplicar_reducao_com_pedido_feito_antes_da_referencia_recusa_e_nada_muda() {
    let png_gigante = png_sintetico(4100, 8);
    let cena_grande = cena_sintetica(24, Some(png_gigante));
    let glb = escrever_glb(&cena_grande).expect("GLB com textura gigante");

    let mut projeto = projeto_de_exemplo();
    let mut recursos = BTreeMap::new();
    let (id_rec_orig, ids) = adicionar_bloco_glb(
        &mut projeto,
        &mut recursos,
        "quadro.glb",
        "Quadro 4K",
        glb,
        2,
    );
    let (mut sessao, _avisos) = Sessao::de_arquivo(projeto, &recursos);

    let pedido = sessao
        .pedido_de_reducao_de_texturas_do_recurso(id_rec_orig)
        .expect("pedido");
    let versao = pedido.calcular().expect("versão reduzida");
    // Depois do pedido, uma cópia vira a referência do arquiteto.
    virar_referencia(&mut sessao, ids[0]);
    let antes = serde_json::to_string(sessao.projeto()).expect("projeto em JSON");
    let passos_antes = sessao.historico().passos_desfazer();

    let erro = match sessao.aplicar_reducao_de_texturas(pedido, versao) {
        Err(e) => e,
        Ok(_) => panic!("a redução calculada antes da referência foi aplicada"),
    };
    assert!(erro.to_string().contains("modelo do arquiteto"), "{erro}");
    assert_eq!(
        serde_json::to_string(sessao.projeto()).expect("projeto em JSON"),
        antes,
        "o projeto fica idêntico"
    );
    assert_eq!(
        sessao.historico().passos_desfazer(),
        passos_antes,
        "nenhum passo novo"
    );
}
