use super::*;
use importador::recursos::RecursosEmMemoria;
use importador::{Formato, Opcoes, ler_bytes};
use modelo::{Ambiente, Recurso};

/// Um quadrado de 600 x 400 mm com material "Madeira" (cor 0,5 / 0,25 / 0,125) e imagem
/// `madeira.jpg`. O `vt` do vértice de baixo é 0,2: com `v` invertido, a cena guarda 0,8.
const OBJ_TEXTURIZADO: &str = "mtllib m.mtl\nusemtl Madeira\n\
        v 0 0 0\nv 600 0 0\nv 600 400 0\nv 0 400 0\n\
        vt 0 0.2\nvt 1 0.2\nvt 1 1\nvt 0 1\n\
        f 1/1 2/2 3/3\nf 1/1 3/3 4/4\n";
const MTL_TEXTURIZADO: &str = "newmtl Madeira\nKd 0.5 0.25 0.125\nmap_Kd madeira.jpg\n";
/// Assinatura de JPEG: o importador só confere o formato; o desenho é que decodifica.
const JPEG: &[u8] = b"\xFF\xD8\xFF\xE0imagem de teste";

fn importada(com_imagem: bool) -> CenaImportada {
    let mut recursos = RecursosEmMemoria::novo().com("m.mtl", MTL_TEXTURIZADO);
    if com_imagem {
        recursos = recursos.com("madeira.jpg", JPEG);
    }
    ler_bytes(
        Formato::Obj,
        OBJ_TEXTURIZADO.as_bytes(),
        &recursos,
        &Opcoes::default(),
    )
    .unwrap()
}

/// Um projeto com `quantas` decorações do mesmo recurso (sem mm próprio: a cena do arquivo).
fn projeto_com_decoracoes(quantas: usize) -> (Projeto, Vec<Id<ObjetoMalha>>, Id<Recurso>) {
    let mut projeto = Projeto::novo("p");
    let (ids, recurso) = projeto
        .transacao("decoracoes", |tx| {
            let recurso = tx.inserir(Recurso {
                hash: "h".into(),
                extensao: "obj".into(),
                nome_original: "madeira.obj".into(),
            });
            let ambiente = tx.inserir(Ambiente {
                codigo: 0,
                nome: "A".into(),
                pe_direito: 2700.0,
                ordem: 0,
                nivel: None,
                etiquetas: vec![],
            });
            let ids: Vec<Id<ObjetoMalha>> = (0..quantas)
                .map(|i| {
                    tx.inserir(ObjetoMalha {
                        credito: None,
                        parametrico: None,
                        ambiente,
                        recurso,
                        nome: format!("cópia {i}"),
                        posicao: Transformacao::identidade(),
                        dicas: None,
                        etiquetas: vec![],
                        partes_ocultas: vec![],
                        mm_por_unidade: None,
                        impressoes_das_partes: vec![],
                        quarentena: None,
                        partes_em_quarentena: Vec::new(),
                        impressoes_das_partes_em_quarentena: Vec::new(),
                        liberado_pela_pessoa: false,
                        recurso_original: None,
                        arquivo_original: None,
                        laudo: None,
                    })
                })
                .collect();
            Ok((ids, recurso))
        })
        .unwrap()
        .0;
    (projeto, ids, recurso)
}

fn cenas_com(recurso: Id<Recurso>, importada: CenaImportada) -> CenasImportadas {
    let mut cenas = CenasImportadas::new();
    cenas.insert(ChaveCena::nova(recurso, None), Arc::new(importada));
    cenas
}

