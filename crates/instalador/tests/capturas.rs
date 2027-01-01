//! Capturas das telas do instalador, para conferir com o desenho (`desenho/Main.dc.html`).
//!
//! Não é teste de regressão. Renderiza cada tela com o renderizador de software do Slint, numa
//! plataforma própria (`MinimalSoftwareWindow`) com relógio controlado, e grava PNG em
//! `AXARQ_CAPTURAS_DIR` (padrão: `/mnt/project-files/instalador/telas`). Os textos são os do
//! próprio desenho (placeholders entre colchetes inclusive).
//!
//! Rodar: `cargo test -p instalador --test capturas -- --ignored`.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use instalador::fluxo::{
    ComponentePacote, Computador, Entrada, Estilo, Evento, Fluxo, Gesto, InstalacaoAtual, Operacao,
    PacoteInfo, TEXTO_RODAPE_CREDITOS, TEXTO_RODAPE_CREDITOS_DA_FOTO_FINAL,
};
use instalador::local::Escopo;
use instalador::transacao::Relatorio;
use instalador::{Codigo, Erro};
use slint::platform::software_renderer::{
    MinimalSoftwareWindow, PremultipliedRgbaColor, RepaintBufferType,
};
use slint::platform::{Platform, PlatformError, WindowAdapter, WindowEvent};
use slint::{ComponentHandle, LogicalSize, ModelRc, VecModel};

slint::include_modules!();

const PASTA_PADRAO: &str = "/mnt/project-files/instalador/telas";
const GB: u64 = 1 << 30;
const MB: u64 = 1 << 20;
const PASTA_TODOS_USUARIOS: &str = "C:\\Program Files\\Axiordos\\Arq";
const LARGURA: u32 = 880;
const ALTURA: u32 = 560;
const ESCALA: f32 = 2.0;
/// Tempo simulado antes de cada captura: passa das entradas (0,35 s) e das barras (0,3 s).
const ESPERA: Duration = Duration::from_millis(1600);

struct Estado {
    relogio: Cell<Duration>,
    ultima: RefCell<Option<Rc<MinimalSoftwareWindow>>>,
}

struct Plataforma(Rc<Estado>);

impl Platform for Plataforma {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        let janela = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
        *self.0.ultima.borrow_mut() = Some(janela.clone());
        Ok(janela)
    }

    fn duration_since_start(&self) -> Duration {
        self.0.relogio.get()
    }
}

fn lista<T: Clone + 'static>(itens: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(itens))
}

/// Entrada do fluxo com espaço de sobra. `manutencao` põe uma instalação 1.1.0 já feita.
fn entrada(manutencao: bool) -> Entrada {
    Entrada {
        computador: Computador {
            versao_windows: "[versão do Windows]".into(),
            windows_64: true,
            placa: Some("[placa encontrada]".into()),
            placa_atende: true,
            espaco_livre: 10 * GB,
        },
        pacote: PacoteInfo {
            versao: "1.2.0".into(),
            // O caso padrão: o pacote traz os objetos e não traz o extra.
            componentes: vec![
                ComponentePacote {
                    id: "programa".into(),
                    tamanho: 100 * MB,
                    modelos: 0,
                },
                ComponentePacote {
                    id: "acervo-objetos".into(),
                    tamanho: 40 * MB,
                    modelos: 150,
                },
            ],
            tamanho_instalador: 0,
            leitor_de_revit: false,
        },
        instalacao: manutencao.then(|| InstalacaoAtual {
            versao: "1.1.0".into(),
            pasta: PASTA_TODOS_USUARIOS.into(),
            escopo: Escopo::TodosUsuarios,
            // Atualização: a instalação tem o extra, e o pacote novo traz os objetos no lugar.
            componentes: vec!["programa".into(), "acervo-extra".into()],
        }),
        pasta_todos: PASTA_TODOS_USUARIOS.into(),
        pasta_so_mim: "C:\\Users\\ana\\AppData\\Local\\Programs\\Axiordos\\Arq".into(),
    }
}

fn andar(fluxo: &mut Fluxo, gestos: &[Gesto]) {
    for gesto in gestos {
        fluxo.acionar(*gesto);
    }
}

