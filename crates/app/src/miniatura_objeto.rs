//! A miniatura dos objetos do acervo que não trazem arquivo `Miniatura` (PR 2b). O programa lê o GLB do
//! acervo (já conferido por sha256), desenha com `vista3d::miniatura::renderizar_miniatura` e guarda o
//! JPEG de 256 px na pasta de cache do usuário. A segunda abertura lê o JPEG e não desenha de novo.
//!
//! - O nome do arquivo é `<sha256 do GLB>-v<VERSAO_DO_DESENHO>.jpg`. Quando o desenho muda, a versão sobe e
//!   os arquivos antigos deixam de ser lidos (e saem pelo limite).
//! - Gravação atômica: o JPEG vai para `<nome>.parcial` e só então recebe o nome final.
//! - Cache estragado ou de tamanho errado é ignorado, e o objeto é desenhado de novo. Pasta sem permissão:
//!   segue só com a memória (a miniatura aparece, só não fica no disco).
//! - O limite de [`LIMITE_DO_CACHE`] arquivos tira os mais antigos, e só arquivos com o padrão de nome deste
//!   cache. Arquivo alheio na pasta não é tocado.
//! - Nada disso entra no `.axarq`, nem no acervo.
//!
//! O desenho usa o renderizador do próprio programa, com o céu padrão do Realista e o fundo da paleta. O
//! GLB é lido com o importador comum (sem a limpeza do `preparar`): a miniatura mostra o modelo como ele
//! vem no acervo.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

use acervo::{Acervos, Categoria, Papel};
use vista3d::ImagemCor;
use vista3d::miniatura::{DesenhadorDeMiniatura, ErroMiniatura, LADO_MINIATURA_PX, codificar_jpeg};
use vista3d::realista::texturas::imagem::decodificar;
use vista3d::wgpu;

use crate::acervo_tela::Miniatura;
use crate::configuracao_disco::{PASTA_DO_PROGRAMA, Sistema};

/// Versão do desenho: sobe quando o desenho muda. Faz parte do nome do arquivo de cache.
pub const VERSAO_DO_DESENHO: u32 = 1;
/// Quantos arquivos o cache guarda; passando disso, saem os mais antigos.
pub const LIMITE_DO_CACHE: usize = 500;
/// Nome da pasta do cache dentro da pasta de cache do programa.
const PASTA_DO_CACHE: &str = "miniaturas-do-acervo";
/// Um JPEG de 256 px tem poucas dezenas de KiB; o que passa disso não é do cache.
const TAMANHO_MAXIMO_DO_ARQUIVO: u64 = 4 * 1024 * 1024;
const QUALIDADE_JPEG: u8 = 90;
/// Um `.parcial` com mais disso é de gravação que morreu no meio (uma gravação dura milissegundos).
const IDADE_DO_PARCIAL: Duration = Duration::from_secs(24 * 60 * 60);
/// Contador das gravações deste processo: entra no nome do temporário, que não se repete.
static SEQUENCIA_DO_PARCIAL: AtomicU64 = AtomicU64::new(0);

/// O nome do arquivo de cache de um GLB (pelo sha256 dele) na versão atual do desenho.
pub fn nome_do_cache(sha256: &str) -> String {
    format!("{sha256}-v{VERSAO_DO_DESENHO}.jpg")
}

/// Se o nome é de um arquivo deste cache: 64 hexadecimais minúsculos, `-v`, um número e `.jpg`.
pub fn e_nome_do_cache(nome: &str) -> bool {
    let Some(resto) = nome.strip_suffix(".jpg") else {
        return false;
    };
    let Some((hash, versao)) = resto.split_once("-v") else {
        return false;
    };
    hash.len() == 64
        && hash
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        && !versao.is_empty()
        && versao.bytes().all(|b| b.is_ascii_digit())
}

/// Se o nome é de um temporário deste cache: o nome do arquivo final, `.`, o processo, `-`, a gravação, `.parcial`.
pub fn e_nome_de_parcial(nome: &str) -> bool {
    let Some(resto) = nome.strip_suffix(".parcial") else {
        return false;
    };
    let Some((final_, sufixo)) = resto.rsplit_once('.') else {
        return false;
    };
    e_nome_do_cache(final_)
        && sufixo.split_once('-').is_some_and(|(processo, seq)| {
            !processo.is_empty()
                && !seq.is_empty()
                && processo.bytes().all(|b| b.is_ascii_digit())
                && seq.bytes().all(|b| b.is_ascii_digit())
        })
}