#[test]
fn decoracao_com_imagem_vira_aparencia_com_textura_e_uv_normalizado() {
    let (projeto, _, recurso) = projeto_com_decoracoes(1);
    let cenas = cenas_com(recurso, importada(true));
    let cena = CenaVista::montar(&projeto, &cenas);
    assert_eq!(cena.objetos.len(), 1);
    assert_eq!(cena.texturas.len(), 1, "uma imagem, uma textura");
    assert_eq!(cena.texturas[0].tamanho_mm, [1.0, 1.0]);
    let malha = &cena.objetos[0].malha;
    assert_eq!(malha.uvs.len(), malha.triangulos.len());
    for i in 0..malha.triangulos.len() {
        let a = cena.aparencia(malha.aparencia_do_triangulo(i)).unwrap();
        assert_eq!(a.textura_cor, Some(0), "triângulo {i}");
    }
    // Normalizado: cada canto entre 0 e 1, e o `v` de baixo (0,2 no arquivo) virou 0,8.
    let cantos: Vec<[f32; 2]> = malha.uvs.iter().flatten().copied().collect();
    assert!(
        cantos
            .iter()
            .all(|uv| (0.0..=1.0).contains(&uv[0]) && (0.0..=1.0).contains(&uv[1]))
    );
    assert!(
        cantos
            .iter()
            .any(|uv| (uv[0] - 0.0).abs() < 1e-6 && (uv[1] - 0.8).abs() < 1e-6)
    );
    // O `vt 1 1` (canto de cima à direita) vira (1, 0).
    assert!(
        cantos
            .iter()
            .any(|uv| (uv[0] - 1.0).abs() < 1e-6 && (uv[1] - 0.0).abs() < 1e-6)
    );
}

#[test]
fn duas_copias_da_mesma_imagem_usam_uma_textura() {
    let (projeto, _, recurso) = projeto_com_decoracoes(2);
    let cenas = cenas_com(recurso, importada(true));
    let cena = CenaVista::montar(&projeto, &cenas);
    assert_eq!(cena.objetos.len(), 2);
    assert_eq!(cena.texturas.len(), 1, "as cópias dividem a imagem");
    for objeto in &cena.objetos {
        let a = cena
            .aparencia(objeto.malha.aparencia_do_triangulo(0))
            .unwrap();
        assert_eq!(a.textura_cor, Some(0));
    }
}

#[test]
fn a_lista_de_uv_so_existe_com_textura_e_fica_alinhada_aos_triangulos() {
    let tri = |x: f64| [[x, 0.0, 0.0], [x + 1.0, 0.0, 0.0], [x, 1.0, 0.0]];
    let uv = [[0.1, 0.2], [0.3, 0.4], [0.5, 0.6]];
    let sem = MalhaMundo::de_sopa_com_uvs([
        (tri(0.0), [1, 2, 3, 255], 0, None),
        (tri(10.0), [1, 2, 3, 255], 0, None),
    ]);
    assert!(sem.uvs.is_empty(), "sem textura, nenhuma lista de UV");
    // O do meio é o único texturizado: os outros dois levam zeros, na ordem dos triângulos.
    let com = MalhaMundo::de_sopa_com_uvs([
        (tri(0.0), [1, 2, 3, 255], 0, None),
        (tri(10.0), [1, 2, 3, 255], 0, Some(uv)),
        (tri(20.0), [1, 2, 3, 255], 0, None),
    ]);
    assert_eq!(com.uvs.len(), com.triangulos.len());
    assert_eq!(com.uvs[0], [[0.0; 2]; 3]);
    assert_eq!(com.uvs[1], uv);
    assert_eq!(com.uvs[2], [[0.0; 2]; 3]);
}

/// A chave (FNV) da imagem da primeira textura da cena.
fn chave_da_primeira_textura(cena: &CenaVista) -> u64 {
    match &cena.texturas[0].fonte {
        crate::realista::texturas::FonteTextura::Imagem(i) => i.chave,
        outra => panic!("textura que não é foto: {outra:?}"),
    }
}

#[test]
fn a_chave_da_imagem_nao_se_recalcula_entre_montagens() {
    let (projeto, _, recurso) = projeto_com_decoracoes(1);
    let mut chaves = ChavesDasTexturas::new();
    let cenas = cenas_com(recurso, importada(true));
    let primeira = CenaVista::montar_com_cache(
        &projeto,
        &cenas,
        &ImagensDoCatalogo::new(),
        &MalhasDoModeloLivre::new(),
        &mut chaves,
    );
    assert_eq!(chave_da_primeira_textura(&primeira), fnv1a64(JPEG));
    // Um valor sentinela no lugar da chave: a segunda montagem com a mesma imagem tem de usá-lo,
    // ou seja, não recalcula o FNV dos bytes.
    for (_, k) in chaves.values_mut() {
        *k = 42;
    }
    let segunda = CenaVista::montar_com_cache(
        &projeto,
        &cenas,
        &ImagensDoCatalogo::new(),
        &MalhasDoModeloLivre::new(),
        &mut chaves,
    );
    assert_eq!(chave_da_primeira_textura(&segunda), 42);
    // Outra imagem (outro `Arc`, mesmo recurso): a chave é refeita.
    let trocada = cenas_com(recurso, importada(true));
    let terceira = CenaVista::montar_com_cache(
        &projeto,
        &trocada,
        &ImagensDoCatalogo::new(),
        &MalhasDoModeloLivre::new(),
        &mut chaves,
    );
    assert_eq!(chave_da_primeira_textura(&terceira), fnv1a64(JPEG));
}