/// O `Fluxo` que a captura mostra, andado pelos mesmos gestos do usuário. Os botões da barra
/// saem dele, como no programa.
/// O pacote da tela Local com o extra e o motor da foto final juntos (a captura `04-local-foto-final`).
fn entrada_com_foto_final() -> Entrada {
    let mut entrada = entrada(false);
    entrada.pacote.componentes.push(ComponentePacote {
        id: "acervo-extra".into(),
        tamanho: 20 * MB,
        modelos: 0,
    });
    entrada.pacote.componentes.push(ComponentePacote {
        id: "cycles".into(),
        tamanho: 400 * MB,
        modelos: 0,
    });
    entrada
}

fn fluxo_da_captura(nome: &str) -> Fluxo {
    let manutencao = matches!(
        nome,
        "08-manutencao"
            | "09-confirmar-atualizar"
            | "10-confirmar-desinstalar"
            | "11-desinstalando"
    );
    let base = if nome == "04-local-foto-final" {
        entrada_com_foto_final()
    } else {
        entrada(manutencao)
    };
    let mut fluxo = Fluxo::novo(base);
    let ate_local = [Gesto::Comecar, Gesto::AlternarAceite, Gesto::Avancar];
    let atualizar = [Gesto::EscolherAcao(Operacao::Atualizar), Gesto::Continuar];
    let desinstalar = [Gesto::EscolherAcao(Operacao::Desinstalar), Gesto::Continuar];
    match nome {
        "01-boas-vindas" => {}
        "02-licenca" => andar(&mut fluxo, &[Gesto::Comecar]),
        "03-licenca-creditos"
        | "03-licenca-creditos-teste-revit"
        | "03-licenca-creditos-foto-final" => {
            andar(&mut fluxo, &[Gesto::Comecar, Gesto::MostrarCreditos])
        }
        "04-local" | "04-local-foto-final" => andar(&mut fluxo, &ate_local),
        "05-instalando" => {
            andar(&mut fluxo, &ate_local);
            andar(&mut fluxo, &[Gesto::Instalar]);
        }
        "06-pronto" => {
            andar(&mut fluxo, &ate_local);
            andar(&mut fluxo, &[Gesto::Instalar]);
            fluxo.evento(Evento::Concluido(Relatorio {
                mensagem: "ok".into(),
                pasta: PASTA_TODOS_USUARIOS.into(),
                versao: "1.2.0".into(),
                arquivos: 3,
                avisos: Vec::new(),
                registro_de_eventos: "registro.log".into(),
            }));
        }
        "07-erro" => {
            andar(&mut fluxo, &ate_local);
            andar(&mut fluxo, &[Gesto::Instalar]);
            fluxo.evento(Evento::Falhou(Erro::new(
                Codigo::Arquivo,
                "[mensagem do Windows]",
            )));
        }
        "08-manutencao" => {}
        "09-confirmar-atualizar" => andar(&mut fluxo, &atualizar),
        "10-confirmar-desinstalar" => andar(&mut fluxo, &desinstalar),
        "11-desinstalando" => {
            andar(&mut fluxo, &desinstalar);
            andar(&mut fluxo, &[Gesto::Confirmar]);
        }
        outro => panic!("captura sem estado do fluxo: {outro}"),
    }
    fluxo
}

/// Os botões da barra, do mesmo jeito que `atualizar_janela` (em `src/telas.rs`) preenche:
/// a posição em `Fluxo::botoes()` volta no clique.
fn botoes_do(fluxo: &Fluxo) -> ModelRc<BotaoTela> {
    lista(
        fluxo
            .botoes()
            .into_iter()
            .enumerate()
            .map(|(posicao, b)| BotaoTela {
                gesto: posicao as i32,
                // As capturas não recebem cliques: a geração é só a de uma tela só.
                geracao: 1,
                texto: b.rotulo.into(),
                habilitado: b.habilitado,
                estilo: match b.estilo {
                    Estilo::Secundario => 0,
                    Estilo::Primario => 1,
                    Estilo::Perigo => 2,
                },
            })
            .collect(),
    )
}