/// A pasta do cache, a partir de uma função que lê variáveis de ambiente (injetada para poder testar).
/// Variável vazia vale como ausente. Segue a convenção de `configuracao_disco`: a pasta de cache do
/// usuário em cada sistema, com o nome do programa.
pub fn pasta_do_cache_a_partir_do_ambiente(
    sistema: Sistema,
    ambiente: impl Fn(&str) -> Option<String>,
) -> Option<PathBuf> {
    let ler = |nome: &str| {
        ambiente(nome)
            .filter(|v| !v.trim().is_empty())
            .map(PathBuf::from)
    };
    let base = match sistema {
        Sistema::Windows => ler("LOCALAPPDATA"),
        Sistema::MacOs => ler("HOME").map(|h| h.join("Library").join("Caches")),
        Sistema::Outro => ler("XDG_CACHE_HOME").or_else(|| ler("HOME").map(|h| h.join(".cache"))),
    }?;
    Some(base.join(PASTA_DO_PROGRAMA).join(PASTA_DO_CACHE))
}

/// A pasta do cache deste usuário neste sistema (`None` se o sistema não diz onde fica).
pub fn pasta_padrao_do_cache() -> Option<PathBuf> {
    pasta_do_cache_a_partir_do_ambiente(Sistema::atual(), |n| std::env::var(n).ok())
}

/// A miniatura guardada para este GLB, se existe e está inteira. Arquivo ausente, estragado, grande demais
/// ou de outro tamanho dá `None`: quem chama desenha de novo.
pub fn ler_do_cache(pasta: &Path, sha256: &str) -> Option<Miniatura> {
    let caminho = pasta.join(nome_do_cache(sha256));
    let meta = fs::metadata(&caminho).ok()?;
    if !meta.is_file() || meta.len() > TAMANHO_MAXIMO_DO_ARQUIVO {
        return None;
    }
    let bytes = fs::read(&caminho).ok()?;
    // Um JPEG inteiro acaba no marcador de fim `FF D9`. Corte ou cauda zerada não acaba: o decodificador
    // completaria com cinza, e a miniatura estragada ficaria para sempre.
    if !bytes.ends_with(&[0xFF, 0xD9]) {
        return None;
    }
    let imagem = decodificar(&bytes).ok()?;
    if imagem.largura != LADO_MINIATURA_PX || imagem.altura != LADO_MINIATURA_PX {
        return None;
    }
    Some(Miniatura {
        largura: imagem.largura,
        altura: imagem.altura,
        rgba: imagem.dados,
    })
}

/// Grava o JPEG no cache, de forma atômica: primeiro num temporário na mesma pasta (com nome único, criado só
/// se não existe, e gravado em disco antes da troca), depois com o nome final. Se algo falha, o temporário sai e
/// o erro volta. Duas gravações (ou duas instâncias do programa) não disputam o mesmo temporário.
pub fn gravar_no_cache(pasta: &Path, sha256: &str, jpeg: &[u8]) -> std::io::Result<()> {
    fs::create_dir_all(pasta)?;
    let nome = nome_do_cache(sha256);
    let seq = SEQUENCIA_DO_PARCIAL.fetch_add(1, Ordering::Relaxed);
    let parcial = pasta.join(format!("{nome}.{}-{seq}.parcial", std::process::id()));
    let final_ = pasta.join(&nome);
    // `create_new` não segue link simbólico nem sobrescreve: se algo já está nesse nome, não é nosso.
    let mut arquivo = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&parcial)?;
    let escrito = arquivo.write_all(jpeg).and_then(|()| arquivo.sync_all());
    drop(arquivo);
    if let Err(erro) = escrito.and_then(|()| fs::rename(&parcial, &final_)) {
        let _ = fs::remove_file(&parcial);
        return Err(erro);
    }
    Ok(())
}

/// Tira os temporários deste cache que sobraram de gravação interrompida (com mais de [`IDADE_DO_PARCIAL`]).
/// Só arquivos comuns com o nome de temporário do cache; o resto da pasta não é tocado. Devolve quantos saíram.
pub fn limpar_parciais_antigos(pasta: &Path, agora: SystemTime) -> std::io::Result<usize> {
    let mut saiu = 0;
    for entrada in fs::read_dir(pasta)? {
        let Ok(entrada) = entrada else { continue };
        if !entrada.file_name().to_str().is_some_and(e_nome_de_parcial) {
            continue;
        }
        let caminho = entrada.path();
        let Ok(meta) = fs::symlink_metadata(&caminho) else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        let quando = meta.modified().unwrap_or(agora);
        let velho = agora
            .duration_since(quando)
            .is_ok_and(|idade| idade > IDADE_DO_PARCIAL);
        if velho && fs::remove_file(&caminho).is_ok() {
            saiu += 1;
        }
    }
    Ok(saiu)
}

