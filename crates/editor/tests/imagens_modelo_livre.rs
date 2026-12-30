//! Imagens do modelo livre (PR 1C, segunda parte): a caixa de 600 mm que a sessão insere, ao lado de um móvel do
//! exemplo e sobre um piso, na Maquete e no Realista. Três estados por modo: sem seleção, com o contorno de
//! seleção e com o corte 3D horizontal atravessando a caixa. Os testes conferem os pixels (a caixa cobre a região
//! esperada, as faces têm tons diferentes, o contorno e a tampa do corte aparecem, e a caixa some ao desfazer) e
//! gravam os PNGs em `target/imagens-modelo-livre/`.
//!
//! Sem adaptador wgpu o teste avisa e passa; com `AXIORDOS_EXIGIR_GPU=1` a falta é falha.

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use editor::Sessao;
use modelo::{Ambiente, Id, Nivel, ObjetoLivre, Transformacao};
use modelo_livre::{DVec3, ModeloLivre, casos, desenho, para_geometria, puxar};
use vista3d::exportacao::png::{FormatoPng, codificar_png};
use vista3d::gpu::COR_DA_TAMPA;
use vista3d::maquete::{FUNDO_MAQUETE, VarianteMaquete};
use vista3d::wgpu as wgpu_;
use vista3d::{
    COR_DO_CONTORNO_DE_SELECAO, Caixa3, CameraVista, CenaVista, Destaque3d, ImagemCor, ImagemId,
    MalhaMundo, ModoVista, OpcoesDesenho, OpcoesRealista, PlanoDeCorte, ReferenciaObjeto,
    Renderizador, camera_isometrica_para,
};

const LARGURA: u32 = 960;
const ALTURA: u32 = 600;
/// Cota do corte horizontal: a meio caminho da caixa (que vai de 0 a 600 mm).
const COTA_DO_CORTE_MM: f64 = 300.0;

fn criar_dispositivo() -> Option<(wgpu_::Device, wgpu_::Queue)> {
    let instancia =
        wgpu_::Instance::new(wgpu_::InstanceDescriptor::new_without_display_handle_from_env());
    let adaptador = pollster::block_on(instancia.request_adapter(&wgpu_::RequestAdapterOptions {
        power_preference: wgpu_::PowerPreference::LowPower,
        ..Default::default()
    }))
    .ok()?;
    pollster::block_on(adaptador.request_device(&wgpu_::DeviceDescriptor {
        required_limits: wgpu_::Limits::downlevel_webgl2_defaults(),
        ..Default::default()
    }))
    .ok()
}

fn dispositivo() -> Option<(wgpu_::Device, wgpu_::Queue)> {
    static DISPOSITIVO: OnceLock<Option<(wgpu_::Device, wgpu_::Queue)>> = OnceLock::new();
    DISPOSITIVO.get_or_init(criar_dispositivo).clone()
}

fn trava_de_gpu() -> MutexGuard<'static, ()> {
    static TRAVA: Mutex<()> = Mutex::new(());
    TRAVA.lock().unwrap_or_else(|e| e.into_inner())
}

fn exigir_gpu() -> bool {
    std::env::var("AXIORDOS_EXIGIR_GPU").is_ok_and(|v| !v.is_empty() && v != "0")
}

macro_rules! precisa_de_gpu {
    () => {{
        let guarda = trava_de_gpu();
        match dispositivo() {
            Some((device, queue)) => (guarda, device, queue),
            None => {
                if exigir_gpu() {
                    panic!("sem adaptador wgpu, e AXIORDOS_EXIGIR_GPU=1 pede um");
                }
                eprintln!("AVISO: sem adaptador wgpu; teste de GPU ignorado");
                return;
            }
        }
    }};
}

/// Pasta das imagens (na `target/` do workspace).
fn pasta_das_imagens() -> std::path::PathBuf {
    let raiz = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let pasta = raiz.join("target/imagens-modelo-livre");
    std::fs::create_dir_all(&pasta).expect("pasta das imagens");
    pasta
}

fn gravar_png(nome: &str, img: &ImagemCor) {
    let rgb: Vec<u8> = img
        .dados
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|p| [p[0], p[1], p[2]])
        .collect();
    let png = codificar_png(img.largura, img.altura, &rgb, FormatoPng::Rgb8Srgb, &[])
        .expect("codificar PNG");
    std::fs::write(pasta_das_imagens().join(nome), png).expect("gravar PNG");
}

/// Luminância aproximada (0 a 255) de um pixel RGBA.
fn luminancia(img: &ImagemCor, x: u32, y: u32) -> f64 {
    let i = ((y * img.largura + x) * 4) as usize;
    0.2126 * f64::from(img.dados[i])
        + 0.7152 * f64::from(img.dados[i + 1])
        + 0.0722 * f64::from(img.dados[i + 2])
}

fn cor(img: &ImagemCor, x: u32, y: u32) -> [u8; 3] {
    let i = ((y * img.largura + x) * 4) as usize;
    [img.dados[i], img.dados[i + 1], img.dados[i + 2]]
}

