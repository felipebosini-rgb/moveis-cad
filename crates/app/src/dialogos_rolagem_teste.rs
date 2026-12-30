//! Testes para a lista dentro de diálogo. O defeito evitado: o `Dialogo` alinha o conteúdo no início
//! (`alignment: start`), então uma lista rolável que não pede a altura útil do cartão recebe só a altura
//! mínima, e as janelas "Blocos com problema" e "Conferir planta" aparecem cortadas. O conserto é a
//! escora: um `HorizontalLayout` com um `Rectangle` de `width: 0px` e `min-height: root.altura-util;`
//! ao lado do conteúdo. Não se põe `min-height` no próprio conteúdo: escrito ali, ele SUBSTITUI o mínimo
//! calculado do conteúdo, e a janela baixa deixa de rolar até os botões de baixo.
//! Limite do teste que lê os `.slint`: ele não vê lista dentro de outro componente, nem `ScrollView` sem
//! `vertical-stretch: 1` escrito, nem um diálogo cujo cabeçalho não seja exatamente
//! `component NOME inherits Dialogo {` (ou com `export`).

use std::path::{Path, PathBuf};
use std::rc::Rc;

use slint::{ComponentHandle, ModelRc, VecModel};

use crate::{
    CamadaPlantaUi, ConferirPlantaUi, ItemBlocoProblemaUi, ItemPlantaUi, Janela, PavimentoPlantaUi,
    QuarentenaUi,
};

/// `Paleta.petroleo` de `estilo.slint` (#15434d), em (r, g, b).
const PETROLEO: (u8, u8, u8) = (0x15, 0x43, 0x4d);

struct Plataforma(std::time::Instant);

impl slint::platform::Platform for Plataforma {
    fn create_window_adapter(
        &self,
    ) -> Result<Rc<dyn slint::platform::WindowAdapter>, slint::PlatformError> {
        use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
        Ok(MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer))
    }

    fn duration_since_start(&self) -> std::time::Duration {
        self.0.elapsed()
    }
}

/// Uma janela de `largura` x `altura`, escala 1, com a plataforma de teste da thread.
fn janela(largura: f32, altura: f32) -> Janela {
    slint::platform::set_platform(Box::new(Plataforma(std::time::Instant::now())))
        .expect("plataforma de teste");
    let app = Janela::new().expect("janela de teste");
    app.window()
        .set_size(slint::LogicalSize::new(largura, altura));
    app.show().expect("mostra");
    app
}

/// Deixa o Slint processar a janela (como `assentar` em `instalacoes_ui_teste.rs`).
fn assentar(app: &Janela) {
    for _ in 0..3 {
        slint::platform::update_timers_and_animations();
        app.window()
            .dispatch_event(slint::platform::WindowEvent::PointerMoved {
                position: slint::LogicalPosition::new(1.0, 1.0),
            });
    }
}

/// Os pixels de uma foto da janela, em (r, g, b), por linhas.
struct Foto {
    largura: usize,
    pixels: Vec<(u8, u8, u8)>,
}

/// Repete `assentar` e a foto antes da foto final, como na sonda que gerou as imagens de antes e depois.
fn foto(app: &Janela) -> Foto {
    for _ in 0..3 {
        assentar(app);
        let _ = app.window().take_snapshot();
    }
    let s = app.window().take_snapshot().expect("foto da janela");
    Foto {
        largura: s.width() as usize,
        pixels: s.as_slice().iter().map(|p| (p.r, p.g, p.b)).collect(),
    }
}

impl Foto {
    fn cor(&self, x: usize, y: usize) -> (u8, u8, u8) {
        self.pixels[y * self.largura + x]
    }

    /// Porcentagem dos pixels da região `x0..x1`, `y0..y1` que atendem a `criterio`.
    fn porcentagem(
        &self,
        (x0, x1): (usize, usize),
        (y0, y1): (usize, usize),
        criterio: impl Fn((u8, u8, u8)) -> bool,
    ) -> f64 {
        let mut total = 0usize;
        let mut acertos = 0usize;
        for y in y0..y1 {
            for x in x0..x1 {
                total += 1;
                if criterio(self.cor(x, y)) {
                    acertos += 1;
                }
            }
        }
        acertos as f64 * 100.0 / total as f64
    }

    /// Porcentagem dos pixels da região `x0..x1`, `y0..y1` que são diferentes da cor `papel`.
    fn porcentagem_diferente(
        &self,
        regiao_x: (usize, usize),
        regiao_y: (usize, usize),
        papel: (u8, u8, u8),
    ) -> f64 {
        self.porcentagem(regiao_x, regiao_y, |cor| cor != papel)
    }

