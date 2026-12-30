//! A vista 3D no navegador (T0-c2): o `vista3d` desenha o projeto com WebGPU numa textura, e um
//! passe mínimo copia essa textura para o `<canvas>`. Só existe no alvo do navegador (wasm).
//!
//! - Cena leve: as chapas e a obra. As decorações importadas ficam de fora (cenas importadas
//!   vazias, como o `peso.rs` do editor faz), e o desenho é o sombreado com arestas do desktop, sem
//!   o Realista e sem a luz indireta.
//! - Desenha só quando algo muda (um gesto, o redimensionamento, o "Ajustar"), um quadro por
//!   `requestAnimationFrame`. Sem laço contínuo: economia de bateria.
//! - Sem WebGPU, ou se a placa perde o dispositivo, a tela diz o que houve e a planta continua.
//!
//! Os gestos e as contas de órbita estão em [`crate::orbita`] (sem web_sys, testados no Linux).

use std::cell::RefCell;
use std::ops::Deref;
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use leptos::html;
use leptos::prelude::*;
use modelo::Projeto;
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use wasm_bindgen_futures::spawn_local;
use web_sys::{Element, HtmlCanvasElement, PointerEvent, ResizeObserver};

use vista3d::realista::Capacidades;
use vista3d::{
    CameraVista, CenaVista, CenasImportadas, ModoVista, OpcoesDesenho, Projecao, Renderizador, V3,
    camera_isometrica_para,
};

use crate::orbita::{GestosOrbita, Medidas, Orbita, direcao_do_olho, tamanho_do_alvo};
use crate::pe_do_desenho::{grupo_do_zoom, pe_do_desenho};

/// O mesmo passe de cópia para qualquer formato de tela: lê a textura de cor pixel a pixel (a
/// mesma resolução, então não há filtro) e escreve no quadro da tela. Um triângulo cobre a tela.
const PASSE_DE_COPIA: &str = r#"
@group(0) @binding(0) var origem: texture_2d<f32>;

@vertex
fn vertice(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let x = f32((i << 1u) & 2u);
    let y = f32(i & 2u);
    return vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
}

@fragment
fn pixel(@builtin(position) posicao: vec4<f32>) -> @location(0) vec4<f32> {
    return textureLoad(origem, vec2<i32>(posicao.xy), 0);
}
"#;

/// O observador de tamanho e a função que ele chama (guardada para não ser solta antes da hora).
type ObservadorDeTela = (ResizeObserver, Closure<dyn FnMut(js_sys::Array)>);

/// Em que pé está a vista: o que a tela mostra no lugar do desenho.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EstadoVista {
    /// Pedindo a placa de vídeo e preparando o desenho.
    Iniciando,
    /// Desenhando: o canvas aparece.
    Pronto,
    /// O navegador não tem WebGPU (ou não há adaptador).
    SemWebGpu,
    /// A placa perdeu o dispositivo (a tela pode ter ido para o fundo, por exemplo).
    Perdido,
    /// Algo mais falhou ao preparar (a criação da superfície ou do dispositivo).
    Falhou,
}

/// O que sai da preparação: a superfície e o desenho prontos para quadros.
struct Gpu {
    dispositivo: wgpu::Device,
    fila: wgpu::Queue,
    superficie: wgpu::Surface<'static>,
    /// A configuração que o `wgpu` escolheu para o navegador (formato e modo de alfa); o tamanho
    /// entra em `configurar_tamanho`.
    configuracao: wgpu::SurfaceConfiguration,
    renderizador: Renderizador,
    copia: wgpu::RenderPipeline,
    grupo_layout: wgpu::BindGroupLayout,
    /// Tamanho em pixels do alvo, como foi configurado na superfície.
    tamanho: (u32, u32),
    /// Instância e adaptador, guardados só para ficarem vivos junto com o dispositivo.
    _instancia: wgpu::Instance,
    _adaptador: wgpu::Adapter,
    /// Verdadeiro enquanto esta GPU está em uso. O gancho de perda do dispositivo só mostra o erro
    /// se ainda estiver: uma GPU já trocada ou solta não deve mexer na tela.
    vivo: Arc<AtomicBool>,
}

