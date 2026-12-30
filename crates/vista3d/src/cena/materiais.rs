//! Os materiais na cena: as fotos do catálogo, as texturas, as cores e a aparência de cada material.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use modelo::{Id, Material, PadraoMaterial, Projeto, Recurso, TipoMaterial};

use crate::realista::indireta::cor_media;
use crate::realista::texturas::{
    ImagemDoCatalogo, MapaDeRugosidade, MapasFoto, TexturaCena, fnv1a64,
};

use super::CenaVista;
use super::tipos::{Aparencia, RUGOSIDADE_PADRAO_CHAPA};

/// Fotos do catálogo: os bytes (PNG ou JPEG) de cada recurso de textura.
pub type ImagensDoCatalogo = BTreeMap<Id<Recurso>, Arc<[u8]>>;

/// A chave de conteúdo (FNV-1a) de cada imagem de modelo importado, por (recurso, índice da textura),
/// guardada entre montagens da cena. Calcular a chave é uma passada nos bytes (~1 ns por byte) e a
/// cena é refeita a cada edição, então a sessão guarda esta tabela. A entrada vale enquanto o `Arc`
/// dos bytes for o mesmo ([`Arc::ptr_eq`]): um reimporte que troca a imagem cria outro `Arc` e a
/// chave é refeita.
pub type ChavesDasTexturas = HashMap<(Id<Recurso>, usize), (Arc<[u8]>, u64)>;

/// A chave da imagem `t` do recurso, da tabela `chaves` se o `Arc` ainda for o mesmo; senão calcula
/// e guarda.
pub(super) fn chave_da_imagem(
    chaves: &mut ChavesDasTexturas,
    recurso: Id<Recurso>,
    t: usize,
    bytes: &Arc<[u8]>,
) -> u64 {
    if let Some((guardado, chave)) = chaves.get(&(recurso, t))
        && Arc::ptr_eq(guardado, bytes)
    {
        return *chave;
    }
    let chave = fnv1a64(bytes);
    chaves.insert((recurso, t), (Arc::clone(bytes), chave));
    chave
}

/// Tamanho físico padrão, em mm, que a foto de um material cobre: a **chapa inteira**
/// (`[comprimento, largura]`, com o veio ao longo do comprimento); a fita, `[1000, largura]`;
/// outros materiais, `[600, 600]`.
pub fn tamanho_padrao_da_foto(tipo: &TipoMaterial) -> [f32; 2] {
    match tipo {
        TipoMaterial::Chapa {
            comprimento,
            largura,
            ..
        } => [comprimento.mm() as f32, largura.mm() as f32],
        TipoMaterial::Fita { largura, .. } => [1000.0, largura.mm() as f32],
        TipoMaterial::Outro => [600.0, 600.0],
    }
}

fn sem_acento(nome: &str) -> String {
    nome.to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' => 'a',
            'é' | 'ê' => 'e',
            'í' => 'i',
            'ó' | 'ô' | 'õ' => 'o',
            'ú' | 'ü' => 'u',
            'ç' => 'c',
            c => c,
        })
        .collect()
}

