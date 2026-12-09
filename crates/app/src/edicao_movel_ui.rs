//! A **edição do móvel** na janela principal: a elevação frontal 2D à esquerda e o 3D do móvel
//! isolado à direita (a divisão da área de vistas é do `principal.slint`). Seleção e realce das
//! chapas e, com a faixa de ferramentas (PR B), inserir pela elevação: o mouse realça o vão, o
//! clique aplica, os campos aceitam a medida digitada. **A conta é toda do `editor`**: aqui o
//! mouse (pixels) e o texto dos campos viram chamadas da [`Sessao`].
//!
//! O que mora aqui:
//!
//! - [`EstadoDaElevacao`]: o renderizador 2D (criado quando o Slint entrega o dispositivo wgpu,
//!   como o da planta), a [`VisaoDaElevacao`] (pan e zoom), o [`ConversorDaElevacao`] e o que a
//!   tela precisa saber para refazer o quadro só quando algo mudou.
//! - A **entrada**: ponteiro e roda chegam em pixels físicos. Clique esquerdo escolhe a chapa
//!   (Ctrl soma, Shift alterna, Ctrl+Shift tira; clique repetido cicla), botão do meio desloca,
//!   roda dá zoom fixando o cursor. A escolha vai para a [`Sessao`], que é dona da seleção (a
//!   mesma do 3D). Com uma ferramenta de inserir, o mouse que anda realça o vão e o clique age
//!   nele (Ctrl+clique junta vãos).
//! - A **faixa** ([`Faixa`]): a ferramenta escolhida e os campos Abaixo/Acima, espelhados na
//!   janela só quando mudam.
//! - Os **rótulos** das abas de trecho e dos botões ([`rotulos`]).
//!
//! Tudo o que decide é função das estruturas daqui e do `editor`, sem janela e com teste; o que
//! toca a GPU é uma chamada só ([`EstadoDaElevacao::desenhar`]).

use editor::edicao_movel::EdicaoDaElevacao;
use editor::edicao_movel::desenho::ConversorDaElevacao;
use editor::edicao_movel::insercao::{
    CamposDaElevacao, FerramentaDaElevacao, Lado, RealceDeInsercao,
};
use editor::edicao_movel::visao::VisaoDaElevacao;
use editor::{Contexto, GaveteiroRef, Item, Modificadores, Sessao};
use modelo::{Id, Movel};
use vista3d::desenho2d::{Cena2D, Janela2D, Renderizador2D};

use crate::planta_ui::{DUPLO_CLIQUE, botao_do_slint, passos_da_roda};
use editor::planta::BotaoDoMouse;
use std::time::Instant;

/// Quanto o segundo clique pode se afastar do primeiro (pixels lógicos) para valer como duplo.
const TOLERANCIA_DO_DUPLO_CLIQUE: f64 = 6.0;

/// O que a tela mostra em cima da elevação.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rotulos {
    /// Os nomes dos trechos (as abas).
    pub trechos: Vec<String>,
    /// O trecho mostrado.
    pub trecho: usize,
    /// As frentes estão ocultas?
    pub sem_frentes: bool,
    /// O móvel tem portas de correr (só então aparecem os botões delas)?
    pub tem_correr: bool,
    /// As portas de correr estão abertas na vista 3D?
    pub correr_abertas: bool,
    /// As portas de correr estão ocultas na vista 3D?
    pub correr_ocultas: bool,
    /// O vão selecionado já tem cabideiro (o botão tira)?
    pub cabideiro_tem: bool,
    /// O botão do cabideiro está habilitado (põe ou tira no vão selecionado)?
    pub cabideiro_pode: bool,
}

/// Os rótulos da barra da elevação, ou `None` sem edição aberta.
pub fn rotulos(sessao: &Sessao) -> Option<Rotulos> {
    let edicao = sessao.edicao_do_movel()?;
    let cabideiro = sessao.botao_do_cabideiro_na_elevacao();
    Some(Rotulos {
        trechos: edicao.trechos(sessao.projeto()),
        trecho: edicao.trecho(),
        sem_frentes: edicao.ocultar_frentes(),
        tem_correr: editor::portas_na_vista::tem_portas_de_correr(sessao.projeto(), edicao.movel()),
        correr_abertas: edicao.portas_de_correr_abertas(),
        correr_ocultas: edicao.portas_de_correr_ocultas(),
        cabideiro_tem: cabideiro.is_some_and(|(tem, _)| tem),
        cabideiro_pode: cabideiro.is_some_and(|(_, pode)| pode),
    })
}

/// O texto do botão que alterna as frentes.
pub fn texto_do_botao_de_frentes(sem_frentes: bool) -> &'static str {
    if sem_frentes {
        "Mostrar frentes"
    } else {
        "Ocultar frentes"
    }
}

/// O texto do botão que abre e fecha as portas de correr na vista 3D.
pub fn texto_do_botao_de_abrir_correr(abertas: bool) -> &'static str {
    if abertas {
        "Fechar portas"
    } else {
        "Abrir portas"
    }
}

/// O texto do botão que oculta e mostra as portas de correr na vista 3D.
pub fn texto_do_botao_de_ocultar_correr(ocultas: bool) -> &'static str {
    if ocultas {
        "Mostrar portas"
    } else {
        "Ocultar portas"
    }
}

/// O texto do botão que põe e tira o cabideiro do vão selecionado.
pub fn texto_do_botao_de_cabideiro(tem: bool) -> &'static str {
    if tem {
        "Tirar cabideiro"
    } else {
        "Pôr cabideiro"
    }
}

/// A faixa de ferramentas e os campos, como a janela os mostra.
#[derive(Clone, Debug, PartialEq)]
pub struct Faixa {
    /// A ferramenta escolhida (a posição na faixa).
    pub ferramenta: usize,
    /// O móvel tem receita: as ferramentas de inserir estão disponíveis.
    pub pode_inserir: bool,
    /// Os campos, com uma ferramenta de inserir.
    pub campos: Option<CamposDaElevacao>,
}

/// A faixa de agora, ou `None` sem edição aberta.
pub fn faixa(sessao: &mut Sessao) -> Option<Faixa> {
    sessao.edicao_do_movel()?;
    Some(Faixa {
        ferramenta: sessao.ferramenta_da_elevacao().indice(),
        pode_inserir: sessao.pode_inserir_pela_elevacao(),
        campos: sessao.campos_da_elevacao(),
    })
}

/// O número do campo no Slint (0 o primeiro, 1 o segundo) como [`Lado`].
pub fn lado_do_campo(campo: i32) -> Option<Lado> {
    match campo {
        0 => Some(Lado::Primeiro),
        1 => Some(Lado::Segundo),
        _ => None,
    }
}

