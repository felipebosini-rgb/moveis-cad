use super::*;

/// Uma imagem PNG de `l x a` pixels com a cor de cada um dada por `cor(x, y)`.
fn png(l: u32, a: u32, cor: impl Fn(u32, u32) -> [u8; 3]) -> Vec<u8> {
    let mut img = image::RgbaImage::new(l, a);
    for (x, y, p) in img.enumerate_pixels_mut() {
        let c = cor(x, y);
        *p = image::Rgba([c[0], c[1], c[2], 255]);
    }
    let mut bytes = std::io::Cursor::new(Vec::new());
    img.write_to(&mut bytes, image::ImageFormat::Png).unwrap();
    bytes.into_inner()
}

/// Um material sem cor cadastrada, com a foto `recurso` (se houver) e o nome dado.
fn material(nome: &str, cor: Option<[u8; 3]>, recurso: Option<Id<Recurso>>) -> Material {
    Material {
        nome: nome.into(),
        codigo: "M".into(),
        revisao: 1,
        codigos_externos: Default::default(),
        tipo: TipoMaterial::Outro,
        cor,
        textura: recurso,
        aparencia: None,
    }
}

/// Os bytes de uma foto no catálogo, para o recurso dado.
fn catalogo(recurso: Id<Recurso>, bytes: Vec<u8>) -> ImagensDoCatalogo {
    let mut imagens = ImagensDoCatalogo::new();
    imagens.insert(recurso, Arc::from(bytes));
    imagens
}

#[test]
fn a_cor_cadastrada_vence_a_foto() {
    let recurso = Id::novo();
    let m = material("Mármore", Some([60, 120, 190]), Some(recurso));
    let imagens = catalogo(recurso, png(4, 4, |_, _| [240, 240, 240]));
    let cor = cor_na_cena(Some(&m), &imagens, &mut ChavesDasTexturas::new());
    assert_eq!(cor, [60, 120, 190, 255]);
}

#[test]
fn mármore_claro_da_a_cor_da_foto_e_nao_a_do_nome() {
    let recurso = Id::novo();
    let m = material("Mármore", None, Some(recurso));
    let imagens = catalogo(recurso, png(4, 4, |_, _| [200, 200, 200]));
    let cor = cor_na_cena(Some(&m), &imagens, &mut ChavesDasTexturas::new());
    // A média em luz linear de um cinza de 200 volta para 200 (± 1 de arredondamento).
    for c in &cor[..3] {
        assert!((i32::from(*c) - 200).abs() <= 1, "cor {cor:?}");
    }
    assert_eq!(cor[3], 255);
    // O nome "Mármore" daria um tom quente de pedra, não cinza.
    assert_ne!(cor, cor_do_material(Some(&material("Mármore", None, None))));
}

#[test]
fn xadrez_preto_e_branco_da_188_e_nao_128() {
    // A média em luz linear de preto e branco é 0,5 linear, que em sRGB é 188 (a média dos bytes daria 128).
    let recurso = Id::novo();
    let m = material("Xadrez", None, Some(recurso));
    let imagens = catalogo(
        recurso,
        png(2, 2, |x, y| {
            if (x + y) % 2 == 0 {
                [0, 0, 0]
            } else {
                [255, 255, 255]
            }
        }),
    );
    let cor = cor_na_cena(Some(&m), &imagens, &mut ChavesDasTexturas::new());
    assert_eq!(cor, [188, 188, 188, 255]);
}

#[test]
fn foto_ilegivel_e_foto_ausente_caem_na_cor_do_nome() {
    let recurso = Id::novo();
    let m = material("Mármore", None, Some(recurso));
    let de_nome = cor_do_material(Some(&m));
    let ruim = catalogo(recurso, b"lixo".to_vec());
    assert_eq!(
        cor_na_cena(Some(&m), &ruim, &mut ChavesDasTexturas::new()),
        de_nome
    );
    let ausente = ImagensDoCatalogo::new();
    assert_eq!(
        cor_na_cena(Some(&m), &ausente, &mut ChavesDasTexturas::new()),
        de_nome
    );
}

#[test]
fn sem_material_e_a_cor_padrao_da_chapa() {
    let imagens = ImagensDoCatalogo::new();
    assert_eq!(
        cor_na_cena(None, &imagens, &mut ChavesDasTexturas::new()),
        COR_PADRAO_CHAPA
    );
}

