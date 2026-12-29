//! A planta desenhada de verdade (etapa 5D-1): o projeto de exemplo com obra vira vista gerada
//! (`cad2d::vistas`), o `Quadro` vira primitivas (`editor::planta::desenho2d`) e o renderizador 2D do
//! `vista3d` as pinta numa textura sem janela. Confere pixels-chave e, se `AXIORDOS_CAPTURAS`
//! aponta uma pasta, grava as capturas PNG (planta, elevação, corte e detalhe).
//!
//! Sem adaptador wgpu os testes de GPU avisam e passam; com `AXIORDOS_EXIGIR_GPU=1` a falta é falha.
//! A parte que não precisa de GPU (a conversão do quadro) roda sempre.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use cad2d::vistas::{Escopo, Olhar};
use editor::exemplo::projeto_de_exemplo_com_obra;
use editor::planta::desenho2d::{
    AZUL_DA_SELECAO, ConversorDeQuadro, LATAO, OPACIDADE_ESMAECIDA, OpcoesDoDesenho, TINTA,
};
use editor::planta::{
    AlcaVisivel, CaixaDeSelecao, Cardinal, GradeVisivel, MarcadorDeCaptura, Mundo, Planta, Quadro,
    QueMostrar,
};
use modelo::{Historico, Ponto2D, Projeto};
use vista3d::ImagemCor;
use vista3d::desenho2d::{FUNDO_PAPEL, Renderizador2D};
use vista3d::exportacao::png::{FormatoPng, codificar_png, textos_padrao};
use vista3d::wgpu as wgpu_;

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

const LARGURA: u32 = 1280;
const ALTURA: u32 = 800;

/// O projeto, o histórico e a planta de uma captura.
struct Banca {
    projeto: Projeto,
    historico: Historico,
    planta: Planta,
}

impl Banca {
    fn nova() -> Self {
        let mut b = Banca {
            projeto: projeto_de_exemplo_com_obra(),
            historico: Historico::default(),
            planta: Planta::nova(),
        };
        b.planta
            .definir_tamanho(f64::from(LARGURA), f64::from(ALTURA));
        b
    }

    fn escopo(&self) -> Escopo {
        let amb = self
            .projeto
            .ambientes()
            .iter()
            .map(|(i, _)| i)
            .next()
            .unwrap();
        Escopo::Ambiente(amb)
    }

    /// Mostra, enquadra e devolve o quadro.
    fn quadro(&mut self, que: QueMostrar) -> Quadro {
        let mut mundo = Mundo::novo(&mut self.projeto, &mut self.historico);
        self.planta.mostrar(que);
        self.planta.enquadrar_tudo(&mundo);
        let q = self.planta.quadro(&mundo);
        let _ = &mut mundo;
        q
    }
}

fn pixel(img: &ImagemCor, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * img.largura + x) * 4) as usize;
    [
        img.dados[i],
        img.dados[i + 1],
        img.dados[i + 2],
        img.dados[i + 3],
    ]
}

fn e_papel(p: [u8; 4]) -> bool {
    (0..3).all(|i| p[i] == FUNDO_PAPEL[i])
}

/// Quantos pixels do retângulo `x0..x1, y0..y1` não são papel.
fn tinta_em(img: &ImagemCor, x0: u32, y0: u32, x1: u32, y1: u32) -> usize {
    (y0..y1)
        .flat_map(|y| (x0..x1).map(move |x| (x, y)))
        .filter(|&(x, y)| !e_papel(pixel(img, x, y)))
        .count()
}

fn desenhar(
    r: &mut Renderizador2D,
    conv: &mut ConversorDeQuadro,
    q: &Quadro,
    escala: f64,
) -> ImagemCor {
    let opcoes = OpcoesDoDesenho {
        escala_da_tela: escala,
        ..OpcoesDoDesenho::default()
    };
    let (cena, janela) = conv.converter(q, &opcoes);
    let (l, a) = q.visao.tamanho();
    let _ = r.desenhar(&cena, &janela, l as u32, a as u32);
    r.ler_imagem_cor().expect("imagem")
}