/// Tira do cache os arquivos mais antigos até sobrarem `limite`. Só mexe em arquivos com o nome deste cache
/// (e que são arquivos comuns); o resto da pasta fica como está. Devolve quantos saíram.
pub fn limitar_cache(pasta: &Path, limite: usize) -> std::io::Result<usize> {
    let mut arquivos: Vec<(SystemTime, PathBuf)> = Vec::new();
    for entrada in fs::read_dir(pasta)? {
        let Ok(entrada) = entrada else { continue };
        let nome = entrada.file_name();
        if !nome.to_str().is_some_and(e_nome_do_cache) {
            continue;
        }
        let caminho = entrada.path();
        let Ok(meta) = fs::symlink_metadata(&caminho) else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        let quando = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
        arquivos.push((quando, caminho));
    }
    if arquivos.len() <= limite {
        return Ok(0);
    }
    // Mais antigos primeiro (o nome desempata, para a ordem ser sempre a mesma).
    arquivos.sort();
    let sair = arquivos.len() - limite;
    let mut saiu = 0;
    for (_, caminho) in arquivos.into_iter().take(sair) {
        if fs::remove_file(&caminho).is_ok() {
            saiu += 1;
        }
    }
    Ok(saiu)
}

/// Se o item é um objeto do acervo sem arquivo `Miniatura`: a miniatura dele sai do desenho do GLB.
pub fn e_objeto_sem_miniatura(acervo: &Acervos, id: &str) -> bool {
    acervo.item(id).is_some_and(|item| {
        item.categoria == Categoria::Objeto
            && !item.arquivos.iter().any(|a| a.papel == Papel::Miniatura)
    })
}

/// O desenho de um GLB com o desenhador da vista 3D. O desenhador é reaproveitado entre objetos: `desenhador` é
/// o da thread de miniaturas (criado no primeiro objeto com GPU). Sem GPU (`gpu` é `None`), não tenta: devolve o
/// erro de imagem que a GPU não devolveu. Se o desenho falha, o desenhador sai e o próximo objeto cria outro.
pub fn desenhar_com_gpu(
    desenhador: &mut Option<DesenhadorDeMiniatura>,
    gpu: Option<&(wgpu::Device, wgpu::Queue)>,
    cena: &importador::Cena,
) -> Result<ImagemCor, ErroMiniatura> {
    let Some((device, queue)) = gpu else {
        return Err(ErroMiniatura::SemImagem);
    };
    let mut atual = desenhador
        .take()
        .unwrap_or_else(|| DesenhadorDeMiniatura::novo(device, queue));
    let imagem = atual.renderizar(cena)?;
    *desenhador = Some(atual);
    Ok(imagem)
}

/// A miniatura de um objeto do acervo que não tem arquivo `Miniatura`: do cache, se está lá; senão, lê o
/// GLB (já conferido pelo acervo), desenha com `desenhar` e grava o JPEG no cache (se há pasta e ela aceita).
/// Um item que não é objeto, ou um GLB que não lê, dá `None`. Um erro de desenho também dá `None`: quem
/// chama mostra o quadro cinza, e não tenta de novo em laço.
pub fn miniatura_do_objeto(
    acervo: &Acervos,
    id: &str,
    pasta: Option<&Path>,
    desenhar: impl FnOnce(&importador::Cena) -> Result<ImagemCor, ErroMiniatura>,
) -> Option<Miniatura> {
    let item = acervo.item(id)?;
    if item.categoria != Categoria::Objeto {
        return None;
    }
    let sha = item
        .arquivos
        .iter()
        .find(|a| a.papel == Papel::Objeto)?
        .sha256
        .clone();
    if let Some(pasta) = pasta
        && let Some(miniatura) = ler_do_cache(pasta, &sha)
    {
        return Some(miniatura);
    }
    let bytes = acervo.ler_arquivo(id, Papel::Objeto).ok()?;
    let cena = importador::gltf::ler_glb(&bytes, &importador::Opcoes::default()).ok()?;
    let imagem = desenhar(&cena).ok()?;
    if let Some(pasta) = pasta {
        let gravado = codificar_jpeg(&imagem, QUALIDADE_JPEG)
            .map_err(|erro| erro.to_string())
            .and_then(|jpeg| gravar_no_cache(pasta, &sha, &jpeg).map_err(|e| e.to_string()));
        match gravado {
            Ok(()) => {
                let _ = limitar_cache(pasta, LIMITE_DO_CACHE);
                let _ = limpar_parciais_antigos(pasta, SystemTime::now());
            }
            Err(motivo) => {
                eprintln!("Aviso: a miniatura de {id} segue só na memória ({motivo})");
            }
        }
    }
    Some(Miniatura {
        largura: imagem.largura,
        altura: imagem.altura,
        rgba: imagem.dados,
    })
}

/// Como [`miniatura_do_objeto`], para qualquer item: o objeto sem `Miniatura` pelo desenho; os outros pelo
/// arquivo deles (ou pela cor reduzida, como sempre). Um pânico em qualquer etapa vira `None`, e a thread
/// de trabalho segue.
pub fn miniatura_do_item(
    acervo: &Acervos,
    id: &str,
    pasta: Option<&Path>,
    desenhar: impl FnOnce(&importador::Cena) -> Result<ImagemCor, ErroMiniatura>,
) -> Option<Miniatura> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if e_objeto_sem_miniatura(acervo, id) {
            miniatura_do_objeto(acervo, id, pasta, desenhar)
        } else {
            crate::acervo_tela::miniatura_ou_nada(acervo, id)
        }
    }))
    .ok()
    .flatten()
}