/// A foto de teste é cinza 200: a média em luz linear volta para 200 (±1).
const FOTO: [u8; 3] = [200, 200, 200];

/// Cada canal de `cor` a até 1 de `esperada`, e alfa 255.
fn perto(cor: [u8; 4], esperada: [u8; 3]) -> bool {
    cor[3] == 255 && (0..3).all(|i| (i32::from(cor[i]) - i32::from(esperada[i])).abs() <= 1)
}

/// Um projeto com um nível de piso (cota 0), um ambiente nele, a foto `recurso` no projeto e o
/// material "Mármore" sem cor, com essa foto. Devolve o projeto, o material, a foto, o ambiente e
/// o nível.
fn projeto_com() -> (
    Projeto,
    Id<Material>,
    Id<Recurso>,
    Id<modelo::Ambiente>,
    Id<modelo::Nivel>,
) {
    let mut p = Projeto::novo("cor da foto");
    let ((mat, recurso, ambiente, nivel), _) = p
        .transacao("Montar", |tx| {
            let recurso = tx.inserir(modelo::Recurso {
                hash: "ab".repeat(32),
                extensao: "png".into(),
                nome_original: "marmore.png".into(),
            });
            let nivel = tx.inserir(modelo::Nivel {
                nome: "Piso".into(),
                elevacao: 0.0,
                pe_direito: 2800.0,
                ordem: 0,
                etiquetas: vec![],
            });
            // Do tipo chapa: a chapa e a bancada só aceitam material de chapa.
            let mat = tx.inserir(modelo::Material {
                nome: "Mármore".into(),
                codigo: "M".into(),
                revisao: 1,
                codigos_externos: Default::default(),
                tipo: modelo::TipoMaterial::Chapa {
                    espessura: modelo::Medida::de_decimos(180),
                    comprimento: modelo::Medida::de_decimos(27500),
                    largura: modelo::Medida::de_decimos(18500),
                    tem_veio: false,
                    refilo: modelo::Medida::ZERO,
                },
                cor: None,
                textura: Some(recurso),
                aparencia: None,
            });
            let ambiente = tx.inserir(modelo::Ambiente {
                nome: "Sala".into(),
                pe_direito: 2800.0,
                ordem: 0,
                nivel: Some(nivel),
                etiquetas: vec![],
                codigo: 1,
            });
            Ok((mat, recurso, ambiente, nivel))
        })
        .expect("montar");
    (p, mat, recurso, ambiente, nivel)
}

/// Um móvel "Balcão" no `ambiente`, com uma chapa de 800 x 500 x 18 mm do material `mat`. Com
/// `bancada`, a bancada de 40 mm do mesmo material (como em `projeto_com_movel`).
fn com_movel(
    p: &mut Projeto,
    ambiente: Id<modelo::Ambiente>,
    mat: Id<Material>,
    bancada: bool,
) -> (Id<modelo::Movel>, Id<modelo::Chapa>) {
    let mm = |v: i32| modelo::Medida::de_decimos(v * 10);
    let ((movel, chapa), _) = p
        .transacao("móvel", |tx| {
            let movel = tx.inserir(modelo::Movel {
                ambiente,
                nome: "Balcão".into(),
                posicao: modelo::Transformacao::identidade(),
                receita: None,
                ajustes: vec![],
                encostado_em: None,
                etiquetas: vec![],
                numero: 0,
                proximo_numero_peca: 0,
                bancada: bancada.then_some(modelo::BancadaVisual {
                    material: mat,
                    espessura_mm: 40.0,
                    avanco_frontal_mm: 0.0,
                }),
            });
            let chapa = tx.inserir(modelo::Chapa {
                movel,
                nome: None,
                origem: modelo::Origem::Manual,
                papel: modelo::Papel::Outro("Teste".into()),
                comprimento: mm(800),
                largura: mm(500),
                espessura: mm(18),
                material: mat,
                veio: modelo::Veio::Indiferente,
                fitas: modelo::Fitas::default(),
                usinagens: vec![],
                posicao: modelo::Transformacao::identidade(),
                etiquetas: vec![],
                numero: 0,
            });
            Ok((movel, chapa))
        })
        .expect("móvel");
    (movel, chapa)
}