impl Drop for Gpu {
    fn drop(&mut self) {
        // Antes de destruir: a perda de propósito não deve mexer na tela (o gancho confere `vivo`).
        self.vivo.store(false, Ordering::SeqCst);
        // O `wgpu` no navegador não solta nada ao ser descartado (os `Drop` são vazios); sem isto
        // cada ida à aba 3D deixaria o dispositivo e os alvos de GPU esperando o coletor de lixo.
        self.dispositivo.destroy();
    }
}

/// A cena leve do projeto aberto e o enquadramento, montados uma vez (a primeira vez que a aba 3D
/// é aberta) e guardados na tela do projeto. Clonar é barato: são ponteiros e uma lista de cantos.
#[derive(Clone)]
pub struct CenaDaVista {
    cena: Arc<CenaVista>,
    /// Os cantos da cena (para enquadrar): vazio se não há nada para desenhar.
    pontos: Arc<Vec<V3>>,
    /// Diagonal da cena (pelo menos 1 mm): escala os planos da câmera e o deslocamento máximo.
    diagonal: f64,
    /// Centro do enquadramento (o "Ajustar"), usado como origem da cena no `vista3d`.
    origem: V3,
    /// Quantas paredes o projeto tinha quando a cena foi montada (vai ao `data-paredes` do canvas).
    paredes: usize,
}

impl CenaDaVista {
    /// Monta a cena leve (chapas e obra, sem decorações importadas) do projeto.
    pub fn montar(projeto: &Projeto) -> CenaDaVista {
        // Esconde o que será demolido: a vizinha escondida não conta na junção.
        let mut cena = CenaVista::montar_da_obra(
            projeto,
            &CenasImportadas::new(),
            &vista3d::cena::ImagensDoCatalogo::new(),
            &vista3d::cena::MalhasDoModeloLivre::new(),
            &mut vista3d::cena::ChavesDasTexturas::new(),
            vista3d::cena::ParedesADemolir::NaoContam,
        );
        // I7: o que será demolido não aparece no 3D por padrão (o iPad ainda não tem o item de menu).
        vista3d::reforma::aplicar_fase_da_reforma(&mut cena, projeto, false);
        let caixa = cena.caixa();
        let (pontos, diagonal): (Vec<V3>, f64) = if caixa.e_vazia() {
            (Vec::new(), 2000.0)
        } else {
            (caixa.cantos().to_vec(), caixa.diagonal().max(1.0))
        };
        let origem = camera_isometrica_para(pontos.iter().copied(), 1.0).alvo;
        CenaDaVista {
            cena: Arc::new(cena),
            pontos: Arc::new(pontos),
            diagonal,
            origem,
            paredes: projeto.paredes().len(),
        }
    }
}

/// A vista de um projeto aberto: canvas, GPU (quando houver), órbita e os gestos.
struct Quadro {
    canvas: HtmlCanvasElement,
    estado: RwSignal<EstadoVista>,
    gpu: Option<Gpu>,
    /// A cena leve (chapas e obra), montada uma vez por abertura da vista.
    cena: Arc<CenaVista>,
    /// Os cantos da cena (para enquadrar): vazio se não há nada para desenhar.
    pontos: Arc<Vec<V3>>,
    /// Diagonal da cena (pelo menos 1 mm): escala os planos da câmera.
    diagonal: f64,
    /// Centro do enquadramento (o `alvo` do "Ajustar"), usado como origem da cena no `vista3d`.
    origem: V3,
    orbita: Orbita,
    /// Onde a órbita fica guardada na tela do projeto: a vista volta igual quando se volta à aba.
    guardada: RwSignal<Orbita>,
    gestos: GestosOrbita,
    /// Cada "Tentar de novo" ou montagem ganha um número: uma preparação antiga que termine tarde
    /// não sobrescreve a nova.
    geracao: u64,
    /// Há um quadro agendado no `requestAnimationFrame`?
    pendente: bool,
    /// Falso depois que a tela saiu da página: nada mais desenha nem agenda.
    ativo: bool,
    observador: Option<ObservadorDeTela>,
}

impl Quadro {
    /// Solta a GPU e o observador. Chamado quando a vista sai da página.
    fn encerrar(&mut self) {
        self.ativo = false;
        if let Some((observador, _cb)) = self.observador.take() {
            observador.disconnect();
        }
        self.gpu = None;
    }
}