#[test]
fn imagem_que_falta_fica_so_com_a_cor_do_material() {
    let (projeto, _, recurso) = projeto_com_decoracoes(1);
    let cenas = cenas_com(recurso, importada(false));
    let cena = CenaVista::montar(&projeto, &cenas);
    assert!(cena.texturas.is_empty());
    let malha = &cena.objetos[0].malha;
    assert!(malha.uvs.is_empty(), "sem textura, a malha não carrega UV");
    let a = cena.aparencia(malha.aparencia_do_triangulo(0)).unwrap();
    assert_eq!(a.textura_cor, None);
    // A cor do material (0,5 / 0,25 / 0,125 em sRGB) é a que aparece.
    assert_eq!(a.cor_base, [128, 64, 32, 255]);
}

#[test]
fn uv_sem_veio_mantem_textura_na_vista() {
    let (projeto, _, recurso) = projeto_com_decoracoes(1);
    let mut imp = importada(true);
    for malha in &mut imp.malhas {
        for tri in &mut malha.triangulos {
            tri.uv_para_veio = false;
        }
    }
    let cenas = cenas_com(recurso, imp);
    let cena = CenaVista::montar(&projeto, &cenas);
    assert_eq!(cena.texturas.len(), 1);
    let malha = &cena.objetos[0].malha;
    assert_eq!(malha.uvs.len(), malha.triangulos.len());
    let a = cena.aparencia(malha.aparencia_do_triangulo(0)).unwrap();
    assert_eq!(a.textura_cor, Some(0));
}

#[test]
fn cena_monta_pilar_viga_e_laje_com_abertura() {
    use modelo::{Fase, Laje, Nivel, PerfilPilar, Pilar, PontoPlanta, Projeto, Viga};

    let mut projeto = Projeto::novo("Estruturais 3D");
    let ((p1, p2, v1, l1), _) = projeto
        .transacao("estruturais", |tx| {
            let nivel = tx.inserir(Nivel {
                nome: "Térreo".into(),
                elevacao: 100.0,
                pe_direito: 3000.0,
                ordem: 0,
                etiquetas: Vec::new(),
            });
            let p1 = tx.inserir(Pilar {
                nome: "P1".into(),
                nivel,
                ambiente: None,
                material: None,
                perfil: PerfilPilar::Retangular {
                    centro: PontoPlanta::novo(500.0, 500.0),
                    largura: 200.0,
                    profundidade: 300.0,
                    angulo_graus: 0.0,
                },
                elevacao_base: 0.0,
                altura: 3000.0,
                fase: Fase::Existente,
                etiquetas: Vec::new(),
            });
            let p2 = tx.inserir(Pilar {
                nome: "P2".into(),
                nivel,
                ambiente: None,
                material: None,
                perfil: PerfilPilar::Circular {
                    centro: PontoPlanta::novo(2000.0, 500.0),
                    raio: 150.0,
                },
                elevacao_base: 0.0,
                altura: 3000.0,
                fase: Fase::Existente,
                etiquetas: Vec::new(),
            });
            let v1 = tx.inserir(Viga {
                nome: "V1".into(),
                nivel,
                ambiente: None,
                material: None,
                inicio: PontoPlanta::novo(500.0, 500.0),
                fim: PontoPlanta::novo(2000.0, 500.0),
                largura: 200.0,
                altura: 400.0,
                elevacao_base: 2600.0,
                fase: Fase::Existente,
                etiquetas: Vec::new(),
            });
            let l1 = tx.inserir(Laje {
                nome: "L1".into(),
                nivel,
                ambiente: None,
                material: None,
                contorno: vec![
                    PontoPlanta::novo(0.0, 0.0),
                    PontoPlanta::novo(4000.0, 0.0),
                    PontoPlanta::novo(4000.0, 4000.0),
                    PontoPlanta::novo(0.0, 4000.0),
                ],
                aberturas: vec![vec![
                    PontoPlanta::novo(1000.0, 1000.0),
                    PontoPlanta::novo(2000.0, 1000.0),
                    PontoPlanta::novo(2000.0, 2000.0),
                    PontoPlanta::novo(1000.0, 2000.0),
                ]],
                elevacao_topo: 3000.0,
                espessura: 150.0,
                fase: Fase::Existente,
                etiquetas: Vec::new(),
            });
            Ok((p1, p2, v1, l1))
        })
        .expect("transacao");

    let cena = CenaVista::montar(&projeto, &CenasImportadas::new());
    assert_eq!(cena.objetos.len(), 4);
    assert!(cena.id_de(ReferenciaObjeto::Pilar { pilar: p1 }).is_some());
    let obj_p2 = cena
        .objetos
        .iter()
        .find(|o| o.referencia == ReferenciaObjeto::Pilar { pilar: p2 })
        .expect("P2 na cena");
    assert!(obj_p2.malha.triangulos.len() >= 24 * 4);
    let obj_v1 = cena
        .objetos
        .iter()
        .find(|o| o.referencia == ReferenciaObjeto::Viga { viga: v1 })
        .expect("V1 na cena");
    assert!((obj_v1.caixa.min[2] - 2700.0).abs() < 1e-6);
    assert!((obj_v1.caixa.max[2] - 3100.0).abs() < 1e-6);
    let obj_l1 = cena
        .objetos
        .iter()
        .find(|o| o.referencia == ReferenciaObjeto::Laje { laje: l1 })
        .expect("L1 na cena");
    assert!(!obj_l1.malha.triangulos.is_empty());
    assert!((obj_l1.caixa.min[2] - 2950.0).abs() < 1e-6);
    assert!((obj_l1.caixa.max[2] - 3100.0).abs() < 1e-6);
}