/// Leva à janela o que a edição mostra (o estado dos botões, as abas, o texto das frentes, a faixa
/// de ferramentas e os campos). Só escreve nas propriedades do Slint o que mudou desde a última
/// vez.
pub fn espelhar(app: &crate::Janela, sessao: &mut Sessao, estado: &mut EstadoDaElevacao) {
    app.set_pode_editar_movel(sessao.pode_entrar_na_edicao_do_movel());
    let r = rotulos(sessao);
    app.set_edicao_ativa(r.is_some());
    // A legenda da marca de ajuste: só aparece quando há peça marcada no móvel em edição.
    let tem_marca = sessao
        .edicao_do_movel()
        .is_some_and(|e| !sessao.chapas_ajustadas(e.movel()).is_empty());
    if app.get_elevacao_tem_marca() != tem_marca {
        app.set_elevacao_tem_marca(tem_marca);
        app.set_elevacao_legenda_da_marca(editor::peca::LEGENDA_DA_MARCA.into());
    }
    espelhar_a_faixa(app, sessao, estado);
    if estado.espelhados == r {
        return;
    }
    if r.is_none() && estado.espelhados.is_some() {
        // A edição fechou (botão, Esc, móvel que sumiu, inserção): solta o que era dela, qualquer
        // que tenha sido o caminho.
        estado.ao_fechar();
    }
    if let Some(r) = &r {
        app.set_elevacao_trechos(slint::ModelRc::new(slint::VecModel::from(
            r.trechos
                .iter()
                .map(|t| slint::SharedString::from(t.as_str()))
                .collect::<Vec<_>>(),
        )));
        app.set_elevacao_trecho(r.trecho as i32);
        app.set_elevacao_texto_frentes(texto_do_botao_de_frentes(r.sem_frentes).into());
        app.set_elevacao_tem_correr(r.tem_correr);
        app.set_elevacao_texto_correr(texto_do_botao_de_abrir_correr(r.correr_abertas).into());
        app.set_elevacao_texto_ocultar_correr(
            texto_do_botao_de_ocultar_correr(r.correr_ocultas).into(),
        );
        app.set_elevacao_texto_cabideiro(texto_do_botao_de_cabideiro(r.cabideiro_tem).into());
        app.set_elevacao_pode_cabideiro(r.cabideiro_pode);
    }
    estado.espelhados = r;
}

/// A faixa e os campos na janela. O campo que a pessoa está digitando **não** é reescrito (o
/// cursor não pode pular); quando ela deixa de digitar (o mouse voltou a mandar, ou a ação
/// foi aplicada), a `versao` sobe e os dois campos passam a mostrar o que o editor diz.
fn espelhar_a_faixa(app: &crate::Janela, sessao: &mut Sessao, estado: &mut EstadoDaElevacao) {
    let f = faixa(sessao);
    if estado.faixa_espelhada == f {
        return;
    }
    if f.is_none() {
        estado.faixa_espelhada = None;
        estado.textos_enviados = (String::new(), String::new());
        return;
    }
    let anterior = estado.faixa_espelhada.take();
    if anterior.is_none() {
        app.set_elevacao_ferramentas(slint::ModelRc::new(slint::VecModel::from(
            FerramentaDaElevacao::TODAS
                .iter()
                .map(|f| slint::SharedString::from(f.nome()))
                .collect::<Vec<_>>(),
        )));
    }
    if let Some(f) = &f {
        app.set_elevacao_ferramenta(f.ferramenta as i32);
        app.set_elevacao_pode_inserir(f.pode_inserir);
        let c = f.campos.as_ref();
        app.set_elevacao_tem_campos(c.is_some_and(|c| c.rotulos.is_some()));
        app.set_elevacao_rotulo_1(c.and_then(|c| c.rotulos).map_or("", |r| r.0).into());
        app.set_elevacao_rotulo_2(c.and_then(|c| c.rotulos).map_or("", |r| r.1).into());
        let digitando = c.and_then(|c| c.digitando);
        let (novo_1, novo_2) = c.map_or((String::new(), String::new()), |c| c.textos.clone());
        let (enviado_1, enviado_2) = estado.textos_enviados.clone();
        let (texto_1, texto_2) = (
            if digitando == Some(Lado::Primeiro) {
                enviado_1
            } else {
                novo_1
            },
            if digitando == Some(Lado::Segundo) {
                enviado_2
            } else {
                novo_2
            },
        );
        let deixou_de_digitar = anterior
            .as_ref()
            .and_then(|a| a.campos.as_ref())
            .is_some_and(|a| a.digitando.is_some())
            && digitando.is_none();
        app.set_elevacao_texto_1(texto_1.as_str().into());
        app.set_elevacao_texto_2(texto_2.as_str().into());
        if deixou_de_digitar {
            app.set_elevacao_versao_campos(app.get_elevacao_versao_campos().wrapping_add(1));
        }
        estado.textos_enviados = (texto_1, texto_2);
        app.set_elevacao_campos_validos(c.is_none_or(|c| c.valido));
        app.set_elevacao_dica(c.map_or("", |c| c.dica.as_str()).into());
        app.set_elevacao_escolhidos(c.map_or(0, |c| c.escolhidos) as i32);
    }
    estado.faixa_espelhada = f;
}

/// Tudo o que, mudando, pede um quadro novo da elevação.
#[derive(Clone, Debug, PartialEq)]
struct Chave {
    versao_do_projeto: u64,
    movel: Id<Movel>,
    contexto: Contexto,
    selecao: Vec<Item>,
    sem_frentes: bool,
    trecho: usize,
    /// O que a inserção desenha por cima (vão sob o mouse, escolhidos, peça-fantasma).
    insercao: RealceDeInsercao,
    tamanho: (u32, u32),
    escala_da_tela: u64,
}