/// Regra pelo **nome** do material, para quem não cadastrou aparência nem foto: madeira (carvalho,
/// nogueira, freijó, ipê...), pedra (granito, quartzo, mármore), azulejo/porcelanato, concreto e
/// metal escovado (inox, aço, alumínio). A cor do material vira a cor média do padrão. Nome que
/// não casa (um "MDF Branco") fica liso. Devolve o padrão e se o material é um metal.
pub fn padrao_pelo_nome(nome: &str, cor: [u8; 3]) -> Option<(PadraoMaterial, bool)> {
    let n = sem_acento(nome);
    let tem = |chaves: &[&str]| chaves.iter().any(|k| n.contains(k));
    let clarear = |f: f32| cor.map(|c| (f32::from(c) * f).round().clamp(0.0, 255.0) as u8);
    let semente = crate::realista::texturas::fnv1a64(n.as_bytes()) as u32;
    if tem(&[
        "madeira",
        "carvalho",
        "nogueira",
        "freijo",
        "imbuia",
        "cedro",
        "pinus",
        "ipe",
        "jatoba",
        "louro",
        "tauari",
        "mogno",
        "cumaru",
        "amadeirad",
        "canela",
        "peroba",
    ]) {
        return Some((
            PadraoMaterial::Madeira {
                cor_clara: clarear(1.18),
                cor_escura: clarear(0.72),
                espacamento_mm: 6.0,
                semente,
            },
            false,
        ));
    }
    if tem(&["granito", "quartzo", "marmore", "silestone", "ardosia"]) {
        return Some((
            PadraoMaterial::Pedra {
                cor_base: cor,
                cor_clara: clarear(1.7),
                cor_escura: clarear(0.4),
                grao_mm: 3.0,
                semente,
            },
            false,
        ));
    }
    if tem(&["azulejo", "porcelanato", "ceramica", "revestimento"]) {
        return Some((
            PadraoMaterial::Azulejo {
                cor_peca: cor,
                cor_rejunte: clarear(0.8),
                peca_mm: [300.0, 600.0],
                rejunte_mm: 3.0,
                semente,
            },
            false,
        ));
    }
    if tem(&["concreto", "cimento"]) {
        return Some((PadraoMaterial::Concreto { cor, semente }, false));
    }
    // "aço" só como palavra inteira (não casa "braço" nem "espaço"), no meio ou no fim do nome.
    let palavra_aco = n
        .split(|c: char| !c.is_alphanumeric())
        .any(|palavra| palavra == "aco");
    if palavra_aco || tem(&["inox", "aluminio", "escovado"]) {
        return Some((PadraoMaterial::MetalEscovado { cor, semente }, true));
    }
    None
}

/// Os mapas de relevo e de rugosidade de uma foto do material, com os bytes do catálogo. Um mapa
/// sem bytes fica de fora (a foto segue com os outros). Com mapa de rugosidade, o valor do mapa é
/// a rugosidade da foto: a do material (`rugosidade`) não se aplica a ela.
pub(super) fn mapas_da_foto(
    ap: Option<&modelo::AparenciaMaterial>,
    imagens: &ImagensDoCatalogo,
    chaves: &mut ChavesDasTexturas,
) -> MapasFoto {
    let Some(mapas) = ap.and_then(|x| x.mapas.as_ref()) else {
        return MapasFoto::default();
    };
    // A chave de cada mapa vem da tabela de chaves (não recalcula o FNV a cada montagem).
    let mut bytes = |r: Option<Id<Recurso>>| {
        let r = r?;
        let b = imagens.get(&r)?;
        let chave = chave_da_imagem(chaves, r, 0, b);
        Some(ImagemDoCatalogo::com_chave(Arc::clone(b), chave))
    };
    MapasFoto {
        relevo: bytes(mapas.relevo),
        rugosidade: bytes(mapas.rugosidade).map(|imagem| MapaDeRugosidade { imagem }),
    }
}