#[test]
fn parede_aplica_material_distinto_por_face_no_realista_e_na_maquete() {
    let mut projeto = Projeto::novo("parede-3d");
    let (parede_id, mat_esq, mat_dir, rec_esq, rec_dir) = projeto
        .transacao("parede com dois materiais", |tx| {
            let ambiente = tx.inserir(Ambiente {
                codigo: 1,
                nome: "Sala".into(),
                pe_direito: 2700.0,
                ordem: 1,
                nivel: None,
                etiquetas: vec![],
            });
            let rec_esq = tx.inserir(Recurso {
                hash: "esq".into(),
                extensao: "jpg".into(),
                nome_original: "esq.jpg".into(),
            });
            let rec_dir = tx.inserir(Recurso {
                hash: "dir".into(),
                extensao: "jpg".into(),
                nome_original: "dir.jpg".into(),
            });
            let mat_esq = tx.inserir(Material {
                codigo: "PAR-ESQ".into(),
                nome: "Tijolo Esquerda".into(),
                revisao: 1,
                codigos_externos: Default::default(),
                tipo: TipoMaterial::Outro,
                cor: Some([180, 70, 50]),
                textura: Some(rec_esq),
                aparencia: None,
            });
            let mat_dir = tx.inserir(Material {
                codigo: "PAR-DIR".into(),
                nome: "Cimento Direita".into(),
                revisao: 1,
                codigos_externos: Default::default(),
                tipo: TipoMaterial::Outro,
                cor: Some([60, 120, 190]),
                textura: Some(rec_dir),
                aparencia: None,
            });
            let parede_id = tx.inserir(modelo::Parede {
                ambiente,
                nivel: None,
                inicio: modelo::PontoPlanta { x: 0.0, y: 0.0 },
                fim: modelo::PontoPlanta { x: 3000.0, y: 0.0 },
                espessura: 150.0,
                altura: 2700.0,
                lado_referencia: modelo::LadoReferencia::Esquerdo,
                fase: modelo::Fase::Existente,
                etiquetas: vec![],
                material_face_esquerda: None,
                material_face_direita: None,
            });
            Ok((parede_id, mat_esq, mat_dir, rec_esq, rec_dir))
        })
        .unwrap()
        .0;

    // Mesmo sem material aplicado, a parede entra na cena 3D com aparência padrão para ser selecionável.
    let cena_sem = CenaVista::montar(&projeto, &CenasImportadas::new());
    let obj_sem = cena_sem
        .objetos
        .iter()
        .find(|o| o.referencia == ReferenciaObjeto::Parede { parede: parede_id })
        .expect("parede sem material deve aparecer selecionável na cena 3D");
    assert!(obj_sem.malha.cores.iter().all(|&c| c == COR_PADRAO_PAREDE));

    // Com materiais distintos nas duas faces: Realista (aparencias + texturas) e Maquete (cores).
    projeto
        .transacao("aplica faces", |tx| {
            tx.alterar(parede_id, |pa| {
                pa.material_face_esquerda = Some(mat_esq);
                pa.material_face_direita = Some(mat_dir);
            })
            .map(drop)
        })
        .unwrap();

    let mut imagens = ImagensDoCatalogo::new();
    imagens.insert(rec_esq, Arc::from(JPEG));
    imagens.insert(rec_dir, Arc::from([0xFFu8, 0xD8, 0xFF, 0xDB, 0x01, 0x02]));
    let cena = CenaVista::montar_com_imagens(&projeto, &CenasImportadas::new(), &imagens);
    let obj = cena
        .objetos
        .iter()
        .find(|o| o.referencia == ReferenciaObjeto::Parede { parede: parede_id })
        .expect("parede deve aparecer na cena");
    assert_eq!(obj.malha.triangulos.len(), 12);

    // Maquete: cores distintas por face (triângulos 4..6 = direita, 6..8 = esquerda, 0..4 = bordas).
    assert_eq!(obj.malha.cores[4], [60, 120, 190, 255]);
    assert_eq!(obj.malha.cores[5], [60, 120, 190, 255]);
    assert_eq!(obj.malha.cores[6], [180, 70, 50, 255]);
    assert_eq!(obj.malha.cores[7], [180, 70, 50, 255]);
    assert_eq!(obj.malha.cores[0], COR_PADRAO_PAREDE);

    // Realista: aparências distintas com suas respectivas texturas.
    let ap_dir = cena.aparencia(obj.malha.aparencia_do_triangulo(4)).unwrap();
    let ap_esq = cena.aparencia(obj.malha.aparencia_do_triangulo(6)).unwrap();
    let ap_borda = cena.aparencia(obj.malha.aparencia_do_triangulo(0)).unwrap();
    assert_eq!(ap_dir.cor_base, [60, 120, 190, 255]);
    assert_eq!(ap_esq.cor_base, [180, 70, 50, 255]);
    assert!(ap_dir.textura_cor.is_some());
    assert!(ap_esq.textura_cor.is_some());
    assert_ne!(ap_dir.textura_cor, ap_esq.textura_cor);
    assert_eq!(ap_borda.textura_cor, None);

    // Maquete também atribui um grupo próprio válido para a parede.
    let grupos = crate::maquete::grupos_da_cena(&cena);
    assert_ne!(grupos[obj.id as usize], 0);
}