/// A janela do navegador tem WebGPU? (`navigator.gpu` existe e é um objeto.)
fn webgpu_disponivel() -> bool {
    let Some(janela) = web_sys::window() else {
        return false;
    };
    let navegador = janela.navigator();
    js_sys::Reflect::get(&navegador, &"gpu".into())
        .map(|gpu| gpu.is_object())
        .unwrap_or(false)
}

/// Por que não foi possível montar a GPU.
enum ErroGpu {
    SemWebGpu,
    Falhou,
}

/// Pede o adaptador, o dispositivo e a superfície, e prepara o desenho e o passe de cópia.
async fn preparar(
    canvas: HtmlCanvasElement,
    cena: Arc<CenaVista>,
    origem: V3,
    estado: RwSignal<EstadoVista>,
) -> Result<Gpu, ErroGpu> {
    let instancia = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let superficie = instancia
        .create_surface(wgpu::SurfaceTarget::Canvas(canvas))
        .map_err(|_| ErroGpu::Falhou)?;
    let adaptador = instancia
        .request_adapter(&wgpu::RequestAdapterOptions {
            compatible_surface: Some(&superficie),
            ..Default::default()
        })
        .await
        .map_err(|_| ErroGpu::SemWebGpu)?;
    let (dispositivo, fila) = adaptador
        .request_device(&wgpu::DeviceDescriptor {
            label: Some("vista 3D"),
            // De propósito: pede todos os limites do adaptador, porque o `vista3d` divide as malhas
            // pelo tamanho máximo de buffer da placa (`blocos.rs`).
            required_limits: adaptador.limits(),
            ..Default::default()
        })
        .await
        .map_err(|_| ErroGpu::Falhou)?;

    // A placa perdeu o dispositivo: a tela mostra o erro e o "Tentar de novo" na hora.
    let vivo = Arc::new(AtomicBool::new(true));
    let ainda_em_uso = Arc::clone(&vivo);
    dispositivo.set_device_lost_callback(move |_razao, _mensagem| {
        if ainda_em_uso.load(Ordering::SeqCst) {
            estado.set(EstadoVista::Perdido);
        }
    });

    let capacidades = Capacidades::do_adaptador(&adaptador);
    let mut renderizador = Renderizador::novo_com_capacidades(&dispositivo, &fila, capacidades);
    renderizador.definir_cena(cena, origem);

    let configuracao = superficie
        .get_default_config(&adaptador, 1, 1)
        .ok_or(ErroGpu::Falhou)?;
    let (copia, grupo_layout) = passe_de_copia(&dispositivo, configuracao.format);
    Ok(Gpu {
        _instancia: instancia,
        _adaptador: adaptador,
        dispositivo,
        fila,
        superficie,
        configuracao,
        renderizador,
        copia,
        grupo_layout,
        tamanho: (0, 0),
        vivo,
    })
}

/// O passe que copia a textura de cor para o quadro da tela (um triângulo, sem vértices).
fn passe_de_copia(
    dispositivo: &wgpu::Device,
    formato: wgpu::TextureFormat,
) -> (wgpu::RenderPipeline, wgpu::BindGroupLayout) {
    let modulo = dispositivo.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("copia para o canvas"),
        source: wgpu::ShaderSource::Wgsl(PASSE_DE_COPIA.into()),
    });
    let grupo_layout = dispositivo.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("copia para o canvas"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        }],
    });
    let layout = dispositivo.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("copia para o canvas"),
        bind_group_layouts: &[Some(&grupo_layout)],
        immediate_size: 0,
    });
    let copia = dispositivo.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("copia para o canvas"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &modulo,
            entry_point: Some("vertice"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: &modulo,
            entry_point: Some("pixel"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: formato,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    });
    (copia, grupo_layout)
}

/// Altura visível (em mm do mundo, na vertical) do enquadramento do projeto com o aspecto dado: o
/// "Ajustar" com zoom 1. A projeção é a paralela (ortogonal) do editor.
fn altura_base(pontos: &[V3], aspecto: f64) -> f64 {
    match camera_isometrica_para(pontos.iter().copied(), aspecto).projecao {
        Projecao::Ortogonal { altura } => altura,
        Projecao::Perspectiva { .. } => 2000.0,
    }
}

/// As medidas da área para o gesto: milímetros por pixel no "Ajustar" e o limite do deslocamento.
fn medidas_da_area(q: &Quadro, largura: f64, altura: f64) -> Medidas {
    Medidas {
        largura_px: largura,
        altura_px: altura,
        mm_por_px: altura_base(&q.pontos, largura / altura) / altura,
        limite_mm: q.diagonal,
    }
}