/// Pixels (x, y) em que a imagem de ids diz que é o objeto `id`.
fn pixels_do_objeto(ids: &ImagemId, id: u32) -> Vec<(u32, u32)> {
    let mut saida = Vec::new();
    for y in 0..ids.altura {
        for x in 0..ids.largura {
            if ids.id_em(x, y) == id {
                saida.push((x, y));
            }
        }
    }
    saida
}

/// Retângulo (x0, y0, x1, y1) em pixels dos cantos projetados de uma caixa, na câmera e no quadro dados.
fn retangulo_projetado(cam: &CameraVista, caixa: &Caixa3) -> (f64, f64, f64, f64) {
    let pontos: Vec<(f64, f64)> = caixa
        .cantos()
        .iter()
        .map(|p| {
            let (x, y, _) = cam
                .projetar(*p, f64::from(LARGURA), f64::from(ALTURA))
                .expect("o canto da caixa aparece");
            (x, y)
        })
        .collect();
    let x0 = pontos.iter().map(|p| p.0).fold(f64::MAX, f64::min);
    let x1 = pontos.iter().map(|p| p.0).fold(f64::MIN, f64::max);
    let y0 = pontos.iter().map(|p| p.1).fold(f64::MAX, f64::min);
    let y1 = pontos.iter().map(|p| p.1).fold(f64::MIN, f64::max);
    (x0, y0, x1, y1)
}

/// A cena da sessão com um piso de 6 m (topo em z = 0, sob os móveis e a caixa) acrescentado no fim, para a caixa
/// ter chão. O piso é só desta prova: não entra na sessão.
fn cena_com_piso(s: &mut Sessao) -> Arc<CenaVista> {
    let mut cena: CenaVista = (*s.cena()).clone();
    let piso = MalhaMundo::caixa_orientada(
        &modelo::Transformacao::translacao(-3000.0, -3000.0, -20.0),
        6000.0,
        6000.0,
        20.0,
        [206, 200, 188, 255],
    );
    cena.adicionar(
        ReferenciaObjeto::Decoracao { malha: Id::novo() },
        "Piso de prova".into(),
        piso,
    );
    Arc::new(cena)
}

/// A sessão do exemplo com a caixa do modelo livre inserida (ao lado da obra) e a câmera que enquadra a caixa e os
/// móveis perto dela.
struct Cena {
    sessao: Sessao,
    caixa: Id<ObjetoLivre>,
    cena: Arc<CenaVista>,
    camera: CameraVista,
    id_da_caixa: u32,
    retangulo: (f64, f64, f64, f64),
}

fn montar() -> Cena {
    let mut sessao = Sessao::com_projeto(editor::exemplo::projeto_de_exemplo());
    let caixa = sessao.inserir_modelo_livre().expect("inserir a caixa");
    let cena = cena_com_piso(&mut sessao);
    let id_da_caixa = cena
        .objetos
        .iter()
        .find(
            |o| matches!(o.referencia, ReferenciaObjeto::ModeloLivre { objeto } if objeto == caixa),
        )
        .expect("a caixa está na cena")
        .id;
    let caixa_mundo = cena
        .objetos
        .iter()
        .find(|o| o.id == id_da_caixa)
        .expect("a caixa")
        .caixa;
    // Enquadra a caixa e os móveis a até 1,5 m dela, vistos de cima e da frente.
    let perto: Vec<_> = cena
        .objetos
        .iter()
        .filter(|o| {
            matches!(o.referencia, ReferenciaObjeto::Chapa { .. })
                && o.caixa.min[0] < caixa_mundo.max[0] + 1500.0
                && o.caixa.max[0] > caixa_mundo.min[0] - 1500.0
        })
        .flat_map(|o| o.malha.posicoes.iter().copied())
        .collect();
    let pontos = perto.into_iter().chain(
        cena.objetos
            .iter()
            .find(|o| o.id == id_da_caixa)
            .expect("caixa")
            .malha
            .posicoes
            .iter()
            .copied(),
    );
    let camera = camera_isometrica_para(pontos, f64::from(LARGURA) / f64::from(ALTURA));
    let retangulo = retangulo_projetado(&camera, &caixa_mundo);
    Cena {
        sessao,
        caixa,
        cena,
        camera,
        id_da_caixa,
        retangulo,
    }
}

fn desenhar_maquete(
    r: &mut Renderizador,
    cena: &Arc<CenaVista>,
    camera: &CameraVista,
    selecionados: &[u32],
    corte: Option<PlanoDeCorte>,
) -> (ImagemCor, Option<ImagemId>) {
    r.definir_cena(cena.clone(), camera.alvo);
    r.definir_corte(corte);
    r.desenhar(
        camera,
        &OpcoesDesenho {
            modo: ModoVista::Maquete {
                variante: VarianteMaquete::Colorida,
            },
            selecionados,
            fundo: FUNDO_MAQUETE,
            ..Default::default()
        },
        LARGURA,
        ALTURA,
    );
    (r.ler_imagem_cor().expect("cor"), r.ler_imagem_id())
}

