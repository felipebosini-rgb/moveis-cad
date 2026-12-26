//! Leitura de um .skp uma peça por vez: abre uma peça, converte, guarda só o resultado pequeno e fecha.
//!
//! Por que existe: hoje a OpenSKP abre todas as peças ao mesmo tempo e guarda a geometria bruta de todas
//! elas na memória. Aqui cada definição com geometria é aberta sozinha, convertida numa cena pequena, e só
//! o resultado pequeno fica guardado. Depois a peça sai da memória e a próxima entra.
//!
//! Etapas, nesta ordem:
//! - `enxuto`: tira do arquivo as definições (7C15) e as imagens de material, e devolve um .skp que a
//!   OpenSKP lê sem elas.
//! - `arvore`: monta a árvore da cena sem geometria, com um contexto (definição, material, camada) por
//!   tipo de nó, em pós-ordem.
//! - `geometria`: uma cena pequena por peça (definição com geometria e contexto).
//! - `juntar`: junta as peças na cena inteira, com a numeração da OpenSKP.
//! - `cores`: confere as cores padrão e a cor por etiqueta, que a OpenSKP acha varrendo o modelo inteiro.
//!
//! Regra que manda em tudo: qualquer dúvida cai no caminho de hoje, a "reserva", que é a própria OpenSKP
//! lendo o arquivo inteiro. Só o caminho de hoje pode dar erro à pessoa. Quando a reserva acontece, o que
//! as duas passadas guardaram já saiu da memória antes da leitura de hoje começar.
//!
//! Motivos de reserva. São textos fixos do código, nunca conteúdo do arquivo:
//! - `arquivo pequeno`: menos de 32 MiB. Nesse caso nem tenta.
//! - `formato clássico`, `sem início de ZIP`, `ZIP ilegível`, `entrada ilegível`, `sem model.dat`,
//!   `model.dat ilegível`, `model.dat repetido`: o arquivo não tem o formato que a leitura conhece.
//! - `nome de entrada fora do UTF-8`, `nome de entrada repetido`, `razão de compressão suspeita`: o ZIP.
//! - `modelo grande embrulhado`, `registros ilegíveis`, `registro fora do modelo`, `registro ilegível`,
//!   `modelo grande demais para o embrulho`, `quase tudo fora de grupos`: o modelo que sobra depois de
//!   tirar as definições.
//! - `definições fora dos registros esperados`, `definição com registro que a leitura em peças não cobre`,
//!   `definição fora do registro`: a estrutura das definições não é a que a leitura em peças conhece.
//! - `material de definição diferente do arquivo`, `material com nome repetido`: materiais que a tinta
//!   casa pelo nome, ou que não batem com o arquivo.
//! - `material aponta para miniatura`: um `materials/*.xml` cita `thumbnails/`, então a miniatura não pode ser pulada.
//! - `ZIP com entradas demais`, `nome de entrada fora do padrão`: o ZIP passa do que a leitura em peças aceita.
//! - `imagens demais com a mesma conferência`: passaram de 64 as leituras do ZIP em que duas imagens de mesmo crc e
//!   tamanho tinham conteúdo diferente.
//! - `registro único depois de enxugar`: sem embrulho, sobrou um único registro F401, que a OpenSKP leria como embrulho.
//! - `cores padrão diferentes`: a cor padrão do modelo original não é a que o enxuto deu.
//! - `textura sem triângulo`: a OpenSKP registra uma textura antes de saber se a face virou triângulo.
//! - `árvore não bate com a ordem`, `filhos da cena não batem com as instâncias`, `chave sem textura
//!   herdada`, `nome de recurso fora do padrão`, `malha fora da peça`, `curva fora da peça`, `textura fora
//!   da peça`, `material fora da peça`, `material tingido sem id`, `imagem ilegível`, `marca sem imagem`:
//!   a conta de junção não fecha; a reserva é melhor que um número errado.
//! - `a OpenSKP recusou uma parte`: qualquer erro que a OpenSKP devolva nas duas passadas.
//!
//! Panic de cancelamento e de limite de instâncias não entram aqui: passam direto.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::sync::Arc;