/// O estado da elevação na janela.
#[derive(Default)]
pub struct EstadoDaElevacao {
    /// O renderizador 2D, criado quando o Slint entrega o dispositivo (e solto ao desfazer).
    pub render: Option<Renderizador2D>,
    visao: VisaoDaElevacao,
    conversor: ConversorDaElevacao,
    /// Pede quadro novo (mouse, roda, mudança de tamanho).
    pub suja: bool,
    /// A visão já foi enquadrada com a área do tamanho real.
    enquadrada: bool,
    /// Pixels físicos por pixel lógico da tela (0 até a tela informar; vale 1 então). A margem e a
    /// tolerância do clique são em pixels lógicos.
    escala: f64,
    /// O botão do meio está arrastando; a última posição (px).
    arrasto: Option<(f64, f64)>,
    ultima: Option<Chave>,
    /// O último clique esquerdo (quando e onde, em px), para o duplo clique.
    ultimo_clique: Option<(Instant, (f64, f64))>,
    /// O duplo clique caiu numa peça ou frente de gaveta: o gaveteiro cujo painel a janela abre
    /// ([`Self::gaveteiro_pedido`]).
    gaveteiro_a_abrir: Option<GaveteiroRef>,
    /// O que a janela já mostra dos rótulos (para só atualizar o que mudou).
    espelhados: Option<Rotulos>,
    /// O que a janela já mostra da faixa de ferramentas e dos campos.
    faixa_espelhada: Option<Faixa>,
    /// O texto que a janela tem em cada campo (o do campo digitado fica como a pessoa pôs).
    textos_enviados: (String, String),
}

impl EstadoDaElevacao {
    /// A visão (para os testes).
    #[cfg(test)]
    pub fn visao(&self) -> &VisaoDaElevacao {
        &self.visao
    }

    /// Informa a escala da tela (pixels físicos por pixel lógico). Valor inválido é ignorado.
    pub fn definir_escala(&mut self, escala: f64) {
        if escala.is_finite() && escala > 0.0 {
            self.escala = escala;
        }
    }

    fn escala(&self) -> f64 {
        if self.escala > 0.0 { self.escala } else { 1.0 }
    }

    /// Abre a edição do móvel selecionado. `true` se abriu (ou já estava aberta no mesmo móvel).
    /// A visão enquadra a frontal quando a área já tem tamanho (ou no primeiro tamanho real).
    pub fn entrar(&mut self, sessao: &mut Sessao) -> bool {
        let aberta_antes = sessao.edicao_do_movel().map(EdicaoDaElevacao::movel);
        if !sessao.entrar_na_edicao_do_movel() {
            return false;
        }
        let agora = sessao.edicao_do_movel().map(EdicaoDaElevacao::movel);
        if aberta_antes != agora {
            self.enquadrada = false;
            self.arrasto = None;
            self.ultima = None;
            self.suja = true;
        }
        true
    }

    /// Fecha a edição e solta o estado da visão.
    pub fn sair(&mut self, sessao: &mut Sessao) {
        sessao.sair_da_edicao_do_movel();
        self.ao_fechar();
    }

    /// A edição fechou (pelo botão, pelo Esc ou porque o móvel sumiu): limpa o que era dela.
    pub fn ao_fechar(&mut self) {
        self.enquadrada = false;
        self.arrasto = None;
        self.ultima = None;
        self.ultimo_clique = None;
        self.gaveteiro_a_abrir = None;
        self.faixa_espelhada = None;
        self.textos_enviados = (String::new(), String::new());
    }

    /// Um evento do ponteiro (`tipo`: 0 apertou, 1 soltou, 2 moveu; outro: cancelado), em pixels
    /// físicos. Devolve `true` se a tela precisa de um quadro novo.
    pub fn ponteiro(
        &mut self,
        sessao: &mut Sessao,
        botao: i32,
        tipo: i32,
        x: f64,
        y: f64,
        mods: Modificadores,
    ) -> bool {
        self.ponteiro_em(sessao, botao, tipo, x, y, mods, Instant::now())
    }

    /// O gaveteiro que o último duplo clique pediu para abrir (uma vez só).
    pub fn gaveteiro_pedido(&mut self) -> Option<GaveteiroRef> {
        self.gaveteiro_a_abrir.take()
    }

    /// Como [`Self::ponteiro`], com a hora do evento (para o duplo clique, que os testes
    /// controlam).
    ///
    /// **Duplo clique** (dois cliques esquerdos em [`DUPLO_CLIQUE`], quase no mesmo ponto) numa
    /// peça ou frente de gaveta pede o painel do gaveteiro: o segundo clique **não** escolhe de
    /// novo (o clique repetido no mesmo ponto cicla para a peça de trás, e o painel perderia o
    /// gaveteiro). Fora de gaveta, e com uma ferramenta de inserir, o segundo clique age como
    /// sempre.
    #[allow(clippy::too_many_arguments)]
    pub fn ponteiro_em(
        &mut self,
        sessao: &mut Sessao,
        botao: i32,
        tipo: i32,
        x: f64,
        y: f64,
        mods: Modificadores,
        agora: Instant,
    ) -> bool {
        if !(x.is_finite() && y.is_finite()) || sessao.edicao_do_movel().is_none() {
            return false;
        }
        match (tipo, botao_do_slint(botao)) {
            (0, Some(BotaoDoMouse::Esquerdo)) => {
                let duplo = self.ultimo_clique.is_some_and(|(t, (x0, y0))| {
                    agora.saturating_duration_since(t) < DUPLO_CLIQUE
                        && (x - x0).hypot(y - y0) <= TOLERANCIA_DO_DUPLO_CLIQUE * self.escala()
                });
                if duplo {
                    self.ultimo_clique = None;
                    if !mods.shift
                        && !mods.ctrl
                        && !sessao.ferramenta_da_elevacao().e_de_insercao()
                        && let Some(g) = sessao.gaveteiro_da_selecao()
                    {
                        self.gaveteiro_a_abrir = Some(g);
                        self.suja = true;
                        return true;
                    }
                } else {
                    self.ultimo_clique = Some((agora, (x, y)));
                }
                let ponto = self.visao.px_para_mm((x, y));
                let tolerancia = self.visao.tolerancia_do_clique_mm_na_escala(self.escala());
                sessao.clicar_na_elevacao(ponto, tolerancia, mods);
            }
            (0, Some(BotaoDoMouse::Meio)) => self.arrasto = Some((x, y)),
            (1, Some(BotaoDoMouse::Meio)) => self.arrasto = None,
            (2, _) => {
                if let Some((x0, y0)) = self.arrasto {
                    self.visao.deslocar(x - x0, y - y0);
                    self.arrasto = Some((x, y));
                } else if sessao.ferramenta_da_elevacao().e_de_insercao() {
                    // O mouse sem botão: o vão sob o cursor é realçado e a peça-fantasma o segue.
                    let ponto = self.visao.px_para_mm((x, y));
                    let tolerancia = self.visao.tolerancia_do_clique_mm_na_escala(self.escala());
                    sessao.mover_na_elevacao(Some(ponto), tolerancia);
                } else {
                    return false;
                }
            }
            (0 | 1, _) => return false,
            // Cancelado: solta o arrasto.
            (t, _) if t != 2 => self.arrasto = None,
            _ => return false,
        }
        self.suja = true;
        true
    }