fn desenhar_realista(
    r: &mut Renderizador,
    cena: &Arc<CenaVista>,
    camera: &CameraVista,
    selecionados: &[u32],
    corte: Option<PlanoDeCorte>,
) -> (ImagemCor, Option<ImagemId>) {
    r.definir_cena(cena.clone(), camera.alvo);
    r.definir_corte(corte);
    let opcoes = OpcoesRealista::default();
    r.desenhar(
        camera,
        &OpcoesDesenho {
            modo: ModoVista::Realista,
            selecionados,
            realista: Some(&opcoes),
            ..Default::default()
        },
        LARGURA,
        ALTURA,
    );
    (r.ler_imagem_cor().expect("cor"), r.ler_imagem_id())
}

/// As conferências comuns a um quadro com a caixa: a região de ids cobre a caixa projetada, e a região tem faces
/// de tons diferentes.
fn conferir_caixa(
    img: &ImagemCor,
    ids: &ImagemId,
    id_da_caixa: u32,
    retangulo: (f64, f64, f64, f64),
    nome: &str,
) -> Vec<(u32, u32)> {
    let regiao = pixels_do_objeto(ids, id_da_caixa);
    assert!(
        regiao.len() > 2000,
        "{nome}: a caixa cobre {} pixels",
        regiao.len()
    );
    let (x0, y0, x1, y1) = retangulo;
    let dentro = regiao
        .iter()
        .filter(|(x, y)| {
            f64::from(*x) >= x0 - 2.0
                && f64::from(*x) <= x1 + 2.0
                && f64::from(*y) >= y0 - 2.0
                && f64::from(*y) <= y1 + 2.0
        })
        .count();
    assert_eq!(
        dentro,
        regiao.len(),
        "{nome}: a caixa sai do retângulo projetado"
    );
    let area = (x1 - x0) * (y1 - y0);
    assert!(
        regiao.len() as f64 > 0.45 * area,
        "{nome}: a caixa cobre {} de um retângulo de {area:.0} px",
        regiao.len()
    );
    let tons: BTreeSet<[u8; 3]> = regiao.iter().map(|(x, y)| cor(img, *x, *y)).collect();
    assert!(
        tons.len() >= 3,
        "{nome}: {} tons na caixa; as faces deviam ter tons diferentes",
        tons.len()
    );
    regiao
}

#[test]
fn caixa_do_modelo_livre_na_maquete_sem_selecao_com_selecao_e_com_corte() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let c = montar();
    let mut r = Renderizador::novo(&device, &queue);
    let (sem, ids) = desenhar_maquete(&mut r, &c.cena, &c.camera, &[], None);
    let ids = ids.expect("imagem de ids");
    let regiao = conferir_caixa(
        &sem,
        &ids,
        c.id_da_caixa,
        c.retangulo,
        "maquete sem seleção",
    );
    gravar_png("maquete-sem-selecao.png", &sem);

    // Arestas mais escuras na Maquete: o traço da borda é mais escuro que o miolo das faces.
    let mut luz: Vec<f64> = regiao
        .iter()
        .map(|(x, y)| luminancia(&sem, *x, *y))
        .collect();
    luz.sort_by(|a, b| a.partial_cmp(b).expect("finito"));
    let mediana = luz[luz.len() / 2];
    let fronteira: Vec<f64> = regiao
        .iter()
        .filter(|(x, y)| {
            [(1i64, 0i64), (-1, 0), (0, 1), (0, -1)]
                .iter()
                .any(|(dx, dy)| {
                    let (nx, ny) = (i64::from(*x) + dx, i64::from(*y) + dy);
                    nx < 0
                        || ny < 0
                        || nx >= i64::from(LARGURA)
                        || ny >= i64::from(ALTURA)
                        || ids.id_em(nx as u32, ny as u32) != c.id_da_caixa
                })
        })
        .map(|(x, y)| luminancia(&sem, *x, *y))
        .collect();
    let escura = fronteira.iter().filter(|l| **l < 0.6 * mediana).count();
    assert!(
        escura > 20,
        "a borda da caixa devia ter um traço escuro: {escura} pixels escuros de {}",
        fronteira.len()
    );

    // Com seleção: o contorno laranja aparece em volta da caixa, e sem seleção não há laranja.
    let (com, _) = desenhar_maquete(&mut r, &c.cena, &c.camera, &[c.id_da_caixa], None);
    gravar_png("maquete-selecao.png", &com);
    let laranja = |img: &ImagemCor| {
        img.dados
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| [p[0], p[1], p[2]] == COR_DO_CONTORNO_DE_SELECAO)
            .count()
    };
    assert_eq!(laranja(&sem), 0, "sem seleção não há contorno laranja");
    assert!(
        laranja(&com) > 100,
        "com seleção o contorno aparece: {} pixels",
        laranja(&com)
    );

    // Com o corte: a tampa aparece no plano do corte (a caixa não fica aberta), e sem corte não há tampa.
    let corte = PlanoDeCorte::horizontal(COTA_DO_CORTE_MM);
    let (cortada, _) = desenhar_maquete(&mut r, &c.cena, &c.camera, &[], Some(corte));
    gravar_png("maquete-corte.png", &cortada);
    let tampa = |img: &ImagemCor| {
        img.dados
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| [p[0], p[1], p[2]] == COR_DA_TAMPA)
            .count()
    };
    assert_eq!(tampa(&sem), 0, "sem corte não há tampa");
    assert!(
        tampa(&cortada) > 500,
        "com o corte a tampa aparece: {} pixels",
        tampa(&cortada)
    );
    r.definir_corte(None);
}