fn gravar(img: &ImagemCor, nome: &str) {
    let Ok(pasta) = std::env::var("AXIORDOS_CAPTURAS") else {
        return;
    };
    let pasta = PathBuf::from(pasta);
    std::fs::create_dir_all(&pasta).expect("criar a pasta das capturas");
    let rgb: Vec<u8> = img
        .dados
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|p| [p[0], p[1], p[2]])
        .collect();
    let mut textos = textos_padrao();
    textos.push(("Description".into(), format!("Etapa 5D-1: {nome}")));
    let png = codificar_png(img.largura, img.altura, &rgb, FormatoPng::Rgb8Srgb, &textos)
        .expect("codificar o PNG");
    std::fs::write(pasta.join(format!("{nome}.png")), png).expect("gravar o PNG");
}

// ---------------------------------------------------------------- sem GPU: a conversão

#[test]
fn a_conversao_nao_refaz_as_estaticas_no_pan_nem_no_zoom_do_mesmo_nivel() {
    let mut b = Banca::nova();
    let escopo = b.escopo();
    let q = b.quadro(QueMostrar::Planta(escopo));
    assert!(q.fundo.is_some());
    let mut conv = ConversorDeQuadro::novo();
    let opcoes = OpcoesDoDesenho::default();
    let (c1, j1) = conv.converter(&q, &opcoes);
    assert_eq!(conv.estaticas_refeitas(), 1);
    assert!(
        c1.estatica.iter().map(|c| c.segmentos.len()).sum::<usize>() > 100,
        "a planta tem muitos segmentos"
    );
    assert!(
        c1.estatica
            .iter()
            .map(|c| c.triangulos.len())
            .sum::<usize>()
            > 0,
        "texto das cotas e hachuras sólidas viram triângulos"
    );
    assert_eq!(j1.fundo, FUNDO_PAPEL);
    // Pan e mouse: o mesmo quadro com outro centro.
    let mut q2 = q.clone();
    q2.visao.deslocar_px(50.0, -20.0);
    q2.cursor = Some(Ponto2D::novo(100.0, 100.0));
    let (c2, _) = conv.converter(&q2, &opcoes);
    assert_eq!(conv.estaticas_refeitas(), 1, "pan não refaz");
    assert_eq!(c2.geracao, c1.geracao);
    assert!(Arc::ptr_eq(&c1.estatica, &c2.estatica));
    // Zoom pequeno (mesmo nível): não refaz.
    let mut q3 = q.clone();
    q3.visao.definir_escala(q.visao.escala() * 1.1);
    let _ = conv.converter(&q3, &opcoes);
    assert_eq!(conv.estaticas_refeitas(), 1, "zoom de 10% não refaz");
    // Zoom grande: muda o nível das curvas, refaz.
    let mut q4 = q.clone();
    q4.visao.definir_escala(q.visao.escala() / 8.0);
    let (c4, _) = conv.converter(&q4, &opcoes);
    assert_eq!(conv.estaticas_refeitas(), 2);
    assert!(c4.geracao > c1.geracao);
    // Mudar a escala da tela (HiDPI) refaz (as espessuras mudam).
    let _ = conv.converter(
        &q4,
        &OpcoesDoDesenho {
            escala_da_tela: 2.0,
            ..OpcoesDoDesenho::default()
        },
    );
    assert_eq!(conv.estaticas_refeitas(), 3);
}

#[test]
fn as_cores_e_as_espessuras_da_planta_gerada() {
    let mut b = Banca::nova();
    let escopo = b.escopo();
    let q = b.quadro(QueMostrar::Planta(escopo));
    let mut conv = ConversorDeQuadro::novo();
    let (c, _) = conv.converter(&q, &OpcoesDoDesenho::default());
    let todos: Vec<_> = c.estatica.iter().flat_map(|c| &c.segmentos).collect();
    // O branco (parede, ACI 7) virou a tinta; nenhuma linha ficou branca no papel.
    assert!(todos.iter().any(|s| s.cor == TINTA), "parede em tinta");
    assert!(
        todos
            .iter()
            .all(|s| !(s.cor[0] > 235 && s.cor[1] > 235 && s.cor[2] > 235)),
        "nada branco sobre o papel"
    );
    // A parede (0,5 mm) é mais grossa que a hachura (0,13 mm): a espessura vem do modelo.
    let grossa = todos.iter().map(|s| s.largura_px).fold(0.0f32, f32::max);
    assert!(grossa > 1.8, "{grossa}");
    assert!(todos.iter().all(|s| s.largura_px >= 1.0));
}

