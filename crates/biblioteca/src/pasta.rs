//! A pasta da biblioteca da empresa: uma pasta por item (`<id>/item.json`, `objeto.glb`,
//! `miniatura.jpg`), sem índice central, porque a pasta pode estar na rede com gente gravando ao mesmo
//! tempo.
//!
//! - **Gravar** ([`guardar`]): monta o item numa pasta temporária com ponto no nome, ao lado, e só então
//!   a renomeia para o id. Item pela metade nunca aparece com o nome final.
//! - **Ler** ([`ler`]): trata tudo como dado de fora. Limite de tamanho, JSON tolerante a campo
//!   desconhecido, sha256 do GLB conferido, link simbólico recusado. Item estragado vira um [`Problema`]
//!   com o motivo e não derruba os outros.
//! - **Editar** ([`editar`]) e **excluir** ([`excluir`]): a exclusão move a pasta para `lixeira/`; não mexe
//!   em projeto nenhum (o projeto guarda a sua cópia do GLB).

use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

use acervo::Subcategoria;
use sha2::{Digest, Sha256};

use crate::erro::ErroBiblioteca;
use crate::item::{
    FORMATO_COM_CREDITO, ItemDaBiblioteca, NovoItem, formato_para, validar_credito, validar_id,
    validar_medida, validar_nome, validar_receita, validar_texto_opcional,
};

/// O arquivo com os dados do item.
pub const ARQUIVO_DO_ITEM: &str = "item.json";
/// O modelo 3D do item (GLB).
pub const ARQUIVO_DO_OBJETO: &str = "objeto.glb";
/// A miniatura do item (JPEG), opcional.
pub const ARQUIVO_DA_MINIATURA: &str = "miniatura.jpg";
/// A pasta, dentro da biblioteca, para onde vão os itens excluídos.
pub const PASTA_DA_LIXEIRA: &str = "lixeira";
/// Tamanho máximo do `item.json`. Item de verdade tem poucos KiB.
pub const LIMITE_ITEM_JSON_BYTES: u64 = 256 * 1024;
/// Tamanho máximo do `objeto.glb`.
pub const LIMITE_GLB_BYTES: u64 = 64 * 1024 * 1024;
/// Tamanho máximo da miniatura.
pub const LIMITE_MINIATURA_BYTES: u64 = 2 * 1024 * 1024;
/// Quantos nomes se tentam na lixeira quando o nome do item já está lá.
const MAX_TENTATIVAS_NA_LIXEIRA: u32 = 1000;
/// Uma pasta `.parcial` mais velha que isto é de gravação interrompida, e [`guardar`] a apaga.
const IDADE_DO_PARCIAL: Duration = Duration::from_secs(24 * 60 * 60);

/// Contador de arquivos temporários deste processo: entra no nome, que não se repete.
static SEQUENCIA: AtomicU64 = AtomicU64::new(0);

/// Um item lido da pasta, já conferido.
#[derive(Debug, Clone, PartialEq)]
pub struct ItemLido {
    pub item: ItemDaBiblioteca,
    /// A pasta do item (dentro da biblioteca).
    pub pasta: PathBuf,
    /// Se a pasta tem `miniatura.jpg` (a miniatura de verdade é lida pela tela).
    pub tem_miniatura: bool,
}

/// Um item que a leitura recusou: a pasta e o motivo, em português.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problema {
    pub pasta: String,
    pub motivo: String,
}

/// O resultado da leitura da pasta: os itens bons e os estragados.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Lido {
    /// Ordenados pelo nome.
    pub itens: Vec<ItemLido>,
    pub problemas: Vec<Problema>,
}