/// A aparência de um material do catálogo (`None` = sem material, que só tem a cor). Acrescenta a
/// textura à cena quando há uma. Ver [`CenaVista::montar_com_imagens`] para a precedência.
pub(super) fn aparencia_do_material(
    cena: &mut CenaVista,
    material: Option<&Material>,
    imagens: &ImagensDoCatalogo,
    chaves: &mut ChavesDasTexturas,
) -> Aparencia {
    let nome = material.map_or("Chapa sem material", |m| m.nome.as_str());
    let cor = cor_na_cena(material, imagens, chaves);
    let mut a = Aparencia::opaca(nome, [cor[0], cor[1], cor[2]], RUGOSIDADE_PADRAO_CHAPA, 0.0);
    let Some(m) = material else {
        return a;
    };
    let ap = m.aparencia.as_ref();
    let foto = m.textura.and_then(|r| imagens.get(&r).map(|b| (r, b)));
    let tamanho = |padrao: [f32; 2]| {
        ap.and_then(|x| x.tamanho_mm)
            .map_or(padrao, |t| [t[0] as f32, t[1] as f32])
    };
    let mut metal_pela_regra = false;
    let textura = if let Some((r, bytes)) = foto {
        let chave = chave_da_imagem(chaves, r, 0, bytes);
        let imagem = ImagemDoCatalogo::com_chave(Arc::clone(bytes), chave);
        let mut t = TexturaCena::de_imagem(imagem, tamanho(tamanho_padrao_da_foto(&m.tipo)));
        t.mapas = mapas_da_foto(ap, imagens, chaves);
        Some(t)
    } else if let Some(p) = ap.and_then(|x| x.padrao.clone()) {
        let mut t = TexturaCena::gerada(p);
        t.tamanho_mm = tamanho(t.tamanho_mm);
        Some(t)
    } else if ap.is_none_or(|x| x.padrao.is_none()) {
        padrao_pelo_nome(&m.nome, [cor[0], cor[1], cor[2]]).map(|(p, metal)| {
            metal_pela_regra = metal;
            let mut t = TexturaCena::gerada(p);
            t.tamanho_mm = tamanho(t.tamanho_mm);
            t
        })
    } else {
        None
    };
    if let Some(t) = textura {
        a.textura_cor = Some(cena.adicionar_textura(t));
    }
    if metal_pela_regra {
        a.metalico = 1.0;
        a.rugosidade = 0.35;
    }
    if let Some(x) = ap {
        if let Some(v) = x.rugosidade {
            a.rugosidade = (v as f32).clamp(0.0, 1.0);
        }
        if let Some(v) = x.metalico {
            a.metalico = (v as f32).clamp(0.0, 1.0);
        }
        if let Some(v) = x.transparencia {
            a.transparencia = (v as f32).clamp(0.0, 1.0);
        }
        if let Some(v) = x.reflexo {
            a.reflexo = (v as f32).clamp(0.0, 1.0);
        }
    }
    a
}

/// Cor de um material: a dele, ou um tom de madeira tirado do nome; sem material, a cor padrão.
pub(super) fn cor_do_material(material: Option<&Material>) -> [u8; 4] {
    match material {
        Some(m) => match m.cor {
            Some([r, g, b]) => [r, g, b, 255],
            None => cor_de_nome(&m.nome),
        },
        None => COR_PADRAO_CHAPA,
    }
}

/// A cor de um material na cena (Maquete e a cor de reserva da Realista). Ordem: a `cor` cadastrada;
/// senão, a média da foto do catálogo, em luz linear, se a foto está em `imagens` e pode ser lida;
/// senão, a cor tirada do nome ([`cor_do_material`]). Sem material, a cor padrão da chapa. A foto
/// cuja média não se lê cai no nome, como antes.
pub fn cor_na_cena(
    material: Option<&Material>,
    imagens: &ImagensDoCatalogo,
    chaves: &mut ChavesDasTexturas,
) -> [u8; 4] {
    let Some(m) = material else {
        return COR_PADRAO_CHAPA;
    };
    if m.cor.is_some() {
        return cor_do_material(Some(m));
    }
    if let Some((r, bytes)) = m.textura.and_then(|r| imagens.get(&r).map(|b| (r, b))) {
        let textura = textura_da_foto(chaves, m, r, bytes);
        if let Some([cr, cg, cb]) = cor_media::cor_srgb(&textura) {
            return [cr, cg, cb, 255];
        }
    }
    cor_do_material(Some(m))
}

/// Enche o cache de cores médias (`cor_media`) com as fotos dos materiais do projeto que não têm cor
/// cadastrada, para a montagem não ler os JPEGs um a um (cada foto de 2048 px leva cerca de 0,1 s,
/// quase tudo leitura). Uma conta por chave de conteúdo: dois materiais com os mesmos bytes contam
/// uma. Os fios são no máximo 4 e no máximo o número de fotos: uma foto de 8K ocupa cerca de 215 MiB
/// ao ser lida, e o limite de 4 é de memória. Com um fio só (o navegador não tem thread), roda ali.
/// Lista vazia não faz nada.
pub fn preparar_cores_das_fotos(
    projeto: &Projeto,
    imagens: &ImagensDoCatalogo,
    chaves: &mut ChavesDasTexturas,
) {
    let texturas = texturas_sem_cor(projeto, imagens, chaves);
    if texturas.is_empty() {
        return;
    }
    let fios = std::thread::available_parallelism()
        .map_or(1, |n| n.get())
        .min(4)
        .min(texturas.len());
    let proximo = AtomicUsize::new(0);
    let trabalho = || {
        while let Some(textura) = texturas.get(proximo.fetch_add(1, Ordering::Relaxed)) {
            // Só enche o cache: a cor sai dele na montagem.
            let _ = cor_media::cor_srgb(textura);
        }
    };
    if fios <= 1 {
        trabalho();
    } else {
        std::thread::scope(|escopo| {
            for _ in 0..fios {
                escopo.spawn(trabalho);
            }
        });
    }
}