/// Monta a cena de `p` com as imagens e os modelos livres dados.
fn montar(p: &Projeto, imagens: &ImagensDoCatalogo, modelos: &MalhasDoModeloLivre) -> CenaVista {
    CenaVista::montar_com_cache(
        p,
        &CenasImportadas::new(),
        imagens,
        modelos,
        &mut ChavesDasTexturas::new(),
    )
}

/// Confere o objeto `refer` da cena. Com a foto do material `recurso`, cada triângulo (fora
/// `ignora`) e a aparência dele estão na cor da foto. Sem a foto, a cor é a do nome do material.
fn confere_objeto(
    p: &Projeto,
    mat: Id<Material>,
    recurso: Id<Recurso>,
    modelos: &MalhasDoModeloLivre,
    refer: ReferenciaObjeto,
    ignora: &[[u8; 4]],
) {
    let nome = cor_do_material(p.obter(mat));
    let mut imagens = ImagensDoCatalogo::new();
    imagens.insert(recurso, Arc::from(png(4, 4, |_, _| FOTO)));
    let com = montar(p, &imagens, modelos);
    let objeto = com
        .objetos
        .iter()
        .find(|o| o.referencia == refer)
        .expect("objeto na cena");
    let mut conferidos = 0;
    for (i, cor) in objeto.malha.cores.iter().enumerate() {
        if ignora.contains(cor) {
            continue;
        }
        assert!(perto(*cor, FOTO), "triângulo {i} com {cor:?}");
        let ap = com
            .aparencia(objeto.malha.aparencias[i])
            .expect("aparência do triângulo");
        assert!(perto(ap.cor_base, FOTO), "aparência {:?}", ap.cor_base);
        conferidos += 1;
    }
    assert!(conferidos > 0, "nenhum triângulo conferido");

    let sem = montar(p, &ImagensDoCatalogo::new(), modelos);
    let objeto = sem
        .objetos
        .iter()
        .find(|o| o.referencia == refer)
        .expect("objeto na cena sem foto");
    for (i, cor) in objeto.malha.cores.iter().enumerate() {
        if ignora.contains(cor) {
            continue;
        }
        assert_eq!(*cor, nome, "triângulo {i} sem a foto");
    }
}

#[test]
fn chapa_de_movel_com_material_sem_cor_mostra_a_cor_da_foto() {
    let (mut p, mat, recurso, ambiente, _) = projeto_com();
    let (movel, chapa) = com_movel(&mut p, ambiente, mat, false);
    confere_objeto(
        &p,
        mat,
        recurso,
        &MalhasDoModeloLivre::new(),
        ReferenciaObjeto::Chapa { chapa, movel },
        &[],
    );
}

#[test]
fn bancada_com_material_sem_cor_mostra_a_cor_da_foto() {
    let (mut p, mat, recurso, ambiente, _) = projeto_com();
    let (movel, _) = com_movel(&mut p, ambiente, mat, true);
    confere_objeto(
        &p,
        mat,
        recurso,
        &MalhasDoModeloLivre::new(),
        ReferenciaObjeto::Bancada { movel },
        &[],
    );
}

#[test]
fn face_de_parede_com_material_sem_cor_mostra_a_cor_da_foto() {
    let (mut p, mat, recurso, ambiente, _) = projeto_com();
    let (parede, _) = p
        .transacao("parede", |tx| {
            Ok(tx.inserir(modelo::Parede {
                ambiente,
                nivel: None,
                inicio: modelo::PontoPlanta { x: 0.0, y: 0.0 },
                fim: modelo::PontoPlanta { x: 3000.0, y: 0.0 },
                espessura: 150.0,
                altura: 2800.0,
                lado_referencia: modelo::LadoReferencia::Esquerdo,
                fase: modelo::Fase::Existente,
                etiquetas: vec![],
                material_face_esquerda: Some(mat),
                material_face_direita: Some(mat),
            }))
        })
        .expect("parede");
    // O miolo da parede segue com a cor padrão; as duas faces, com o material, levam a foto.
    confere_objeto(
        &p,
        mat,
        recurso,
        &MalhasDoModeloLivre::new(),
        ReferenciaObjeto::Parede { parede },
        &[COR_PADRAO_PAREDE],
    );
}