fn passos(nomes: &[&str], atual: usize) -> ModelRc<Passo> {
    lista(
        nomes
            .iter()
            .enumerate()
            .map(|(i, nome)| Passo {
                numero: format!("{:02}", i + 1).into(),
                nome: (*nome).into(),
                feito: i < atual,
                atual: i == atual,
            })
            .collect(),
    )
}

fn etapas(nomes: &[&str], progresso: i32) -> ModelRc<Etapa> {
    let atual = ((progresso as usize * nomes.len()) / 100).min(nomes.len() - 1);
    lista(
        nomes
            .iter()
            .enumerate()
            .map(|(i, nome)| Etapa {
                nome: (*nome).into(),
                feita: i < atual,
                agora: i == atual,
            })
            .collect(),
    )
}

fn requisitos() -> ModelRc<Requisito> {
    lista(vec![
        Requisito {
            nome: "Windows 64 bits".into(),
            valor: "[versão do Windows]".into(),
            atende: true,
            aviso: "".into(),
        },
        Requisito {
            nome: "Placa de vídeo com DirectX 12 ou Vulkan".into(),
            valor: "[placa encontrada]".into(),
            atende: true,
            aviso: "".into(),
        },
        Requisito {
            nome: "Espaço livre no disco".into(),
            valor: "[livre] de [necessário]".into(),
            atende: true,
            aviso: "".into(),
        },
    ])
}

/// Os créditos do pacote da captura; `leitor_de_revit` é o do instalador de teste.
fn creditos(leitor_de_revit: bool) -> ModelRc<Credito> {
    let mut entrada = entrada(false);
    entrada.pacote.leitor_de_revit = leitor_de_revit;
    lista(
        instalador::fluxo::creditos_para(&entrada)
            .into_iter()
            .map(|c| Credito {
                nome: c.nome.into(),
                uso: c.uso.into(),
                licenca: c.licenca.into(),
            })
            .collect(),
    )
}

fn aba_creditos(j: &JanelaInstalador, leitor_de_revit: bool) {
    j.set_tela(1);
    j.set_aba_creditos(true);
    j.set_creditos(creditos(leitor_de_revit));
    j.set_aceite(false);
    j.set_passos(passos(&NOMES_INSTALAR, 1));
    j.set_rodape(TEXTO_RODAPE_CREDITOS.into());
}

fn dicas() -> ModelRc<Dica> {
    let itens = [
        (
            "DO SKETCHUP PARA CÁ",
            "Importe modelos em glTF, OBJ, Collada, 3DS e SketchUp (.skp) e transforme as peças em chapas.",
        ),
        (
            "DA TELA PARA A FÁBRICA",
            "Lista de corte, etiquetas, plano de corte e um DXF por peça com a furação em camadas.",
        ),
        (
            "UM MODELO SÓ",
            "Planta, elevação, corte e 3D saem do mesmo desenho. Mudou um, mudam todos.",
        ),
        (
            "CANTOS PRONTOS",
            "Armários em L e U com canto cego, aberto ou a 45°, já com as ferragens de canto.",
        ),
    ];
    lista(
        itens
            .iter()
            .map(|(t, x)| Dica {
                titulo: (*t).into(),
                texto: (*x).into(),
            })
            .collect(),
    )
}

fn acoes_manutencao(com_atualizar: bool) -> ModelRc<Acao> {
    let mut itens = Vec::new();
    if com_atualizar {
        itens.push(Acao {
            id: "atualizar".into(),
            nome: "Atualizar".into(),
            texto: "Instala a versão nova. Projetos e configurações ficam como estão.".into(),
            selo: "NOVA [versão nova]".into(),
            icone: "M12 4v11M7 10l5 5l5-5M5 20h14".into(),
        });
    }
    itens.push(Acao {
        id: "reparar".into(),
        nome: "Reparar".into(),
        texto: "Repõe arquivos do programa que faltam ou foram alterados.".into(),
        selo: "".into(),
        icone: "M14.5 5.5a4 4 0 0 0-5 5L4 16l4 4l5.5-5.5a4 4 0 0 0 5-5l-2.5 2.5l-3-3z".into(),
    });
    itens.push(Acao {
        id: "desinstalar".into(),
        nome: "Desinstalar".into(),
        texto: "Remove o programa. Seus projetos .axarq não são apagados.".into(),
        selo: "".into(),
        icone: "M5 7h14M10 7V4h4v3M7 7l1 13h8l1-13".into(),
    });
    lista(itens)
}

