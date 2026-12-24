//! A parede vista de frente ("Detalhar parede", P2a): a face que `croqui::elevacao` lê, desenhada como quem está
//! dentro do cômodo a vê. A vista mostra a parede e os móveis (o desenho de `elevacao_tela`), a corrente de cotas,
//! o pé-direito, a altura e o peitoril de cada abertura, os pontos de instalação e a miniatura da planta. Corrigir
//! é o P2b: um toque numa cota, ou no corpo de uma porta, janela ou vão, abre um painel
//! (`painel_da_parede.rs`, com a decisão em `medir_parede`) onde se digitam as medidas da trena; o toque no
//! pé-direito corrige o do cômodo. Os gestos são os da folha (um dedo arrasta, dois ampliam), sem traço; a câmera
//! é só desta vista, e a da planta não muda. Quem decide a face é o `croqui`; aqui só se desenha e se repassa o
//! que a pessoa toca.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;

use croqui::elevacao::{self, AlvoDaFace, Face};
use js_sys::Array;
use leptos::prelude::*;
use modelo::{Id, Nivel, PontoPlanta, Projeto};
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use web_sys::{Element, KeyboardEvent, PointerEvent, ResizeObserver};

use super::Ctx;
use super::abas::{self, CroquiSinais};
use super::folha::{self, Medida};
use super::painel::{Acao as AcaoDoPainel, Quando};
use super::painel_da_parede::painel_da_parede_view;
use crate::croqui_tela::{
    self as ct, Acao, Camera, Entrada, PosicaoDoPainel, Quadro, TeclaDoValor, Tela,
};
use crate::elevacao_tela::{
    self as vista, CotaDaFace, CotaNaVista, DesenhoDaFace, Estimados, MINIATURA_PX, Miniatura,
    PontoNaVista, QualCota,
};
use crate::gesto::Ponto;
use crate::medir_parede::{
    self as medir, PainelDaAbertura, PainelDaVista, PainelDoPeDireito, Pedido, frase_do_pe_direito,
    frase_do_que_falta,
};

/// A faixa diz isto quando a parede sai do desenho (a vista volta à planta).
const MSG_SAIU: &str = "Esta parede saiu do desenho. Voltamos para a planta.";
/// O "Desfazer" da vista não passa do topo que ela guardou ao abrir.
const MSG_SEM_MAIS_DESFAZER: &str =
    "Nada mais para desfazer nesta parede. O resto se desfaz na planta.";
/// A largura da parede é palpite (cinza) quando a vista abre ou troca de lado.
const MSG_ESTIMADA: &str = "A largura desta parede ainda é estimada. Confira na planta.";
/// Parede solta: as medidas até as pontas vão pelo eixo, no lugar do aviso de estimada.
const MSG_SOLTA: &str =
    "Parede solta: as medidas até as pontas vão pelo eixo da parede, não pela face.";

/// O que a vista mostra e que não muda quando só a câmera anda: a face e o que sai dela. Refeito quando o projeto
/// muda ou a parede muda de lado.
struct Dados {
    alvo: AlvoDaFace,
    face: Face,
    cotas: Vec<CotaDaFace>,
    faixas: usize,
    estimados: Estimados,
    desenho: DesenhoDaFace,
    titulo: String,
    miniatura: Option<Miniatura>,
    outro_lado: Option<AlvoDaFace>,
}

/// O nível da vista: o escolhido na folha, ou o mais baixo do projeto. Sem nível, o provisório (só serve para ler).
fn nivel_da_vista(p: &Projeto, escolhido: Option<Id<Nivel>>, provisorio: Id<Nivel>) -> Id<Nivel> {
    escolhido
        .or_else(|| p.vista().nivel_mais_baixo())
        .unwrap_or(provisorio)
}

/// Lê a face do alvo e tudo o que sai dela. `None` se o projeto ainda não abriu; `Err` se a parede saiu do desenho.
fn ler_dados(
    ctx: Ctx,
    id: u64,
    alvo: AlvoDaFace,
    escolhido: Option<Id<Nivel>>,
    provisorio: Id<Nivel>,
) -> Option<Result<Dados, String>> {
    abas::ler(ctx, id, |p, _| -> Result<Dados, String> {
        let nivel = nivel_da_vista(p, escolhido, provisorio);
        let face = elevacao::face(p, nivel, &alvo)?;
        let estimados = vista::estimados(p, nivel, &face);
        let cotas = vista::cotas_da_face(&face, estimados);
        Ok(Dados {
            alvo,
            faixas: vista::quantas_faixas(&cotas),
            estimados,
            desenho: vista::desenho_da_face(p, &face),
            titulo: vista::titulo_da_face(p, &face),
            miniatura: vista::miniatura(p, escolhido, &alvo),
            outro_lado: elevacao::outro_lado(p, nivel, &alvo),
            cotas,
            face,
        })
    })
}

/// Enquadra a face na tela (ver `enquadrar_face`) e zera "a pessoa mexeu".
fn enquadrar(
    camera: RwSignal<Camera>,
    movida: RwSignal<bool>,
    dados: RwSignal<Option<Dados>>,
    tela: Tela,
) {
    dados.with_untracked(|d| {
        if let Some(d) = d {
            camera.set(vista::enquadrar_face(&d.face, d.faixas, tela));
        }
    });
    movida.set(false);
}