#[test]
fn bancada_aplica_material_acima_do_movel_no_realista_e_na_maquete() {
    let mut projeto = Projeto::novo("bancada-3d");
    let (movel_id, rec_pedra) = projeto
        .transacao("balcão com bancada", |tx| {
            let ambiente = tx.inserir(Ambiente {
                codigo: 1,
                nome: "Cozinha".into(),
                pe_direito: 2700.0,
                ordem: 1,
                nivel: None,
                etiquetas: vec![],
            });
            let rec_pedra = tx.inserir(Recurso {
                hash: "pedra".into(),
                extensao: "jpg".into(),
                nome_original: "pedra.jpg".into(),
            });
            let mdf = tx.inserir(Material {
                codigo: "MDF-18".into(),
                nome: "MDF Branco".into(),
                revisao: 1,
                codigos_externos: Default::default(),
                tipo: TipoMaterial::Chapa {
                    espessura: Medida::de_mm(18.0).unwrap(),
                    comprimento: Medida::de_mm(2750.0).unwrap(),
                    largura: Medida::de_mm(1850.0).unwrap(),
                    tem_veio: false,
                    refilo: Medida::ZERO,
                },
                cor: Some([240, 240, 235]),
                textura: None,
                aparencia: None,
            });
            let pedra = tx.inserir(Material {
                codigo: "PEDRA".into(),
                nome: "Granito Preto".into(),
                revisao: 1,
                codigos_externos: Default::default(),
                tipo: TipoMaterial::Outro,
                cor: Some([35, 38, 42]),
                textura: Some(rec_pedra),
                aparencia: None,
            });
            let movel_id = tx.inserir(Movel {
                ambiente,
                nome: "Balcão Pia".into(),
                posicao: Transformacao::identidade(),
                encostado_em: None,
                receita: None,
                ajustes: vec![],
                numero: 0,
                proximo_numero_peca: 1,
                bancada: Some(modelo::BancadaVisual {
                    material: pedra,
                    espessura_mm: 40.0,
                    avanco_frontal_mm: 20.0,
                }),
                etiquetas: vec![],
            });
            tx.inserir(Chapa {
                numero: 0,
                movel: movel_id,
                nome: Some("Lateral".into()),
                origem: modelo::Origem::Manual,
                papel: modelo::Papel::Outro("Lateral".into()),
                material: mdf,
                comprimento: Medida::de_mm(800.0).unwrap(),
                largura: Medida::de_mm(550.0).unwrap(),
                espessura: Medida::de_mm(18.0).unwrap(),
                posicao: Transformacao::identidade(),
                fitas: modelo::Fitas::default(),
                veio: Veio::Indiferente,
                usinagens: vec![],
                etiquetas: vec![],
            });
            Ok((movel_id, rec_pedra))
        })
        .unwrap()
        .0;

    let mut imagens = ImagensDoCatalogo::new();
    imagens.insert(rec_pedra, Arc::from(JPEG));
    let cena = CenaVista::montar_com_imagens(&projeto, &CenasImportadas::new(), &imagens);
    let obj_chapa = cena
        .objetos
        .iter()
        .find(
            |o| matches!(o.referencia, ReferenciaObjeto::Chapa { movel, .. } if movel == movel_id),
        )
        .expect("chapa do móvel");
    let obj = cena
        .objetos
        .iter()
        .find(|o| o.referencia == ReferenciaObjeto::Bancada { movel: movel_id })
        .expect("bancada deve aparecer na cena");
    let caixa = obj.malha.caixa();
    // A chapa tem espessura 18 mm (Z de 0 a 18), então a bancada de 40 mm vai de Z=18 a Z=58.
    assert!(
        (caixa.min[2] - 18.0).abs() < 1e-3,
        "min Z = {}",
        caixa.min[2]
    );
    assert!(
        (caixa.max[2] - 58.0).abs() < 1e-3,
        "max Z = {}",
        caixa.max[2]
    );

    // Maquete: cor da pedra em todos os triângulos.
    assert!(obj.malha.cores.iter().all(|&c| c == [35, 38, 42, 255]));
    // Realista: aparência da pedra com textura.
    let ap = cena.aparencia(obj.malha.aparencia_do_triangulo(0)).unwrap();
    assert_eq!(ap.cor_base, [35, 38, 42, 255]);
    assert!(ap.textura_cor.is_some());

    // Maquete agrupa a bancada no mesmo grupo do móvel.
    let grupos = crate::maquete::grupos_da_cena(&cena);
    assert_ne!(grupos[obj.id as usize], 0);
    assert_eq!(grupos[obj.id as usize], grupos[obj_chapa.id as usize]);
}