    /// Se todos os pixels da região `x0..x1`, `y0..y1` têm a cor `papel`.
    fn toda_papel(
        &self,
        (x0, x1): (usize, usize),
        (y0, y1): (usize, usize),
        papel: (u8, u8, u8),
    ) -> bool {
        (y0..y1).all(|y| (x0..x1).all(|x| self.cor(x, y) == papel))
    }
}

/// O nome do componente, se a linha for `component NOME inherits Dialogo {` (com ou sem `export`).
fn nome_do_dialogo(linha: &str) -> Option<&str> {
    let sem_comentario = linha.split("//").next().unwrap_or("");
    let partes: Vec<&str> = sem_comentario.split_whitespace().collect();
    match partes.as_slice() {
        ["component", nome, "inherits", "Dialogo", "{"]
        | ["export", "component", nome, "inherits", "Dialogo", "{"] => Some(*nome),
        _ => None,
    }
}

/// Os arquivos `.slint` da pasta `ui`, em ordem.
fn arquivos_slint() -> Vec<PathBuf> {
    let pasta = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/ui"));
    let mut arquivos: Vec<PathBuf> = std::fs::read_dir(pasta)
        .expect("pasta ui")
        .map(|entrada| entrada.expect("entrada da pasta ui").path())
        .filter(|caminho| caminho.extension().and_then(|e| e.to_str()) == Some("slint"))
        .collect();
    arquivos.sort();
    arquivos
}

/// Preenche a conferência com os dados da sonda: 12 camadas, 20 itens, `pavimentos` pavimentos e 3 dúvidas.
fn encher_conferencia(app: &Janela, pavimentos: i32) {
    let c = app.global::<ConferirPlantaUi>();
    c.set_titulo("Conferir planta".into());
    c.set_resumo("12 paredes, 4 portas".into());
    c.set_camadas(ModelRc::new(VecModel::from(
        (0..12)
            .map(|i| CamadaPlantaUi {
                nome: format!("CAM-{i}").into(),
                quantidade: 3,
                classe_indice: 0,
            })
            .collect::<Vec<_>>(),
    )));
    c.set_itens(ModelRc::new(VecModel::from(
        (0..20)
            .map(|i| ItemPlantaUi {
                indice: i,
                titulo: format!("Parede {i}").into(),
                detalhe: "3000 mm".into(),
                origem: "do desenho".into(),
                estado: i % 3,
                ..Default::default()
            })
            .collect::<Vec<_>>(),
    )));
    c.set_pavimentos(ModelRc::new(VecModel::from(
        (0..pavimentos)
            .map(|i| PavimentoPlantaUi {
                nome: format!("Pav {i}").into(),
                ordem: i,
                detalhe: "x".into(),
            })
            .collect::<Vec<_>>(),
    )));
    c.set_duvidas_pendentes(3);
}

#[test]
fn todo_dialogo_com_lista_rolavel_usa_a_altura_util() {
    let mut dialogos = 0usize;
    let mut faltas: Vec<String> = Vec::new();
    for arquivo in arquivos_slint() {
        let texto = std::fs::read_to_string(&arquivo).expect("ler o arquivo .slint");
        let texto = texto.replace("\r\n", "\n");
        let linhas: Vec<&str> = texto.lines().collect();
        for (i, linha) in linhas.iter().enumerate() {
            let Some(nome) = nome_do_dialogo(linha) else {
                continue;
            };
            dialogos += 1;
            let corpo: Vec<&str> = linhas[i + 1..]
                .iter()
                .take_while(|l| **l != "}")
                .map(|l| l.split("//").next().unwrap_or(""))
                .collect();
            let tem_lista = corpo.iter().any(|l| {
                l.contains("ScrollView") || l.contains("ListView") || l.contains("Flickable")
            });
            let enche = corpo.iter().any(|l| l.contains("vertical-stretch: 1"));
            let usa_altura_util = corpo.iter().any(|l| l.contains("altura-util"));
            if enche && tem_lista && !usa_altura_util {
                faltas.push(format!(
                    "{} (componente {nome}): a lista rolável não usa a altura útil do cartão. Conserto: use a escora como em `quarentena.slint`",
                    arquivo.display()
                ));
            }
        }
    }
    assert!(
        dialogos >= 20,
        "achou {dialogos} diálogos; esperava ao menos 20, então o teste não confere nada"
    );
    assert!(
        faltas.is_empty(),
        "diálogos com lista sem altura útil:\n{}",
        faltas.join("\n")
    );
}