/// Aplica o que a máquina de entrada devolveu. Só a câmera importa aqui: a vista não desenha traço. Diz se a
/// câmera andou (a pessoa mexeu nela).
fn aplicar(acoes: Vec<Acao>, camera: RwSignal<Camera>, movida: RwSignal<bool>) -> bool {
    let mut andou = false;
    for acao in acoes {
        if let Acao::Camera(nova) = acao {
            camera.set(nova);
            movida.set(true);
            andou = true;
        }
    }
    andou
}

/// Grava a câmera que a pessoa deixou, com a parede (ver `CroquiSinais::camera_da_parede`).
fn guardar_camera(s: CroquiSinais, camera: RwSignal<Camera>) {
    if let Some(alvo) = s.detalhe.with_untracked(|d| d.map(|d| d.alvo)) {
        s.camera_da_parede.set(Some((alvo, camera.get_untracked())));
    }
}

/// Um contato saiu: a medida congelada só sai com o último contato. Sem gesto em curso, a vista mede de novo.
fn contato_saiu(
    entrada: &RefCell<Entrada>,
    ativos: &RefCell<BTreeSet<i32>>,
    medida: &Cell<Option<Medida>>,
    el: &Element,
    ponteiro: i32,
    tela: RwSignal<Tela>,
) {
    let sem_contato = {
        let mut ativos = ativos.borrow_mut();
        ativos.remove(&ponteiro);
        ativos.is_empty()
    };
    if sem_contato {
        medida.set(None);
    }
    if !entrada.borrow().em_gesto() {
        folha::medir_elemento(tela, el);
    }
}

/// "Desfazer" da vista: não passa do topo que a vista guardou ao abrir (ver `Detalhe::topo`). Quando o topo atual é
/// o da abertura, o próximo passo é de antes da vista: a faixa diz que o resto se desfaz na planta.
fn desfazer_na_vista(ctx: Ctx, id: u64, s: CroquiSinais) {
    let aberto = s.detalhe.with_untracked(|d| d.and_then(|d| d.topo));
    if abas::topo_do_historico(ctx, id) == aberto {
        abas::avisar_folha(ctx, id, MSG_SEM_MAIS_DESFAZER.to_owned());
        return;
    }
    abas::desfazer(ctx, id);
}

/// O nome da cota para o atributo `data-cota` (o que a cota mede).
fn data_da_cota(qual: &QualCota) -> &'static str {
    match qual {
        QualCota::Largura => "largura",
        QualCota::PeDireito => "pe-direito",
        QualCota::Trecho { .. } => "trecho",
        QualCota::LarguraDaAbertura(_) => "abertura-largura",
        QualCota::AlturaDaAbertura(_) => "abertura-altura",
        QualCota::Peitoril(_) => "abertura-peitoril",
    }
}

/// Uma cota na vista: a linha, as pontas, a chamada (se o texto saiu da linha) e o valor. Cinza se for estimada.
fn desenhar_cota(cota: &CotaDaFace, n: CotaNaVista) -> AnyView {
    let classe = if cota.estimada {
        "cota cota-estimada"
    } else {
        "cota"
    };
    let (a, b) = n.linha;
    let tracos: String = n
        .tracos
        .iter()
        .map(|(p, q)| format!("M{} {} L{} {}", p.x, p.y, q.x, q.y))
        .collect::<Vec<_>>()
        .join(" ");
    let girada =
        (n.angulo != 0.0).then(|| format!("rotate({} {} {})", n.angulo, n.texto.x, n.texto.y));
    let chamada = n.chamada.map(|(p, q)| {
        view! { <line class="cota-chamada" x1=p.x y1=p.y x2=q.x y2=q.y /> }
    });
    view! {
        <g class=classe data-cota=data_da_cota(&cota.qual)>
            <line class="cota-linha" x1=a.x y1=a.y x2=b.x y2=b.y />
            <path class="cota-tracos" d=tracos />
            {chamada}
            <text
                class="cota-valor"
                transform=girada
                x=n.texto.x
                y=n.texto.y
                text-anchor="middle"
                dominant-baseline="central"
            >
                {n.valor}
            </text>
        </g>
    }
    .into_any()
}

/// Um ponto de instalação: o círculo, a sigla ao lado e, sem altura, a guia do piso ao teto.
fn desenhar_ponto(p: PontoNaVista) -> AnyView {
    let (x, y) = (p.centro.x, p.centro.y);
    view! {
        <g class="ponto-da-parede">
            {p.guia.map(|(a, b)| {
                view! { <line class="guia-da-parede" x1=a.x y1=a.y x2=b.x y2=b.y /> }
            })}
            <circle cx=x cy=y r="7" />
            <text class="ponto-texto" x=x + 12.0 y=y dominant-baseline="central">{p.texto}</text>
        </g>
    }
    .into_any()
}

/// Os três vértices da ponta da seta, na ponta `q` (a seta vai de `p` a `q`). A ponta tem 6% da maior
/// medida, e no máximo metade da seta.
fn ponta_da_seta(p: Ponto, q: Ponto, maior: f64) -> String {
    let (dx, dy) = (q.x - p.x, q.y - p.y);
    let comprimento = dx.hypot(dy);
    if comprimento < 1e-9 {
        return String::new();
    }
    let (ux, uy) = (dx / comprimento, dy / comprimento);
    let k = (0.06 * maior).min(0.5 * comprimento);
    let base = (q.x - ux * k, q.y - uy * k);
    let (nx, ny) = (-uy * k * 0.5, ux * k * 0.5);
    format!(
        "{},{} {},{} {},{}",
        q.x,
        q.y,
        base.0 + nx,
        base.1 + ny,
        base.0 - nx,
        base.1 - ny
    )
}