/// Grava um objeto novo na biblioteca. Quem chama já examinou o objeto e só passa o que pode ser
/// guardado (a regra de quarentena é do editor). Devolve o item gravado, com id novo.
pub fn guardar(
    raiz: &Path,
    novo: &NovoItem,
    glb: &[u8],
    miniatura: Option<&[u8]>,
) -> Result<ItemDaBiblioteca, ErroBiblioteca> {
    let nome = validar_nome(&novo.nome)?;
    let fonte = validar_texto_opcional(novo.fonte.as_deref(), "fonte")?;
    let licenca = validar_texto_opcional(novo.licenca.as_deref(), "licença")?;
    let medida = validar_medida(novo.medida_mm)?;
    if let Some(receita) = &novo.receita {
        validar_receita(receita)?;
    }
    if let Some(credito) = &novo.credito {
        validar_credito(credito)?;
    }
    if glb.is_empty() {
        return Err(ErroBiblioteca::Invalido(
            "O arquivo do objeto está vazio.".into(),
        ));
    }
    if glb.len() as u64 > LIMITE_GLB_BYTES {
        return Err(ErroBiblioteca::Invalido(
            "O arquivo do objeto passa do limite da biblioteca (64 MiB).".into(),
        ));
    }
    if miniatura.is_some_and(|m| m.len() as u64 > LIMITE_MINIATURA_BYTES) {
        return Err(ErroBiblioteca::Invalido(
            "A miniatura é grande demais.".into(),
        ));
    }

    let id = uuid::Uuid::new_v4().simple().to_string();
    let item = ItemDaBiblioteca {
        formato: formato_para(novo.credito.as_ref()),
        id: id.clone(),
        nome,
        subcategoria: novo.subcategoria,
        apoio: novo.apoio,
        medida_mm: medida,
        glb_sha256: sha256_hex(glb),
        glb_bytes: glb.len() as u64,
        fonte,
        licenca,
        receita: novo.receita.clone(),
        credito: novo.credito.clone(),
    };
    let json =
        serde_json::to_vec_pretty(&item).map_err(|e| ErroBiblioteca::Gravacao(e.to_string()))?;

    // A pasta escolhida tem de existir: criar uma pasta local no lugar de uma rede desmontada faria o item
    // sumir quando a rede voltasse. Só a pasta padrão é criada (`criar_pasta_padrao`).
    if !raiz.is_dir() {
        return Err(ErroBiblioteca::PastaAusente);
    }
    let temporaria = raiz.join(format!(".{id}.{}.parcial", sequencia()));
    fs::create_dir(&temporaria).map_err(|e| ErroBiblioteca::Gravacao(e.to_string()))?;
    // A limpeza das gravações interrompidas sai aqui (não na leitura), e conta a idade a partir da data desta pasta
    // recém-criada: as duas datas vêm do mesmo disco, e o relógio deste computador não entra na conta.
    if let Ok(agora) = fs::symlink_metadata(&temporaria).and_then(|m| m.modified()) {
        apagar_parciais_antigos(raiz, agora);
    }

    let resultado = gravar_conteudo(&temporaria, glb, miniatura, &json);
    if let Err(e) = resultado {
        let _ = fs::remove_dir_all(&temporaria);
        return Err(ErroBiblioteca::Gravacao(e.to_string()));
    }
    let destino = raiz.join(&id);
    if destino.exists() {
        let _ = fs::remove_dir_all(&temporaria);
        return Err(ErroBiblioteca::JaExiste);
    }
    if let Err(e) = fs::rename(&temporaria, &destino) {
        let _ = fs::remove_dir_all(&temporaria);
        return Err(ErroBiblioteca::Gravacao(e.to_string()));
    }
    Ok(item)
}

/// Cria a pasta padrão da biblioteca (e só ela): a pessoa não escolheu outra, então a pasta vazia é esperada.
/// Pasta escolhida que não existe não passa por aqui: [`guardar`] recusa com [`ErroBiblioteca::PastaAusente`].
pub fn criar_pasta_padrao(raiz: &Path) -> Result<(), ErroBiblioteca> {
    fs::create_dir_all(raiz).map_err(|e| ErroBiblioteca::PastaIndisponivel(e.to_string()))
}

/// Lê a biblioteca sem cache: cada item é lido por inteiro. Pasta ausente é erro; cada item é lido à parte,
/// e o que está estragado vai para `problemas` com o motivo. Pasta pela metade (sem `item.json`) e pasta
/// temporária com ponto são ignoradas (a leitura não apaga nada). Quem abre a biblioteca muitas vezes usa
/// [`ler_com_cache`].
pub fn ler(raiz: &Path) -> Result<Lido, ErroBiblioteca> {
    ler_com_cache(raiz, &mut CacheDeLeitura::default())
}

/// A leitura de cada item guardada entre uma leitura da biblioteca e a seguinte. Um item cuja assinatura
/// (tamanho e data de modificação de `item.json`, `objeto.glb` e `miniatura.jpg`) não mudou não é lido de
/// novo: o sha256 do GLB, que é o custo, não se refaz. Uma troca que mantenha tamanho e data passa
/// despercebida aqui; a inserção não confia no cache e confere o GLB de novo ([`ler_glb`]).
#[derive(Debug, Default)]
pub struct CacheDeLeitura {
    /// A pasta a que as entradas se referem: outra pasta esvazia o cache (a cópia de uma biblioteca tem os
    /// mesmos nomes, tamanhos e datas, e não pode trazer os caminhos da pasta antiga).
    raiz: Option<PathBuf>,
    entradas: HashMap<String, EntradaDoCache>,
    leituras_completas: u64,
}

#[derive(Debug)]
struct EntradaDoCache {
    assinatura: Assinatura,
    resultado: Result<Option<ItemLido>, String>,
}