#[test]
fn caixa_do_modelo_livre_no_realista_sem_selecao_com_selecao_e_com_corte() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let c = montar();
    let mut r = Renderizador::novo(&device, &queue);
    let (sem, ids) = desenhar_realista(&mut r, &c.cena, &c.camera, &[], None);
    let ids = ids.expect("imagem de ids");
    conferir_caixa(
        &sem,
        &ids,
        c.id_da_caixa,
        c.retangulo,
        "realista sem seleção",
    );
    gravar_png("realista-sem-selecao.png", &sem);

    let (com, _) = desenhar_realista(&mut r, &c.cena, &c.camera, &[c.id_da_caixa], None);
    gravar_png("realista-selecao.png", &com);
    let laranja = |img: &ImagemCor| {
        img.dados
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| [p[0], p[1], p[2]] == COR_DO_CONTORNO_DE_SELECAO)
            .count()
    };
    assert!(
        laranja(&com) > 100,
        "com seleção o contorno aparece: {} pixels",
        laranja(&com)
    );

    // Limitação conhecida (fase A3 do renderizador): o Realista ainda não recebe o corte, então esta
    // imagem sai igual à sem corte. Grava-se só para registro; não há asserção de corte no Realista.
    let corte = PlanoDeCorte::horizontal(COTA_DO_CORTE_MM);
    let (cortada, _) = desenhar_realista(&mut r, &c.cena, &c.camera, &[], Some(corte));
    gravar_png("realista-corte.png", &cortada);
    r.definir_corte(None);
}

#[test]
fn a_caixa_some_ao_desfazer_e_o_quadro_volta_a_ser_o_do_chao_sem_caixa() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let mut c = montar();
    let mut r = Renderizador::novo(&device, &queue);
    let (com_caixa, _) = desenhar_maquete(&mut r, &c.cena, &c.camera, &[], None);
    assert!(!pixels_do_objeto(&r.ler_imagem_id().expect("ids"), c.id_da_caixa).is_empty());

    assert!(
        c.sessao.desfazer().is_some(),
        "a inserção é um passo de desfazer"
    );
    assert!(c.sessao.projeto().modelos_livres().obter(c.caixa).is_none());
    // A cena sem a caixa: o mesmo chão e os mesmos móveis, na mesma câmera.
    let sem_caixa = cena_com_piso(&mut c.sessao);
    let (depois, ids) = desenhar_maquete(&mut r, &sem_caixa, &c.camera, &[], None);
    let ids = ids.expect("ids");
    // Os ids são posições na lista: sem a caixa, o número dela é o do piso. Confere pela cena, não pelo número.
    assert!(
        !sem_caixa
            .objetos
            .iter()
            .any(|o| matches!(o.referencia, ReferenciaObjeto::ModeloLivre { .. })),
        "a caixa não está mais na cena"
    );
    let dono_do_id = sem_caixa
        .objetos
        .get((c.id_da_caixa - 1) as usize)
        .map(|o| o.nome.clone());
    assert_eq!(dono_do_id.as_deref(), Some("Piso de prova"));
    assert_eq!(ids.largura, LARGURA);
    let trocados = depois
        .dados
        .as_chunks::<4>()
        .0
        .iter()
        .zip(com_caixa.dados.as_chunks::<4>().0.iter())
        .filter(|(a, b)| a != b)
        .count();
    assert!(
        trocados > 1000,
        "a caixa saiu da imagem: {trocados} pixels mudaram"
    );
    // Sem a caixa, o que sobra é o que o desenho de sem caixa teria: a mesma cena e o mesmo quadro de uma
    // sessão que nunca teve a caixa. A ordem dos objetos não é estável entre sessões (duas sessões limpas
    // já saem em ordens diferentes), então a cena se compara como conjunto. O quadro difere só por empates
    // de profundidade na ordem de desenho: a tolerância é de 0,1% dos pixels.
    let mut limpa = Sessao::com_projeto(editor::exemplo::projeto_de_exemplo());
    let sem_caixa_limpa = cena_com_piso(&mut limpa);
    let (referencia, _) = desenhar_maquete(&mut r, &sem_caixa_limpa, &c.camera, &[], None);
    let conjunto = |cena: &CenaVista| {
        let mut v: Vec<(String, usize)> = cena
            .objetos
            .iter()
            .map(|o| (o.nome.clone(), o.malha.posicoes.len()))
            .collect();
        v.sort();
        v
    };
    assert_eq!(
        conjunto(&sem_caixa),
        conjunto(&sem_caixa_limpa),
        "a cena depois de desfazer tem os mesmos objetos de uma sessão sem a caixa"
    );
    let diferentes = depois
        .dados
        .as_chunks::<4>()
        .0
        .iter()
        .zip(referencia.dados.as_chunks::<4>().0.iter())
        .filter(|(a, b)| a != b)
        .count();
    let limite = (depois.dados.len() / 4) / 1000;
    assert!(
        diferentes <= limite,
        "depois de desfazer, o quadro difere da sessão limpa em {diferentes} pixels (limite {limite})"
    );
}