/// A miniatura da planta, no canto de cima à direita da folha: a planta, a parede em azul e a seta para onde se olha.
fn miniatura_view(m: &Miniatura) -> AnyView {
    let (x, y, w, h) = m.caixa;
    let (a, b) = m.parede;
    let (p, q) = m.seta;
    let ponta = ponta_da_seta(p, q, w.max(h));
    view! {
        <svg
            class="miniatura-da-parede"
            role="img"
            aria-label="Onde esta parede fica na planta"
            width=MINIATURA_PX.0
            height=MINIATURA_PX.1
            viewBox=format!("{x} {y} {w} {h}")
            preserveAspectRatio="xMidYMid meet"
        >
            <image
                href=m.planta.url.clone()
                x=m.planta.x
                y=m.planta.y
                width=m.planta.largura
                height=m.planta.altura
                preserveAspectRatio="none"
            />
            <line class="miniatura-parede" x1=a.x y1=a.y x2=b.x y2=b.y />
            <line class="miniatura-seta" x1=p.x y1=p.y x2=q.x y2=q.y />
            <polygon class="miniatura-ponta" points=ponta />
        </svg>
    }
    .into_any()
}

/// O que o painel da parede precisa: a aba (`ctx`, `id`) e os sinais da vista (`s`), a revisão, a câmera, a
/// tela, o painel e o lado em que ele aparece. Tudo `Copy`, para cada manipulador levar uma cópia; a rolagem do
/// miolo é um `Rc` e vai à parte.
#[derive(Clone, Copy)]
struct Vista {
    ctx: Ctx,
    id: u64,
    s: CroquiSinais,
    rev: RwSignal<u64>,
    dados: RwSignal<Option<Dados>>,
    camera: RwSignal<Camera>,
    tela: RwSignal<Tela>,
    /// O painel aberto e a revisão do projeto em que ele vale (uma revisão nova o fecha).
    painel: RwSignal<Option<(u64, PainelDaVista)>>,
    posicao: RwSignal<PosicaoDoPainel>,
    /// O nível de reserva da vista (ver `nivel_da_vista`).
    provisorio: Id<Nivel>,
}

impl Vista {
    /// A parede aberta nesta vista, se há uma.
    fn alvo(self) -> Option<AlvoDaFace> {
        self.s.detalhe.with_untracked(|d| d.map(|d| d.alvo))
    }

    /// A face da parede aberta, relida do projeto (`None` se ela não pôde ser lida).
    fn ler_face(self) -> Option<Face> {
        let alvo = self.alvo()?;
        abas::ler(self.ctx, self.id, |p, _| {
            elevacao::face(
                p,
                nivel_da_vista(p, self.s.nivel.get_untracked(), self.provisorio),
                &alvo,
            )
        })
        .and_then(Result::ok)
    }

    /// Fecha o painel, sem aplicar nada.
    fn fechar(self) {
        self.painel.set(None);
    }

    /// Volta à planta: o painel, a câmera guardada e a parede aberta vão embora.
    fn voltar(self) {
        self.painel.set(None);
        self.s.camera_da_parede.set(None);
        self.s.detalhe.set(None);
    }

    /// O que o painel pede (teclado, campo, "Confirmar", "Cancelar"). As outras ações não existem aqui.
    fn executar(self, acao: AcaoDoPainel, rolagem: &Cell<i32>) {
        match acao {
            AcaoDoPainel::Tecla(tecla) => self.tecla(tecla),
            AcaoDoPainel::Campo(i) => self.escolher(i),
            AcaoDoPainel::Aplicar => self.confirmar(rolagem),
            AcaoDoPainel::Fechar => self.fechar(),
            _ => {}
        }
    }

    /// Uma tecla no campo ativo (da abertura, ou do pé-direito).
    fn tecla(self, tecla: TeclaDoValor) {
        self.painel.update(|p| match p {
            Some((_, PainelDaVista::Abertura(a))) => a.tecla(tecla),
            Some((_, PainelDaVista::PeDireito(pe))) => pe.tecla(tecla),
            _ => {}
        });
    }

    /// Dá o foco a um campo da abertura.
    fn escolher(self, i: usize) {
        self.painel.update(|p| {
            if let Some((_, PainelDaVista::Abertura(a))) = p {
                a.escolher(i);
            }
        });
    }

    /// Mostra o erro no painel aberto (o que foi digitado fica). A rolagem volta ao topo, para o erro estar à vista.
    fn erro_no_painel(self, texto: String, rolagem: &Cell<i32>) {
        rolagem.set(0);
        self.painel.update(|p| match p {
            Some((_, PainelDaVista::Abertura(a))) => a.erro = Some(texto),
            Some((_, PainelDaVista::PeDireito(pe))) => pe.erro = Some(texto),
            _ => {}
        });
    }

    /// "Confirmar": pede ao `croqui` o que o painel mostra.
    fn confirmar(self, rolagem: &Cell<i32>) {
        let Some((_, aberto)) = self.painel.get_untracked() else {
            return;
        };
        match aberto {
            PainelDaVista::Abertura(a) => self.confirmar_abertura(&a, rolagem),
            PainelDaVista::PeDireito(pe) => self.confirmar_pe_direito(&pe, rolagem),
            PainelDaVista::Explicacao { .. } => {}
        }
    }