/// A câmera da órbita: o enquadramento isométrico do projeto (com o aspecto da área) girado,
/// aproximado e deslocado conforme `orbita`. O alvo é o centro da cena mais o deslocamento, que
/// já está em milímetros no plano da imagem.
fn camera_da_orbita(
    pontos: &[V3],
    orbita: &Orbita,
    origem: V3,
    aspecto: f64,
    diagonal: f64,
) -> CameraVista {
    let altura = altura_base(pontos, aspecto) / orbita.zoom;
    let para_olho = direcao_do_olho(orbita.azimute, orbita.elevacao);
    let frente = [-para_olho[0], -para_olho[1], -para_olho[2]];
    let direita = [orbita.azimute.cos(), orbita.azimute.sin(), 0.0];
    let cima = normalizar(produto_vetorial(direita, frente));
    let (du, dv) = (orbita.deslocamento[0], orbita.deslocamento[1]);
    let alvo = [
        origem[0] + direita[0] * du + cima[0] * dv,
        origem[1] + direita[1] * du + cima[1] * dv,
        origem[2] + direita[2] * du + cima[2] * dv,
    ];
    let distancia = 1.5 * diagonal + 1000.0;
    CameraVista {
        olho: [
            alvo[0] + para_olho[0] * distancia,
            alvo[1] + para_olho[1] * distancia,
            alvo[2] + para_olho[2] * distancia,
        ],
        alvo,
        cima,
        projecao: Projecao::Ortogonal { altura },
        // Folga grande: a cena fica dentro dos planos em qualquer ângulo e deslocamento.
        perto: distancia - 2.0 * diagonal,
        longe: distancia + 2.0 * diagonal,
    }
}

fn produto_vetorial(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn normalizar(a: V3) -> V3 {
    let n = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
    if n > 1e-12 {
        [a[0] / n, a[1] / n, a[2] / n]
    } else {
        a
    }
}

/// Configura a superfície no tamanho pedido (e o canvas, que guarda o tamanho do desenho).
fn configurar_tamanho(gpu: &mut Gpu, canvas: &HtmlCanvasElement, largura: u32, altura: u32) {
    canvas.set_width(largura);
    canvas.set_height(altura);
    let mut configuracao = gpu.configuracao.clone();
    configuracao.usage = wgpu::TextureUsages::RENDER_ATTACHMENT;
    configuracao.width = largura;
    configuracao.height = altura;
    gpu.superficie.configure(&gpu.dispositivo, &configuracao);
    gpu.tamanho = (largura, altura);
}

/// Desenha um quadro (se a área tem tamanho e a GPU está pronta) e o copia para o canvas.
fn desenhar(q: &mut Quadro) {
    if !q.ativo {
        return;
    }
    let (largura_css, altura_css, dpr) = match web_sys::window() {
        Some(janela) => {
            let el: &Element = q.canvas.as_ref();
            (
                f64::from(el.client_width()),
                f64::from(el.client_height()),
                janela.device_pixel_ratio(),
            )
        }
        None => return,
    };
    let (largura, altura) = tamanho_do_alvo(largura_css, altura_css, dpr);
    if largura == 0 || altura == 0 {
        return;
    }
    // Sem o "Pronto" (perdeu a placa, ou ainda montando) não há o que desenhar.
    if q.estado.get_untracked() != EstadoVista::Pronto {
        return;
    }
    let canvas = q.canvas.clone();
    let Some(gpu) = q.gpu.as_mut() else {
        return;
    };
    if gpu.tamanho != (largura, altura) {
        configurar_tamanho(gpu, &canvas, largura, altura);
    }

    let aspecto = f64::from(largura) / f64::from(altura);
    let camera = camera_da_orbita(&q.pontos, &q.orbita, q.origem, aspecto, q.diagonal);
    let opcoes = OpcoesDesenho {
        modo: ModoVista::SombreadoComArestas,
        ..OpcoesDesenho::default()
    };
    let textura = gpu.renderizador.desenhar(&camera, &opcoes, largura, altura);

    let quadro = match gpu.superficie.get_current_texture() {
        wgpu::CurrentSurfaceTexture::Success(t) | wgpu::CurrentSurfaceTexture::Suboptimal(t) => t,
        wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
            // A superfície pediu para ser refeita: a próxima mudança de tamanho a reconfigura.
            gpu.tamanho = (0, 0);
            return;
        }
        _ => return,
    };
    let origem_vista = textura.create_view(&wgpu::TextureViewDescriptor::default());
    let destino = quadro
        .texture
        .create_view(&wgpu::TextureViewDescriptor::default());
    let grupo = gpu
        .dispositivo
        .create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("copia para o canvas"),
            layout: &gpu.grupo_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&origem_vista),
            }],
        });
    let mut codificador = gpu
        .dispositivo
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("copia para o canvas"),
        });
    {
        let mut passe = codificador.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("copia para o canvas"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &destino,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        passe.set_pipeline(&gpu.copia);
        passe.set_bind_group(0, Some(&grupo), &[]);
        passe.draw(0..3, 0..1);
    }
    gpu.fila.submit(Some(codificador.finish()));
    gpu.fila.present(quadro);
}