/// Projeto de um escritório com um objeto de modelo livre, para abrir pela sessão como um arquivo.
fn projeto_com_modelo(geometria: modelo::GeometriaLivre, nome: &str) -> modelo::Projeto {
    let mut projeto = modelo::Projeto::novo("Teste");
    projeto
        .transacao("Montar", |tx| {
            let ambiente = tx.inserir(modelo::Ambiente {
                codigo: 0,
                nome: "Sala".into(),
                pe_direito: 2700.0,
                ordem: 0,
                nivel: None,
                etiquetas: vec![],
            });
            Ok(tx.inserir(ObjetoLivre {
                ambiente,
                nome: nome.into(),
                posicao: modelo::Transformacao {
                    translacao: [0.0, 0.0, 0.0],
                    rotacao: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
                },
                geometria,
                etiquetas: Vec::new(),
            }))
        })
        .expect("montar");
    projeto
}

/// Tempo até a primeira imagem com 20 mil entidades (769 caixas de 26 entidades, 19 994 no total): a sessão abre o
/// arquivo (que tesselava o modelo), monta a cena e desenha o primeiro quadro na Maquete; depois o Realista. Pesado:
/// `cargo test -p editor --test imagens_modelo_livre -- --ignored --nocapture --test-threads=1`.
#[test]
#[ignore]
fn tempo_ate_a_primeira_imagem_com_20_mil_entidades() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let geometria =
        modelo_livre::para_geometria(&modelo_livre::casos::caixas_diretas(769)).expect("grava");
    let projeto = projeto_com_modelo(geometria, "Caixas");
    let inicio = std::time::Instant::now();
    let (mut s, _avisos) = Sessao::de_arquivo(projeto, &std::collections::BTreeMap::new());
    let aberto = inicio.elapsed();
    let cena = s.cena_da_obra();
    let montada = inicio.elapsed();
    let pontos: Vec<_> = cena
        .objetos
        .iter()
        .filter(|o| matches!(o.referencia, ReferenciaObjeto::ModeloLivre { .. }))
        .flat_map(|o| o.malha.posicoes.iter().copied())
        .collect();
    let camera = camera_isometrica_para(pontos, f64::from(LARGURA) / f64::from(ALTURA));
    let mut r = Renderizador::novo(&device, &queue);
    let (_, _) = desenhar_maquete(&mut r, &cena, &camera, &[], None);
    let primeira_maquete = inicio.elapsed();
    let (_, _) = desenhar_realista(&mut r, &cena, &camera, &[], None);
    let primeiro_realista = inicio.elapsed();
    eprintln!(
        "20 mil entidades: abrir {:.3} s, cena {:.3} s, primeira imagem (Maquete, com o renderizador) {:.3} s, \
         Realista {:.3} s",
        aberto.as_secs_f64(),
        (montada - aberto).as_secs_f64(),
        primeira_maquete.as_secs_f64(),
        (primeiro_realista - primeira_maquete).as_secs_f64(),
    );
}

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

/// Uma caixa de 600 mm no ponto `o`, solta na raiz, sem grupo.
fn caixa_solta(m: &mut ModeloLivre, o: DVec3) {
    let r = [
        o,
        o + v(0.6, 0.0, 0.0),
        o + v(0.6, 0.6, 0.0),
        o + v(0.0, 0.6, 0.0),
    ];
    let f = desenho::desenhar_retangulo(m, None, r, None).unwrap().faces[0];
    let sinal = m.modelo().normal(f).z.signum();
    puxar::puxar(m, f, 0.6 * sinal, None).unwrap();
}

/// Uma caixa de 600 mm como grupo automático (peça, sem grupo filho). Devolve o id do grupo.
fn peca(m: &mut ModeloLivre, o: DVec3) -> u32 {
    let antes: BTreeSet<u32> = m.modelo().faces.keys().copied().collect();
    caixa_solta(m, o);
    let novas: Vec<u32> = m
        .modelo()
        .faces
        .keys()
        .copied()
        .filter(|f| !antes.contains(f))
        .collect();
    m.operar(None, |x| x.group(&novas, "Peça".to_string()))
        .expect("peça")
}