const NOMES_INSTALAR: [&str; 5] = ["Boas-vindas", "Licença", "Local", "Instalação", "Pronto"];
const NOMES_MANUTENCAO: [&str; 4] = ["Escolher", "Confirmar", "Andamento", "Pronto"];
const ETAPAS_INSTALAR: [&str; 4] = [
    "Conferindo o computador",
    "Copiando o programa",
    "Associando arquivos .axarq",
    "Criando atalhos",
];
const ETAPAS_DESINSTALAR: [&str; 3] = [
    "Fechando o Axiordos Arq",
    "Removendo o programa",
    "Removendo atalhos e a associação .axarq",
];
const PASTA_TODOS: &str = "C:\\Program Files\\Axiordos\\Arq";
const RODAPE_BOAS_VINDAS: &str = "Windows 10 ou 11, 64 bits";
const RODAPE_LOCAL: &str = "Espaço necessário: [tamanho] · livre: [espaço livre]";
const RODAPE_ANDAMENTO: &str = "Pode continuar usando o computador.";

/// Uma captura: nome do PNG e as propriedades que a tela precisa.
type Ajuste = Box<dyn Fn(&JanelaInstalador)>;

/// A aba de créditos com o motor da foto final no pacote: o rodapé cita `cycles/licencas`.
fn aba_creditos_foto_final(j: &JanelaInstalador) {
    let entrada = entrada_com_foto_final();
    j.set_tela(1);
    j.set_aba_creditos(true);
    j.set_creditos(lista(
        instalador::fluxo::creditos_para(&entrada)
            .into_iter()
            .map(|c| Credito {
                nome: c.nome.into(),
                uso: c.uso.into(),
                licenca: c.licenca.into(),
            })
            .collect(),
    ));
    j.set_aceite(false);
    j.set_passos(passos(&NOMES_INSTALAR, 1));
    j.set_rodape(TEXTO_RODAPE_CREDITOS_DA_FOTO_FINAL.into());
}

/// A tela Local da captura `nome` (`04-local` ou `04-local-foto-final`): as opções vêm do fluxo da captura.
fn tela_local(j: &JanelaInstalador, nome: &str) {
    j.set_tela(2);
    j.set_para_todos(true);
    j.set_pasta(PASTA_TODOS.into());
    j.set_opcoes(lista(
        fluxo_da_captura(nome)
            .opcoes()
            .into_iter()
            .map(|o| Opcao {
                nome: o.nome.into(),
                nota: o.nota.into(),
                ligado: o.ligado,
                habilitada: o.disponivel,
                ajuda: o.ajuda.into(),
            })
            .collect::<Vec<_>>(),
    ));
    j.set_passos(passos(&NOMES_INSTALAR, 2));
    j.set_rodape(RODAPE_LOCAL.into());
}