    /// "Confirmar" de uma porta, janela ou vão. Aplicada, o painel fica aberto (com as marcas que sobraram) se a
    /// abertura ainda tem "a definir"; senão, fecha.
    fn confirmar_abertura(self, a: &PainelDaAbertura, rolagem: &Cell<i32>) {
        let pedido = match a.pedido() {
            Ok(pedido) => pedido,
            Err(motivo) => return self.erro_no_painel(motivo, rolagem),
        };
        match pedido {
            Pedido::Nada => self.fechar(),
            Pedido::Faltam => {
                rolagem.set(0);
                self.painel.update(|p| {
                    if let Some((_, PainelDaVista::Abertura(x))) = p {
                        let falta = x.falta();
                        x.aviso = frase_do_que_falta(&falta);
                    }
                })
            }
            Pedido::Aplicar { mudanca, modo } => {
                let Some(alvo) = self.alvo() else {
                    return self.fechar();
                };
                let escolhido = self.s.nivel.get_untracked();
                let id = a.id;
                let resultado = abas::editar(self.ctx, self.id, |p, _| {
                    let nivel = nivel_da_vista(p, escolhido, self.provisorio);
                    elevacao::definir_abertura_com(p, nivel, &alvo, id, &mudanca, modo)
                        .map(|r| ((), r))
                });
                match resultado {
                    Err(motivo) => self.erro_no_painel(motivo, rolagem),
                    Ok(()) => match self.ler_face() {
                        None => self.fechar(),
                        Some(face) => {
                            let mut seguinte = a.clone();
                            if seguinte.depois_de_aplicar(&face) {
                                self.fechar();
                            } else {
                                // A revisão é a nova (o `croqui` acabou de mudar): o painel vale para ela.
                                self.painel.set(Some((
                                    self.rev.get_untracked(),
                                    PainelDaVista::Abertura(seguinte),
                                )));
                                rolagem.set(0);
                            }
                        }
                    },
                }
            }
        }
    }

    /// "Confirmar" do pé-direito do cômodo. Sem mudança, só fecha; com uma, o `croqui` ajusta as paredes e a
    /// faixa conta o que aconteceu.
    fn confirmar_pe_direito(self, pe: &PainelDoPeDireito, rolagem: &Cell<i32>) {
        let valor = match pe.pedido() {
            Ok(Some(valor)) => valor,
            Ok(None) => return self.fechar(),
            Err(motivo) => return self.erro_no_painel(motivo, rolagem),
        };
        let Some(alvo) = self.alvo() else {
            return self.fechar();
        };
        let antes = self
            .dados
            .with_untracked(|d| d.as_ref().map(|d| d.face.clone()));
        let escolhido = self.s.nivel.get_untracked();
        let resultado = abas::editar(self.ctx, self.id, |p, _| {
            let nivel = nivel_da_vista(p, escolhido, self.provisorio);
            elevacao::definir_pe_direito(p, nivel, &alvo, valor)
        });
        match resultado {
            Err(motivo) => self.erro_no_painel(motivo, rolagem),
            Ok(feito) => {
                self.fechar();
                if let (Some(antes), Some(depois)) = (antes, self.ler_face()) {
                    let frase = frase_do_pe_direito(&antes, &depois, valor, feito);
                    abas::avisar_folha(self.ctx, self.id, frase);
                }
            }
        }
    }

    /// Um toque curto na vista. Só com leitura, nada abre. Senão, a cota ou o corpo tocado abre o painel dele
    /// (trocando o que estava aberto); o vazio fecha, a não ser que o painel tenha medida digitada.
    fn tocar(self, ponto: Ponto, rolagem: &Cell<i32>) {
        if abas::somente_leitura(self.ctx, self.id) {
            abas::avisar_folha(self.ctx, self.id, abas::SO_LEITURA.to_owned());
            return;
        }
        let (camera, tela) = (self.camera.get_untracked(), self.tela.get_untracked());
        let novo = self.dados.with_untracked(|d| {
            let d = d.as_ref()?;
            let na_vista = vista::cotas_na_vista(&d.cotas, camera, tela);
            let toque = medir::toque_na_vista(&d.face, &d.cotas, &na_vista, camera, tela, ponto)?;
            medir::abrir(toque, &d.face, d.estimados)
        });
        match novo {
            None => {
                // O vazio fecha o painel, a não ser que haja medida digitada (ela se perderia).
                let digitado = self.painel.with_untracked(|p| {
                    p.as_ref().is_some_and(|(_, aberto)| aberto.tem_digitado())
                });
                if !digitado {
                    self.fechar();
                }
            }
            Some(painel) => {
                // Numa porta, janela ou vão, o lado do painel sai do centro da abertura, não do toque: tocar na cota
                // do trecho não pode pôr o painel sobre a abertura. Nos outros painéis, vale o toque.
                let lugar = match &painel {
                    PainelDaVista::Abertura(a) => self
                        .dados
                        .with_untracked(|d| {
                            let ab = d.as_ref()?.face.aberturas.iter().find(|ab| ab.id == a.id)?;
                            Some(camera.para_tela(
                                PontoPlanta::novo(
                                    ab.distancia + ab.largura / 2.0,
                                    ab.peitoril + ab.altura / 2.0,
                                ),
                                tela,
                            ))
                        })
                        .unwrap_or(ponto),
                    _ => ponto,
                };
                self.painel.set(Some((self.rev.get_untracked(), painel)));
                self.posicao.set(ct::posicao_do_painel(lugar, tela));
                rolagem.set(0);
            }
        }
    }
}

