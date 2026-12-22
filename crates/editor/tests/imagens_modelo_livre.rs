//! Imagens do modelo livre (PR 1C, segunda parte): a caixa de 600 mm que a sessão insere, ao lado de um móvel do
//! exemplo e sobre um piso, na Maquete e no Realista. Três estados por modo: sem seleção, com o contorno de
//! seleção e com o corte 3D horizontal atravessando a caixa. Os testes conferem os pixels (a caixa cobre a região
//! esperada, as faces têm tons diferentes, o contorno e a tampa do corte aparecem, e a caixa some ao desfazer) e
//! gravam os PNGs em `target/imagens-modelo-livre/`.
//!
//! Sem adaptador wgpu o teste avisa e passa; com `AXIORDOS_EXIGIR_GPU=1` a falta é falha.

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use editor::Sessao;
use modelo::{Id, ObjetoLivre};
use vista3d::exportacao::png::{FormatoPng, codificar_png};
use vista3d::gpu::COR_DA_TAMPA;
use vista3d::maquete::{FUNDO_MAQUETE, VarianteMaquete};
use vista3d::wgpu as wgpu_;
use vista3d::{
    COR_DO_CONTORNO_DE_SELECAO, Caixa3, CameraVista, CenaVista, ImagemCor, ImagemId, MalhaMundo,
    ModoVista, OpcoesDesenho, OpcoesRealista, PlanoDeCorte, ReferenciaObjeto, Renderizador,
    camera_isometrica_para,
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
        .chunks_exact(4)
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
            .chunks_exact(4)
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
            .chunks_exact(4)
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
            .chunks_exact(4)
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
        .chunks_exact(4)
        .zip(com_caixa.dados.chunks_exact(4))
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
        .chunks_exact(4)
        .zip(referencia.dados.chunks_exact(4))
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