#[test]
fn camada_esmaecida_e_fundo_esmaecido() {
    let mut b = Banca::nova();
    let escopo = b.escopo();
    let q = b.quadro(QueMostrar::Planta(escopo));
    let mut conv = ConversorDeQuadro::novo();
    let (normal, _) = conv.converter(&q, &OpcoesDoDesenho::default());
    assert!(normal.estatica.iter().all(|c| c.opacidade == 1.0));
    // Uma camada esmaecida vai para uma camada à parte, mais fraca.
    let (c, _) = conv.converter(
        &q,
        &OpcoesDoDesenho {
            camadas_esmaecidas: vec!["AX-MOVEL".into()],
            ..OpcoesDoDesenho::default()
        },
    );
    let fracas: Vec<_> = c
        .estatica
        .iter()
        .filter(|c| (c.opacidade - OPACIDADE_ESMAECIDA).abs() < 1e-6)
        .collect();
    assert_eq!(fracas.len(), 1, "uma camada esmaecida");
    assert!(!fracas[0].segmentos.is_empty());
    // Fundo esmaecido: tudo da vista gerada com a opacidade fraca.
    let (f, _) = conv.converter(
        &q,
        &OpcoesDoDesenho {
            esmaecer_fundo: true,
            ..OpcoesDoDesenho::default()
        },
    );
    assert!(f.estatica.iter().all(|c| c.opacidade < 1.0));
}

#[test]
fn o_retorno_visual_vira_camada_dinamica() {
    let mut b = Banca::nova();
    let escopo = b.escopo();
    let mut q = b.quadro(QueMostrar::Planta(escopo));
    let mut conv = ConversorDeQuadro::novo();
    let (vazia, _) = conv.converter(&q, &OpcoesDoDesenho::default());
    assert!(vazia.dinamica.is_empty(), "sem retorno visual, sem camada");
    let c = q.visao.centro;
    q.marcador = Some(MarcadorDeCaptura {
        tipo: cad2d::captura::TipoCaptura::Ponta,
        ponto: c,
    });
    q.elastico = Some((c, Ponto2D::novo(c.x + 500.0, c.y)));
    q.caixa = Some(CaixaDeSelecao {
        a: c,
        b: Ponto2D::novo(c.x - 300.0, c.y - 300.0),
        cruzada: true,
    });
    q.alcas = vec![AlcaVisivel {
        ponto: c,
        tipo: cad2d::edicao::TipoAlca::Origem1,
        quente: true,
    }];
    q.grade = Some(GradeVisivel {
        origem: Ponto2D::novo(0.0, 0.0),
        passo: 100.0,
    });
    let (d, _) = conv.converter(&q, &OpcoesDoDesenho::default());
    assert_eq!(
        conv.estaticas_refeitas(),
        1,
        "o retorno visual não refaz a estática"
    );
    // Grade e retorno visual: duas camadas dinâmicas.
    assert_eq!(d.dinamica.len(), 2, "{:?}", d.dinamica.len());
    // A grade tem pontos (passo de 100 mm a ~5 mm por pixel = 20 px: aparece).
    assert!(d.dinamica[0].segmentos.len() > 50);
    // Passo denso demais: some.
    q.grade = Some(GradeVisivel {
        origem: Ponto2D::novo(0.0, 0.0),
        passo: 1.0,
    });
    let (d2, _) = conv.converter(&q, &OpcoesDoDesenho::default());
    assert_eq!(d2.dinamica.len(), 1, "grade densa demais não é desenhada");
    // A caixa cruzada é tracejada: muitos segmentos curtos.
    assert!(d2.dinamica[0].segmentos.len() > 30);
}

// ---------------------------------------------------------------- com GPU