#[test]
fn pilar_com_material_sem_cor_mostra_a_cor_da_foto() {
    let (mut p, mat, recurso, _, nivel) = projeto_com();
    let (pilar, _) = p
        .transacao("pilar", |tx| {
            Ok(tx.inserir(modelo::Pilar {
                nome: "Pilar".into(),
                nivel,
                ambiente: None,
                material: Some(mat),
                perfil: modelo::PerfilPilar::Retangular {
                    centro: modelo::PontoPlanta { x: 0.0, y: 0.0 },
                    largura: 200.0,
                    profundidade: 200.0,
                    angulo_graus: 0.0,
                },
                elevacao_base: 0.0,
                altura: 2800.0,
                fase: modelo::Fase::default(),
                etiquetas: Vec::new(),
            }))
        })
        .expect("pilar");
    confere_objeto(
        &p,
        mat,
        recurso,
        &MalhasDoModeloLivre::new(),
        ReferenciaObjeto::Pilar { pilar },
        &[],
    );
}

#[test]
fn face_pintada_de_modelo_livre_com_material_sem_cor_mostra_a_cor_da_foto() {
    let (mut p, mat, recurso, ambiente, _) = projeto_com();
    let (objeto, _) = p
        .transacao("modelo livre", |tx| {
            Ok(tx.inserir(modelo::ObjetoLivre {
                ambiente,
                nome: "Tampo".into(),
                posicao: modelo::Transformacao::identidade(),
                geometria: modelo::GeometriaLivre::vazia(),
                etiquetas: Vec::new(),
            }))
        })
        .expect("objeto");
    // Um triângulo de 600 mm, pintado com o material do projeto (a reserva é madeira).
    let malha = MalhaDoModeloLivre {
        malha: MalhaMundo {
            posicoes: vec![[0.0, 0.0, 0.0], [600.0, 0.0, 0.0], [0.0, 600.0, 0.0]],
            triangulos: vec![[0, 1, 2]],
            cores: vec![[200, 100, 50, 255]],
            aparencias: vec![1],
            uvs: Vec::new(),
            arestas: vec![[0, 1]],
        },
        aparencias: vec![Aparencia::opaca("Madeira", [200, 100, 50], 0.5, 0.0)],
        do_projeto: vec![Some(mat)],
        soltas: Vec::new(),
    };
    let modelos = BTreeMap::from([(objeto, Arc::new(malha))]);
    confere_objeto(
        &p,
        mat,
        recurso,
        &modelos,
        ReferenciaObjeto::ModeloLivre { objeto },
        &[],
    );
}

/// Porta com material no detalhe (sem cor, com foto): a folha e o marco saem com a cor da foto. O
/// vidro e o metal (ferragens) têm cor própria e ficam de fora da conta.
#[test]
fn esquadria_com_material_sem_cor_mostra_a_cor_da_foto() {
    let (mut p, mat, recurso, ambiente, _) = projeto_com();
    let abertura = p
        .transacao("porta", |tx| {
            let parede = tx.inserir(modelo::Parede {
                ambiente,
                nivel: None,
                inicio: modelo::PontoPlanta { x: 0.0, y: 0.0 },
                fim: modelo::PontoPlanta { x: 3000.0, y: 0.0 },
                espessura: 150.0,
                altura: 2800.0,
                lado_referencia: modelo::LadoReferencia::Esquerdo,
                fase: modelo::Fase::Existente,
                etiquetas: vec![],
                material_face_esquerda: None,
                material_face_direita: None,
            });
            Ok(tx.inserir(modelo::Abertura {
                parede,
                tipo: modelo::TipoAbertura::Porta,
                posicao: 500.0,
                largura: 800.0,
                altura: 2100.0,
                peitoril: 0.0,
                sentido: Some(modelo::SentidoAbertura {
                    dobradica: modelo::LadoPorta::Esquerda,
                    abre_para_referencia: true,
                }),
                detalhe: Some(modelo::DetalheDaEsquadria {
                    folha: modelo::TipoDeFolha::Giro,
                    folhas: 1,
                    material: Some(mat),
                    acabamento: String::new(),
                    codigo: None,
                }),
                fase: modelo::Fase::Existente,
                etiquetas: vec![],
            }))
        })
        .expect("porta")
        .0;
    let metal = [COR_METAL[0], COR_METAL[1], COR_METAL[2], 255];
    confere_objeto(
        &p,
        mat,
        recurso,
        &MalhasDoModeloLivre::new(),
        ReferenciaObjeto::Abertura { abertura },
        &[[204, 226, 235, 255], metal],
    );
}