impl CacheDeLeitura {
    /// Quantos itens foram lidos por inteiro (com sha256) por este cache, desde que ele existe.
    pub fn leituras_completas(&self) -> u64 {
        self.leituras_completas
    }
}

/// Por que um item não pôde ser lido. Falha de disco (a rede caiu, um antivírus segura o arquivo, sumiu no
/// meio) é passageira: não fica no cache, e a próxima leitura tenta de novo. Falha de conteúdo (JSON
/// estragado, sha256 que não confere) fica, até o item mudar.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Falha {
    motivo: String,
    passageira: bool,
}

impl Falha {
    fn conteudo(motivo: impl Into<String>) -> Self {
        Self {
            motivo: motivo.into(),
            passageira: false,
        }
    }

    fn disco(motivo: impl Into<String>) -> Self {
        Self {
            motivo: motivo.into(),
            passageira: true,
        }
    }
}

/// Tamanho e data de modificação de cada arquivo do item (`None` se o arquivo não existe).
#[derive(Debug, Clone, PartialEq, Eq)]
struct Assinatura(Vec<Option<(u64, Option<SystemTime>)>>);

impl Assinatura {
    fn de(pasta: &Path) -> Self {
        Assinatura(
            [ARQUIVO_DO_ITEM, ARQUIVO_DO_OBJETO, ARQUIVO_DA_MINIATURA]
                .iter()
                .map(|nome| {
                    fs::symlink_metadata(pasta.join(nome))
                        .ok()
                        .map(|m| (m.len(), m.modified().ok()))
                })
                .collect(),
        )
    }
}

/// Como um arquivo de item é lido: (caminho, limite em bytes) para os bytes. A leitura de disco é
/// [`ler_bytes_limitados`]; o teste põe um leitor que falha uma vez, sem depender de permissão de arquivo (I4).
pub type LeitorDeArquivo<'a> = &'a dyn Fn(&Path, u64) -> io::Result<Vec<u8>>;

/// Como [`ler`], reaproveitando a leitura de cada item que não mudou desde a última vez (ver
/// [`CacheDeLeitura`]). Item que sumiu da pasta sai do cache.
pub fn ler_com_cache(raiz: &Path, cache: &mut CacheDeLeitura) -> Result<Lido, ErroBiblioteca> {
    ler_com_cache_com_leitor(raiz, cache, &ler_bytes_limitados)
}

/// Como [`ler_com_cache`], lendo os arquivos de item por `leitor`. Falha de leitura (de disco) não fica no cache:
/// a leitura seguinte tenta de novo (I4).
pub fn ler_com_cache_com_leitor(
    raiz: &Path,
    cache: &mut CacheDeLeitura,
    leitor: LeitorDeArquivo<'_>,
) -> Result<Lido, ErroBiblioteca> {
    if cache.raiz.as_deref() != Some(raiz) {
        cache.entradas.clear();
        cache.raiz = Some(raiz.to_path_buf());
    }
    let entradas = match fs::read_dir(raiz) {
        Ok(e) => e,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Err(ErroBiblioteca::PastaAusente),
        Err(e) => return Err(ErroBiblioteca::PastaIndisponivel(e.to_string())),
    };
    let mut lido = Lido::default();
    let mut vistos: HashSet<String> = HashSet::new();
    for entrada in entradas {
        let entrada = match entrada {
            Ok(e) => e,
            Err(e) => {
                lido.problemas.push(Problema {
                    pasta: String::from("(sem nome)"),
                    motivo: format!("não foi possível listar uma pasta ({e})"),
                });
                continue;
            }
        };
        let nome = entrada.file_name().to_string_lossy().into_owned();
        let caminho = entrada.path();
        if nome.starts_with('.') || nome == PASTA_DA_LIXEIRA {
            continue;
        }
        let meta = match fs::symlink_metadata(&caminho) {
            Ok(m) => m,
            // Sumiu entre a listagem e a leitura: não é item.
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => {
                lido.problemas.push(Problema {
                    pasta: nome,
                    motivo: format!("não foi possível ver a pasta ({e})"),
                });
                continue;
            }
        };
        if meta.file_type().is_symlink() {
            lido.problemas.push(Problema {
                pasta: nome,
                motivo: "link simbólico recusado".into(),
            });
            continue;
        }
        if !meta.is_dir() {
            continue;
        }
        let assinatura = Assinatura::de(&caminho);
        let resultado = match cache.entradas.get(&nome) {
            Some(antiga) if antiga.assinatura == assinatura => antiga.resultado.clone(),
            _ => {
                cache.leituras_completas += 1;
                match ler_pasta(&caminho, &nome, leitor) {
                    // Falha de disco não fica no cache: a próxima leitura tenta de novo.
                    Err(falha) if falha.passageira => {
                        cache.entradas.remove(&nome);
                        Err(falha.motivo)
                    }
                    resultado => {
                        let resultado = resultado.map_err(|falha| falha.motivo);
                        cache.entradas.insert(
                            nome.clone(),
                            EntradaDoCache {
                                assinatura,
                                resultado: resultado.clone(),
                            },
                        );
                        resultado
                    }
                }
            }
        };
        vistos.insert(nome.clone());
        match resultado {
            Ok(Some(item)) => lido.itens.push(item),
            Ok(None) => {}
            Err(motivo) => lido.problemas.push(Problema {
                pasta: nome,
                motivo,
            }),
        }
    }
    cache.entradas.retain(|nome, _| vistos.contains(nome));
    lido.itens.sort_by(|a, b| {
        a.item
            .nome
            .cmp(&b.item.nome)
            .then_with(|| a.item.id.cmp(&b.item.id))
    });
    lido.problemas.sort_by(|a, b| a.pasta.cmp(&b.pasta));
    Ok(lido)
}