#[test]
fn blocos_com_problema_enche_a_janela() {
    let app = janela(1366.0, 768.0);
    let q = app.global::<QuarentenaUi>();
    let blocos: Vec<ItemBlocoProblemaUi> = (0..6)
        .map(|i| ItemBlocoProblemaUi {
            id: format!("{i}").into(),
            nome: format!("Suíte hóspedes {i}").into(),
            situacao: "16 partes em quarentena".into(),
            achados_texto: "[B02] O bloco tem triângulos sem área, que não formam superfície. A luz pode falhar nesse ponto do desenho. Use Corrigir para tirar esses triângulos.\n[B14] O bloco traz uma luz embutida. Ela não entra no projeto. Ponha uma luminária do programa no lugar.".into(),
            pode_corrigir: true,
            tem_luminaria_b14: i % 2 == 0,
        })
        .collect();
    q.set_blocos(ModelRc::new(VecModel::from(blocos)));
    q.set_aberto(true);
    let f = foto(&app);
    let papel = f.cor(315, 640);
    let pct = f.porcentagem_diferente((330, 1035), (600, 636), papel);
    assert!(
        pct >= 50.0,
        "a lista de blocos não enche a janela: {pct:.1}% da região 330..1035 x 600..636 é diferente do papel (precisa de 50%)"
    );
}

#[test]
fn blocos_com_nome_comprido_nao_cortam_a_janela() {
    let app = janela(1366.0, 768.0);
    let nome = "Suíte hóspedes ".repeat(15);
    let q = app.global::<QuarentenaUi>();
    q.set_blocos(ModelRc::new(VecModel::from(vec![ItemBlocoProblemaUi {
        id: "0".into(),
        nome: nome.clone().into(),
        situacao: "16 partes em quarentena".into(),
        achados_texto: "".into(),
        pode_corrigir: true,
        tem_luminaria_b14: false,
    }])));
    q.set_id_confirmando_liberar("0".into());
    q.set_nome_confirmando_liberar(nome.into());
    q.set_aberto(true);
    let f = foto(&app);
    let papel = f.cor(315, 640);
    assert!(
        f.toda_papel((1044, 1058), (110, 655), papel),
        "o nome comprido corta a janela: a faixa da margem direita 1044..1058 x 110..655 não é toda papel"
    );
}

#[test]
fn conferir_planta_lendo_fica_no_topo() {
    let app = janela(1366.0, 768.0);
    let c = app.global::<ConferirPlantaUi>();
    c.set_titulo("Conferir planta".into());
    c.set_resumo("Trabalho em segundo plano".into());
    c.set_lendo(true);
    c.set_aberta(true);
    let f = foto(&app);
    let papel = f.cor(255, 700);
    assert!(
        f.toda_papel((270, 1095), (300, 700), papel),
        "a conferência lendo deixa o conteúdo no meio da janela: a região 270..1095 x 300..700 não é toda papel"
    );
}

#[test]
fn conferir_planta_enche_a_janela() {
    let app = janela(1366.0, 768.0);
    encher_conferencia(&app, 3);
    app.global::<ConferirPlantaUi>().set_aberta(true);
    let f = foto(&app);
    let papel = f.cor(255, 700);
    let pct = f.porcentagem_diferente((270, 540), (560, 600), papel);
    assert!(
        pct >= 5.0,
        "a lista de conferência não enche a janela: {pct:.1}% da região 270..540 x 560..600 é diferente do papel (precisa de 5%)"
    );
}

#[test]
fn conferir_planta_cabe_na_largura() {
    let app = janela(1366.0, 768.0);
    encher_conferencia(&app, 3);
    app.global::<ConferirPlantaUi>().set_aberta(true);
    let f = foto(&app);
    let papel = f.cor(255, 700);
    assert!(
        f.toda_papel((1104, 1118), (100, 700), papel),
        "a conferência avança sobre a margem direita (faixa 1104..1118 x 100..700 não é toda papel): a lista está cortada à direita"
    );
}

#[test]
fn conferir_planta_alta_rola_ate_os_botoes() {
    let app = janela(1280.0, 620.0);
    encher_conferencia(&app, 6);
    let c = app.global::<ConferirPlantaUi>();
    let avisos: Vec<String> = (1..=7).map(|n| format!("Aviso {n} da planta")).collect();
    c.set_avisos(avisos.join("\n").into());
    c.set_mensagem("Mensagem de teste".into());
    c.set_pode_aplicar(true);
    c.set_aberta(true);
    let _antes = foto(&app);
    // Rolagem com o ponteiro sobre o título, fora das listas de dentro.
    app.window()
        .dispatch_event(slint::platform::WindowEvent::PointerScrolled {
            position: slint::LogicalPosition::new(640.0, 50.0),
            delta_x: 0.0,
            delta_y: -3000.0,
        });
    let depois = foto(&app);
    let pct = depois.porcentagem((960, 1050), (536, 572), |cor| cor == PETROLEO);
    assert!(
        pct >= 50.0,
        "o botão Aplicar não chegou ao alcance depois da rolagem: {pct:.1}% da região 960..1050 x 536..572 é petróleo (precisa de 50%)"
    );
}