/// As texturas das fotos dos materiais sem cor cadastrada, na ordem da tabela de materiais, uma por
/// chave de conteúdo. Foto que falta em `imagens` fica de fora.
pub(super) fn texturas_sem_cor(
    projeto: &Projeto,
    imagens: &ImagensDoCatalogo,
    chaves: &mut ChavesDasTexturas,
) -> Vec<TexturaCena> {
    let mut vistas = HashSet::new();
    let mut texturas = Vec::new();
    for (_, material) in projeto.materiais().iter() {
        if material.cor.is_some() {
            continue;
        }
        let Some((recurso, bytes)) = material
            .textura
            .and_then(|r| imagens.get(&r).map(|b| (r, b)))
        else {
            continue;
        };
        let textura = textura_da_foto(chaves, material, recurso, bytes);
        if vistas.insert(textura.fonte.chave()) {
            texturas.push(textura);
        }
    }
    texturas
}

/// A textura de cena da foto de um material, com a chave de conteúdo da tabela de chaves. É a mesma
/// usada pela cor (`cor_na_cena`) e pelo preparo (`preparar_cores_das_fotos`), para o cache de médias
/// reconhecer a foto.
fn textura_da_foto(
    chaves: &mut ChavesDasTexturas,
    material: &Material,
    recurso: Id<Recurso>,
    bytes: &Arc<[u8]>,
) -> TexturaCena {
    let chave = chave_da_imagem(chaves, recurso, 0, bytes);
    let imagem = ImagemDoCatalogo::com_chave(Arc::clone(bytes), chave);
    TexturaCena::de_imagem(imagem, tamanho_padrao_da_foto(&material.tipo))
}

/// A cor de um material dentro de uma montagem: calculada uma vez por material (o `HashMap` local
/// evita tocar o cache de médias por chapa).
pub(super) fn cor_da_montagem(
    cores: &mut HashMap<Id<Material>, [u8; 4]>,
    projeto: &Projeto,
    id: Id<Material>,
    imagens: &ImagensDoCatalogo,
    chaves: &mut ChavesDasTexturas,
) -> [u8; 4] {
    *cores
        .entry(id)
        .or_insert_with(|| cor_na_cena(projeto.obter(id), imagens, chaves))
}

pub(super) const COR_PADRAO_CHAPA: [u8; 4] = [214, 184, 140, 255];
pub(super) const COR_PADRAO_ESTRUTURA: [u8; 4] = [192, 195, 200, 255];

pub(super) const COR_PADRAO_PAREDE: [u8; 4] = [236, 232, 224, 255];
pub(super) const RUGOSIDADE_PADRAO_PAREDE: f32 = 0.90;

/// A cor das ferragens de metal (o tubo do cabideiro e os desenhos das dobradiças, corrediças e
/// puxadores): uma aparência só, a "Metal", criada na primeira vez.
pub(super) const COR_METAL: [u8; 3] = [200, 200, 205];

/// Tom de madeira estável a partir de um nome (para materiais sem cor).
pub(super) fn cor_de_nome(nome: &str) -> [u8; 4] {
    if nome.trim().is_empty() {
        return COR_PADRAO_CHAPA;
    }
    // FNV-1a de 32 bits: estável entre execuções e plataformas.
    let mut h: u32 = 0x811c_9dc5;
    for b in nome.bytes() {
        h ^= u32::from(b);
        h = h.wrapping_mul(0x0100_0193);
    }
    let variacao = (h % 61) as i32 - 30;
    let c = |base: i32| (base + variacao).clamp(0, 255) as u8;
    [c(206), c(176), c(132), 255]
}