/// Agenda um quadro para o próximo `requestAnimationFrame`. Vários eventos no mesmo frame viram
/// um desenho só.
fn pedir_quadro(q: &Rc<RefCell<Quadro>>) {
    {
        let mut b = q.borrow_mut();
        if b.pendente || !b.ativo {
            return;
        }
        b.pendente = true;
    }
    let fraca: Weak<RefCell<Quadro>> = Rc::downgrade(q);
    let quadro = Closure::once_into_js(move || {
        if let Some(q) = fraca.upgrade() {
            let mut b = q.borrow_mut();
            b.pendente = false;
            desenhar(&mut b);
        }
    });
    if let Some(janela) = web_sys::window() {
        let _ = janela.request_animation_frame(quadro.unchecked_ref());
    }
}

/// Monta a GPU de novo (a primeira vez, ou no "Tentar de novo").
fn iniciar(q: &Rc<RefCell<Quadro>>) {
    let (canvas, cena, origem, geracao, estado) = {
        let mut b = q.borrow_mut();
        b.gpu = None;
        b.geracao += 1;
        (
            b.canvas.clone(),
            Arc::clone(&b.cena),
            b.origem,
            b.geracao,
            b.estado,
        )
    };
    if !webgpu_disponivel() {
        estado.set(EstadoVista::SemWebGpu);
        return;
    }
    estado.set(EstadoVista::Iniciando);
    let q = Rc::clone(q);
    spawn_local(async move {
        let resultado = preparar(canvas, cena, origem, estado).await;
        let mut b = q.borrow_mut();
        // Só vale a preparação da última vez que se pediu, e se a vista ainda está na página.
        if !b.ativo || b.geracao != geracao {
            return;
        }
        match resultado {
            Ok(gpu) => {
                b.gpu = Some(gpu);
                b.estado.set(EstadoVista::Pronto);
                drop(b);
                pedir_quadro(&q);
            }
            Err(ErroGpu::SemWebGpu) => b.estado.set(EstadoVista::SemWebGpu),
            Err(ErroGpu::Falhou) => b.estado.set(EstadoVista::Falhou),
        }
    });
}

/// Posição do ponteiro dentro da área do canvas, em pixels de CSS.
fn ponto_na_area(el: &Element, ev: &PointerEvent) -> crate::gesto::Ponto {
    let caixa = el.get_bounding_client_rect();
    crate::gesto::Ponto {
        x: f64::from(ev.client_x()) - caixa.left(),
        y: f64::from(ev.client_y()) - caixa.top(),
    }
}

/// Põe a órbita nova na vista e a guarda na tela do projeto (para voltar a ela ao reabrir a aba).
fn definir_orbita(q: &mut Quadro, nova: Orbita) {
    q.orbita = nova;
    q.guardada.set(nova);
}