    /// O mouse saiu da área da elevação: o realce e a peça-fantasma somem, os campos ficam com
    /// o vão alvo (o clicado, ou aquele em que o mouse parou; os vãos só atravessados a
    /// caminho dos campos não contam: ver `EdicaoDaElevacao`). Devolve se a tela precisa de um quadro novo.
    pub fn mouse_saiu(&mut self, sessao: &mut Sessao) -> bool {
        if !sessao.ferramenta_da_elevacao().e_de_insercao() {
            return false;
        }
        sessao.mover_na_elevacao(None, 0.0);
        self.suja = true;
        true
    }

    /// A roda (`delta`: rolagem do Slint em pixels; positiva aproxima), com o cursor em `(x, y)`.
    pub fn roda(&mut self, delta: f64, x: f64, y: f64) -> bool {
        let passos = passos_da_roda(delta);
        if passos == 0.0 || !(x.is_finite() && y.is_finite()) {
            return false;
        }
        self.visao.zoom_na_roda(passos, (x, y));
        self.suja = true;
        true
    }

    /// Dá a área em pixels físicos à visão e, na primeira vez com tamanho real, enquadra a
    /// frontal. Devolve `false` sem edição aberta.
    pub fn ajustar_a_area(&mut self, sessao: &mut Sessao, tamanho: (u32, u32)) -> bool {
        let Some(frontal) = sessao.frontal_de_edicao() else {
            return false;
        };
        self.visao
            .definir_area(f64::from(tamanho.0), f64::from(tamanho.1));
        if !self.enquadrada {
            self.visao.enquadrar_na_escala(&frontal, self.escala());
            self.enquadrada = true;
        }
        true
    }

    /// Precisa de quadro novo? (A edição existe e algo mudou desde o último.)
    pub fn precisa_de_quadro(
        &mut self,
        sessao: &mut Sessao,
        tamanho: (u32, u32),
        escala_da_tela: f64,
    ) -> bool {
        sessao.sincronizar_edicao_do_movel();
        self.definir_escala(escala_da_tela);
        let Some(chave) = chave_de(sessao, tamanho, escala_da_tela) else {
            return false;
        };
        self.suja || !self.enquadrada || self.ultima.as_ref() != Some(&chave)
    }

    /// Prepara o quadro: sincroniza a edição, ajusta a visão e converte. `None` sem edição.
    /// Sem GPU.
    pub fn preparar(
        &mut self,
        sessao: &mut Sessao,
        tamanho: (u32, u32),
        escala_da_tela: f64,
    ) -> Option<(Cena2D, Janela2D)> {
        sessao.sincronizar_edicao_do_movel();
        self.definir_escala(escala_da_tela);
        let chave = chave_de(sessao, tamanho, escala_da_tela)?;
        if !self.ajustar_a_area(sessao, tamanho) {
            return None;
        }
        let frontal = sessao.frontal_de_edicao()?;
        let realcadas = sessao
            .edicao_do_movel()
            .map(|e| e.chapas_realcadas(sessao.selecao()))
            .unwrap_or_default();
        let insercao = sessao.realce_de_insercao();
        let ajustadas = sessao
            .edicao_do_movel()
            .map(|e| sessao.chapas_ajustadas(e.movel()))
            .unwrap_or_default();
        let quadro = self.conversor.converter_com_marcas(
            &frontal,
            &realcadas,
            &ajustadas,
            &insercao,
            &self.visao,
            escala_da_tela,
        );
        self.suja = false;
        self.ultima = Some(chave);
        Some(quadro)
    }

    /// Prepara o quadro e o desenha na textura do renderizador (`None` sem renderizador ou sem
    /// edição aberta).
    pub fn desenhar(
        &mut self,
        sessao: &mut Sessao,
        tamanho: (u32, u32),
        escala_da_tela: f64,
    ) -> Option<vista3d::wgpu::Texture> {
        self.render.as_ref()?;
        let (cena, janela) = self.preparar(sessao, tamanho, escala_da_tela)?;
        let render = self.render.as_mut()?;
        Some(render.desenhar(&cena, &janela, tamanho.0, tamanho.1))
    }

    /// A área da elevação sumiu (edição fechada ou largura zero): solta da GPU o que era dela e
    /// devolve se havia algo (então a tela também larga a imagem).
    pub fn area_escondida(&mut self) -> bool {
        let Some(render) = self.render.as_mut() else {
            return false;
        };
        if render.tamanho().is_none() {
            return false;
        }
        render.liberar();
        self.suja = true;
        true
    }
}