/// Põe `ids` (grupos de peça) dentro de um grupo do usuário novo.
fn agrupar_em(m: &mut ModeloLivre, ids: &[u32]) -> u32 {
    m.operar(None, |x| x.group(ids, "Conjunto".to_string()))
        .expect("grupo do usuário")
}

/// Sessão com o modelo `m` em edição, como em `grupo_veu.rs`. A câmera da sessão não importa: a imagem usa a sua.
fn sessao_com(m: &ModeloLivre) -> (Sessao, Id<ObjetoLivre>) {
    let mut s = Sessao::nova();
    s.definir_viewport(1000.0, 800.0);
    let id = s.inserir_modelo_livre().unwrap();
    let geometria = para_geometria(m).unwrap();
    let mut projeto = s.projeto().clone();
    let ambiente = projeto.modelos_livres().obter(id).unwrap().ambiente;
    projeto
        .transacao("t", |tx| {
            let nivel = tx.inserir(Nivel {
                nome: "P".into(),
                elevacao: 0.0,
                pe_direito: 2800.0,
                ordem: 0,
                etiquetas: vec![],
            });
            tx.alterar(ambiente, |a: &mut Ambiente| a.nivel = Some(nivel))?;
            tx.alterar(id, |o: &mut ObjetoLivre| {
                o.geometria = geometria.clone();
                o.posicao = Transformacao::identidade();
            })?;
            Ok(())
        })
        .unwrap();
    let mut s = Sessao::com_projeto(projeto);
    s.definir_viewport(1000.0, 800.0);
    s.atualizar_modelos_livres();
    let cena = s
        .cena()
        .id_de(ReferenciaObjeto::ModeloLivre { objeto: id })
        .unwrap();
    s.duplo_clique(cena);
    assert_eq!(s.editando_livre(), Some(id));
    s.enquadrar_selecao();
    (s, id)
}

/// O pixel (x, y) em que o ponto `p` (metros, no objeto) cai na câmera `cam`, na imagem de LARGURA por ALTURA.
fn pixel_do_objeto_em(s: &Sessao, id: Id<ObjetoLivre>, cam: &CameraVista, p: DVec3) -> (u32, u32) {
    let t = vista3d::cena::posicao_do_modelo_livre(
        s.projeto(),
        s.projeto().modelos_livres().obter(id).unwrap(),
    );
    let mundo = editor::inferencia::mundo_de_metros(&t, p);
    let (x, y, _) = cam
        .projetar(mundo, f64::from(LARGURA), f64::from(ALTURA))
        .expect("o ponto aparece na câmera");
    (x.round() as u32, y.round() as u32)
}

/// Desenha a Maquete com o véu dado (ou a lista vazia).
fn desenhar_com_veu(
    r: &mut Renderizador,
    cena: &Arc<CenaVista>,
    camera: &CameraVista,
    veu: Option<&Arc<Vec<Destaque3d>>>,
) -> (ImagemCor, ImagemId) {
    r.definir_cena(cena.clone(), camera.alvo);
    r.definir_corte(None);
    r.desenhar(
        camera,
        &OpcoesDesenho {
            modo: ModoVista::Maquete {
                variante: VarianteMaquete::Colorida,
            },
            veu,
            fundo: FUNDO_MAQUETE,
            ..Default::default()
        },
        LARGURA,
        ALTURA,
    );
    (
        r.ler_imagem_cor().expect("cor"),
        r.ler_imagem_id().expect("ids"),
    )
}

/// Distância do pixel ao fundo da Maquete, somada nos três canais.
fn distancia_ao_fundo(c: [u8; 3]) -> f64 {
    (0..3)
        .map(|k| (f64::from(c[k]) - f64::from(FUNDO_MAQUETE[k])).abs())
        .sum()
}