use openskp::face_groups::sniff_image_mime;
use openskp::internal::{
    GeometryBuilder, RawDefinition, RawMaterial, RawParsed, TlvNode, collect_definitions,
    collect_material_ids, full_parse, parse_tlv_recursive,
};
use openskp::observability::{
    LogFn, LogLevel, ParseProgress, ParseStage, ProgressFn, emit_log, emit_progress,
};
use openskp::{EntityId, InstancedScene, ParseOptions, SkpParseError};

use enxuto::Enxuto;

mod arvore;
mod cores;
mod enxuto;
mod geometria;
mod juntar;

/// Por que o arquivo não passa pelas duas passadas. Leva um texto fixo (nunca conteúdo do arquivo) e quer
/// dizer: use o caminho de hoje.
#[derive(Debug)]
pub(crate) struct Reserva(pub &'static str);

/// Abaixo deste tamanho o arquivo segue pelo caminho de hoje: o ganho é só para arquivo grande.
pub(crate) const MINIMO_EM_PECAS: u64 = 32 * 1024 * 1024;

/// Lê o arquivo. `None` no segundo campo = foi em peças; `Some(motivo)` = caminho de hoje.
pub(crate) fn ler(
    dados: &[u8],
    o: &ParseOptions,
) -> Result<(InstancedScene, Option<&'static str>), SkpParseError> {
    if (dados.len() as u64) < MINIMO_EM_PECAS {
        return caminho_de_hoje(dados, o, "arquivo pequeno");
    }
    match ler_em_pecas(dados, o) {
        Ok(cena) => Ok((cena, None)),
        Err(Reserva(motivo)) => {
            // O que a leitura em peças guardou sai da memória antes de a OpenSKP ler o arquivo inteiro.
            crate::memoria_livre::devolver(dados.len() as u64);
            caminho_de_hoje(dados, o, motivo)
        }
    }
}

fn caminho_de_hoje(
    dados: &[u8],
    o: &ParseOptions,
    motivo: &'static str,
) -> Result<(InstancedScene, Option<&'static str>), SkpParseError> {
    Ok((
        openskp::parser::build_instanced_scene(dados, o)?,
        Some(motivo),
    ))
}

/// Enxugar, primeira passada, árvore, peças e junção, nessa ordem.
pub(crate) fn ler_em_pecas(dados: &[u8], o: &ParseOptions) -> Result<InstancedScene, Reserva> {
    let mut e = enxuto::enxugar(dados, o)?;
    let mut leve = primeira_passada(&e, o)?;
    e.bytes = Vec::new();
    let arvore = arvore::montar_arvore(&leve.cru, o)?;
    // A árvore já tem os nós; as definições da primeira passada não são mais precisas.
    leve.cru.definitions.clear();
    let montagem = geometria::montar_pecas(&e, &mut leve, &arvore, o)?;
    e.modelo = Vec::new();
    emit_log(o, LogLevel::Information, "Building instanced scene: pieces");
    let cena = juntar::juntar(dados, &e, &leve, arvore, montagem, o)?;
    // O 100% da segunda passada só sai depois de a junção dar certo. Sem definições, o total é 1.
    let fim = (2 * e.definicoes.len()).max(1) as u64;
    emit_progress(o, ParseStage::TlvWalk, fim, fim);
    emit_log(o, LogLevel::Information, "Instanced scene build complete");
    Ok(cena)
}

/// Cópia de `cru` para montar as cenas, sem definições (cada chamador põe as suas). Os estilos saem sempre. Com
/// `sem_repasse`, saem também as páginas, as camadas e os dicionários do modelo e da raiz: a montagem só os repassa
/// à cena da peça, e a junção não os lê. Os campos são copiados um a um; o que sai nem é clonado.
pub(super) fn copia_para_montagem(cru: &RawParsed, sem_repasse: bool) -> RawParsed {
    let raiz = &cru.root;
    RawParsed {
        version: cru.version.clone(),
        units: cru.units.clone(),
        layer_colors: cru.layer_colors.clone(),
        layer_order: cru.layer_order.clone(),
        layer_hidden: if sem_repasse {
            Default::default()
        } else {
            cru.layer_hidden.clone()
        },
        layer_line_styles: if sem_repasse {
            Default::default()
        } else {
            cru.layer_line_styles.clone()
        },
        layer_attribute_dictionaries: if sem_repasse {
            Default::default()
        } else {
            cru.layer_attribute_dictionaries.clone()
        },
        layer_parsed_dictionaries: if sem_repasse {
            Default::default()
        } else {
            cru.layer_parsed_dictionaries.clone()
        },
        layer_typed_dictionaries: if sem_repasse {
            Default::default()
        } else {
            cru.layer_typed_dictionaries.clone()
        },
        layer_id_to_name: cru.layer_id_to_name.clone(),
        pages: if sem_repasse {
            Vec::new()
        } else {
            cru.pages.clone()
        },
        camera: cru.camera,
        unread_root_entities: cru.unread_root_entities,
        dimensions: if sem_repasse {
            Vec::new()
        } else {
            cru.dimensions.clone()
        },
        material_id_to_name: cru.material_id_to_name.clone(),
        materials: cru.materials.clone(),
        materials_by_folder: cru.materials_by_folder.clone(),
        styles: Vec::new(),
        face_colors: cru.face_colors,
        color_by_tag: cru.color_by_tag,
        definitions: BTreeMap::new(),
        root: RawDefinition {
            guid: raiz.guid.clone(),
            name: raiz.name.clone(),
            always_faces_camera: raiz.always_faces_camera,
            shadows_face_sun: raiz.shadows_face_sun,
            no_scale_mask: raiz.no_scale_mask,
            is_image: raiz.is_image,
            is_group: raiz.is_group,
            builder: raiz.builder.clone(),
            parsed_dictionaries: if sem_repasse {
                Default::default()
            } else {
                raiz.parsed_dictionaries.clone()
            },
            typed_dictionaries: if sem_repasse {
                Default::default()
            } else {
                raiz.typed_dictionaries.clone()
            },
        },
        model_attribute_dicts: if sem_repasse {
            Default::default()
        } else {
            cru.model_attribute_dicts.clone()
        },
        model_typed_attribute_dicts: if sem_repasse {
            Default::default()
        } else {
            cru.model_typed_attribute_dicts.clone()
        },
    }
}

/// O que a primeira passada guarda do arquivo. `cru` é a leitura da OpenSKP com as definições só com as
/// instâncias (a geometria foi tirada) e a raiz também só com as instâncias. `raiz` é a raiz com a
/// geometria e sem instâncias. `registro_da` diz em qual registro de `Enxuto::definicoes` está cada
/// definição. `tem_geometria` são as definições com ao menos uma face ou aresta.
#[derive(Debug)]
pub(super) struct Leve {
    pub cru: RawParsed,
    pub raiz: RawDefinition,
    pub registro_da: BTreeMap<EntityId, usize>,
    pub tem_geometria: BTreeSet<EntityId>,
}

/// Lê as definições de cada registro do modelo original, uma por vez, e as guarda sem a geometria. Cada
/// registro lido conta uma unidade da primeira passada (de `n` até `2 * n`, com `n` registros).
fn primeira_passada(e: &Enxuto, o: &ParseOptions) -> Result<Leve, Reserva> {
    let mut cru = full_parse(&e.bytes, &opcoes_internas(o, o.log.clone()))
        .map_err(|_| Reserva("a OpenSKP recusou uma parte"))?;
    if !cru.definitions.is_empty() {
        return Err(Reserva("definições fora dos registros esperados"));
    }
    cores::conferir(&e.modelo, (cru.face_colors, cru.color_by_tag))?;
    conferir_materiais_crus(&cru)?;

    let n = e.definicoes.len();
    let mut registro_da = BTreeMap::new();
    let mut tem_geometria = BTreeSet::new();
    for (i, h) in e.definicoes.iter().enumerate() {
        let inicio = h.offset as usize;
        let fim = inicio + 6 + h.size as usize;
        let nos = parse_tlv_recursive(&e.modelo, inicio, fim)
            .map_err(|_| Reserva("registro ilegível"))?;
        if tem_etiqueta_proibida(&nos) {
            return Err(Reserva(
                "definição com registro que a leitura em peças não cobre",
            ));
        }
        let mut materiais = BTreeMap::new();
        collect_material_ids(&nos, &mut materiais).map_err(|_| Reserva("registro ilegível"))?;
        conferir_materiais(&materiais, &cru.material_id_to_name)?;
        let mut mapa = BTreeMap::new();
        collect_definitions(&nos, &mut mapa).map_err(|_| Reserva("registro ilegível"))?;
        drop(nos);

        for (id, mut d) in mapa {
            if d.builder.faces.is_empty() && d.builder.edges.is_empty() {
                tem_geometria.remove(&id);
            } else {
                tem_geometria.insert(id);
            }
            registro_da.insert(id, i);
            d.builder = GeometryBuilder {
                instances: std::mem::take(&mut d.builder.instances),
                ..Default::default()
            };
            cru.definitions.insert(id, d);
        }
        emit_progress(o, ParseStage::TlvWalk, (i + 1) as u64, (2 * n) as u64);
    }

    // A raiz: a geometria vai para `raiz`; `cru.root` guarda só as instâncias.
    let instancias = std::mem::take(&mut cru.root.builder.instances);
    let geometria = std::mem::take(&mut cru.root.builder);
    let resto = cru.root.clone();
    cru.root.builder.instances = instancias;
    let raiz = RawDefinition {
        builder: geometria,
        ..resto
    };

    Ok(Leve {
        cru,
        raiz,
        registro_da,
        tem_geometria,
    })
}

/// Os materiais que a definição usa têm de ser os do arquivo, com o mesmo id e o mesmo nome. Id novo ou
/// com outro nome → reserva.
fn conferir_materiais(
    achados: &BTreeMap<EntityId, String>,
    do_arquivo: &BTreeMap<EntityId, String>,
) -> Result<(), Reserva> {
    for (id, nome) in achados {
        if do_arquivo.get(id) != Some(nome) {
            return Err(Reserva("material de definição diferente do arquivo"));
        }
    }
    Ok(())
}

/// Com tinta (material colorido com textura PNG), tingimento casa por nome: cada material com imagem precisa
/// de nome não vazio e único entre os materiais distintos.
fn conferir_materiais_crus(cru: &RawParsed) -> Result<(), Reserva> {
    let mut distintos: Vec<&RawMaterial> = Vec::new();
    let mut vistos = HashSet::new();
    for m in cru
        .materials
        .values()
        .chain(cru.materials_by_folder.values())
    {
        if vistos.insert(Arc::as_ptr(m)) {
            distintos.push(&**m);
        }
    }
    let png = |m: &RawMaterial| {
        m.texture
            .as_ref()
            .and_then(|t| t.data.as_deref())
            .and_then(sniff_image_mime)
            == Some("image/png")
    };
    // Antes do retorno antecipado: vale com ou sem tinta.
    let fora_do_formato: Vec<(&str, bool)> = distintos
        .iter()
        .map(|m| {
            let dados = m
                .texture
                .as_ref()
                .and_then(|t| t.data.as_deref())
                .unwrap_or_default();
            (
                m.name.as_str(),
                !dados.is_empty() && sniff_image_mime(dados).is_none(),
            )
        })
        .collect();
    conferir_nomes_de_imagem_estranha(&fora_do_formato)?;
    if !distintos.iter().any(|m| m.colorized && png(m)) {
        return Ok(());
    }
    let nomes: Vec<(&str, bool)> = distintos
        .iter()
        .map(|m| {
            let com_imagem = m.texture.as_ref().and_then(|t| t.data.as_ref()).is_some();
            (m.name.as_str(), com_imagem)
        })
        .collect();
    conferir_nomes_de_tinta(&nomes)
}

/// Cada material com imagem (`bool` verdadeiro) precisa de nome não vazio, e o nome não pode repetir entre
/// os materiais distintos.
fn conferir_nomes_de_tinta(materiais: &[(&str, bool)]) -> Result<(), Reserva> {
    for (nome, com_imagem) in materiais {
        if !com_imagem {
            continue;
        }
        let repetido = materiais.iter().filter(|(n, _)| n == nome).count() > 1;
        if nome.is_empty() || repetido {
            return Err(Reserva("material com nome repetido"));
        }
    }
    Ok(())
}

/// Dois materiais distintos com o mesmo nome e os dois com imagem que não é PNG nem JPEG: a leitura não sabe qual
/// é qual. `bool` verdadeiro = imagem que não é PNG nem JPEG (dados vazios não contam).
fn conferir_nomes_de_imagem_estranha(materiais: &[(&str, bool)]) -> Result<(), Reserva> {
    for (nome, estranha) in materiais {
        if !*estranha {
            continue;
        }
        let repetido = materiais.iter().filter(|(n, e)| n == nome && *e).count() > 1;
        if repetido {
            return Err(Reserva("material com nome repetido"));
        }
    }
    Ok(())
}

/// Árvore de uma definição com etiqueta que a leitura em peças não cobre: `993A` (camadas), `0802` (estilos
/// de linha) e `0702`, em qualquer nível. Percurso com pilha, sem recursão.
fn tem_etiqueta_proibida(nos: &[TlvNode]) -> bool {
    let mut pilha: Vec<&TlvNode> = nos.iter().collect();
    while let Some(no) = pilha.pop() {
        if matches!(no.tag.as_str(), "993A" | "0802" | "0702") {
            return true;
        }
        pilha.extend(no.children.iter());
    }
    false
}

/// Opções para as chamadas internas da OpenSKP. O progresso passa, mas a varredura (`TlvWalk`) que a OpenSKP
/// faz em cada chamada interna sai como `BuildScene` com 0 de 1: não anuncia fim (senão a conta de quem está
/// de fora sairia errada), mas o cancelamento de quem está de fora é conferido nela. O registro de avisos é o
/// que a chamada pede.
pub(super) fn opcoes_internas(o: &ParseOptions, log: Option<Arc<LogFn>>) -> ParseOptions {
    let progress = o.progress.clone().map(|de_fora| {
        Arc::new(move |p: &ParseProgress| {
            if p.stage == ParseStage::TlvWalk {
                de_fora(&ParseProgress {
                    stage: ParseStage::BuildScene,
                    current: 0,
                    total: 1,
                });
            } else {
                de_fora(p);
            }
        }) as Arc<ProgressFn>
    });
    // Os dois textos de montagem são os marcos da medição. A OpenSKP os emite nas suas montagens internas,
    // e de dentro daqui não são marcos: não saem.
    let log = log.map(|de_fora| {
        Arc::new(move |nivel: LogLevel, mensagem: &str| {
            let marco = mensagem.starts_with("Building instanced scene:")
                || mensagem.starts_with("Instanced scene build complete");
            if !marco {
                de_fora(nivel, mensagem);
            }
        }) as Arc<LogFn>
    });
    ParseOptions {
        progress,
        log,
        ..o.clone()
    }
}

/// Geradores de .skp para os testes, com semente e horas fixas.
#[cfg(test)]
mod ajudas {
    use openskp::create::{DefinitionOptions, FaceOptions, InstanceOptions};
    use openskp::create_vff::{VffCreateOptions, VffTextureOptions, create_vff};

    /// PNG de 16 x 16 pixels de uma cor só. A mesma cor dá o mesmo arquivo.
    pub(super) fn png_de_cor(cor: [u8; 3]) -> Vec<u8> {
        let pixels: Vec<u8> = cor.iter().copied().cycle().take(16 * 16 * 3).collect();
        openskp::glb_textures::encode_png_u8(&pixels, 16, 16, 3).expect("PNG de teste")
    }

    /// Como `gerar_vff` de `tests/memoria.rs`: `definicoes` componentes com `faces` quadrados cada e três
    /// instâncias por componente. Cada textura vira um material; as faces se revezam entre sem material e
    /// os materiais.
    pub(super) fn gerar_vff(definicoes: usize, faces: usize, texturas: &[Vec<u8>]) -> Vec<u8> {
        let opcoes = VffCreateOptions {
            guid_seed: Some(1),
            save_time: Some(1_700_000_000),
            definition_time: Some(1_700_000_000),
            ..Default::default()
        };
        let mut b = create_vff(opcoes).expect("criar o gerador de .skp");
        let mut materiais = Vec::new();
        for (k, imagem) in texturas.iter().enumerate() {
            let material = b
                .add_texture_material_bytes(
                    &format!("Textura{k}"),
                    imagem,
                    &VffTextureOptions {
                        image_name: Some(format!("textura{k}.png")),
                        filename: Some(format!("textura{k}.png")),
                        ..Default::default()
                    },
                )
                .expect("adicionar a textura");
            materiais.push(material);
        }
        for d in 0..definicoes {
            let mut definicao = b
                .add_component_definition(&format!("D{d}"), &DefinitionOptions::default())
                .expect("criar a definição");
            for k in 0..faces {
                let x = (k % 20) as f64 * 20.0;
                let y = (k / 20) as f64 * 100.0;
                let quadrado = [
                    [x, y, 0.0],
                    [x + 10.0, y, 0.0],
                    [x + 10.0, y + 10.0, 0.0],
                    [x, y + 10.0, 0.0],
                ];
                let material = match k % (materiais.len() + 1) {
                    0 => None,
                    r => Some(materiais[r - 1]),
                };
                definicao
                    .add_face(
                        &quadrado,
                        &FaceOptions {
                            material,
                            ..Default::default()
                        },
                    )
                    .expect("adicionar a face");
            }
            let handle = definicao.close().expect("fechar a definição");
            for j in 0..3 {
                b.add_instance(
                    &handle,
                    &InstanceOptions {
                        translation: [j as f64 * 1000.0, d as f64 * 1000.0, 0.0],
                        ..Default::default()
                    },
                )
                .expect("adicionar a instância");
            }
        }
        b.to_bytes().expect("gerar os bytes do .skp")
    }
}

#[cfg(test)]
mod testes {
    use super::ajudas::{gerar_vff, png_de_cor};
    use super::enxuto::enxugar;
    use super::*;
    use openskp::create::{DefinitionOptions, FaceOptions, InstanceOptions};
    use openskp::create_vff::{VffCreateOptions, create_vff};
    use std::sync::Mutex;

    /// Lê pelas peças e devolve os (current, total) da varredura, na ordem em que saíram.
    fn progresso_da_varredura(original: &[u8]) -> Vec<(u64, u64)> {
        let eventos = Arc::new(Mutex::new(Vec::new()));
        let guardar = Arc::clone(&eventos);
        let o = ParseOptions {
            progress: Some(Arc::new(move |p: &ParseProgress| {
                if p.stage == ParseStage::TlvWalk {
                    guardar
                        .lock()
                        .expect("trava do progresso")
                        .push((p.current, p.total));
                }
            })),
            ..Default::default()
        };
        ler_em_pecas(original, &o).expect("a leitura em peças");
        eventos.lock().expect("trava do progresso").clone()
    }

    #[test]
    fn primeira_passada_guarda_a_arvore() {
        let azul = png_de_cor([10, 20, 200]);
        let verde = png_de_cor([20, 200, 10]);
        let original = gerar_vff(5, 50, &[azul.clone(), azul, verde]);
        let o = ParseOptions::default();
        let e = enxugar(&original, &o).expect("o arquivo de teste deve passar pelo enxugamento");
        let leve = primeira_passada(&e, &o).expect("a primeira passada");

        let mut completo = full_parse(&original, &o).expect("ler o original");
        let raiz_original = completo.root.clone();
        for d in completo.definitions.values_mut() {
            d.builder = GeometryBuilder {
                instances: std::mem::take(&mut d.builder.instances),
                ..Default::default()
            };
        }
        assert_eq!(leve.cru.definitions, completo.definitions);
        assert_eq!(leve.registro_da.len(), 5);
        assert_eq!(leve.tem_geometria.len(), 5);

        assert!(leve.raiz.builder.instances.is_empty());
        assert_eq!(leve.raiz.name, raiz_original.name);
        assert_eq!(leve.raiz.builder.faces, raiz_original.builder.faces);
        assert_eq!(
            leve.cru.root.builder.instances.len(),
            raiz_original.builder.instances.len()
        );
    }

    #[test]
    fn arquivo_pequeno_vai_para_a_reserva() {
        let o = ParseOptions::default();
        let original = gerar_vff(2, 4, &[]);
        let (_, motivo) = ler(&original, &o).expect("a OpenSKP lê o arquivo");
        assert_eq!(motivo, Some("arquivo pequeno"));
    }

    #[test]
    fn lixo_nao_passa_pelas_pecas() {
        let o = ParseOptions::default();
        assert!(matches!(ler_em_pecas(b"nada", &o), Err(Reserva(_))));
    }

    #[test]
    fn etiqueta_proibida_pede_reserva() {
        for etiqueta in [[0x99u8, 0x3A], [0x08, 0x02], [0x07, 0x02]] {
            let mut registro = etiqueta.to_vec();
            registro.extend_from_slice(&0u32.to_le_bytes());
            let nos = parse_tlv_recursive(&registro, 0, registro.len()).expect("registro de teste");
            assert!(tem_etiqueta_proibida(&nos));
        }
        let mut outro = vec![0xF9u8, 0x01];
        outro.extend_from_slice(&0u32.to_le_bytes());
        let nos = parse_tlv_recursive(&outro, 0, outro.len()).expect("registro de teste");
        assert!(!tem_etiqueta_proibida(&nos));
    }

    #[test]
    fn etiqueta_proibida_em_nivel_interno_pede_reserva() {
        // Um registro 993A dentro de um F9 01: a etiqueta está um nível abaixo do registro.
        let interno = [0x99u8, 0x3A, 0, 0, 0, 0];
        let mut externo = vec![0xF9u8, 0x01];
        externo.extend_from_slice(&(interno.len() as u32).to_le_bytes());
        externo.extend_from_slice(&interno);
        let nos = parse_tlv_recursive(&externo, 0, externo.len()).expect("registro de teste");
        assert!(tem_etiqueta_proibida(&nos));
    }

    #[test]
    fn material_de_definicao_novo_ou_com_outro_nome_pede_reserva() {
        let do_arquivo = BTreeMap::from([(7, "Azul".to_string())]);
        let id_novo = BTreeMap::from([(9, "Azul".to_string())]);
        assert!(matches!(
            conferir_materiais(&id_novo, &do_arquivo),
            Err(Reserva("material de definição diferente do arquivo"))
        ));
        let outro_nome = BTreeMap::from([(7, "Verde".to_string())]);
        assert!(matches!(
            conferir_materiais(&outro_nome, &do_arquivo),
            Err(Reserva(_))
        ));
        let igual = BTreeMap::from([(7, "Azul".to_string())]);
        assert!(conferir_materiais(&igual, &do_arquivo).is_ok());
    }

    #[test]
    fn dois_materiais_com_nome_igual_e_imagem_estranha_pedem_reserva() {
        assert!(matches!(
            conferir_nomes_de_imagem_estranha(&[("Madeira", true), ("Madeira", true)]),
            Err(Reserva("material com nome repetido"))
        ));
        assert!(
            conferir_nomes_de_imagem_estranha(&[("Madeira", true), ("Madeira", false)]).is_ok()
        );
        assert!(conferir_nomes_de_imagem_estranha(&[("Madeira", true), ("Vidro", true)]).is_ok());
        assert!(conferir_nomes_de_imagem_estranha(&[("", false), ("", false)]).is_ok());
    }

    #[test]
    fn nomes_de_material_com_tinta_pedem_nome_unico_e_nao_vazio() {
        // Com imagem: nome repetido ou vazio → reserva. Sem imagem, nome repetido não importa aqui.
        assert!(matches!(
            conferir_nomes_de_tinta(&[("Madeira", true), ("Madeira", false)]),
            Err(Reserva("material com nome repetido"))
        ));
        assert!(matches!(
            conferir_nomes_de_tinta(&[("", true)]),
            Err(Reserva("material com nome repetido"))
        ));
        assert!(conferir_nomes_de_tinta(&[("Madeira", true), ("Vidro", false)]).is_ok());
        assert!(conferir_nomes_de_tinta(&[("Madeira", false), ("Madeira", false)]).is_ok());
    }

    #[test]
    fn definicao_sem_face_nao_tem_geometria() {
        let opcoes = VffCreateOptions {
            guid_seed: Some(1),
            save_time: Some(1_700_000_000),
            definition_time: Some(1_700_000_000),
            ..Default::default()
        };
        let mut b = create_vff(opcoes).expect("criar o gerador de .skp");
        let quadrado = [
            [0.0, 0.0, 0.0],
            [10.0, 0.0, 0.0],
            [10.0, 10.0, 0.0],
            [0.0, 10.0, 0.0],
        ];
        let handle_folha = {
            let mut f = b
                .add_component_definition("Folha", &DefinitionOptions::default())
                .expect("definição Folha");
            f.add_face(&quadrado, &FaceOptions::default())
                .expect("face de Folha");
            f.close().expect("fechar Folha")
        };
        let handle_pai = {
            let mut p = b
                .add_component_definition("Pai", &DefinitionOptions::default())
                .expect("definição Pai");
            for x in [1000.0, 2000.0] {
                p.add_instance(
                    &handle_folha,
                    &InstanceOptions {
                        translation: [x, 0.0, 0.0],
                        ..Default::default()
                    },
                )
                .expect("Folha dentro de Pai");
            }
            p.close().expect("fechar Pai")
        };
        b.add_instance(&handle_pai, &InstanceOptions::default())
            .expect("Pai na raiz");
        let original = b.to_bytes().expect("gerar os bytes");

        let o = ParseOptions::default();
        let e = enxugar(&original, &o).expect("o arquivo de teste deve passar pelo enxugamento");
        let leve = primeira_passada(&e, &o).expect("a primeira passada");
        let completo = full_parse(&original, &o).expect("ler o original");
        let id_de = |nome: &str| {
            completo
                .definitions
                .iter()
                .find(|(_, d)| d.name == nome)
                .map(|(id, _)| *id)
                .expect("definição pelo nome")
        };
        let folha = id_de("Folha");
        let pai = id_de("Pai");

        assert!(leve.tem_geometria.contains(&folha));
        assert!(!leve.tem_geometria.contains(&pai));
        assert_eq!(leve.cru.definitions[&pai].builder.instances.len(), 2);
    }

    #[test]
    fn progresso_da_varredura_termina_uma_vez_e_por_ultimo() {
        // Cinco definições: primeira passada de 1 a 5 e segunda de 6 a 10, de 2n = 10.
        let eventos = progresso_da_varredura(&gerar_vff(5, 50, &[]));
        assert_eq!(eventos.iter().filter(|(c, t)| c == t).count(), 1);
        assert_eq!(eventos.last(), Some(&(10, 10)));
    }

    #[test]
    fn sem_definicoes_o_progresso_termina_em_um() {
        let eventos = progresso_da_varredura(&gerar_vff(0, 0, &[]));
        assert_eq!(eventos.iter().filter(|(c, t)| c == t).count(), 1);
        assert_eq!(eventos.last(), Some(&(1, 1)));
    }

    #[test]
    fn panico_no_progresso_da_segunda_passada_atravessa() {
        let original = gerar_vff(5, 50, &[]);
        let o = ParseOptions {
            progress: Some(Arc::new(|p: &ParseProgress| {
                if p.stage == ParseStage::TlvWalk && p.current == 7 {
                    panic!("cancelado no meio da segunda passada");
                }
            })),
            ..Default::default()
        };
        let resultado =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| ler_em_pecas(&original, &o)));
        assert!(resultado.is_err());
    }

    #[test]
    fn cancelamento_de_dentro_da_openskp_atravessa() {
        // O primeiro BuildScene que chega antes de qualquer TlvWalk de fora com current >= 1 é a varredura de
        // dentro da OpenSKP (a primeira passada de fora só relata depois de ler a primeira definição).
        let original = gerar_vff(20, 500, &[]);
        let passou_da_primeira = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let vigia = Arc::clone(&passou_da_primeira);
        let o = ParseOptions {
            progress: Some(Arc::new(move |p: &ParseProgress| {
                if p.stage == ParseStage::TlvWalk && p.current >= 1 {
                    vigia.store(true, std::sync::atomic::Ordering::SeqCst);
                } else if p.stage == ParseStage::BuildScene
                    && !vigia.load(std::sync::atomic::Ordering::SeqCst)
                {
                    panic!("cancelado dentro da OpenSKP");
                }
            })),
            ..Default::default()
        };
        let resultado =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| ler_em_pecas(&original, &o)));
        let carga = resultado.expect_err("o panic de dentro da OpenSKP tem de atravessar");
        assert_eq!(
            carga.downcast_ref::<&str>().copied(),
            Some("cancelado dentro da OpenSKP")
        );
    }
}