/// O GLB de um item, lido de novo e conferido pelo sha256 do `item.json`. Quem insere usa este caminho:
/// o arquivo que vai para o projeto é o que passou na conferência agora.
pub fn ler_glb(raiz: &Path, id: &str) -> Result<Vec<u8>, ErroBiblioteca> {
    validar_id(id)?;
    let pasta = pasta_do_item(raiz, id)?;
    let item = conferir_item(&pasta, id, &ler_bytes_limitados)
        .map_err(falha_como_estragado)?
        .ok_or_else(|| ErroBiblioteca::Estragado("falta o item.json (item pela metade)".into()))?;
    let caminho = pasta.join(ARQUIVO_DO_OBJETO);
    let tamanho = conferir_arquivo(&caminho, LIMITE_GLB_BYTES, ARQUIVO_DO_OBJETO)
        .map_err(falha_como_estragado)?;
    if tamanho != item.glb_bytes {
        return Err(ErroBiblioteca::Estragado(format!(
            "o objeto.glb tem {tamanho} bytes e o item registra {}",
            item.glb_bytes
        )));
    }
    // Uma leitura só, com limite: os bytes que entram no projeto são os que passaram na conferência.
    let bytes = ler_bytes_limitados(&caminho, tamanho).map_err(|e| {
        ErroBiblioteca::Estragado(format!("não foi possível ler o objeto.glb ({e})"))
    })?;
    if bytes.len() as u64 != tamanho {
        return Err(ErroBiblioteca::Estragado(
            "o objeto.glb mudou de tamanho enquanto era lido".into(),
        ));
    }
    if sha256_hex(&bytes) != item.glb_sha256 {
        return Err(ErroBiblioteca::Estragado(
            "o objeto.glb mudou depois de guardado (sha256 não confere)".into(),
        ));
    }
    Ok(bytes)
}

/// Muda o nome e a subcategoria de um item. O GLB, a miniatura e o restante do `item.json` (inclusive
/// campos que esta versão não conhece) ficam como estão.
pub fn editar(
    raiz: &Path,
    id: &str,
    nome: &str,
    subcategoria: Subcategoria,
) -> Result<ItemDaBiblioteca, ErroBiblioteca> {
    validar_id(id)?;
    let nome = validar_nome(nome)?;
    let lido = ler_um(raiz, id)?;
    let caminho = lido.pasta.join(ARQUIVO_DO_ITEM);
    let texto =
        fs::read_to_string(&caminho).map_err(|e| ErroBiblioteca::Estragado(e.to_string()))?;
    let mut json: serde_json::Value =
        serde_json::from_str(&texto).map_err(|e| ErroBiblioteca::Estragado(e.to_string()))?;
    let subcategoria_texto =
        serde_json::to_value(subcategoria).map_err(|e| ErroBiblioteca::Gravacao(e.to_string()))?;
    let Some(campos) = json.as_object_mut() else {
        return Err(ErroBiblioteca::Estragado(
            "o item.json não é um objeto".into(),
        ));
    };
    campos.insert("nome".into(), serde_json::Value::String(nome.clone()));
    campos.insert("subcategoria".into(), subcategoria_texto);
    let bytes =
        serde_json::to_vec_pretty(&json).map_err(|e| ErroBiblioteca::Gravacao(e.to_string()))?;
    substituir_arquivo(&caminho, &bytes).map_err(|e| ErroBiblioteca::Gravacao(e.to_string()))?;

    let mut item = lido.item;
    item.nome = nome;
    item.subcategoria = subcategoria;
    Ok(item)
}