#[test]
fn veu_clareia_o_que_esta_fora_do_grupo_aberto() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    // P: a caixa A (0 a 0,6 m) num grupo do usuário. B: caixa comum ao lado, de 0,9 a 1,5 m em x.
    let mut m = ModeloLivre::novo();
    let a = peca(&mut m, v(0.0, 0.0, 0.0));
    let p = agrupar_em(&mut m, &[a]);
    caixa_solta(&mut m, v(0.9, 0.0, 0.0));
    let (mut s, id) = sessao_com(&m);
    let cena = s.cena();
    let id_na_cena = cena
        .id_de(ReferenciaObjeto::ModeloLivre { objeto: id })
        .expect("o modelo está na cena");
    // Enquadra o objeto inteiro, vista isométrica (como em `montar`).
    let pontos: Vec<[f64; 3]> = cena
        .objetos
        .iter()
        .filter(|o| matches!(o.referencia, ReferenciaObjeto::ModeloLivre { .. }))
        .flat_map(|o| o.malha.posicoes.iter().copied())
        .collect();
    let camera = camera_isometrica_para(pontos, f64::from(LARGURA) / f64::from(ALTURA));
    let mut r = Renderizador::novo(&device, &queue);

    // Grupo fechado: não há escolha, logo nenhum destaque.
    s.fechar_grupo();
    let fechado = s.veu_livre();
    let (img_fechado, ids_fechado) = desenhar_com_veu(&mut r, &cena, &camera, Some(&fechado));
    gravar_png("veu-maquete-fechado.png", &img_fechado);

    // Grupo P aberto: o véu cobre B (a caixa comum). Quebra da prova: trocar esta linha por lista vazia.
    s.abrir_grupo(p);
    let aberto = s.veu_livre();
    let (img_aberto, _ids_aberto) = desenhar_com_veu(&mut r, &cena, &camera, Some(&aberto));
    gravar_png("veu-maquete-aberto.png", &img_aberto);

    // Meio da face de cima de B (x 1,2 m, y 0,3 m, z 0,6 m): o véu chega aqui.
    let (xb, yb) = pixel_do_objeto_em(&s, id, &camera, v(1.2, 0.3, 0.6));
    assert_eq!(
        ids_fechado.id_em(xb, yb),
        id_na_cena,
        "o pixel da caixa comum é do objeto"
    );
    let antes = cor(&img_fechado, xb, yb);
    let depois = cor(&img_aberto, xb, yb);
    assert!(
        distancia_ao_fundo(antes) > 30.0,
        "a face de B devia aparecer contra o fundo: {antes:?}"
    );
    for k in 0..3 {
        assert!(
            (f64::from(depois[k]) - f64::from(FUNDO_MAQUETE[k])).abs()
                <= (f64::from(antes[k]) - f64::from(FUNDO_MAQUETE[k])).abs(),
            "canal {k} de B devia ficar mais perto do fundo: {antes:?} -> {depois:?}"
        );
    }
    assert!(
        distancia_ao_fundo(depois) <= 0.7 * distancia_ao_fundo(antes),
        "a diferença ao fundo de B devia cair 30%: {antes:?} -> {depois:?}"
    );

    // Meio da face de cima de A (x 0,3 m, y 0,3 m, z 0,6 m): é de P, o véu não passa, a cor é a mesma.
    let (xp, yp) = pixel_do_objeto_em(&s, id, &camera, v(0.3, 0.3, 0.6));
    assert!(
        distancia_ao_fundo(cor(&img_fechado, xp, yp)) > 30.0,
        "a face de P devia aparecer contra o fundo"
    );
    assert_eq!(
        cor(&img_fechado, xp, yp),
        cor(&img_aberto, xp, yp),
        "a face de P não muda com o grupo aberto"
    );
    eprintln!(
        "veu: pixel de B ({xb}, {yb}) fechado {antes:?} aberto {depois:?}; pixel de P ({xp}, {yp}) fechado {:?} aberto {:?}; PNG em {}",
        cor(&img_fechado, xp, yp),
        cor(&img_aberto, xp, yp),
        pasta_das_imagens().display()
    );
}