#[test]
fn bancada_de_movel_em_l_tem_uma_placa_por_trecho_e_nao_cobre_o_vazio() {
    let mut projeto = Projeto::novo("bancada-l");
    let movel_id = projeto
        .transacao("balcão em L com bancada", |tx| {
            let ambiente = tx.inserir(modelo::Ambiente {
                codigo: 1,
                nome: "Cozinha".into(),
                pe_direito: 2700.0,
                ordem: 1,
                nivel: None,
                etiquetas: vec![],
            });
            let mdf = tx.inserir(Material {
                codigo: "MDF-18".into(),
                nome: "MDF Branco".into(),
                revisao: 1,
                codigos_externos: Default::default(),
                tipo: TipoMaterial::Chapa {
                    espessura: Medida::de_mm(18.0).unwrap(),
                    comprimento: Medida::de_mm(2750.0).unwrap(),
                    largura: Medida::de_mm(1850.0).unwrap(),
                    tem_veio: false,
                    refilo: Medida::ZERO,
                },
                cor: Some([240, 240, 235]),
                textura: None,
                aparencia: None,
            });
            let pedra = tx.inserir(Material {
                codigo: "PEDRA".into(),
                nome: "Granito Preto".into(),
                revisao: 1,
                codigos_externos: Default::default(),
                tipo: TipoMaterial::Outro,
                cor: Some([35, 38, 42]),
                textura: None,
                aparencia: None,
            });
            let movel_id = tx.inserir(Movel {
                ambiente,
                nome: "Balcão em L".into(),
                posicao: Transformacao::identidade(),
                encostado_em: None,
                receita: Some(receita_de_l_para_a_bancada(mdf)),
                ajustes: vec![],
                numero: 0,
                proximo_numero_peca: 3,
                bancada: Some(modelo::BancadaVisual {
                    material: pedra,
                    espessura_mm: 40.0,
                    avanco_frontal_mm: 20.0,
                }),
                etiquetas: vec![],
            });
            // Braço A: x 0..1000, y 0..550. Braço B (trecho 1): x 0..550, y 550..1550.
            // O vazio interno do L é x 550..1000, y 550..1550.
            for (trecho, comprimento, largura, x, y) in [
                (0u8, 1000.0, 550.0, 0.0, 0.0),
                (1u8, 550.0, 1000.0, 0.0, 550.0),
            ] {
                tx.inserir(Chapa {
                    numero: u32::from(trecho) + 1,
                    movel: movel_id,
                    nome: Some(format!("Lateral {}", trecho)),
                    origem: modelo::Origem::Gerada {
                        chave: modelo::Chave {
                            trecho,
                            no: 1,
                            papel: modelo::Papel::Outro("Lateral".into()),
                            indice: 0,
                        },
                    },
                    papel: modelo::Papel::Outro("Lateral".into()),
                    material: mdf,
                    comprimento: Medida::de_mm(comprimento).unwrap(),
                    largura: Medida::de_mm(largura).unwrap(),
                    espessura: Medida::de_mm(18.0).unwrap(),
                    posicao: Transformacao::translacao(x, y, 0.0),
                    fitas: modelo::Fitas::default(),
                    veio: Veio::Indiferente,
                    usinagens: vec![],
                    etiquetas: vec![],
                });
            }
            Ok(movel_id)
        })
        .unwrap()
        .0;

    let cena =
        CenaVista::montar_com_imagens(&projeto, &CenasImportadas::new(), &ImagensDoCatalogo::new());
    let bancadas: Vec<&ObjetoVista> = cena
        .objetos
        .iter()
        .filter(|o| o.referencia == ReferenciaObjeto::Bancada { movel: movel_id })
        .collect();
    assert_eq!(bancadas.len(), 2, "uma placa por trecho do L");
    let cobre = |b: &ObjetoVista, x: f64, y: f64| {
        let c = b.malha.caixa();
        x >= c.min[0] && x <= c.max[0] && y >= c.min[1] && y <= c.max[1]
    };
    assert!(
        !bancadas.iter().any(|b| cobre(b, 800.0, 1000.0)),
        "o vazio interno do L não pode ficar coberto pela bancada"
    );
    assert!(
        bancadas.iter().any(|b| cobre(b, 800.0, 300.0)),
        "o braço A precisa de placa"
    );
    assert!(
        bancadas.iter().any(|b| cobre(b, 300.0, 1000.0)),
        "o braço B precisa de placa"
    );
}