/// Exclui um item: a pasta vai para `lixeira/` dentro da biblioteca. Não mexe em projeto. Vale também
/// para item estragado (que a leitura não mostra com o nome bom). Devolve o caminho na lixeira.
pub fn excluir(raiz: &Path, id: &str) -> Result<PathBuf, ErroBiblioteca> {
    validar_id(id)?;
    let origem = raiz.join(id);
    let meta = match fs::symlink_metadata(&origem) {
        Ok(m) => m,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Err(ErroBiblioteca::ItemAusente),
        Err(e) => return Err(ErroBiblioteca::PastaIndisponivel(e.to_string())),
    };
    if meta.file_type().is_symlink() {
        return Err(ErroBiblioteca::Estragado("link simbólico recusado".into()));
    }
    if !meta.is_dir() {
        return Err(ErroBiblioteca::ItemAusente);
    }
    let lixeira = raiz.join(PASTA_DA_LIXEIRA);
    // Lixeira que é link (para outra pasta, ou para a rede) levaria o item para fora da biblioteca.
    if let Ok(m) = fs::symlink_metadata(&lixeira)
        && m.file_type().is_symlink()
    {
        return Err(ErroBiblioteca::Gravacao(
            "a pasta lixeira é um link e o item não pode ser movido para lá".into(),
        ));
    }
    fs::create_dir_all(&lixeira).map_err(|e| ErroBiblioteca::Gravacao(e.to_string()))?;
    let destino = (1..=MAX_TENTATIVAS_NA_LIXEIRA)
        .map(|k| {
            if k == 1 {
                lixeira.join(id)
            } else {
                lixeira.join(format!("{id}-{k}"))
            }
        })
        .find(|p| fs::symlink_metadata(p).is_err())
        .ok_or(ErroBiblioteca::JaExiste)?;
    fs::rename(&origem, &destino).map_err(|e| ErroBiblioteca::Gravacao(e.to_string()))?;
    Ok(destino)
}

// ------------------------------------------------------------------ por dentro