fn capturas() -> Vec<(&'static str, Ajuste)> {
    vec![
        (
            "01-boas-vindas",
            Box::new(|j: &JanelaInstalador| {
                j.set_tela(0);
                j.set_requisitos(requisitos());
                j.set_passos(passos(&NOMES_INSTALAR, 0));
                j.set_rodape(RODAPE_BOAS_VINDAS.into());
            }),
        ),
        (
            "02-licenca",
            Box::new(|j: &JanelaInstalador| {
                j.set_tela(1);
                j.set_aba_creditos(false);
                j.set_aceite(false);
                j.set_passos(passos(&NOMES_INSTALAR, 1));
            }),
        ),
        (
            "03-licenca-creditos",
            Box::new(|j: &JanelaInstalador| aba_creditos(j, false)),
        ),
        (
            "03-licenca-creditos-teste-revit",
            Box::new(|j: &JanelaInstalador| aba_creditos(j, true)),
        ),
        (
            "03-licenca-creditos-foto-final",
            Box::new(|j: &JanelaInstalador| aba_creditos_foto_final(j)),
        ),
        (
            "04-local",
            Box::new(|j: &JanelaInstalador| tela_local(j, "04-local")),
        ),
        (
            "04-local-foto-final",
            Box::new(|j: &JanelaInstalador| tela_local(j, "04-local-foto-final")),
        ),
        (
            "05-instalando",
            Box::new(|j: &JanelaInstalador| {
                j.set_tela(3);
                j.set_andamento_rotulo("INSTALANDO".into());
                j.set_progresso(47);
                j.set_etapas(etapas(&ETAPAS_INSTALAR, 47));
                j.set_etapa_atual("Copiando o programa…".into());
                j.set_dicas(dicas());
                j.set_passos(passos(&NOMES_INSTALAR, 3));
                j.set_rodape(RODAPE_ANDAMENTO.into());
            }),
        ),
        (
            "06-pronto",
            Box::new(|j: &JanelaInstalador| {
                j.set_tela(4);
                j.set_fim_titulo("Tudo pronto".into());
                j.set_fim_texto("O Axiordos Arq está instalado. Ele fica no menu Iniciar e na área de trabalho.".into());
                j.set_fim_mouse(true);
                j.set_fim_abrir(true);
                j.set_abrir(true);
                j.set_passos(passos(&NOMES_INSTALAR, 4));
                j.set_rodape("".into());
            }),
        ),
        (
            "07-erro",
            Box::new(|j: &JanelaInstalador| {
                j.set_tela(5);
                j.set_erro_codigo("[código do erro]".into());
                j.set_erro_caminho("[arquivo ou pasta]".into());
                j.set_erro_mensagem("[mensagem do Windows]".into());
                j.set_erro_registro("[caminho do arquivo de registro]".into());
                j.set_passos(passos(&NOMES_INSTALAR, 3));
                j.set_rodape("".into());
            }),
        ),
        (
            "08-manutencao",
            Box::new(|j: &JanelaInstalador| {
                j.set_tela(6);
                j.set_versao("[versão]".into());
                j.set_acoes(acoes_manutencao(true));
                j.set_acao("atualizar".into());
                j.set_passos(passos(&NOMES_MANUTENCAO, 0));
                j.set_rodape(format!("Instalado em {PASTA_TODOS}").into());
            }),
        ),
        (
            "09-confirmar-atualizar",
            Box::new(|j: &JanelaInstalador| {
                j.set_tela(7);
                j.set_conf_titulo("Atualizar o Axiordos Arq".into());
                j.set_conf_texto("O programa será fechado durante a atualização. Salve o que estiver aberto antes de continuar.".into());
                j.set_mostrar_novidades(true);
                j.set_versao_nova("[versão nova]".into());
                j.set_mostrar_apagar(false);
                j.set_conf_aviso(
                    "Se algo der errado, o instalador volta sozinho para a versão atual.".into(),
                );
                j.set_conf_aviso_verde(false);
                j.set_conf_nota(
                    fluxo_da_captura("09-confirmar-atualizar")
                        .confirmacao()
                        .nota
                        .into(),
                );
                j.set_conf_botao("Atualizar agora".into());
                j.set_conf_botao_perigo(false);
                j.set_passos(passos(&NOMES_MANUTENCAO, 1));
                j.set_rodape("".into());
            }),
        ),
        (
            "10-confirmar-desinstalar",
            Box::new(|j: &JanelaInstalador| {
                j.set_tela(7);
                j.set_conf_titulo("Desinstalar o Axiordos Arq".into());
                j.set_conf_texto("O programa, os atalhos e a associação de arquivos .axarq serão removidos deste computador.".into());
                j.set_mostrar_novidades(false);
                j.set_mostrar_apagar(true);
                j.set_apagar_config(false);
                j.set_conf_aviso(
                    "Seus projetos .axarq não são apagados: ficam nas pastas onde você salvou."
                        .into(),
                );
                j.set_conf_aviso_verde(true);
                j.set_conf_botao("Desinstalar".into());
                j.set_conf_botao_perigo(true);
                j.set_passos(passos(&NOMES_MANUTENCAO, 1));
                j.set_rodape("".into());
            }),
        ),
        (
            "11-desinstalando",
            Box::new(|j: &JanelaInstalador| {
                j.set_tela(3);
                j.set_andamento_rotulo("DESINSTALANDO".into());
                j.set_progresso(60);
                j.set_etapas(etapas(&ETAPAS_DESINSTALAR, 60));
                j.set_etapa_atual("Removendo o programa…".into());
                j.set_dicas(lista(Vec::new()));
                j.set_passos(passos(&NOMES_MANUTENCAO, 2));
                j.set_rodape(RODAPE_ANDAMENTO.into());
            }),
        ),
    ]
}