/// O pé da vista 3D: a frase e o zoom (`grupo_do_zoom`). O zoom e o "Ajustar" do pé fazem a mesma conta dos gestos e
/// de `ao_ajustar`. A órbita nova sai antes do `borrow_mut`: o `RefCell` entra em pânico com dois empréstimos ao
/// mesmo tempo. O zoom usa a diagonal da cena, como o limite dos gestos.
fn pe_da_vista_3d(
    orbita: RwSignal<Orbita>,
    quadro: Rc<RefCell<Option<Rc<RefCell<Quadro>>>>>,
    diagonal: f64,
) -> impl IntoView {
    let para_zoom = Rc::clone(&quadro);
    let aproximar = move |fator: f64| {
        let Some(q) = para_zoom.borrow().clone() else {
            return;
        };
        let nova = q.borrow().orbita.com_zoom(fator, diagonal);
        definir_orbita(&mut q.borrow_mut(), nova);
        pedir_quadro(&q);
    };
    let para_ajustar = quadro;
    let ajustar = move || {
        let Some(q) = para_ajustar.borrow().clone() else {
            return;
        };
        definir_orbita(&mut q.borrow_mut(), Orbita::INICIAL);
        pedir_quadro(&q);
    };
    pe_do_desenho(
        "Um dedo gira. Dois dedos ampliam e deslocam.",
        grupo_do_zoom(
            move || orbita.get().zoom <= crate::orbita::ZOOM_MINIMO,
            move || orbita.get().zoom >= crate::orbita::ZOOM_MAXIMO,
            aproximar,
            ajustar,
        ),
    )
}