/// Lê um item da pasta. `Ok(None)` é item pela metade (sem `item.json`): ignorado, sem aviso.
fn ler_pasta(
    pasta: &Path,
    nome: &str,
    leitor: LeitorDeArquivo<'_>,
) -> Result<Option<ItemLido>, Falha> {
    let Some(item) = conferir_item(pasta, nome, leitor)? else {
        return Ok(None);
    };

    let caminho_do_glb = pasta.join(ARQUIVO_DO_OBJETO);
    let tamanho_glb = conferir_arquivo(&caminho_do_glb, LIMITE_GLB_BYTES, ARQUIVO_DO_OBJETO)?;
    if tamanho_glb != item.glb_bytes {
        return Err(Falha::conteudo(format!(
            "o objeto.glb tem {tamanho_glb} bytes e o item registra {}",
            item.glb_bytes
        )));
    }
    let sha = sha256_do_arquivo(&caminho_do_glb)?;
    if sha != item.glb_sha256 {
        return Err(Falha::conteudo(
            "o objeto.glb mudou depois de guardado (sha256 não confere)",
        ));
    }

    let caminho_da_miniatura = pasta.join(ARQUIVO_DA_MINIATURA);
    let tem_miniatura = match fs::symlink_metadata(&caminho_da_miniatura) {
        Ok(_) => {
            conferir_arquivo(
                &caminho_da_miniatura,
                LIMITE_MINIATURA_BYTES,
                ARQUIVO_DA_MINIATURA,
            )?;
            true
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => false,
        Err(e) => {
            return Err(Falha::disco(format!(
                "não foi possível ver a miniatura ({e})"
            )));
        }
    };

    Ok(Some(ItemLido {
        item,
        pasta: pasta.to_path_buf(),
        tem_miniatura,
    }))
}

/// Lê e confere o `item.json` de uma pasta (sem o GLB). `Ok(None)` é item pela metade. Objeto JSON é
/// obrigatório: lista que o serde aceitaria como struct não é item.
fn conferir_item(
    pasta: &Path,
    nome: &str,
    leitor: LeitorDeArquivo<'_>,
) -> Result<Option<ItemDaBiblioteca>, Falha> {
    let caminho_do_item = pasta.join(ARQUIVO_DO_ITEM);
    match fs::symlink_metadata(&caminho_do_item) {
        Ok(_) => {}
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => {
            return Err(Falha::disco(format!(
                "não foi possível ver o item.json ({e})"
            )));
        }
    }
    let tamanho = conferir_arquivo(&caminho_do_item, LIMITE_ITEM_JSON_BYTES, ARQUIVO_DO_ITEM)?;
    let bytes = leitor(&caminho_do_item, tamanho)
        .map_err(|e| Falha::disco(format!("não foi possível ler o item.json ({e})")))?;
    let texto = String::from_utf8(bytes).map_err(|e| {
        Falha::disco(format!(
            "não foi possível ler o item.json ({})",
            e.utf8_error()
        ))
    })?;
    let valor: serde_json::Value = serde_json::from_str(&texto)
        .map_err(|e| Falha::conteudo(format!("o item.json não é um item da biblioteca ({e})")))?;
    if !valor.is_object() {
        return Err(Falha::conteudo(
            "o item.json não é um item da biblioteca (precisa ser um objeto)",
        ));
    }
    let item: ItemDaBiblioteca = serde_json::from_value(valor)
        .map_err(|e| Falha::conteudo(format!("o item.json não é um item da biblioteca ({e})")))?;

    conferir_formato(item.formato, FORMATO_COM_CREDITO).map_err(Falha::conteudo)?;
    validar_id(nome)
        .map_err(|e| Falha::conteudo(format!("o nome da pasta não é um código de item ({e})")))?;
    if item.id != nome {
        return Err(Falha::conteudo(
            "o código dentro do item não é o nome da pasta",
        ));
    }
    validar_nome(&item.nome).map_err(|e| Falha::conteudo(e.to_string()))?;
    validar_medida(item.medida_mm).map_err(|e| Falha::conteudo(e.to_string()))?;
    validar_texto_opcional(item.fonte.as_deref(), "fonte")
        .map_err(|e| Falha::conteudo(e.to_string()))?;
    validar_texto_opcional(item.licenca.as_deref(), "licença")
        .map_err(|e| Falha::conteudo(e.to_string()))?;
    if let Some(receita) = &item.receita {
        validar_receita(receita).map_err(|e| Falha::conteudo(e.to_string()))?;
    }
    Ok(Some(item))
}

/// Confere a versão do item contra o teto de leitura. Zero não existe; acima do teto é item de programa mais novo.
fn conferir_formato(formato: u32, teto: u32) -> Result<(), String> {
    if formato == 0 {
        return Err("item de outra versão do programa".into());
    }
    if formato > teto {
        return Err(
            "item de programa mais novo: atualize o Axiordos Arq para abrir este item".into(),
        );
    }
    Ok(())
}

/// A pasta de um item pelo id, para editar, excluir ou inserir. Ausente é [`ErroBiblioteca::ItemAusente`];
/// link simbólico é recusado.
fn pasta_do_item(raiz: &Path, id: &str) -> Result<PathBuf, ErroBiblioteca> {
    let pasta = raiz.join(id);
    match fs::symlink_metadata(&pasta) {
        Ok(m) if m.file_type().is_symlink() => {
            Err(ErroBiblioteca::Estragado("link simbólico recusado".into()))
        }
        Ok(m) if m.is_dir() => Ok(pasta),
        Ok(_) => Err(ErroBiblioteca::ItemAusente),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Err(ErroBiblioteca::ItemAusente),
        Err(e) => Err(ErroBiblioteca::PastaIndisponivel(e.to_string())),
    }
}

/// Lê um item pelo id, para editar. Ausente é [`ErroBiblioteca::ItemAusente`]; estragado é
/// [`ErroBiblioteca::Estragado`] com o motivo.
fn ler_um(raiz: &Path, id: &str) -> Result<ItemLido, ErroBiblioteca> {
    let pasta = pasta_do_item(raiz, id)?;
    match ler_pasta(&pasta, id, &ler_bytes_limitados) {
        Ok(Some(lido)) => Ok(lido),
        Ok(None) => Err(ErroBiblioteca::Estragado(
            "falta o item.json (item pela metade)".into(),
        )),
        Err(falha) => Err(falha_como_estragado(falha)),
    }
}

fn falha_como_estragado(falha: Falha) -> ErroBiblioteca {
    ErroBiblioteca::Estragado(falha.motivo)
}

/// Confere que o caminho é um arquivo comum (não link, não pasta) e que cabe no limite. Devolve o tamanho.
/// Erro do disco ao ver o arquivo (inclusive ausente) é passageiro; o resto é conteúdo.
fn conferir_arquivo(caminho: &Path, limite: u64, nome: &str) -> Result<u64, Falha> {
    let meta = fs::symlink_metadata(caminho).map_err(|e| {
        if e.kind() == io::ErrorKind::NotFound {
            Falha::disco(format!("falta o {nome}"))
        } else {
            Falha::disco(format!("não foi possível ver o {nome} ({e})"))
        }
    })?;
    if meta.file_type().is_symlink() {
        return Err(Falha::conteudo(format!("link simbólico recusado ({nome})")));
    }
    if !meta.is_file() {
        return Err(Falha::conteudo(format!("{nome} não é um arquivo")));
    }
    if meta.len() > limite {
        return Err(Falha::conteudo(format!("{nome} é grande demais")));
    }
    Ok(meta.len())
}

/// Lê um arquivo já conferido até `tamanho` + 1 bytes, sem deixar que ele cresça sem limite. Quem chama confere
/// o tamanho: o byte a mais mostra que o arquivo cresceu depois da conferência.
fn ler_bytes_limitados(caminho: &Path, tamanho: u64) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    File::open(caminho)?
        .take(tamanho.saturating_add(1))
        .read_to_end(&mut bytes)?;
    Ok(bytes)
}