#[test]
fn a_planta_aparece_com_paredes_hachura_e_o_papel_no_resto() {
    let (_g, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador2D::novo(&device, &queue);
    let mut conv = ConversorDeQuadro::novo();
    let mut b = Banca::nova();
    let escopo = b.escopo();
    let q = b.quadro(QueMostrar::Planta(escopo));
    let img = desenhar(&mut r, &mut conv, &q, 1.0);
    gravar(&img, "planta");
    // Onde fica a parede sul (y de -150 a 0) no meio do comprimento: tem tinta.
    let sul = q.visao.para_tela(Ponto2D::novo(1500.0, -75.0));
    let (sx, sy) = (sul.0 as u32, sul.1 as u32);
    // A caixa cobre a espessura inteira da parede (150 mm, ~19 px nesta escala). Com 12 px de
    // altura a contagem caía na fase da hachura: 24 no lavapipe, abaixo do limiar de 25.
    let na_parede = tinta_em(&img, sx - 10, sy - 12, sx + 10, sy + 12);
    // Um canto da sala sem móvel, cota nem texto: papel.
    let meio = q.visao.para_tela(Ponto2D::novo(800.0, 2300.0));
    let (mx, my) = (meio.0 as u32, meio.1 as u32);
    let no_meio = tinta_em(&img, mx - 10, my - 10, mx + 10, my + 10);
    assert!(
        na_parede > 25 && no_meio == 0,
        "parede {na_parede} px de tinta, canto livre da sala {no_meio}"
    );
    // O canto do quadro é papel.
    assert!(e_papel(pixel(&img, 2, 2)));
    // A hachura diagonal (ACI 8, cinza #414141) dentro da parede, ao lado do contorno de tinta.
    let cinza = (sy - 6..sy + 6)
        .flat_map(|y| (sx - 10..sx + 10).map(move |x| (x, y)))
        .filter(|&(x, y)| {
            let p = pixel(&img, x, y);
            // Cinza neutro entre a hachura cheia (#414141) e o papel (a linha fina é suavizada).
            let (mn, mx) = (p[0].min(p[1]).min(p[2]), p[0].max(p[1]).max(p[2]));
            (0x40..0xe0).contains(&p[0]) && mx - mn <= 10
        })
        .count();
    assert!(cinza >= 4, "pixels da hachura cinza: {cinza}");
}

#[test]
fn o_marcador_a_caixa_e_a_selecao_aparecem_sobre_a_planta() {
    let (_g, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador2D::novo(&device, &queue);
    let mut conv = ConversorDeQuadro::novo();
    let mut b = Banca::nova();
    let escopo = b.escopo();
    let mut q = b.quadro(QueMostrar::Planta(escopo));
    let vazio = Ponto2D::novo(1800.0, 1500.0);
    q.marcador = Some(MarcadorDeCaptura {
        tipo: cad2d::captura::TipoCaptura::Ponta,
        ponto: vazio,
    });
    q.elastico = Some((Ponto2D::novo(1000.0, 1000.0), Ponto2D::novo(2600.0, 2100.0)));
    q.caixa = Some(CaixaDeSelecao {
        a: Ponto2D::novo(500.0, 400.0),
        b: Ponto2D::novo(1300.0, 800.0),
        cruzada: false,
    });
    q.alcas = vec![
        AlcaVisivel {
            ponto: Ponto2D::novo(2400.0, 800.0),
            tipo: cad2d::edicao::TipoAlca::Origem1,
            quente: false,
        },
        AlcaVisivel {
            ponto: Ponto2D::novo(2800.0, 800.0),
            tipo: cad2d::edicao::TipoAlca::Origem2,
            quente: true,
        },
    ];
    q.grade = Some(GradeVisivel {
        origem: Ponto2D::novo(0.0, 0.0),
        passo: 200.0,
    });
    let img = desenhar(&mut r, &mut conv, &q, 1.0);
    gravar(&img, "planta-retorno-visual");
    // O marcador em latão: o lado esquerdo do quadrado de 14 px em torno do ponto.
    let t = q.visao.para_tela(vazio);
    let (x, y) = (t.0 as i32, t.1 as i32);
    let perto_do_latao = (-9..=9)
        .flat_map(|dy| (-9..=9).map(move |dx| (dx, dy)))
        .filter(|&(dx, dy)| {
            let p = pixel(&img, (x + dx) as u32, (y + dy) as u32);
            (0..3).all(|i| (i32::from(p[i]) - i32::from(LATAO[i])).abs() < 30)
        })
        .count();
    assert!(
        perto_do_latao > 20,
        "marcador de latão: {perto_do_latao} px"
    );
    // A alça fria é azul no centro; a quente, laranja.
    let fria = q.visao.para_tela(Ponto2D::novo(2400.0, 800.0));
    let p = pixel(&img, fria.0 as u32, fria.1 as u32);
    assert!(
        (0..3).all(|i| (i32::from(p[i]) - i32::from(AZUL_DA_SELECAO[i])).abs() < 12),
        "alça fria {p:?}"
    );
    let quente = q.visao.para_tela(Ponto2D::novo(2800.0, 800.0));
    let p = pixel(&img, quente.0 as u32, quente.1 as u32);
    assert!(p[0] > 200 && p[2] < 60, "alça quente {p:?}");
    // A caixa de janela: o interior é azul bem clara (não papel).
    let dentro = q.visao.para_tela(Ponto2D::novo(900.0, 600.0));
    let p = pixel(&img, dentro.0 as u32, dentro.1 as u32);
    assert!(!e_papel(p) && p[2] > p[0], "interior da caixa {p:?}");
}

#[test]
fn elevacao_corte_e_detalhe_tem_conteudo_e_gravam_as_capturas() {
    let (_g, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador2D::novo(&device, &queue);
    let mut b = Banca::nova();
    let escopo = b.escopo();
    // A parede sul (a primeira) vista de dentro: o observador olha para o sul.
    let sul = b
        .projeto
        .paredes()
        .iter()
        .find(|(_, p)| p.inicio.y == 0.0 && p.fim.y == 0.0)
        .map(|(i, _)| i)
        .expect("a parede sul");
    let movel = b.projeto.moveis().iter().map(|(i, _)| i).next().unwrap();
    let vistas = [
        (
            "elevacao-sul",
            QueMostrar::Elevacao {
                parede: sul,
                olhando_para: Cardinal::Sul,
            },
        ),
        (
            "corte",
            QueMostrar::Corte {
                escopo,
                de: Ponto2D::novo(-300.0, 300.0),
                ate: Ponto2D::novo(3900.0, 300.0),
                olhar: Olhar::ParaEsquerda,
            },
        ),
        ("detalhe-do-movel", QueMostrar::Detalhe(movel)),
    ];
    let mut anteriores: Vec<Vec<u8>> = Vec::new();
    for (nome, que) in vistas {
        // Um conversor novo por vista, no mesmo renderizador: a geração é única no processo, então
        // o renderizador não confunde a cena nova com a que já tem.
        let mut conv = ConversorDeQuadro::novo();
        let q = b.quadro(que);
        assert!(
            q.fundo.is_some(),
            "{nome}: a vista não saiu ({:?}) {:?}",
            b.planta.erro_da_vista(),
            q.avisos
        );
        let img = desenhar(&mut r, &mut conv, &q, 1.0);
        let n = tinta_em(&img, 0, 0, LARGURA, ALTURA);
        assert!(n > 2000, "{nome}: só {n} px de tinta");
        // O canto é papel; o desenho cabe no quadro com margem.
        assert!(e_papel(pixel(&img, 2, 2)), "{nome}");
        assert!(
            anteriores.iter().all(|a| *a != img.dados),
            "{nome} saiu igual a uma vista anterior"
        );
        anteriores.push(img.dados.clone());
        gravar(&img, nome);
    }
}

#[test]
fn desenho_livre_aparece_por_cima_da_vista_gerada() {
    let (_g, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador2D::novo(&device, &queue);
    let mut conv = ConversorDeQuadro::novo();
    let mut b = Banca::nova();
    let escopo = b.escopo();
    b.planta.mostrar(QueMostrar::Planta(escopo));
    {
        let mut mundo = Mundo::novo(&mut b.projeto, &mut b.historico);
        // Uma linha de 1,8 m no meio da sala, com os comandos da própria planta.
        b.planta.linha_enter(&mut mundo, "L");
        b.planta.linha_enter(&mut mundo, "1000,1500");
        b.planta.linha_enter(&mut mundo, "2800,1500");
        b.planta.linha_enter(&mut mundo, "");
        b.planta.enquadrar_tudo(&mundo);
    }
    let mundo = Mundo::novo(&mut b.projeto, &mut b.historico);
    let q = b.planta.quadro(&mundo);
    let img = desenhar(&mut r, &mut conv, &q, 1.0);
    let t = q.visao.para_tela(Ponto2D::novo(1900.0, 1500.0));
    let n = tinta_em(
        &img,
        t.0 as u32 - 8,
        t.1 as u32 - 3,
        t.0 as u32 + 8,
        t.1 as u32 + 3,
    );
    assert!(n > 20, "a linha do desenho livre aparece: {n}");
    gravar(&img, "planta-com-desenho-livre");
}

#[test]
fn pan_e_zoom_nao_reenviam_a_estatica_para_a_gpu() {
    let (_g, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador2D::novo(&device, &queue);
    let mut conv = ConversorDeQuadro::novo();
    let mut b = Banca::nova();
    let escopo = b.escopo();
    let mut q = b.quadro(QueMostrar::Planta(escopo));
    let a = desenhar(&mut r, &mut conv, &q, 1.0);
    for passo in 0..5 {
        q.visao.deslocar_px(13.0, 7.0 + f64::from(passo));
        let _ = desenhar(&mut r, &mut conv, &q, 1.0);
    }
    assert_eq!(r.estatisticas().envios_da_estatica, 1);
    assert_eq!(r.estatisticas().quadros, 6);
    // Voltando ao quadro original sai a mesma imagem (determinística).
    let q0 = b.quadro(QueMostrar::Planta(escopo));
    let a2 = desenhar(&mut r, &mut conv, &q0, 1.0);
    assert_eq!(a.dados, a2.dados);
}

/// Medida do caminho inteiro com 100 mil linhas no desenho livre: montar o quadro (5C), convertê-lo
/// em primitivas, subir para a GPU e desenhar. Rodar:
/// `cargo test -p editor --release --test planta_desenho2d -- --ignored --nocapture`.
#[test]
#[ignore = "medida de desempenho: rode em release com --ignored --nocapture"]
fn desempenho_cem_mil_linhas_do_quadro_a_textura() {
    use modelo::{Desenho2D, Documento2D, DonoDesenho, Entidade2D, Forma2D, Linha, Vetor3D};
    use std::time::Instant;
    let (_g, device, queue) = precisa_de_gpu!();
    let mut r = Renderizador2D::novo(&device, &queue);
    let mut conv = ConversorDeQuadro::novo();
    let mut b = Banca {
        projeto: modelo::Projeto::novo("Carga"),
        historico: Historico::default(),
        planta: Planta::nova(),
    };
    b.planta
        .definir_tamanho(f64::from(LARGURA), f64::from(ALTURA));
    let mut doc = Documento2D::novo();
    for j in 0..250 {
        for i in 0..400 {
            let (x, y) = (f64::from(i) * 20.0, f64::from(j) * 20.0);
            doc.modelo.push(Entidade2D::nova(Forma2D::Linha(Linha {
                inicio: Vetor3D::novo(x, y, 0.0),
                fim: Vetor3D::novo(x + 15.0, y + 5.0, 0.0),
            })));
        }
    }
    b.projeto
        .transacao("carga", |tx| {
            Ok(tx.inserir(Desenho2D {
                dono: DonoDesenho::Projeto,
                nome: "Carga".into(),
                documento: doc,
                origem: modelo::OrigemDesenho::Livre,
            }))
        })
        .unwrap();
    let t = Instant::now();
    let q = b.quadro(QueMostrar::Desenho);
    println!("quadro (exibição, captura e índice): {:?}", t.elapsed());
    let t = Instant::now();
    let (cena, janela) = conv.converter(&q, &OpcoesDoDesenho::default());
    println!(
        "converter o quadro ({} segmentos): {:?}",
        cena.estatica
            .iter()
            .map(|c| c.segmentos.len())
            .sum::<usize>(),
        t.elapsed()
    );
    let (l, a) = q.visao.tamanho();
    let t = Instant::now();
    let _ = r.desenhar(&cena, &janela, l as u32, a as u32);
    let _ = r.ler_imagem_cor();
    println!(
        "primeiro desenho (envio + desenho + leitura): {:?}",
        t.elapsed()
    );
    // Pan: o mesmo quadro, só o uniforme muda.
    let mut q2 = q.clone();
    let t = Instant::now();
    for k in 0..10 {
        q2.visao.deslocar_px(7.0, f64::from(k));
        let (cena, janela) = conv.converter(&q2, &OpcoesDoDesenho::default());
        let _ = r.desenhar(&cena, &janela, l as u32, a as u32);
        let _ = r.ler_imagem_cor();
    }
    println!(
        "quadro de pan (converter + desenhar + ler), média de 10: {:?}",
        t.elapsed() / 10
    );
    assert_eq!(r.estatisticas().envios_da_estatica, 1);
    assert_eq!(conv.estaticas_refeitas(), 1);
}