#[cfg(test)]
mod testes {
    use std::cell::Cell;
    use std::collections::HashMap;

    use super::*;
    use crate::acervo_teste::{PastaDeTeste, imagem_colorida, montar_acervo_de_teste};
    use acervo::sha256_hex;

    fn amb(pares: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let m: HashMap<String, String> = pares
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        move |n| m.get(n).cloned()
    }

    fn imagem_lisa(lado: u32, cor: [u8; 3]) -> ImagemCor {
        ImagemCor {
            largura: lado,
            altura: lado,
            dados: [cor[0], cor[1], cor[2], 255].repeat((lado * lado) as usize),
        }
    }

    /// Um GLB com uma caixa (o mesmo tipo de arquivo que o acervo traz): o importador lê de verdade.
    fn glb_caixa() -> Vec<u8> {
        let (c, l, e) = (1000.0f64, 500.0f64, 800.0f64);
        let posicoes = [
            [0.0, 0.0, 0.0],
            [c, 0.0, 0.0],
            [c, l, 0.0],
            [0.0, l, 0.0],
            [0.0, 0.0, e],
            [c, 0.0, e],
            [c, l, e],
            [0.0, l, e],
        ];
        let indices: [u16; 36] = [
            0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 1, 5, 0, 5, 4, 3, 7, 6, 3, 6, 2, 0, 4, 7, 0, 7,
            3, 1, 2, 6, 1, 6, 5,
        ];
        let mut bin = Vec::new();
        for p in posicoes {
            for v in p {
                bin.extend((v as f32).to_le_bytes());
            }
        }
        for i in indices {
            bin.extend(i.to_le_bytes());
        }
        let raiz = serde_json::json!({
            "asset": {"version": "2.0"},
            "scene": 0,
            "scenes": [{"nodes": [0]}],
            "nodes": [{"mesh": 0}],
            "meshes": [{"primitives": [{"attributes": {"POSITION": 0}, "indices": 1}]}],
            "accessors": [
                {"bufferView": 0, "componentType": 5126, "count": 8, "type": "VEC3",
                 "min": [0.0, 0.0, 0.0], "max": [c, l, e]},
                {"bufferView": 1, "componentType": 5123, "count": 36, "type": "SCALAR"}
            ],
            "bufferViews": [
                {"buffer": 0, "byteOffset": 0, "byteLength": 96},
                {"buffer": 0, "byteOffset": 96, "byteLength": 72}
            ],
            "buffers": [{"byteLength": 168}]
        });
        let mut texto = serde_json::to_vec(&raiz).unwrap();
        while !texto.len().is_multiple_of(4) {
            texto.push(b' ');
        }
        let mut blocos = Vec::new();
        blocos.extend((texto.len() as u32).to_le_bytes());
        blocos.extend(0x4E4F_534Au32.to_le_bytes());
        blocos.extend(&texto);
        blocos.extend((bin.len() as u32).to_le_bytes());
        blocos.extend(0x004E_4942u32.to_le_bytes());
        blocos.extend(&bin);
        let mut arquivo = Vec::new();
        arquivo.extend(b"glTF");
        arquivo.extend(2u32.to_le_bytes());
        arquivo.extend(((12 + blocos.len()) as u32).to_le_bytes());
        arquivo.extend(blocos);
        arquivo
    }