fn sha256_do_arquivo(caminho: &Path) -> Result<String, Falha> {
    let mut arquivo =
        File::open(caminho).map_err(|e| Falha::disco(format!("não foi possível abrir ({e})")))?;
    let mut digest = Sha256::new();
    let mut bloco = vec![0u8; 64 * 1024];
    loop {
        let lidos = arquivo
            .read(&mut bloco)
            .map_err(|e| Falha::disco(format!("não foi possível ler ({e})")))?;
        if lidos == 0 {
            break;
        }
        digest.update(&bloco[..lidos]);
    }
    Ok(hexadecimal(&digest.finalize()))
}

/// Apaga as pastas `.parcial` de gravações interrompidas com mais de um dia, contando a idade a partir de
/// `agora` (a data da pasta que [`guardar`] acabou de criar). Só mexe no nome que [`guardar`] cria (ver
/// [`eh_parcial_de_guardar`]): outra pasta com ponto e `.parcial` fica como está. Erro vira nada: é limpeza.
fn apagar_parciais_antigos(raiz: &Path, agora: SystemTime) {
    let Ok(entradas) = fs::read_dir(raiz) else {
        return;
    };
    for entrada in entradas.flatten() {
        let nome = entrada.file_name();
        let Some(nome) = nome.to_str() else {
            continue;
        };
        if !eh_parcial_de_guardar(nome) {
            continue;
        }
        let caminho = entrada.path();
        let Ok(meta) = fs::symlink_metadata(&caminho) else {
            continue;
        };
        if !meta.is_dir() {
            continue;
        }
        let Ok(modificada) = meta.modified() else {
            continue;
        };
        let idade = agora.duration_since(modificada).unwrap_or(Duration::ZERO);
        if idade > IDADE_DO_PARCIAL {
            let _ = fs::remove_dir_all(&caminho);
        }
    }
}

/// Se o nome é o de uma pasta temporária de [`guardar`]: `.<código do item em 32 hex>.<pid>-<sequência>.parcial`.
fn eh_parcial_de_guardar(nome: &str) -> bool {
    let Some(miolo) = nome
        .strip_prefix('.')
        .and_then(|n| n.strip_suffix(".parcial"))
    else {
        return false;
    };
    let Some((id, sequencia)) = miolo.split_once('.') else {
        return false;
    };
    let Some((pid, contador)) = sequencia.split_once('-') else {
        return false;
    };
    let so_digitos = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    id.len() == 32
        && id
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        && so_digitos(pid)
        && so_digitos(contador)
}

fn sha256_hex(bytes: &[u8]) -> String {
    hexadecimal(&Sha256::digest(bytes))
}

fn hexadecimal(bytes: &[u8]) -> String {
    const DIGITOS: &[u8; 16] = b"0123456789abcdef";
    let mut texto = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        texto.push(char::from(DIGITOS[usize::from(b >> 4)]));
        texto.push(char::from(DIGITOS[usize::from(b & 0x0f)]));
    }
    texto
}

/// Um nome que não existe ainda na pasta (com a sequência do processo no nome).
fn sequencia() -> String {
    format!(
        "{}-{}",
        std::process::id(),
        SEQUENCIA.fetch_add(1, Ordering::SeqCst)
    )
}

/// Cria um arquivo novo (não sobrescreve, não segue link), grava e sincroniza.
fn escrever_novo(caminho: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut arquivo = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(caminho)?;
    arquivo.write_all(bytes)?;
    arquivo.sync_all()
}

/// Grava os arquivos de um item dentro da pasta temporária.
fn gravar_conteudo(
    pasta: &Path,
    glb: &[u8],
    miniatura: Option<&[u8]>,
    json: &[u8],
) -> io::Result<()> {
    escrever_novo(&pasta.join(ARQUIVO_DO_OBJETO), glb)?;
    if let Some(m) = miniatura {
        escrever_novo(&pasta.join(ARQUIVO_DA_MINIATURA), m)?;
    }
    escrever_novo(&pasta.join(ARQUIVO_DO_ITEM), json)
}