/// O renderizador entrega cores pré-multiplicadas pelo alfa; o PNG pede cores comuns.
fn desfazer_premultiplicacao(p: &PremultipliedRgbaColor) -> [u8; 4] {
    if p.alpha == 0 {
        return [0, 0, 0, 0];
    }
    let direito =
        |c: u8| ((u32::from(c) * 255 + u32::from(p.alpha) / 2) / u32::from(p.alpha)).min(255) as u8;
    [direito(p.red), direito(p.green), direito(p.blue), p.alpha]
}

/// Anda o relógio simulado em passos de 16 ms, para as animações de entrada terminarem.
fn passar_tempo(estado: &Estado, total: Duration) {
    let passo = Duration::from_millis(16);
    let mut decorrido = Duration::ZERO;
    while decorrido < total {
        estado.relogio.set(estado.relogio.get() + passo);
        decorrido += passo;
        slint::platform::update_timers_and_animations();
    }
}

#[test]
#[ignore = "grava os PNG das telas; rodar com --ignored"]
fn grava_as_capturas_das_telas() {
    let estado = Rc::new(Estado {
        relogio: Cell::new(Duration::from_secs(1)),
        ultima: RefCell::new(None),
    });
    slint::platform::set_platform(Box::new(Plataforma(estado.clone())))
        .expect("plataforma de captura");

    let pasta = std::env::var_os("AXARQ_CAPTURAS_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(PASTA_PADRAO));
    std::fs::create_dir_all(&pasta).expect("criar a pasta das capturas");

    for (nome, ajuste) in capturas() {
        let janela = JanelaInstalador::new().expect("criar a janela do instalador");
        janela
            .window()
            .dispatch_event(WindowEvent::ScaleFactorChanged {
                scale_factor: ESCALA,
            });
        janela
            .window()
            .set_size(LogicalSize::new(LARGURA as f32, ALTURA as f32));
        ajuste(&janela);
        janela.set_botoes(botoes_do(&fluxo_da_captura(nome)));
        janela.show().expect("mostrar a janela de captura");
        passar_tempo(&estado, ESPERA);
        if nome == "03-licenca-creditos-teste-revit" {
            // Os créditos do leitor de Revit são os últimos da lista, que rola.
            janela
                .window()
                .dispatch_event(WindowEvent::PointerScrolled {
                    position: slint::LogicalPosition::new(290.0, 340.0),
                    delta_x: 0.0,
                    delta_y: -5000.0,
                });
            passar_tempo(&estado, ESPERA);
        }

        let adaptador = estado
            .ultima
            .borrow()
            .clone()
            .expect("janela criada pela plataforma");
        let (w, h) = (
            (LARGURA as f32 * ESCALA) as u32,
            (ALTURA as f32 * ESCALA) as u32,
        );
        let mut pixels = vec![
            PremultipliedRgbaColor {
                red: 0,
                green: 0,
                blue: 0,
                alpha: 0
            };
            (w * h) as usize
        ];
        adaptador.draw_if_needed(|renderizador| {
            renderizador.render(&mut pixels, w as usize);
        });
        let imagem = image::RgbaImage::from_raw(
            w,
            h,
            pixels.iter().flat_map(desfazer_premultiplicacao).collect(),
        )
        .expect("tamanho da captura");
        imagem
            .save(pasta.join(format!("{nome}.png")))
            .expect("gravar o PNG");
        janela.hide().expect("esconder a janela de captura");
    }
}