/// Receita de um L de dois trechos (A passa, B para no canto aberto), só para o móvel ser
/// válido na transação: as chapas de teste são postas à mão.
fn receita_de_l_para_a_bancada(material: Id<Material>) -> modelo::Receita {
    let trecho = |no: u32, largura: f64| modelo::Trecho {
        caixa: modelo::Caixa {
            largura: Medida::de_mm(largura).unwrap(),
            altura: Medida::de_mm(720.0).unwrap(),
            profundidade: Medida::de_mm(560.0).unwrap(),
            material_caixa: material,
            material_fundo: material,
            material_frente: material,
            material_fita_caixa: None,
            material_fita_frente: None,
            tampo: modelo::Tampo::Inteiro,
            base: modelo::Base::Chao,
            lateral_a_vista: [false, false],
        },
        interior: modelo::Vao {
            no,
            conteudo: modelo::Conteudo::Livre(vec![]),
        },
        frentes: vec![],
        acabamentos: modelo::Acabamentos::default(),
    };
    modelo::Receita {
        motor: 1,
        trechos: vec![trecho(10, 1000.0), trecho(20, 1000.0)],
        cantos: vec![modelo::Canto {
            virada: modelo::Lado::Direita,
            passa: modelo::Passa::Primeiro,
            tipo: modelo::TipoDeCanto::Aberto,
            regua: Medida::ZERO,
        }],
        padrao: modelo::PadraoConstrutivo::default(),
        proximo_no: 100,
    }
}