/// Tempo do quadro com 20 mil entidades (769 caixas de 26 entidades) e um grupo aberto, com véu em quase tudo: duas
/// caixas postas num grupo P, as outras 767 saem cobertas. Medida, não regra: rodar em release, com
/// `cargo test --release --locked -j 2 -p editor --test imagens_modelo_livre -- --ignored --nocapture --test-threads=1 tempo_do_quadro_com`.
#[test]
#[ignore]
fn tempo_do_quadro_com_20_mil_entidades_e_grupo_aberto() {
    let (_guarda, device, queue) = precisa_de_gpu!();
    let mut m = casos::caixas_diretas(769);
    let faces_a = faces_da_caixa_em(&m, 0.0);
    let faces_b = faces_da_caixa_em(&m, 0.7);
    assert_eq!(faces_a.len(), 6, "a primeira caixa tem 6 faces");
    assert_eq!(faces_b.len(), 6, "a segunda caixa tem 6 faces");
    let ga = m
        .operar(None, |x| x.group(&faces_a, "Peça".to_string()))
        .expect("peça");
    let gb = m
        .operar(None, |x| x.group(&faces_b, "Peça".to_string()))
        .expect("peça");
    let p = m
        .operar(None, |x| x.group(&[ga, gb], "Conjunto".to_string()))
        .expect("grupo do usuário");
    let (mut s, _id) = sessao_com(&m);
    let cena = s.cena();
    let pontos: Vec<[f64; 3]> = cena
        .objetos
        .iter()
        .filter(|o| matches!(o.referencia, ReferenciaObjeto::ModeloLivre { .. }))
        .flat_map(|o| o.malha.posicoes.iter().copied())
        .collect();
    let base = camera_isometrica_para(pontos, f64::from(LARGURA) / f64::from(ALTURA));
    let mut r = Renderizador::novo(&device, &queue);
    // Como o programa, que só troca a cena quando ela muda: uma vez, fora do laço.
    r.definir_cena(cena.clone(), base.alvo);
    r.definir_corte(None);

    // Oito blocos de 11 quadros, alternados: 4 fechados (pares) e 4 abertos (ímpares). O 1º quadro de cada bloco é o
    // que envia ou tira o véu no programa: fica de fora da conta e é medido à parte. Sobram 10 por bloco: 40 de cada.
    const BLOCOS: usize = 8;
    const QUADROS_POR_BLOCO: usize = 11;
    let mut fechado_ms = Vec::new();
    let mut aberto_ms = Vec::new();
    let mut listas_aberto_ms = Vec::new();
    let mut primeiro_ao_abrir_ms = Vec::new();
    let mut primeiro_ao_fechar_ms = Vec::new();
    let mut quadro = 0usize;
    for bloco in 0..BLOCOS {
        let aberto_agora = bloco % 2 == 1;
        for no_bloco in 0..QUADROS_POR_BLOCO {
            if aberto_agora {
                s.abrir_grupo(p);
            } else {
                s.fechar_grupo();
            }
            // A câmera anda a cada quadro: desloca o olho e o alvo em x (15 mm por passo, de 0 a 90 mm).
            let mut camera = base;
            let deslocamento = 15.0 * (quadro % 7) as f64;
            camera.olho[0] += deslocamento;
            camera.alvo[0] += deslocamento;
            // O azimute também muda em todo quadro. O véu não depende da câmera: a lista fica no cache, e a GPU só
            // recebe o buffer de novo no 1º quadro de cada bloco aberto (o quadro fechado anterior o tirou).
            s.definir_azimute_da_camera(quadro as f64 * 0.5);

            let inicio = Instant::now();
            let veu = s.veu_livre();
            let destaques = s.destaques_livres();
            let t_listas = inicio.elapsed();
            r.desenhar(
                &camera,
                &OpcoesDesenho {
                    modo: ModoVista::Maquete {
                        variante: VarianteMaquete::Colorida,
                    },
                    veu: Some(&veu),
                    destaques: destaques.as_slice(),
                    fundo: FUNDO_MAQUETE,
                    ..Default::default()
                },
                LARGURA,
                ALTURA,
            );
            let _ = device.poll(wgpu_::PollType::wait_indefinitely());
            let total = inicio.elapsed();

            if aberto_agora {
                // Duas caixas no grupo: as 767 outras (6 faces de 2 triângulos) saem com véu.
                assert_eq!(veu.len(), 767 * 12, "o véu cobre as 767 caixas fora de P");
            }
            if no_bloco == 0 {
                if aberto_agora {
                    primeiro_ao_abrir_ms.push(total);
                } else {
                    primeiro_ao_fechar_ms.push(total);
                }
            } else if aberto_agora {
                aberto_ms.push(total);
                listas_aberto_ms.push(t_listas);
            } else {
                fechado_ms.push(total);
            }
            quadro += 1;
        }
    }
    assert_eq!(fechado_ms.len(), 40, "4 blocos fechados de 10 quadros");
    assert_eq!(aberto_ms.len(), 40, "4 blocos abertos de 10 quadros");

    let (med_pa, _) = resumo(primeiro_ao_abrir_ms);
    let (med_pf, _) = resumo(primeiro_ao_fechar_ms);
    let (med_f, p90_f) = resumo(fechado_ms);
    let (med_a, p90_a) = resumo(aberto_ms);
    let (med_l, _) = resumo(listas_aberto_ms);
    eprintln!("primeiro quadro ao abrir: mediana {med_pa:.2} ms (4 blocos, fora da conta)");
    eprintln!("primeiro quadro ao fechar: mediana {med_pf:.2} ms (4 blocos, fora da conta)");
    eprintln!("quadro fechado: mediana {med_f:.2} ms, p90 {p90_f:.2} ms (40 quadros)");
    eprintln!(
        "quadro aberto (véu em 767 caixas): mediana {med_a:.2} ms, p90 {p90_a:.2} ms (40 quadros)"
    );
    eprintln!(
        "razão das medianas (aberto / fechado): {:.3}",
        med_a / med_f
    );
    eprintln!("veu_livre() + destaques_livres() com o grupo aberto: mediana {med_l:.3} ms");
}

/// As faces de uma caixa de `caixas_diretas` com o canto em (x0, 0): todos os pontos do contorno dentro dela.
fn faces_da_caixa_em(m: &ModeloLivre, x0: f64) -> Vec<u32> {
    let md = m.modelo();
    md.faces
        .iter()
        .filter(|(_, f)| {
            f.outer.iter().all(|i| {
                let p = md.vertices[i].p;
                p.x >= x0 - 1e-9 && p.x <= x0 + 0.6 + 1e-9 && p.y >= -1e-9 && p.y <= 0.6 + 1e-9
            })
        })
        .map(|(id, _)| *id)
        .collect()
}

/// Mediana e p90 de uma lista de tempos, em milissegundos.
fn resumo(mut tempos: Vec<Duration>) -> (f64, f64) {
    tempos.sort();
    let n = tempos.len();
    let ms = |d: Duration| d.as_secs_f64() * 1e3;
    (ms(tempos[n / 2]), ms(tempos[(n * 9) / 10]))
}