/// Troca o conteúdo de um arquivo: escreve um temporário ao lado e renomeia por cima.
fn substituir_arquivo(caminho: &Path, bytes: &[u8]) -> io::Result<()> {
    let pasta = caminho.parent().unwrap_or_else(|| Path::new("."));
    let nome = caminho
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let temporario = pasta.join(format!(".{nome}.{}.parcial", sequencia()));
    if let Err(e) = escrever_novo(&temporario, bytes) {
        let _ = fs::remove_file(&temporario);
        return Err(e);
    }
    fs::rename(&temporario, caminho).inspect_err(|_| {
        let _ = fs::remove_file(&temporario);
    })
}

#[cfg(test)]
mod testes {
    use super::*;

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

    #[test]
    fn so_o_nome_que_guardar_cria_conta_como_parcial() {
        assert!(eh_parcial_de_guardar(
            ".0123456789abcdef0123456789abcdef.4242-7.parcial"
        ));
        // Código com maiúscula, sem o ponto, sem pid ou com letra no contador: não é o nome de guardar.
        for nome in [
            ".0123456789ABCDEF0123456789ABCDEF.4242-7.parcial",
            ".0123456789abcdef0123456789abcde.4242-7.parcial",
            ".0123456789abcdef0123456789abcdef.4242.parcial",
            ".0123456789abcdef0123456789abcdef.4242-x.parcial",
            ".minha-pasta.parcial",
            "0123456789abcdef0123456789abcdef.4242-7.parcial",
            ".0123456789abcdef0123456789abcdef.4242-7",
        ] {
            assert!(!eh_parcial_de_guardar(nome), "{nome}");
        }
    }

    #[test]
    fn a_idade_conta_a_partir_da_referencia_e_nao_do_relogio_deste_computador() {
        // Referência fixa em 2001: a pasta de duas horas antes da referência fica (idade menor que um dia), e a
        // de dois dias antes sai. Se a conta usasse o relógio de agora, as duas sairiam.
        let raiz = std::env::temp_dir().join(format!("biblioteca-idade-{}", std::process::id()));
        let _ = fs::remove_dir_all(&raiz);
        fs::create_dir_all(&raiz).unwrap();
        let referencia = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
        let perto = raiz.join(".0123456789abcdef0123456789abcdef.1-1.parcial");
        let longe = raiz.join(".fedcba9876543210fedcba9876543210.1-2.parcial");
        fs::create_dir(&perto).unwrap();
        fs::create_dir(&longe).unwrap();
        mudar_data(&perto, referencia - Duration::from_secs(2 * 3600));
        mudar_data(&longe, referencia - Duration::from_secs(2 * 24 * 3600));
        apagar_parciais_antigos(&raiz, referencia);
        let perto_fica = perto.exists();
        let longe_sai = !longe.exists();
        let _ = fs::remove_dir_all(&raiz);
        assert!(perto_fica, "a pasta de duas horas não pode sair");
        assert!(longe_sai, "a pasta de dois dias devia sair");
    }

    #[test]
    fn item_com_credito_e_recusado_pelo_teto_de_programa_antigo() {
        // O programa antes do crédito tinha teto 1 (`FORMATO`). Com o teto dele, o item de versão 2 é recusado
        // com a mensagem de programa mais novo; com o teto deste programa, passa. Item sem crédito (1) passa nos dois.
        use crate::item::FORMATO;
        let recusa = conferir_formato(FORMATO_COM_CREDITO, FORMATO).unwrap_err();
        assert!(recusa.contains("programa mais novo"), "{recusa}");
        assert!(conferir_formato(FORMATO_COM_CREDITO, FORMATO_COM_CREDITO).is_ok());
        assert!(conferir_formato(FORMATO, FORMATO).is_ok());
        assert!(conferir_formato(0, FORMATO_COM_CREDITO).is_err());
        assert!(conferir_formato(FORMATO_COM_CREDITO + 1, FORMATO_COM_CREDITO).is_err());
    }

    #[test]
    fn leitura_do_glb_nao_passa_do_tamanho_conferido() {
        // Menor 3: o GLB é lido uma vez, com limite. Se o arquivo cresceu depois da conferência, a leitura para em um
        // byte acima do conferido (e a conta de tamanho em `ler_glb` recusa), sem carregar o arquivo inteiro.
        let caminho =
            std::env::temp_dir().join(format!("biblioteca-limite-{}", std::process::id()));
        fs::write(&caminho, [1u8; 10]).unwrap();
        let lidos = ler_bytes_limitados(&caminho, 4).unwrap();
        let _ = fs::remove_file(&caminho);
        assert_eq!(
            lidos.len(),
            5,
            "o limite é o conferido mais um, para ver que cresceu"
        );
    }
}