    /// Um pacote de objetos de teste: `caixa` (sem arquivo Miniatura, com o `glb`) e `vaso` (com miniatura
    /// própria, de 16 px).
    fn pacote_com_objetos(pasta: &Path, glb: &[u8]) -> Acervos {
        fs::create_dir_all(pasta.join("objetos")).unwrap();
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
        let miniatura = imagem_colorida(16, 16, [120, 90, 60]);
        fs::write(pasta.join("objetos/caixa.glb"), glb).unwrap();
        fs::write(pasta.join("objetos/vaso.glb"), b"glTF vaso de teste").unwrap();
        fs::write(pasta.join("objetos/vaso-miniatura.png"), &miniatura).unwrap();
        let registro = |caminho: &str, papel: &str, bytes: &[u8]| {
            format!(
                r#"{{"caminho":"{caminho}","papel":"{papel}","sha256":"{}","bytes":{}}}"#,
                sha256_hex(bytes),
                bytes.len()
            )
        };
        let objeto = |id: &str, nome: &str, arquivos: String| {
            format!(
                r#"{{"id":"{id}","revisao":1,"nome":"{nome}","categoria":"objeto","fonte":"Poly Haven","url":"https://exemplo.invalido/{id}","autor":"Poly Haven","licenca":"CC0-1.0","obtido_em":"2026-12-20","arquivos":[{arquivos}],"alterado":"sem alteração","subcategoria":"decoracao","apoio":"chao","medida_mm":[1000.0,500.0,800.0]}}"#
            )
        };
        let caixa = objeto(
            "polyhaven/caixa",
            "Caixa de teste",
            registro("objetos/caixa.glb", "objeto", glb),
        );
        let vaso = objeto(
            "polyhaven/vaso",
            "Vaso de teste",
            format!(
                "{},{}",
                registro("objetos/vaso.glb", "objeto", b"glTF vaso de teste"),
                registro("objetos/vaso-miniatura.png", "miniatura", &miniatura)
            ),
        );
        let manifesto = format!(r#"{{"formato":1,"versao":"acervo-v1","itens":[{caixa},{vaso}]}}"#);
        fs::write(pasta.join("acervo.json"), manifesto).unwrap();
        Acervos::abrir_um(pasta).expect("o pacote de objetos de teste abre")
    }

    #[test]
    fn o_nome_do_cache_leva_a_versao_do_desenho_e_so_esse_padrao_e_do_cache() {
        let sha = "a".repeat(64);
        assert_eq!(
            nome_do_cache(&sha),
            format!("{sha}-v{VERSAO_DO_DESENHO}.jpg")
        );
        assert!(e_nome_do_cache(&nome_do_cache(&sha)));
        assert!(!e_nome_do_cache("leiame.txt"));
        assert!(
            !e_nome_do_cache(&format!("{}-v1.jpg", "A".repeat(64))),
            "hex minúsculo"
        );
        assert!(
            !e_nome_do_cache(&format!("{}.jpg", "a".repeat(63))),
            "sha curto"
        );
        assert!(
            !e_nome_do_cache(&format!("{sha}-v.jpg")),
            "sem número da versão"
        );
        assert!(!e_nome_do_cache(&format!("{sha}-v1.jpg.parcial")));
    }

    #[test]
    fn a_pasta_do_cache_segue_cada_sistema_e_ignora_variavel_vazia() {
        assert_eq!(
            pasta_do_cache_a_partir_do_ambiente(
                Sistema::Windows,
                amb(&[("LOCALAPPDATA", "C:\\Users\\a\\AppData\\Local")])
            ),
            Some(
                PathBuf::from("C:\\Users\\a\\AppData\\Local")
                    .join(PASTA_DO_PROGRAMA)
                    .join(PASTA_DO_CACHE)
            )
        );
        assert_eq!(
            pasta_do_cache_a_partir_do_ambiente(Sistema::Windows, amb(&[("APPDATA", "C:\\x")])),
            None,
            "no Windows é LOCALAPPDATA, não APPDATA"
        );
        assert_eq!(
            pasta_do_cache_a_partir_do_ambiente(Sistema::Outro, amb(&[("XDG_CACHE_HOME", "/c")])),
            Some(
                PathBuf::from("/c")
                    .join(PASTA_DO_PROGRAMA)
                    .join(PASTA_DO_CACHE)
            )
        );
        assert_eq!(
            pasta_do_cache_a_partir_do_ambiente(
                Sistema::Outro,
                amb(&[("XDG_CACHE_HOME", "  "), ("HOME", "/h")])
            ),
            Some(
                PathBuf::from("/h/.cache")
                    .join(PASTA_DO_PROGRAMA)
                    .join(PASTA_DO_CACHE)
            )
        );
        assert_eq!(
            pasta_do_cache_a_partir_do_ambiente(Sistema::MacOs, amb(&[("HOME", "/Users/a")])),
            Some(
                PathBuf::from("/Users/a/Library/Caches")
                    .join(PASTA_DO_PROGRAMA)
                    .join(PASTA_DO_CACHE)
            )
        );
        assert_eq!(
            pasta_do_cache_a_partir_do_ambiente(Sistema::Outro, amb(&[])),
            None
        );
    }

    #[test]
    fn acerto_devolve_a_miniatura_gravada_e_nao_deixa_parcial() {
        let pasta = PastaDeTeste::nova("cache-acerto");
        let cache = pasta.caminho().join("cache");
        let sha = "b".repeat(64);
        let jpeg = codificar_jpeg(&imagem_lisa(LADO_MINIATURA_PX, [200, 80, 40]), 90).unwrap();
        gravar_no_cache(&cache, &sha, &jpeg).expect("grava");
        let lida = ler_do_cache(&cache, &sha).expect("o cache tem a miniatura");
        assert_eq!((lida.largura, lida.altura), (256, 256));
        assert_eq!(lida.rgba.len(), 256 * 256 * 4);
        // O JPEG comprime: a cor volta com uma pequena diferença.
        assert!(
            (i32::from(lida.rgba[0]) - 200).abs() <= 6,
            "vermelho {}",
            lida.rgba[0]
        );
        assert!(
            (i32::from(lida.rgba[2]) - 40).abs() <= 6,
            "azul {}",
            lida.rgba[2]
        );
        assert!(
            !cache
                .join(format!("{}.parcial", nome_do_cache(&sha)))
                .exists()
        );
    }

    #[test]
    fn falta_devolve_nada_e_o_desenho_vai_ser_refeito() {
        let pasta = PastaDeTeste::nova("cache-falta");
        assert!(ler_do_cache(pasta.caminho(), &"c".repeat(64)).is_none());
    }

    #[test]
    fn arquivo_estragado_ou_de_outro_tamanho_e_ignorado() {
        let pasta = PastaDeTeste::nova("cache-estragado");
        let cache = pasta.caminho();
        let sha = "d".repeat(64);
        fs::write(cache.join(nome_do_cache(&sha)), b"nao e uma imagem").unwrap();
        assert!(
            ler_do_cache(cache, &sha).is_none(),
            "texto no lugar do JPEG"
        );
        let pequena = codificar_jpeg(&imagem_lisa(64, [1, 2, 3]), 90).unwrap();
        fs::write(cache.join(nome_do_cache(&sha)), &pequena).unwrap();
        assert!(
            ler_do_cache(cache, &sha).is_none(),
            "JPEG de 64 px, não de 256"
        );
        fs::write(cache.join(nome_do_cache(&sha)), b"").unwrap();
        assert!(ler_do_cache(cache, &sha).is_none(), "arquivo vazio");
    }

    #[test]
    fn jpeg_cortado_ou_com_cauda_zerada_e_ignorado() {
        // O decodificador completa com cinza o que falta: sem a conferência do fim, a miniatura cortada
        // seria aceita e ficaria assim para sempre.
        let pasta = PastaDeTeste::nova("cache-cortado");
        let cache = pasta.caminho();
        let sha = "1".repeat(64);
        let caminho = cache.join(nome_do_cache(&sha));
        let jpeg = codificar_jpeg(&imagem_lisa(LADO_MINIATURA_PX, [200, 80, 40]), 90).unwrap();
        fs::write(&caminho, &jpeg[..jpeg.len() / 2]).unwrap();
        assert!(ler_do_cache(cache, &sha).is_none(), "cortado ao meio");
        let mut zerado = jpeg.clone();
        let inicio_da_cauda = zerado.len() * 2 / 3;
        for byte in &mut zerado[inicio_da_cauda..] {
            *byte = 0;
        }
        fs::write(&caminho, &zerado).unwrap();
        assert!(ler_do_cache(cache, &sha).is_none(), "cauda zerada");
        fs::write(&caminho, &jpeg).unwrap();
        assert!(
            ler_do_cache(cache, &sha).is_some(),
            "o inteiro segue valendo"
        );
    }

    #[test]
    fn duas_gravacoes_do_mesmo_item_ao_mesmo_tempo_nao_erram() {
        let pasta = PastaDeTeste::nova("cache-concorrente");
        let cache = pasta.caminho();
        let sha = "2".repeat(64);
        let jpeg = codificar_jpeg(&imagem_lisa(LADO_MINIATURA_PX, [10, 20, 30]), 90).unwrap();
        std::thread::scope(|s| {
            for _ in 0..2 {
                let (jpeg, sha) = (&jpeg, sha.as_str());
                s.spawn(move || {
                    for _ in 0..200 {
                        gravar_no_cache(cache, sha, jpeg).expect("cada gravação termina sem erro");
                    }
                });
            }
        });
        assert!(
            ler_do_cache(cache, &sha).is_some(),
            "o arquivo final está inteiro"
        );
        let sobrou: Vec<_> = fs::read_dir(cache)
            .unwrap()
            .filter_map(|e| e.ok()?.file_name().into_string().ok())
            .filter(|n| n.ends_with(".parcial"))
            .collect();
        assert!(sobrou.is_empty(), "nenhum temporário ficou: {sobrou:?}");
    }

    #[cfg(unix)]
    #[test]
    fn link_simbolico_no_lugar_do_temporario_nao_e_seguido() {
        let pasta = PastaDeTeste::nova("cache-link");
        let cache = pasta.caminho();
        let sha = "3".repeat(64);
        let alheio = cache.join("do-usuario.txt");
        fs::write(&alheio, b"texto do usuario").unwrap();
        std::os::unix::fs::symlink(
            &alheio,
            cache.join(format!("{}.parcial", nome_do_cache(&sha))),
        )
        .unwrap();
        let jpeg = codificar_jpeg(&imagem_lisa(LADO_MINIATURA_PX, [1, 1, 1]), 90).unwrap();
        gravar_no_cache(cache, &sha, &jpeg).expect("grava");
        assert_eq!(
            fs::read(&alheio).unwrap(),
            b"texto do usuario",
            "o alvo do link fica como está"
        );
        assert!(ler_do_cache(cache, &sha).is_some());
    }

    #[test]
    fn parcial_orfao_de_mais_de_um_dia_sai_e_o_resto_fica() {
        let pasta = PastaDeTeste::nova("cache-parcial");
        let cache = pasta.caminho();
        let sha = "4".repeat(64);
        let nome = nome_do_cache(&sha);
        assert!(e_nome_de_parcial(&format!("{nome}.1234-0.parcial")));
        assert!(!e_nome_de_parcial(&nome), "o final não é parcial");
        assert!(!e_nome_de_parcial("outro.parcial"), "parcial alheio");
        let velho = cache.join(format!("{nome}.1234-0.parcial"));
        let recente = cache.join(format!("{nome}.1234-1.parcial"));
        let alheio = cache.join("outro.parcial");
        fs::write(&velho, b"meio").unwrap();
        fs::write(&recente, b"meio").unwrap();
        fs::write(&alheio, b"x").unwrap();
        let agora = SystemTime::now();
        fs::File::options()
            .write(true)
            .open(&velho)
            .unwrap()
            .set_modified(agora - Duration::from_secs(2 * 24 * 3600))
            .unwrap();
        assert_eq!(limpar_parciais_antigos(cache, agora).unwrap(), 1);
        assert!(!velho.exists(), "o de mais de um dia sai");
        assert!(
            recente.exists(),
            "o recente fica (pode ser gravação em curso)"
        );
        assert!(alheio.exists(), "o arquivo alheio fica");
    }

    #[test]
    fn versao_trocada_nao_e_lida() {
        let pasta = PastaDeTeste::nova("cache-versao");
        let cache = pasta.caminho();
        let sha = "e".repeat(64);
        let jpeg = codificar_jpeg(&imagem_lisa(LADO_MINIATURA_PX, [9, 9, 9]), 90).unwrap();
        fs::write(cache.join(format!("{sha}-v0.jpg")), &jpeg).unwrap();
        assert!(
            ler_do_cache(cache, &sha).is_none(),
            "o desenho antigo não conta"
        );
    }

    #[test]
    fn pasta_sem_permissao_segue_so_com_a_memoria() {
        let pasta = PastaDeTeste::nova("cache-sem-pasta");
        // Um arquivo onde a pasta do cache devia estar: a criação da pasta falha, como sem permissão.
        let no_lugar = pasta.caminho().join("cache");
        fs::write(&no_lugar, b"sou arquivo").unwrap();
        let jpeg = codificar_jpeg(&imagem_lisa(LADO_MINIATURA_PX, [5, 5, 5]), 90).unwrap();
        assert!(gravar_no_cache(&no_lugar, &"f".repeat(64), &jpeg).is_err());
        let acervo = pacote_com_objetos(&pasta.caminho().join("acervo"), &glb_caixa());
        let chamadas = Cell::new(0);
        let desenho = |_: &importador::Cena| {
            chamadas.set(chamadas.get() + 1);
            Ok(imagem_lisa(LADO_MINIATURA_PX, [5, 5, 5]))
        };
        let m = miniatura_do_objeto(&acervo, "polyhaven/caixa", Some(&no_lugar), desenho)
            .expect("a miniatura sai mesmo sem o cache");
        assert_eq!(m.largura, LADO_MINIATURA_PX);
        assert_eq!(chamadas.get(), 1);
    }

    #[test]
    fn o_limite_tira_os_mais_antigos_e_nao_toca_arquivo_alheio() {
        let pasta = PastaDeTeste::nova("cache-limite");
        let cache = pasta.caminho();
        fs::write(cache.join("leiame.txt"), b"de outro programa").unwrap();
        let nomes: Vec<String> = (0..4)
            .map(|i| nome_do_cache(&format!("{i:064x}")))
            .collect();
        for nome in &nomes {
            fs::write(cache.join(nome), b"x").unwrap();
            std::thread::sleep(Duration::from_millis(15));
        }
        assert_eq!(limitar_cache(cache, 2).unwrap(), 2);
        assert!(cache.join("leiame.txt").exists(), "o arquivo alheio fica");
        assert!(!cache.join(&nomes[0]).exists() && !cache.join(&nomes[1]).exists());
        assert!(cache.join(&nomes[2]).exists() && cache.join(&nomes[3]).exists());
        assert_eq!(
            limitar_cache(cache, 2).unwrap(),
            0,
            "dentro do limite, nada sai"
        );
    }

    #[test]
    fn objeto_sem_miniatura_e_desenhado_uma_vez_e_depois_sai_do_cache() {
        let pasta = PastaDeTeste::nova("objeto-cache");
        let glb = glb_caixa();
        let acervo = pacote_com_objetos(&pasta.caminho().join("acervo"), &glb);
        let cache = pasta.caminho().join("cache");
        let chamadas = Cell::new(0);
        let desenho = |_: &importador::Cena| {
            chamadas.set(chamadas.get() + 1);
            Ok(imagem_lisa(LADO_MINIATURA_PX, [90, 140, 80]))
        };
        let primeira = miniatura_do_objeto(&acervo, "polyhaven/caixa", Some(&cache), desenho)
            .expect("desenha");
        assert_eq!((primeira.largura, primeira.altura), (256, 256));
        assert_eq!(chamadas.get(), 1);
        assert!(
            cache.join(nome_do_cache(&sha256_hex(&glb))).is_file(),
            "gravou no cache"
        );
        let segunda = miniatura_do_objeto(&acervo, "polyhaven/caixa", Some(&cache), desenho)
            .expect("lê o cache");
        assert_eq!(chamadas.get(), 1, "a segunda vez não desenha");
        assert_eq!((segunda.largura, segunda.altura), (256, 256));
    }

    #[test]
    fn sem_gpu_o_objeto_vira_cinza_com_uma_tentativa_so() {
        let pasta = PastaDeTeste::nova("objeto-sem-gpu");
        let acervo = pacote_com_objetos(&pasta.caminho().join("acervo"), &glb_caixa());
        let chamadas = Cell::new(0);
        let desenho = |cena: &importador::Cena| {
            chamadas.set(chamadas.get() + 1);
            desenhar_com_gpu(&mut None, None, cena)
        };
        let cache = pasta.caminho().join("cache");
        assert!(miniatura_do_item(&acervo, "polyhaven/caixa", Some(&cache), desenho).is_none());
        assert_eq!(chamadas.get(), 1, "uma tentativa, sem laço");
        assert!(!cache.exists(), "nada é gravado sem desenho");
    }

    #[test]
    fn um_panico_no_desenho_vira_cinza_e_nao_derruba_quem_chama() {
        let pasta = PastaDeTeste::nova("objeto-panico");
        let acervo = pacote_com_objetos(&pasta.caminho().join("acervo"), &glb_caixa());
        let m = miniatura_do_item(&acervo, "polyhaven/caixa", None, |_| {
            panic!("o desenho quebrou (teste)")
        });
        assert!(m.is_none());
    }

    #[test]
    fn objeto_que_ja_traz_miniatura_usa_a_dele_e_material_nao_muda() {
        let pasta = PastaDeTeste::nova("miniatura-dela");
        let acervo = pacote_com_objetos(&pasta.caminho().join("acervo"), &glb_caixa());
        let nunca = |_: &importador::Cena| -> Result<ImagemCor, ErroMiniatura> {
            panic!("objeto com miniatura própria não desenha")
        };
        let vaso = miniatura_do_item(&acervo, "polyhaven/vaso", None, nunca)
            .expect("o vaso tem a miniatura dele");
        assert_eq!(
            (vaso.largura, vaso.altura),
            (16, 16),
            "é a do arquivo, não a desenhada"
        );

        let materiais = PastaDeTeste::nova("material-nao-muda");
        let madeira = montar_acervo_de_teste(&materiais.caminho().join("acervo"));
        assert!(!e_objeto_sem_miniatura(&madeira, "ambientcg/Wood049"));
        let cor = miniatura_do_item(&madeira, "ambientcg/Wood049", None, nunca)
            .expect("a madeira segue com a cor reduzida");
        assert_eq!((cor.largura, cor.altura), (64, 64));
    }

    #[test]
    fn com_gpu_desenha_grava_e_o_segundo_pedido_le_o_cache() {
        let Some((device, queue)) = crate::planta_teste::dispositivo_de_teste() else {
            eprintln!("AVISO: sem adaptador wgpu; teste de GPU ignorado");
            return;
        };
        let gpu = (device, queue);
        let pasta = PastaDeTeste::nova("objeto-gpu");
        let acervo = pacote_com_objetos(&pasta.caminho().join("acervo"), &glb_caixa());
        let cache = pasta.caminho().join("cache");
        let chamadas = Cell::new(0);
        let desenhador = std::cell::RefCell::new(None);
        let desenho = |cena: &importador::Cena| {
            chamadas.set(chamadas.get() + 1);
            desenhar_com_gpu(&mut desenhador.borrow_mut(), Some(&gpu), cena)
        };
        let primeira = miniatura_do_objeto(&acervo, "polyhaven/caixa", Some(&cache), desenho)
            .expect("a GPU desenha a caixa");
        assert_eq!((primeira.largura, primeira.altura), (256, 256));
        let segunda = miniatura_do_objeto(&acervo, "polyhaven/caixa", Some(&cache), desenho)
            .expect("o cache devolve");
        assert_eq!(chamadas.get(), 1, "a segunda abertura não desenha");
        assert_eq!(segunda.rgba.len(), primeira.rgba.len());
    }
}