/// A vista 3D do projeto aberto. Monta o canvas e a GPU; sai da página com a aba da planta. A cena
/// e a órbita vêm da tela do projeto, então voltar à aba não as recalcula nem perde a vista.
#[component]
pub fn Vista3d(cena: CenaDaVista, revisao: u64, orbita: RwSignal<Orbita>) -> impl IntoView {
    let canvas_ref = NodeRef::<html::Canvas>::new();
    let estado = RwSignal::new(EstadoVista::Iniciando);
    let CenaDaVista {
        cena,
        pontos,
        diagonal,
        origem,
        paredes,
    } = cena;

    // Guarda a vista atual para o "Ajustar" e os gestos, e para soltar a GPU ao sair da página.
    let quadro: Rc<RefCell<Option<Rc<RefCell<Quadro>>>>> = Rc::new(RefCell::new(None));

    // Quando o canvas existe na página, cria a vista e começa a montar a GPU (uma vez só).
    let quadro_do_efeito = Rc::clone(&quadro);
    Effect::new(move |_| {
        let Some(elemento) = canvas_ref.get() else {
            return;
        };
        if quadro_do_efeito.borrow().is_some() {
            return;
        }
        let canvas: HtmlCanvasElement = elemento.deref().clone().unchecked_into();
        let q = Rc::new(RefCell::new(Quadro {
            canvas: canvas.clone(),
            estado,
            gpu: None,
            cena: Arc::clone(&cena),
            pontos: Arc::clone(&pontos),
            diagonal,
            origem,
            orbita: orbita.get_untracked(),
            guardada: orbita,
            gestos: GestosOrbita::default(),
            geracao: 0,
            pendente: false,
            ativo: true,
            observador: None,
        }));
        // O redimensionamento (girar o iPad, mostrar a aba) redesenha no tamanho novo.
        let fraca = Rc::downgrade(&q);
        let ao_mudar = Closure::<dyn FnMut(js_sys::Array)>::new(move |_entradas: js_sys::Array| {
            if let Some(q) = fraca.upgrade() {
                pedir_quadro(&q);
            }
        });
        if let Ok(observador) = ResizeObserver::new(ao_mudar.as_ref().unchecked_ref()) {
            observador.observe(canvas.as_ref());
            q.borrow_mut().observador = Some((observador, ao_mudar));
        }
        *quadro_do_efeito.borrow_mut() = Some(Rc::clone(&q));
        iniciar(&q);
    });

    // Ao sair da página, a GPU e o observador são soltos (a GPU por `Drop`, que destrói o
    // dispositivo) e nada mais desenha. O valor fica num `StoredValue` local: o navegador roda numa
    // thread só, e o `on_cleanup` só pede que a função seja `Send`.
    let quadro_ao_sair = StoredValue::new_local(Rc::clone(&quadro));
    on_cleanup(move || {
        let vista = quadro_ao_sair
            .try_with_value(|guardada| guardada.borrow_mut().take())
            .flatten();
        if let Some(q) = vista {
            q.borrow_mut().encerrar();
        }
    });

    let para_pressionar = Rc::clone(&quadro);
    let para_mover = Rc::clone(&quadro);
    let para_soltar = Rc::clone(&quadro);
    let para_cancelar = Rc::clone(&quadro);
    let para_ajustar = Rc::clone(&quadro);
    let para_tentar = Rc::clone(&quadro);

    let ao_pressionar = move |ev: PointerEvent| {
        let Some(q) = para_pressionar.borrow().clone() else {
            return;
        };
        let Some(el) = ev
            .current_target()
            .and_then(|t| t.dyn_into::<Element>().ok())
        else {
            return;
        };
        let _ = el.set_pointer_capture(ev.pointer_id());
        let ponto = ponto_na_area(&el, &ev);
        let mut b = q.borrow_mut();
        let vista = b.orbita;
        b.gestos.pressionar(ev.pointer_id(), ponto, vista);
    };
    let ao_mover = move |ev: PointerEvent| {
        let Some(q) = para_mover.borrow().clone() else {
            return;
        };
        let Some(el) = ev
            .current_target()
            .and_then(|t| t.dyn_into::<Element>().ok())
        else {
            return;
        };
        let ponto = ponto_na_area(&el, &ev);
        let medidas = medidas_da_area(
            &q.borrow(),
            f64::from(el.client_width()),
            f64::from(el.client_height()),
        );
        let nova = q
            .borrow_mut()
            .gestos
            .mover(ev.pointer_id(), ponto, &medidas);
        if let Some(nova) = nova {
            definir_orbita(&mut q.borrow_mut(), nova);
            pedir_quadro(&q);
        }
    };
    let ao_soltar = move |ev: PointerEvent| {
        let Some(q) = para_soltar.borrow().clone() else {
            return;
        };
        let Some(el) = ev
            .current_target()
            .and_then(|t| t.dyn_into::<Element>().ok())
        else {
            return;
        };
        let _ = el.release_pointer_capture(ev.pointer_id());
        let mut b = q.borrow_mut();
        let vista = b.orbita;
        b.gestos.soltar(ev.pointer_id(), vista);
    };
    let ao_cancelar = move |ev: PointerEvent| {
        let Some(q) = para_cancelar.borrow().clone() else {
            return;
        };
        let mut b = q.borrow_mut();
        let vista = b.orbita;
        b.gestos.soltar(ev.pointer_id(), vista);
    };
    let ao_ajustar = move |_| {
        let Some(q) = para_ajustar.borrow().clone() else {
            return;
        };
        definir_orbita(&mut q.borrow_mut(), Orbita::INICIAL);
        pedir_quadro(&q);
    };
    let ao_tentar = move |_| {
        let Some(q) = para_tentar.borrow().clone() else {
            return;
        };
        iniciar(&q);
    };

    view! {
        <section class="planta-secao vista3d-secao">
            <h2 class="planta-nivel">"Vista 3D"</h2>
            <div class="planta-barra">
                <p class="dica">"Arraste com um dedo para girar. Pince com dois dedos para ampliar; arraste com dois para deslocar."</p>
                <button class="botao secundario" on:click=ao_ajustar>
                    "Ajustar"
                </button>
            </div>
            <p class="aviso" class:oculto=move || estado.get() != EstadoVista::Iniciando>
                "Preparando a vista 3D…"
            </p>
            <p class="erro" role="alert" class:oculto=move || estado.get() != EstadoVista::SemWebGpu>
                "A vista 3D precisa do iPadOS 26, do iOS 26 ou de um navegador com WebGPU."
            </p>
            <div class="erro" role="alert" class:oculto=move || !matches!(estado.get(), EstadoVista::Perdido | EstadoVista::Falhou)>
                <p>
                    {move || match estado.get() {
                        EstadoVista::Perdido => "A vista 3D perdeu o acesso à placa de vídeo.",
                        _ => "Não foi possível abrir a vista 3D.",
                    }}
                </p>
                <button class="botao" on:click=ao_tentar>"Tentar de novo"</button>
            </div>
            <div class="palco">
                <canvas
                    node_ref=canvas_ref
                    class="tela3d"
                    data-revisao=revisao.to_string()
                    data-paredes=paredes.to_string()
                    class:oculto=move || estado.get() != EstadoVista::Pronto
                    on:pointerdown=ao_pressionar
                    on:pointermove=ao_mover
                    on:pointerup=ao_soltar
                    on:pointercancel=ao_cancelar
                ></canvas>
            </div>
            {pe_da_vista_3d(orbita, Rc::clone(&quadro), diagonal)}
        </section>
    }
}