fn chave_de(sessao: &mut Sessao, tamanho: (u32, u32), escala_da_tela: f64) -> Option<Chave> {
    sessao.edicao_do_movel()?;
    let insercao = sessao.realce_de_insercao();
    let edicao = sessao.edicao_do_movel()?;
    Some(Chave {
        versao_do_projeto: sessao.versao_do_projeto(),
        movel: edicao.movel(),
        contexto: sessao.selecao().contexto(),
        selecao: sessao.selecao().itens().collect(),
        sem_frentes: edicao.ocultar_frentes(),
        trecho: edicao.trecho(),
        insercao,
        tamanho,
        escala_da_tela: escala_da_tela.to_bits(),
    })
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::planta_teste::dispositivo_de_teste;
    use editor::exemplo::projeto_de_exemplo_com_obra;

    const TAMANHO: (u32, u32) = (800, 600);

    fn sem_mods() -> Modificadores {
        Modificadores::NENHUM
    }

    /// Uma sessão com a obra de exemplo e o primeiro móvel dela selecionado.
    fn sessao_com_movel() -> (Sessao, Id<Movel>) {
        let mut s = Sessao::com_projeto(projeto_de_exemplo_com_obra());
        let movel = s
            .projeto()
            .moveis()
            .iter()
            .map(|(id, _)| id)
            .next()
            .expect("a obra de exemplo tem móvel");
        // Um clique numa chapa dentro do móvel e Esc: sobra o móvel selecionado (nível raiz).
        let chapa = s
            .projeto()
            .chapas_do_movel(movel)
            .map(|(id, _)| id)
            .next()
            .expect("o móvel de exemplo tem chapa");
        s.selecionar_chapa(movel, chapa);
        s.tecla_esc();
        (s, movel)
    }

    fn centro_da_primeira(s: &mut Sessao, e: &EstadoDaElevacao) -> ((f64, f64), Id<modelo::Chapa>) {
        let f = s.frontal_de_edicao().unwrap();
        let p = f.pecas.last().unwrap();
        let mm = ((p.min.0 + p.max.0) / 2.0, (p.min.1 + p.max.1) / 2.0);
        // A que o clique escolhe é a mais à frente sob o ponto (pode não ser a própria `p`).
        let tol = e.visao.tolerancia_do_clique_mm_na_escala(e.escala());
        let da_frente = EdicaoDaElevacao::pecas_sob(&f, mm, tol)[0];
        (e.visao.mm_para_px(mm), da_frente)
    }

    #[test]
    fn os_botoes_do_slint_e_a_roda_sao_os_da_planta() {
        assert_eq!(botao_do_slint(0), Some(BotaoDoMouse::Esquerdo));
        assert_eq!(botao_do_slint(1), Some(BotaoDoMouse::Meio));
        assert_eq!(botao_do_slint(2), Some(BotaoDoMouse::Direito));
        assert_eq!(botao_do_slint(3), None);
        assert_eq!(passos_da_roda(60.0), 1.0);
        assert_eq!(passos_da_roda(f64::NAN), 0.0);
    }

    #[test]
    fn o_texto_do_botao_de_frentes_alterna() {
        assert_eq!(texto_do_botao_de_frentes(false), "Ocultar frentes");
        assert_eq!(texto_do_botao_de_frentes(true), "Mostrar frentes");
        assert_eq!(texto_do_botao_de_abrir_correr(false), "Abrir portas");
        assert_eq!(texto_do_botao_de_abrir_correr(true), "Fechar portas");
        assert_eq!(texto_do_botao_de_ocultar_correr(false), "Ocultar portas");
        assert_eq!(texto_do_botao_de_ocultar_correr(true), "Mostrar portas");
    }

    #[test]
    fn o_texto_do_botao_de_cabideiro_poe_ou_tira() {
        assert_eq!(texto_do_botao_de_cabideiro(false), "Pôr cabideiro");
        assert_eq!(texto_do_botao_de_cabideiro(true), "Tirar cabideiro");
    }

    #[test]
    fn sem_edicao_nada_acontece() {
        let (mut s, _) = sessao_com_movel();
        let mut e = EstadoDaElevacao::default();
        assert!(rotulos(&s).is_none());
        assert!(!e.ponteiro(&mut s, 0, 0, 10.0, 10.0, sem_mods()));
        assert!(!e.precisa_de_quadro(&mut s, TAMANHO, 1.0));
        assert!(e.preparar(&mut s, TAMANHO, 1.0).is_none());
        assert!(!e.ajustar_a_area(&mut s, TAMANHO));
    }

    #[test]
    fn entrar_e_sair_e_os_rotulos_das_abas() {
        let (mut s, movel) = sessao_com_movel();
        let mut e = EstadoDaElevacao::default();
        assert!(s.pode_entrar_na_edicao_do_movel());
        assert!(e.entrar(&mut s));
        assert_eq!(s.edicao_do_movel().unwrap().movel(), movel);
        let r = rotulos(&s).unwrap();
        assert_eq!(r.trechos, vec!["A".to_owned()]);
        assert_eq!(r.trecho, 0);
        assert!(!r.sem_frentes);
        // Entrar de novo no mesmo móvel não zera o estado.
        e.suja = false;
        assert!(e.entrar(&mut s));
        assert!(!e.suja);
        e.sair(&mut s);
        assert!(s.edicao_do_movel().is_none());
        assert!(rotulos(&s).is_none());
    }

    #[test]
    fn sem_movel_selecionado_nao_entra() {
        let mut s = Sessao::com_projeto(projeto_de_exemplo_com_obra());
        let mut e = EstadoDaElevacao::default();
        assert!(!s.pode_entrar_na_edicao_do_movel());
        assert!(!e.entrar(&mut s));
        assert!(s.edicao_do_movel().is_none());
    }

    #[test]
    fn o_primeiro_quadro_enquadra_e_so_ele() {
        let (mut s, _) = sessao_com_movel();
        let mut e = EstadoDaElevacao::default();
        assert!(e.entrar(&mut s));
        assert!(e.precisa_de_quadro(&mut s, TAMANHO, 1.0));
        let (_, janela) = e.preparar(&mut s, TAMANHO, 1.0).expect("quadro");
        assert!(janela.unidades_por_pixel > 0.0);
        assert_eq!(e.visao().area_px(), (800.0, 600.0));
        assert!(!e.precisa_de_quadro(&mut s, TAMANHO, 1.0));
        // A roda muda a escala e o enquadramento não é refeito.
        let antes = e.visao().mm_por_pixel();
        assert!(e.roda(60.0, 400.0, 300.0));
        let _ = e.preparar(&mut s, TAMANHO, 1.0).unwrap();
        assert!(e.visao().mm_por_pixel() < antes);
        // Mudar o tamanho pede quadro novo.
        assert!(e.precisa_de_quadro(&mut s, (900, 600), 1.0));
    }

    #[test]
    fn o_clique_esquerdo_escolhe_a_chapa_e_os_modificadores_somam_alternam_e_tiram() {
        let (mut s, _) = sessao_com_movel();
        let mut e = EstadoDaElevacao::default();
        assert!(e.entrar(&mut s));
        let _ = e.preparar(&mut s, TAMANHO, 1.0).unwrap();
        let (px, chapa) = centro_da_primeira(&mut s, &e);
        let escolhidas = |s: &Sessao| s.edicao_do_movel().unwrap().chapas_realcadas(s.selecao());
        assert!(e.ponteiro(&mut s, 0, 0, px.0, px.1, sem_mods()));
        // Solta o botão: nada muda.
        assert!(!e.ponteiro(&mut s, 0, 1, px.0, px.1, sem_mods()));
        assert_eq!(escolhidas(&s), vec![chapa]);
        // O botão direito não escolhe.
        assert!(!e.ponteiro(&mut s, 2, 0, px.0, px.1, sem_mods()));
        // Shift alterna: tira a mesma; de novo a põe.
        let shift = Modificadores {
            shift: true,
            ..sem_mods()
        };
        e.ponteiro(&mut s, 0, 0, px.0, px.1, shift);
        assert!(escolhidas(&s).is_empty());
        e.ponteiro(&mut s, 0, 0, px.0, px.1, shift);
        assert_eq!(escolhidas(&s), vec![chapa]);
        // Ctrl+Shift tira.
        let ambos = Modificadores {
            shift: true,
            ctrl: true,
            alt: false,
        };
        e.ponteiro(&mut s, 0, 0, px.0, px.1, ambos);
        assert!(escolhidas(&s).is_empty());
        // Ctrl soma.
        let ctrl = Modificadores {
            ctrl: true,
            ..sem_mods()
        };
        e.ponteiro(&mut s, 0, 0, px.0, px.1, ctrl);
        assert_eq!(escolhidas(&s), vec![chapa]);
        // O clique no vazio (longe do móvel) limpa e a edição continua.
        e.ponteiro(&mut s, 0, 0, 2.0, 2.0, sem_mods());
        assert!(escolhidas(&s).is_empty());
        assert!(s.edicao_do_movel().is_some());
    }

    /// O centro (px) da frente da gaveta de cima do gaveteiro de teste.
    fn centro_da_frente_da_gaveta(s: &mut Sessao, e: &EstadoDaElevacao) -> (f64, f64) {
        let f = s.frontal_de_edicao().unwrap();
        let movel = s.edicao_do_movel().unwrap().movel();
        let frente = s
            .projeto()
            .chapas_do_movel(movel)
            .find(|(_, c)| {
                c.chave()
                    .is_some_and(|k| k.papel == modelo::Papel::FrenteGaveta && k.indice == 0)
            })
            .map(|(id, _)| id)
            .unwrap();
        let p = f.pecas.iter().find(|p| p.chapa == frente).unwrap();
        e.visao
            .mm_para_px(((p.min.0 + p.max.0) / 2.0, (p.min.1 + p.max.1) / 2.0))
    }

    #[test]
    fn duplo_clique_numa_frente_de_gaveta_pede_o_painel_e_nao_cicla_a_selecao() {
        use crate::gaveteiro_ui::fixtura::sessao_com_gaveteiro;
        let (mut s, _, g) = sessao_com_gaveteiro();
        let mut e = EstadoDaElevacao::default();
        assert!(e.entrar(&mut s));
        let _ = e.preparar(&mut s, TAMANHO, 1.0).unwrap();
        let px = centro_da_frente_da_gaveta(&mut s, &e);
        let t0 = Instant::now();
        let ms = |n: u64| t0 + std::time::Duration::from_millis(n);
        // O primeiro clique só escolhe a frente.
        assert!(e.ponteiro_em(&mut s, 0, 0, px.0, px.1, sem_mods(), t0));
        assert!(e.gaveteiro_pedido().is_none());
        let escolhidas = |s: &Sessao| s.edicao_do_movel().unwrap().chapas_realcadas(s.selecao());
        let frente = escolhidas(&s);
        assert_eq!(frente.len(), 1);
        assert_eq!(s.gaveteiro_da_selecao(), Some(g));
        // O segundo, em 200 ms e a 2 px: pede o painel e não escolhe de novo.
        e.ponteiro_em(&mut s, 0, 1, px.0, px.1, sem_mods(), ms(100));
        assert!(e.ponteiro_em(&mut s, 0, 0, px.0 + 2.0, px.1, sem_mods(), ms(200)));
        assert_eq!(e.gaveteiro_pedido(), Some(g));
        assert!(e.gaveteiro_pedido().is_none(), "o pedido vale uma vez só");
        assert_eq!(escolhidas(&s), frente, "o duplo clique não cicla a seleção");
        // O terceiro clique seguido já é um clique novo.
        e.ponteiro_em(&mut s, 0, 0, px.0, px.1, sem_mods(), ms(300));
        assert!(e.gaveteiro_pedido().is_none());
    }

    #[test]
    fn duplo_clique_lento_longe_com_shift_ou_fora_de_gaveta_nao_abre() {
        use crate::gaveteiro_ui::fixtura::sessao_com_gaveteiro;
        let (mut s, _, _) = sessao_com_gaveteiro();
        let mut e = EstadoDaElevacao::default();
        assert!(e.entrar(&mut s));
        let _ = e.preparar(&mut s, TAMANHO, 1.0).unwrap();
        let px = centro_da_frente_da_gaveta(&mut s, &e);
        let t0 = Instant::now();
        let ms = |n: u64| t0 + std::time::Duration::from_millis(n);
        let clicar = |e: &mut EstadoDaElevacao, s: &mut Sessao, p: (f64, f64), t, m| {
            e.ponteiro_em(s, 0, 0, p.0, p.1, m, t);
            e.gaveteiro_pedido()
        };
        // Passou do prazo do duplo clique.
        assert!(clicar(&mut e, &mut s, px, ms(0), sem_mods()).is_none());
        assert!(clicar(&mut e, &mut s, px, ms(900), sem_mods()).is_none());
        // Longe do primeiro clique.
        assert!(clicar(&mut e, &mut s, (px.0 + 40.0, px.1), ms(1000), sem_mods()).is_none());
        // Com Shift ou Ctrl o clique é de seleção, não de abrir.
        let shift = Modificadores {
            shift: true,
            ..sem_mods()
        };
        assert!(clicar(&mut e, &mut s, px, ms(2000), sem_mods()).is_none());
        assert!(clicar(&mut e, &mut s, px, ms(2100), shift).is_none());
        // No vazio, fora de qualquer gaveta, o segundo clique age como sempre.
        assert!(clicar(&mut e, &mut s, (2.0, 2.0), ms(3000), sem_mods()).is_none());
        assert!(clicar(&mut e, &mut s, (2.0, 2.0), ms(3100), sem_mods()).is_none());
        assert!(s.edicao_do_movel().is_some());
        // Fechar a edição esquece o clique anterior.
        e.ao_fechar();
        assert!(e.ultimo_clique.is_none() && e.gaveteiro_a_abrir.is_none());
    }

    #[test]
    fn em_tela_hidpi_a_tolerancia_e_a_margem_dobram_em_pixels_fisicos() {
        let (mut s, _) = sessao_com_movel();
        let mut e = EstadoDaElevacao::default();
        e.definir_escala(2.0);
        e.definir_escala(f64::NAN);
        assert!(e.entrar(&mut s));
        let _ = e.preparar(&mut s, (1600, 1200), 2.0).unwrap();
        // A margem do enquadramento é de 24 px lógicos = 48 px físicos.
        let f = s.frontal_de_edicao().unwrap();
        let (min, max) = VisaoDaElevacao::caixa_da_frontal(&f).unwrap();
        let sup = e.visao().mm_para_px((min.0, max.1));
        let inf = e.visao().mm_para_px((max.0, min.1));
        let folga = sup.0.min(sup.1).min(1600.0 - inf.0).min(1200.0 - inf.1);
        assert!((folga - 48.0).abs() < 1e-6, "folga {folga}");
        // Um clique a 6 px físicos (3 lógicos) da borda de uma chapa ainda a acerta com escala 2,
        // e não com escala 1 (tolerância de 4 px).
        let p = f.pecas.iter().find(|p| !p.frente).unwrap();
        let mm = (p.min.0, (p.min.1 + p.max.1) / 2.0);
        let (px, py) = e.visao().mm_para_px(mm);
        let por_fora = (px - 6.0, py);
        let tol1 = e.visao.tolerancia_do_clique_mm_na_escala(1.0);
        let tol2 = e.visao.tolerancia_do_clique_mm_na_escala(e.escala());
        let alvo = e.visao().px_para_mm(por_fora);
        assert!(!EdicaoDaElevacao::pecas_sob(&f, alvo, tol1).contains(&p.chapa));
        assert!(EdicaoDaElevacao::pecas_sob(&f, alvo, tol2).contains(&p.chapa));
    }

    #[test]
    fn o_botao_do_meio_desloca_e_cancelar_solta() {
        let (mut s, _) = sessao_com_movel();
        let mut e = EstadoDaElevacao::default();
        assert!(e.entrar(&mut s));
        let _ = e.preparar(&mut s, TAMANHO, 1.0).unwrap();
        let centro = e.visao().centro();
        // Mover sem apertar não faz nada.
        assert!(!e.ponteiro(&mut s, 1, 2, 100.0, 100.0, sem_mods()));
        assert!(e.ponteiro(&mut s, 1, 0, 400.0, 300.0, sem_mods()));
        assert!(e.ponteiro(&mut s, 1, 2, 440.0, 300.0, sem_mods()));
        let depois = e.visao().centro();
        assert!(depois.0 < centro.0, "o desenho acompanha o mouse");
        assert_eq!(depois.1, centro.1);
        assert!(e.ponteiro(&mut s, 1, 1, 440.0, 300.0, sem_mods()));
        assert!(!e.ponteiro(&mut s, 1, 2, 500.0, 300.0, sem_mods()));
        assert_eq!(e.visao().centro(), depois);
        // Cancelado no meio do arrasto.
        e.ponteiro(&mut s, 1, 0, 400.0, 300.0, sem_mods());
        e.ponteiro(&mut s, 1, 3, 400.0, 300.0, sem_mods());
        assert!(!e.ponteiro(&mut s, 1, 2, 450.0, 300.0, sem_mods()));
    }

    #[test]
    fn entradas_invalidas_sao_ignoradas() {
        let (mut s, _) = sessao_com_movel();
        let mut e = EstadoDaElevacao::default();
        assert!(e.entrar(&mut s));
        assert!(!e.ponteiro(&mut s, 0, 0, f64::NAN, 1.0, sem_mods()));
        assert!(!e.roda(f64::NAN, 1.0, 1.0));
        assert!(!e.roda(0.0, 1.0, 1.0));
        assert!(!e.roda(60.0, f64::INFINITY, 1.0));
    }

    #[test]
    fn ocultar_frentes_e_a_selecao_do_3d_pedem_quadro_novo() {
        let (mut s, _) = sessao_com_movel();
        let mut e = EstadoDaElevacao::default();
        assert!(e.entrar(&mut s));
        let _ = e.preparar(&mut s, TAMANHO, 1.0).unwrap();
        assert!(!e.precisa_de_quadro(&mut s, TAMANHO, 1.0));
        s.alternar_frentes_na_elevacao();
        assert!(e.precisa_de_quadro(&mut s, TAMANHO, 1.0));
        assert!(rotulos(&s).unwrap().sem_frentes);
        let _ = e.preparar(&mut s, TAMANHO, 1.0).unwrap();
        // Uma chapa escolhida por fora (o clique no 3D) também.
        let (_, chapa) = centro_da_primeira(&mut s, &e);
        let movel = s.edicao_do_movel().unwrap().movel();
        s.selecionar_chapa(movel, chapa);
        assert!(e.precisa_de_quadro(&mut s, TAMANHO, 1.0));
    }

    #[test]
    fn esc_em_dois_tempos_e_o_movel_que_some_fecham_a_edicao() {
        let (mut s, _) = sessao_com_movel();
        let mut e = EstadoDaElevacao::default();
        assert!(e.entrar(&mut s));
        let _ = e.preparar(&mut s, TAMANHO, 1.0).unwrap();
        let (px, _) = centro_da_primeira(&mut s, &e);
        e.ponteiro(&mut s, 0, 0, px.0, px.1, sem_mods());
        s.tecla_esc();
        assert!(s.edicao_do_movel().is_some(), "o 1º Esc só limpa a chapa");
        s.tecla_esc();
        assert!(s.edicao_do_movel().is_none(), "o 2º Esc sai");
        assert!(!e.precisa_de_quadro(&mut s, TAMANHO, 1.0));
    }

    #[test]
    fn com_gpu_a_elevacao_desenha_a_textura_do_tamanho_da_area_e_realca() {
        let Some((device, queue)) = dispositivo_de_teste() else {
            if std::env::var("AXIORDOS_EXIGIR_GPU").is_ok_and(|v| !v.is_empty() && v != "0") {
                panic!("sem adaptador wgpu, e AXIORDOS_EXIGIR_GPU=1 pede um");
            }
            eprintln!("AVISO: sem adaptador wgpu; teste de GPU ignorado");
            return;
        };
        let (mut s, _) = sessao_com_movel();
        let mut e = EstadoDaElevacao {
            render: Some(Renderizador2D::novo(&device, &queue)),
            ..EstadoDaElevacao::default()
        };
        // Sem edição não desenha.
        assert!(e.desenhar(&mut s, TAMANHO, 1.0).is_none());
        assert!(e.entrar(&mut s));
        let textura = e.desenhar(&mut s, TAMANHO, 1.0).expect("textura");
        assert_eq!((textura.width(), textura.height()), TAMANHO);
        let tinta = |e: &EstadoDaElevacao| {
            let img = e.render.as_ref().unwrap().ler_imagem_cor().expect("imagem");
            img.dados
                .chunks(4)
                .filter(|p| p[..3] != vista3d::desenho2d::FUNDO_PAPEL[..3])
                .count()
        };
        let sem_realce = tinta(&e);
        assert!(sem_realce > 500, "a elevação tem tinta ({sem_realce} px)");
        let (px, _) = centro_da_primeira(&mut s, &e);
        e.ponteiro(&mut s, 0, 0, px.0, px.1, sem_mods());
        let _ = e.desenhar(&mut s, TAMANHO, 1.0).expect("segundo quadro");
        assert!(tinta(&e) > sem_realce, "a chapa escolhida ganha o realce");
        // A área some: solta a memória.
        assert!(e.area_escondida());
    }

    // ------------------------------------------------- inserir pela elevação

    /// A edição aberta, o primeiro quadro preparado e a ferramenta escolhida.
    fn com_ferramenta(f: FerramentaDaElevacao) -> (Sessao, EstadoDaElevacao) {
        let (mut s, _) = sessao_com_movel();
        let mut e = EstadoDaElevacao::default();
        assert!(e.entrar(&mut s));
        let _ = e.preparar(&mut s, TAMANHO, 1.0).unwrap();
        assert!(s.pode_inserir_pela_elevacao());
        assert!(s.escolher_ferramenta_da_elevacao(f));
        (s, e)
    }

    /// O pixel físico do centro do primeiro vão livre e o vão.
    fn centro_do_primeiro_vao(
        s: &mut Sessao,
        e: &EstadoDaElevacao,
    ) -> ((f64, f64), editor::edicao_movel::insercao::VaoNaElevacao) {
        let v = s.vaos_da_elevacao().unwrap()[0].clone();
        let mm = ((v.min.0 + v.max.0) / 2.0, (v.min.1 + v.max.1) / 2.0);
        (e.visao.mm_para_px(mm), v)
    }

    #[test]
    fn o_lado_do_campo_do_slint_e_o_lado_do_editor() {
        assert_eq!(lado_do_campo(0), Some(Lado::Primeiro));
        assert_eq!(lado_do_campo(1), Some(Lado::Segundo));
        assert_eq!(lado_do_campo(2), None);
        assert_eq!(lado_do_campo(-1), None);
    }

    #[test]
    fn a_faixa_so_existe_com_a_edicao_e_traz_a_ferramenta_e_os_campos() {
        let (mut s, _) = sessao_com_movel();
        assert!(faixa(&mut s).is_none());
        let mut e = EstadoDaElevacao::default();
        assert!(e.entrar(&mut s));
        let f = faixa(&mut s).unwrap();
        assert_eq!(f.ferramenta, 0);
        assert!(f.pode_inserir);
        assert!(f.campos.is_none(), "Selecionar não tem campos");
        assert!(s.escolher_ferramenta_da_elevacao(FerramentaDaElevacao::Horizontal));
        let f = faixa(&mut s).unwrap();
        assert_eq!(f.ferramenta, 2);
        let c = f.campos.unwrap();
        assert_eq!(c.rotulos, Some(("Abaixo", "Acima")));
        assert_eq!(c.textos, (String::new(), String::new()));
    }

    #[test]
    fn o_mouse_andando_com_a_ferramenta_realca_o_vao_e_pede_quadro_novo() {
        let (mut s, mut e) = com_ferramenta(FerramentaDaElevacao::Vertical);
        let (px, vao) = centro_do_primeiro_vao(&mut s, &e);
        assert!(!e.precisa_de_quadro(&mut s, TAMANHO, 1.0));
        // Mover sem botão com a ferramenta de inserir é um evento que conta.
        assert!(e.ponteiro(&mut s, 3, 2, px.0, px.1, sem_mods()));
        assert!(e.precisa_de_quadro(&mut s, TAMANHO, 1.0));
        let r = s.realce_de_insercao();
        assert_eq!(r.sob_o_mouse, Some(vao.retangulo()));
        assert!(r.fantasma.is_some());
        let (cena, _) = e.preparar(&mut s, TAMANHO, 1.0).unwrap();
        assert_eq!(
            cena.dinamica.len(),
            1,
            "só o realce do vão e a peça-fantasma"
        );
        assert!(!e.precisa_de_quadro(&mut s, TAMANHO, 1.0));
        // Os campos acompanham o cursor.
        let c = faixa(&mut s).unwrap().campos.unwrap();
        assert_eq!(c.rotulos, Some(("Esquerda", "Direita")));
        assert!(!c.textos.0.is_empty() && !c.textos.1.is_empty());
        // O mouse que sai tira o realce e a peça-fantasma (e pede quadro novo).
        assert!(e.mouse_saiu(&mut s));
        assert!(s.realce_de_insercao().esta_vazio());
        let (cena, _) = e.preparar(&mut s, TAMANHO, 1.0).unwrap();
        assert!(cena.dinamica.is_empty());
        // Com Selecionar nada disso acontece.
        assert!(s.escolher_ferramenta_da_elevacao(FerramentaDaElevacao::Selecionar));
        assert!(!e.mouse_saiu(&mut s));
        assert!(!e.ponteiro(&mut s, 3, 2, px.0, px.1, sem_mods()));
    }

    #[test]
    fn o_clique_com_a_ferramenta_divide_o_vao_num_passo_e_o_ctrl_so_escolhe() {
        let (mut s, mut e) = com_ferramenta(FerramentaDaElevacao::Vertical);
        let (px, _) = centro_do_primeiro_vao(&mut s, &e);
        let passos = s.historico().passos_desfazer();
        let ctrl = Modificadores {
            ctrl: true,
            ..sem_mods()
        };
        // Ctrl+clique: escolhe o vão, não muda o móvel.
        e.ponteiro(&mut s, 0, 2, px.0, px.1, sem_mods());
        assert!(e.ponteiro(&mut s, 0, 0, px.0, px.1, ctrl));
        assert_eq!(s.historico().passos_desfazer(), passos);
        assert_eq!(faixa(&mut s).unwrap().campos.unwrap().escolhidos, 1);
        // Clique sem Ctrl: divide o vão na posição do cursor.
        let (_, vao) = centro_do_primeiro_vao(&mut s, &e);
        assert!(e.ponteiro(&mut s, 0, 0, px.0, px.1, sem_mods()));
        assert_eq!(s.historico().passos_desfazer(), passos + 1);
        let novos = s.vaos_da_elevacao().unwrap();
        assert_eq!(novos.len(), 2, "o vão virou dois");
        assert!(novos.iter().all(|v| v.no != vao.no));
        // O clique não escolheu chapa nenhuma.
        assert!(
            s.edicao_do_movel()
                .unwrap()
                .chapas_realcadas(s.selecao())
                .is_empty()
        );
        // Digitar e Enter pelo caminho dos campos (o que o Slint faz).
        let (px, _) = centro_do_primeiro_vao(&mut s, &e);
        e.ponteiro(&mut s, 0, 2, px.0, px.1, sem_mods());
        s.digitar_na_elevacao(lado_do_campo(1).unwrap(), "50")
            .unwrap();
        let c = faixa(&mut s).unwrap().campos.unwrap();
        assert_eq!(c.digitando, Some(Lado::Segundo));
        assert_eq!(c.textos.1, "50");
        s.aplicar_campo_da_elevacao(Lado::Segundo, "50").unwrap();
        assert_eq!(s.historico().passos_desfazer(), passos + 2);
    }
}