/// Materiais para o preparo: cor cadastrada, sem foto, foto ausente, foto ilegível, seis cinzas
/// distintas e um material que repete a primeira cinza (mesmos bytes, outro material).
/// Material e cinza da foto (`None` se o material não tem cinza de teste).
type Achado = (Id<Material>, Option<u8>);

fn projeto_de_fotos() -> (Projeto, Vec<Achado>, ImagensDoCatalogo) {
    let cinzas: [u8; 6] = [30, 80, 130, 180, 220, 250];
    let mut p = Projeto::novo("preparo");
    let (recursos, _) = p
        .transacao("fotos", |tx| {
            let mut r = Vec::new();
            for i in 0..8u8 {
                r.push(tx.inserir(modelo::Recurso {
                    hash: format!("{i:02}").repeat(32),
                    extensao: "png".into(),
                    nome_original: format!("foto{i}.png"),
                }));
            }
            Ok(r)
        })
        .expect("fotos");
    let mut imagens = ImagensDoCatalogo::new();
    for (i, &g) in cinzas.iter().enumerate() {
        imagens.insert(recursos[i], Arc::from(png(4, 4, |_, _| [g, g, g])));
    }
    // recursos[6] tem bytes que não são imagem; recursos[7] fica fora de `imagens`.
    imagens.insert(recursos[6], Arc::from(b"isto nao e uma imagem".to_vec()));
    let (ids, _) = p
        .transacao("materiais", |tx| {
            let sem_cinza = [
                (
                    tx.inserir(material("Cadastrado", Some([10, 20, 30]), None)),
                    None,
                ),
                (tx.inserir(material("Sem foto", None, None)), None),
                (
                    tx.inserir(material("Foto ausente", None, Some(recursos[7]))),
                    None,
                ),
                (
                    tx.inserir(material("Ilegivel", None, Some(recursos[6]))),
                    None,
                ),
                (
                    tx.inserir(material("Repete", None, Some(recursos[0]))),
                    None,
                ),
            ];
            let mut ids: Vec<Achado> = sem_cinza.into_iter().collect();
            for (i, &g) in cinzas.iter().enumerate() {
                ids.push((
                    tx.inserir(material("Cinza", None, Some(recursos[i]))),
                    Some(g),
                ));
            }
            Ok(ids)
        })
        .expect("materiais");
    (p, ids, imagens)
}

/// O preparo pega uma foto por conteúdo: seis cinzas e a ilegível (sete), sem a cadastrada, a sem
/// foto, a ausente e a repetida.
#[test]
fn texturas_sem_cor_sao_uma_por_conteudo_e_so_das_fotos_sem_cor() {
    let (p, _, imagens) = projeto_de_fotos();
    let texturas = texturas_sem_cor(&p, &imagens, &mut ChavesDasTexturas::new());
    assert_eq!(texturas.len(), 7, "seis cinzas e a ilegível");
}

/// O preparo não entra em pânico com foto ilegível ou ausente, e cada cinza sai com a sua cor (±1),
/// como a montagem vai buscar depois.
#[test]
fn preparo_das_fotos_deixa_cada_cinza_com_a_sua_cor() {
    let (p, ids, imagens) = projeto_de_fotos();
    let mut chaves = ChavesDasTexturas::new();
    preparar_cores_das_fotos(&p, &imagens, &mut chaves);
    preparar_cores_das_fotos(&p, &ImagensDoCatalogo::new(), &mut ChavesDasTexturas::new());
    for (id, g) in ids {
        let m = p.obter(id).expect("material");
        let Some(g) = g else {
            continue;
        };
        let cor = cor_na_cena(Some(m), &imagens, &mut chaves);
        for canal in 0..3 {
            assert!(
                (cor[canal] as i32 - g as i32).abs() <= 1,
                "{} canal {canal}: {cor:?} contra cinza {g}",
                m.nome
            );
        }
    }
}