/// A parede vista de frente, no lugar da folha (ver `ProjetoAberto`). Só existe com um detalhe aberto.
#[component]
pub(super) fn VistaDaParede(ctx: Ctx, id: u64) -> impl IntoView {
    let Some(s) = abas::sinais_do_croqui(ctx, id) else {
        return view! { <p class="aviso">"Este projeto não está aberto."</p> }.into_any();
    };
    let rev = abas::revisao_da_aba(ctx, id).unwrap_or_else(|| RwSignal::new(0));
    let provisorio = Id::<Nivel>::novo();
    let tela = RwSignal::new(Tela {
        largura: 1000.0,
        altura: 500.0,
    });
    let camera = RwSignal::new(Camera {
        centro: PontoPlanta::novo(0.0, 0.0),
        px_por_mm: 0.1,
    });
    let dados = RwSignal::new(None::<Dados>);
    // A pessoa mexeu na câmera (um gesto): daí em diante a tela, ao mudar de tamanho, não a reenquadra.
    let movida = RwSignal::new(false);
    let ativos = Rc::new(RefCell::new(BTreeSet::<i32>::new()));
    let medida = Rc::new(Cell::new(None::<Medida>));
    let entrada = Rc::new(RefCell::new(Entrada::nova(false)));
    let folha_ref = NodeRef::<leptos::svg::Svg>::new();

    // O painel da parede (no máximo um): o que ele mostra, o lado em que aparece e a rolagem do miolo.
    let painel = RwSignal::new(None::<(u64, PainelDaVista)>);
    let posicao = RwSignal::new(PosicaoDoPainel {
        esquerda: false,
        em_cima: false,
    });
    let rolagem = Rc::new(Cell::new(0_i32));
    // O estado da câmera quando cada contato encostou (a chave é o `pointer_id`): a câmera, `movida` e a câmera
    // guardada. Um toque (que não mexe na câmera) as devolve a este contato, para um dedo que treme não mudar a vista
    // nem uma caneta que toca com o dedo apoiado.
    let inicio = Rc::new(RefCell::new(HashMap::<
        i32,
        (Camera, bool, Option<(AlvoDaFace, Camera)>),
    >::new()));
    let vista_do_painel = Vista {
        ctx,
        id,
        s,
        rev,
        dados,
        camera,
        tela,
        painel,
        posicao,
        provisorio,
    };
    // O que o painel e a vista pedem: uma ação do painel (com a rolagem do miolo), e um toque na vista.
    let executar: Quando = {
        let rolagem = Rc::clone(&rolagem);
        Rc::new(move |acao: AcaoDoPainel| vista_do_painel.executar(acao, &rolagem))
    };
    let tocar: Rc<dyn Fn(Ponto)> = {
        let rolagem = Rc::clone(&rolagem);
        Rc::new(move |ponto: Ponto| vista_do_painel.tocar(ponto, &rolagem))
    };
    let voltar: Rc<dyn Fn()> = Rc::new(move || vista_do_painel.voltar());
    let executar = StoredValue::new_local(executar);
    let voltar = StoredValue::new_local(voltar);
    let rolagem_guardada = StoredValue::new_local(Rc::clone(&rolagem));

    // O tamanho da vista: medido a cada mudança da caixa (menos no meio de um gesto), como a folha.
    let observador = {
        let entrada = Rc::clone(&entrada);
        let chamada = Closure::<dyn FnMut(Array)>::new(move |_entradas: Array| {
            if entrada.borrow().em_gesto() {
                return;
            }
            if let Some(el) = folha_ref.get_untracked() {
                folha::medir_elemento(tela, &el);
            }
        });
        StoredValue::new_local(
            ResizeObserver::new(chamada.as_ref().unchecked_ref())
                .ok()
                .map(|observador| (observador, chamada)),
        )
    };
    on_cleanup(move || {
        if let Some((observador, _chamada)) = observador.try_update_value(Option::take).flatten() {
            observador.disconnect();
        }
    });
    Effect::new(move |_| {
        if let Some(el) = folha_ref.get_untracked() {
            folha::medir_elemento(tela, &el);
            observador.with_value(|guardado| {
                if let Some((observador, _)) = guardado {
                    observador.observe(&el);
                }
            });
        }
    });

    // A face: relida quando o projeto muda (`rev`) ou a parede muda de lado (`detalhe`). Só a câmera não a refaz.
    // Ao abrir e ao trocar de lado, a câmera enquadra a face e, se a largura é palpite, a faixa avisa.
    Effect::new(move |_| {
        let _ = rev.get();
        let Some(detalhe) = s.detalhe.get() else {
            return;
        };
        let antes = dados.with_untracked(|d| d.as_ref().map(|d| d.alvo));
        let escolhido = s.nivel.get_untracked();
        match ler_dados(ctx, id, detalhe.alvo, escolhido, provisorio) {
            // O projeto ainda não abriu: nada a mostrar ainda.
            None => {}
            // A parede saiu do desenho: a vista volta à planta, e a faixa diz por quê.
            Some(Err(_)) => {
                s.camera_da_parede.set(None);
                s.detalhe.set(None);
                abas::avisar_folha(ctx, id, MSG_SAIU.to_owned());
            }
            Some(Ok(novos)) => {
                let trocou = antes != Some(novos.alvo);
                let alvo = novos.alvo;
                let mensagem = match alvo {
                    AlvoDaFace::Solta { .. } => Some(MSG_SOLTA),
                    AlvoDaFace::Aresta { .. } if novos.estimados.largura => Some(MSG_ESTIMADA),
                    AlvoDaFace::Aresta { .. } => None,
                };
                dados.set(Some(novos));
                if trocou {
                    // A câmera que a pessoa deixou nesta parede volta (a vista foi montada de novo); senão, enquadra.
                    match s
                        .camera_da_parede
                        .get_untracked()
                        .filter(|(a, _)| *a == alvo)
                    {
                        Some((_, guardada)) => {
                            camera.set(guardada);
                            movida.set(true);
                        }
                        None => enquadrar(camera, movida, dados, tela.get_untracked()),
                    }
                    // O aviso sai uma vez por entrada (ver `Detalhe::avisado`).
                    let ja_avisou = s
                        .detalhe
                        .with_untracked(|d| d.as_ref().is_some_and(|d| d.avisado));
                    match mensagem {
                        Some(texto) if !ja_avisou => {
                            abas::avisar_folha(ctx, id, texto.to_owned());
                            s.detalhe.update_untracked(|d| {
                                if let Some(d) = d {
                                    d.avisado = true;
                                }
                            });
                        }
                        Some(_) => {}
                        // Medida travada: os avisos da vista que uma abertura anterior deixou não valem mais.
                        None => s.aviso.update(|aviso| {
                            if aviso
                                .as_ref()
                                .is_some_and(|a| a.texto == MSG_ESTIMADA || a.texto == MSG_SOLTA)
                            {
                                *aviso = None;
                            }
                        }),
                    }
                }
            }
        }
    });

    // Mudou o projeto por outro caminho (desfazer, recuperação, outra aba): o painel aberto sobre a revisão antiga
    // fecha. Aplicar pelo próprio painel atualiza a revisão do painel antes deste efeito rodar.
    Effect::new(move |_| {
        let atual = rev.get();
        if painel.with_untracked(|p| p.as_ref().is_some_and(|(r, _)| *r != atual)) {
            painel.set(None);
        }
    });

    // A falha do aparelho aparece aqui também (a folha a mostra, uma vez por erro).
    Effect::new(move |_| folha::avisar_falha_do_aparelho(ctx, id));

    // Mudou o tamanho da vista sem a pessoa ter mexido na câmera: enquadra de novo.
    Effect::new(move |_| {
        let agora = tela.get();
        if !movida.get_untracked() && dados.with_untracked(Option::is_some) {
            enquadrar(camera, movida, dados, agora);
        }
    });

    // Teclado físico: só com um painel aberto. Dígitos, vírgula, Backspace, Enter e Esc (ver `ct::tecla_do_teclado`).
    // A explicação só responde a Esc. A folha da planta não está montada enquanto esta vista está, então só este
    // ouvinte existe.
    let teclado_ouvinte = {
        let executar = executar.get_value();
        leptos::prelude::window_event_listener(leptos::ev::keydown, move |ev: KeyboardEvent| {
            let Some(so_esc) = painel.with_untracked(|p| {
                p.as_ref()
                    .map(|(_, aberto)| matches!(aberto, PainelDaVista::Explicacao { .. }))
            }) else {
                return;
            };
            // Com Ctrl, Cmd ou Alt a tecla é do navegador ou do sistema.
            if ev.ctrl_key() || ev.meta_key() || ev.alt_key() {
                return;
            }
            // Com o foco num botão, seletor ou campo, o Enter é do controle (ele age), não do painel.
            let no_controle = ev
                .target()
                .and_then(|alvo| alvo.dyn_into::<Element>().ok())
                .is_some_and(|el| ct::tecla_e_do_controle(&ev.key(), &el.tag_name()));
            if no_controle {
                return;
            }
            let Some(acao) = ct::tecla_do_teclado(&ev.key()) else {
                return;
            };
            if so_esc && !matches!(acao, ct::AcaoDoTeclado::Cancelar) {
                return;
            }
            // Enter segurado manda repetição: ela não confirma a medida seguinte.
            if ev.repeat() && matches!(acao, ct::AcaoDoTeclado::Aplicar) {
                ev.prevent_default();
                return;
            }
            ev.prevent_default();
            match acao {
                ct::AcaoDoTeclado::Valor(tecla) => executar(AcaoDoPainel::Tecla(tecla)),
                ct::AcaoDoTeclado::Aplicar => executar(AcaoDoPainel::Aplicar),
                ct::AcaoDoTeclado::Cancelar => executar(AcaoDoPainel::Fechar),
            }
        })
    };
    on_cleanup(move || teclado_ouvinte.remove());

    // Os gestos: a mesma máquina da folha, sem traço ("dedo desenha" sempre desligado). Um dedo arrasta, dois
    // ampliam, e a caneta toca (abre o que foi tocado, sem traço).
    let ao_pressionar = {
        let entrada = Rc::clone(&entrada);
        let ativos = Rc::clone(&ativos);
        let medida = Rc::clone(&medida);
        let inicio = Rc::clone(&inicio);
        move |evento: PointerEvent| {
            folha::tirar_foco_dos_controles();
            let Some(el) = folha::elemento(&evento) else {
                return;
            };
            let Some(tipo) = folha::tipo_do(&evento) else {
                return;
            };
            let _ = el.set_pointer_capture(evento.pointer_id());
            if ativos.borrow().is_empty() {
                inicio.borrow_mut().clear();
            }
            ativos.borrow_mut().insert(evento.pointer_id());
            // Sem gesto em curso, a medida é de agora (como `medida_do_contato` da folha).
            let m = match medida.get() {
                Some(m) if entrada.borrow().em_gesto() => m,
                _ => {
                    let m = folha::medida_do_elemento(&el);
                    medida.set(Some(m));
                    m
                }
            };
            if tela.get_untracked() != m.tela {
                tela.set(m.tela);
            }
            let quadro = Quadro {
                camera: camera.get_untracked(),
                tela: m.tela,
                agora: evento.time_stamp(),
            };
            let acoes = entrada.borrow_mut().pressionar(
                evento.pointer_id(),
                tipo,
                folha::ponto_na_folha(m, &evento),
                quadro,
            );
            if aplicar(acoes, camera, movida) {
                guardar_camera(s, camera);
            }
            // O estado deste contato é o de agora, depois das ações: a palma recente pode ter devolvido a câmera.
            inicio.borrow_mut().insert(
                evento.pointer_id(),
                (
                    camera.get_untracked(),
                    movida.get_untracked(),
                    s.camera_da_parede.get_untracked(),
                ),
            );
        }
    };

    let ao_mover = {
        let entrada = Rc::clone(&entrada);
        let medida = Rc::clone(&medida);
        move |evento: PointerEvent| {
            let Some(el) = folha::elemento(&evento) else {
                return;
            };
            let m = medida
                .get()
                .unwrap_or_else(|| folha::medida_do_elemento(&el));
            for coalescido in folha::eventos_coalescidos(&evento) {
                let quadro = Quadro {
                    camera: camera.get_untracked(),
                    tela: m.tela,
                    agora: coalescido.time_stamp(),
                };
                let acoes = entrada.borrow_mut().mover(
                    coalescido.pointer_id(),
                    folha::ponto_na_folha(m, &coalescido),
                    quadro,
                );
                if aplicar(acoes, camera, movida) {
                    guardar_camera(s, camera);
                }
            }
        }
    };

    let ao_soltar = {
        let entrada = Rc::clone(&entrada);
        let ativos = Rc::clone(&ativos);
        let medida = Rc::clone(&medida);
        let inicio = Rc::clone(&inicio);
        let tocar = Rc::clone(&tocar);
        move |evento: PointerEvent| {
            let Some(el) = folha::elemento(&evento) else {
                return;
            };
            let _ = el.release_pointer_capture(evento.pointer_id());
            let m = medida
                .get()
                .unwrap_or_else(|| folha::medida_do_elemento(&el));
            let quadro = Quadro {
                camera: camera.get_untracked(),
                tela: m.tela,
                agora: evento.time_stamp(),
            };
            let acoes = entrada.borrow_mut().soltar(evento.pointer_id(), quadro);
            // Um toque curto (dedo, caneta ou mouse) abre o que foi tocado. Um tremor de alguns px antes dele
            // pode ter mexido na câmera: ela volta ao que era quando ESTE contato encostou.
            let toque = acoes.iter().find_map(|acao| match acao {
                Acao::Toque(ponto) => Some(*ponto),
                _ => None,
            });
            let antes = inicio.borrow_mut().remove(&evento.pointer_id());
            match (toque, antes) {
                (Some(_), Some((cam, mov, guardada))) => {
                    camera.set(cam);
                    movida.set(mov);
                    s.camera_da_parede.set(guardada);
                }
                _ => {
                    if aplicar(acoes, camera, movida) {
                        guardar_camera(s, camera);
                    }
                }
            }
            contato_saiu(&entrada, &ativos, &medida, &el, evento.pointer_id(), tela);
            if let Some(ponto) = toque {
                tocar(ponto);
            }
        }
    };

    // Cancelar e perder a captura são o mesmo fim de contato (a folha faz igual).
    let ao_cancelar = {
        let entrada = Rc::clone(&entrada);
        let ativos = Rc::clone(&ativos);
        let medida = Rc::clone(&medida);
        let inicio = Rc::clone(&inicio);
        move |evento: PointerEvent| {
            let Some(el) = folha::elemento(&evento) else {
                return;
            };
            let m = medida
                .get()
                .unwrap_or_else(|| folha::medida_do_elemento(&el));
            let quadro = Quadro {
                camera: camera.get_untracked(),
                tela: m.tela,
                agora: evento.time_stamp(),
            };
            let acoes = entrada.borrow_mut().cancelar(evento.pointer_id(), quadro);
            inicio.borrow_mut().remove(&evento.pointer_id());
            if aplicar(acoes, camera, movida) {
                guardar_camera(s, camera);
            }
            contato_saiu(&entrada, &ativos, &medida, &el, evento.pointer_id(), tela);
        }
    };
    let ao_perder_captura = ao_cancelar.clone();

    let ajustar = move || {
        enquadrar(camera, movida, dados, tela.get_untracked());
        s.camera_da_parede.set(None);
    };
    let ver_do_outro_lado = move || {
        let outro = dados.with_untracked(|d| d.as_ref().and_then(|d| d.outro_lado));
        if let Some(alvo) = outro {
            // Trocar de lado mantém o topo do histórico que a vista guardou ao abrir, e apaga a câmera e o aviso.
            // O painel era da parede de antes: fecha.
            vista_do_painel.fechar();
            s.camera_da_parede.set(None);
            s.detalhe.update(|d| {
                if let Some(d) = d {
                    d.alvo = alvo;
                    d.avisado = false;
                }
            });
        }
    };

    view! {
        <section class="croqui-secao vista-parede">
            <div class="croqui-barra">
                <button
                    class="botao"
                    on:click=move |_| {
                        let voltar = voltar.get_value();
                        voltar();
                    }
                >
                    "Voltar para a planta"
                </button>
                <p class="titulo-da-vista">
                    {move || dados.with(|d| d.as_ref().map(|d| d.titulo.clone()).unwrap_or_default())}
                </p>
                {move || {
                    dados
                        .with(|d| d.as_ref().is_some_and(|d| d.outro_lado.is_some()))
                        .then(|| {
                            view! {
                                <button
                                    class="botao secundario"
                                    on:click=move |_| ver_do_outro_lado()
                                >
                                    "Ver do outro lado"
                                </button>
                            }
                        })
                }}
                {folha::botao_desfazer(
                    ctx,
                    id,
                    rev,
                    StoredValue::new_local(Rc::new(move || desfazer_na_vista(ctx, id, s))),
                )}
                {folha::botao_refazer(ctx, id, rev)}
                <button class="botao secundario" on:click=move |_| ajustar()>
                    "Ajustar"
                </button>
                {folha::botao_salvar(ctx, id, rev)}
            </div>
            <div class="folha-caixa">
                <div class="faixas-folha">
                    {folha::faixa_da_falha(ctx, id, s)}
                    {move || {
                        s.aviso.get().map(|aviso| {
                            view! {
                                <div class="faixa-folha" role="status">
                                    <span>{aviso.texto}</span>
                                </div>
                            }
                        })
                    }}
                </div>
                <svg
                    class="folha vista-da-parede"
                    node_ref=folha_ref
                    aria-label="Parede vista de frente"
                    on:pointerdown=ao_pressionar
                    on:pointermove=ao_mover
                    on:pointerup=ao_soltar
                    on:pointercancel=ao_cancelar
                    on:lostpointercapture=ao_perder_captura
                >
                    <g
                        class="camera"
                        transform=move || {
                            let (escala, x, y) = camera.get().transformacao_do_svg(tela.get());
                            format!("matrix({escala} 0 0 {escala} {x} {y})")
                        }
                    >
                        {move || {
                            dados.with(|d| {
                                d.as_ref().map(|d| {
                                    view! {
                                        <image
                                            class="desenho-da-parede"
                                            href=d.desenho.url.clone()
                                            x=d.desenho.x
                                            y=d.desenho.y
                                            width=d.desenho.largura
                                            height=d.desenho.altura
                                            preserveAspectRatio="none"
                                            data-formas=d.desenho.formas.to_string()
                                        />
                                    }
                                })
                            })
                        }}
                    </g>
                    <g class="pontos-da-parede">
                        {move || {
                            let c = camera.get();
                            let t = tela.get();
                            dados.with(|d| {
                                d.as_ref().map(|d| {
                                    vista::pontos_na_vista(&d.face, c, t)
                                        .into_iter()
                                        .map(desenhar_ponto)
                                        .collect_view()
                                })
                            })
                        }}
                    </g>
                    <g class="selecao">
                        {move || {
                            let c = camera.get();
                            let t = tela.get();
                            let id_da_abertura = painel.with(|p| match p {
                                Some((_, PainelDaVista::Abertura(a))) => Some(a.id),
                                _ => None,
                            })?;
                            dados.with(|d| {
                                let ab = d
                                    .as_ref()?
                                    .face
                                    .aberturas
                                    .iter()
                                    .find(|ab| ab.id == id_da_abertura)?;
                                let a = c.para_tela(
                                    PontoPlanta::novo(ab.distancia, ab.peitoril + ab.altura),
                                    t,
                                );
                                let b = c.para_tela(
                                    PontoPlanta::novo(ab.distancia + ab.largura, ab.peitoril),
                                    t,
                                );
                                let (x, y) = (a.x.min(b.x), a.y.min(b.y));
                                let (w, h) = ((a.x - b.x).abs(), (a.y - b.y).abs());
                                Some(view! {
                                    <rect class="item-selecionado" x=x y=y width=w height=h />
                                })
                            })
                        }}
                    </g>
                    <g class="cotas">
                        {move || {
                            let c = camera.get();
                            let t = tela.get();
                            dados.with(|d| {
                                d.as_ref().map(|d| {
                                    vista::cotas_na_vista(&d.cotas, c, t)
                                        .into_iter()
                                        .filter_map(|n| {
                                            let cota = d.cotas.get(n.indice)?;
                                            Some(desenhar_cota(cota, n))
                                        })
                                        .collect_view()
                                })
                            })
                        }}
                    </g>
                </svg>
                {move || {
                    dados.with(|d| {
                        d.as_ref()
                            .and_then(|d| d.miniatura.as_ref().map(miniatura_view))
                    })
                }}
                {move || {
                    let quando = executar.get_value();
                    let ir_para_a_planta = voltar.get_value();
                    let rolagem = rolagem_guardada.get_value();
                    let lugar = posicao.get();
                    painel.get().map(|(_, aberto)| {
                        painel_da_parede_view(&aberto, quando, ir_para_a_planta, lugar, rolagem)
                    })
                }}
            </div>
        </section>
    }
    .into_any()
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Numa seta curta, a ponta não passa da metade dela: a base fica no meio da seta (x = 5).
    #[test]
    fn ponta_da_seta_cabe_na_metade_da_seta() {
        let ponta = ponta_da_seta(Ponto { x: 0.0, y: 0.0 }, Ponto { x: 10.0, y: 0.0 }, 1000.0);
        let vertices: Vec<(f64, f64)> = ponta
            .split_whitespace()
            .map(|par| {
                let (x, y) = par.split_once(',').expect("par x,y");
                (x.parse().expect("x"), y.parse().expect("y"))
            })
            .collect();
        assert_eq!(vertices.len(), 3);
        for (x, _) in vertices {
            assert!(x >= 5.0 - 1e-9, "ponta passa da metade: x = {x}");
        }
    }
}
