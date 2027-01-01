//! Mover e girar uma decoração (um [`ObjetoMalha`]) por números ou por arrasto no plano do piso na
//! vista 3D: X e Y do centro da caixa do modelo na planta, a altura da base e o giro em torno do
//! eixo vertical. A posição do objeto já guarda translação e rotação 3×3 (o formato não muda).
//!
//! A referência é o **centro da caixa do modelo**, não a origem do arquivo (que pode estar longe do
//! modelo). Com `R` a rotação e `c` o centro da caixa sem posição (X e Y no meio da caixa, Z no
//! mínimo, que é a base), a translação é `ponto − R·c`: o giro acontece em torno de `c` e
//! [`Sessao::posicao_da_decoracao`] devolve o mesmo `ponto` que [`Sessao::posicionar_decoracao`]
//! recebeu. Para um giro puro em Z, a base da caixa girada fica na altura pedida e o centro da caixa
//! na planta fica no ponto pedido.
//!
//! Se a rotação tiver inclinação (outra rotação além do giro em Z, vinda de outra ferramenta; a
//! validação do projeto aceita qualquer rotação própria), o painel mostra o giro em Z aproximado
//! `θ = atan2(R[1][0], R[0][0])` e trocar o giro muda só essa parte: `R' = Rz(giro − θ)·R`, de modo
//! que a inclinação fica como está. Nesse caso a altura pedida vale para o centro de referência, não
//! para o ponto mais baixo da caixa girada.
//!
//! No arrasto com o mouse (AC5), o raio do cursor é projetado no plano horizontal da base do objeto
//! reaproveitando [`crate::fita::ponto_no_plano_horizontal`]. Durante o arrasto, a cena acompanha o
//! cursor e eventuais giros (`R` / `Shift+R`) sem gravar passos intermediários no histórico; ao
//! soltar, o projeto grava **exatamente 1 único passo de desfazer** ("Mover <nome>"), e cancelar
//! (Esc) restaura a posição e o giro originais sem sujar o histórico.

use importador::Cena;
use modelo::{Id, ObjetoLivre, ObjetoMalha, Transformacao};
use vista3d::{ChaveCena, MalhaDoModeloLivre, ReferenciaObjeto, caixa_da_decoracao};

use crate::fita::ponto_no_plano_horizontal;
use crate::selecao::Item;

use super::{Ferramenta, Sessao};

/// O que se move e gira na vista 3D: uma decoração importada ou um modelo livre. A posição (X, Y, altura
/// da base e giro), o arrasto no piso e `R` / `Shift+R` são os mesmos para os dois: o que muda é só de
/// onde vêm a caixa (de referência) e o nome, e isso fica em [`Sessao::dados_do_alvo`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Alvo {
    Decoracao(Id<ObjetoMalha>),
    ModeloLivre(Id<ObjetoLivre>),
}

/// O que um alvo precisa para ser movido: o nome, a transformação na obra, a `posicao` guardada (relativa ao
/// piso), o centro de referência no modelo e a cota do piso do ambiente (mm).
struct DadosDoAlvo {
    nome: String,
    na_obra: Transformacao,
    guardada: Transformacao,
    centro: [f64; 3],
}

/// Maior valor, em mm (em módulo), de X, Y e da altura da base. Passa disso: recusa.
pub const LIMITE_DE_POSICAO_MM: f64 = 1.0e7;

/// Passo de giro rápido por teclado (`R` / `Shift+R`) na vista 3D, em graus.
pub const PASSO_DE_GIRO_DECORACAO_GRAUS: f64 = 15.0;

/// Diferença em mm abaixo da qual a posição já é a pedida (não entra no histórico).
const TOLERANCIA_MM: f64 = 1e-6;
/// Diferença em graus abaixo da qual o giro já é o pedido.
const TOLERANCIA_GRAUS: f64 = 1e-9;
/// Diferença entre matrizes abaixo da qual a rotação é só o giro em Z (sem inclinação).
const TOLERANCIA_SEM_INCLINACAO: f64 = 1e-9;

type Matriz = [[f64; 3]; 3];

/// Estado interno de um arrasto de decoração em andamento na vista 3D.
#[derive(Clone, Debug)]
pub(super) struct ArrastoDeDecoracao {
    alvo: Alvo,
    nome: String,
    /// A transformação na obra de antes do arrasto (para os cálculos da prévia).
    posicao_original: Transformacao,
    /// A `posicao` guardada (relativa ao piso) de antes do arrasto. Volta **como está** ao cancelar
    /// ou soltar sem mover: somar e subtrair a cota não devolve o mesmo número em `f64`, e o desfazer
    /// exige igualdade exata.
    posicao_guardada: Transformacao,
    centro: [f64; 3],
    x_inicial: f64,
    y_inicial: f64,
    base_z_mm: f64,
    giro_inicial: f64,
    deslocamento_xy: [f64; 2],
    x_atual: f64,
    y_atual: f64,
    giro_atual: f64,
}

/// Por que a decoração não foi movida. O projeto **não** muda.
#[derive(Debug)]
pub enum ErroDecoracao {
    /// O projeto está aberto só para leitura.
    SomenteLeitura,
    /// O objeto não está no projeto.
    Inexistente,
    /// O modelo da decoração não está na sessão (o arquivo não se lê): não há caixa para girar em
    /// torno dela, e o painel fica desligado.
    SemModelo,
    /// X, Y, altura da base ou giro que não são um número finito, ou que passam do limite. A frase
    /// diz qual campo e por quê.
    Invalido(String),
    /// O projeto recusou a mudança.
    Projeto(modelo::Erro),
    /// O modelo livre está aberto no modo de edição: mover e girar o objeto fica para fora do modo (Esc sai).
    NaEdicaoLivre,
    /// O modelo do arquiteto está travado no encaixe: não se move nem se gira por número, nem se arrasta.
    Travada,
}

impl std::fmt::Display for ErroDecoracao {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ErroDecoracao::SomenteLeitura => write!(f, "o projeto está aberto só para leitura"),
            ErroDecoracao::Travada => write!(
                f,
                "o modelo do arquiteto está travado no lugar. Use \"Encaixar de novo\" ou \"Destravar\" no painel dele."
            ),
            ErroDecoracao::Inexistente => write!(f, "a decoração não está no projeto"),
            ErroDecoracao::NaEdicaoLivre => write!(
                f,
                "saia da edição do modelo livre (Esc) para mover ou girar o objeto"
            ),
            ErroDecoracao::SemModelo => write!(
                f,
                "o modelo do objeto não está no projeto aberto (não há o que girar)"
            ),
            ErroDecoracao::Invalido(motivo) => write!(f, "{motivo}"),
            ErroDecoracao::Projeto(e) => write!(f, "o projeto recusou a mudança: {e}"),
        }
    }
}

impl Sessao {
    /// A posição do alvo para o painel: X e Y do centro da caixa do modelo na planta, a altura da base (mm)
    /// e o giro em Z (graus, em [0, 360)). `None` se o alvo não está no projeto ou o modelo não está na sessão.
    pub fn posicao_do_alvo(&self, alvo: Alvo) -> Option<(f64, f64, f64, f64)> {
        let dados = self.dados_do_alvo(alvo).ok()?;
        let p = dados.na_obra.aplicar(dados.centro);
        Some((p[0], p[1], p[2], angulo_em_z(&dados.na_obra.rotacao)))
    }

    /// A posição da decoração para o painel (ver [`Sessao::posicao_do_alvo`]).
    pub fn posicao_da_decoracao(&self, id: Id<ObjetoMalha>) -> Option<(f64, f64, f64, f64)> {
        self.posicao_do_alvo(Alvo::Decoracao(id))
    }

    /// A posição do modelo livre para o painel (ver [`Sessao::posicao_do_alvo`]).
    pub fn posicao_do_modelo_livre(&self, id: Id<ObjetoLivre>) -> Option<(f64, f64, f64, f64)> {
        self.posicao_do_alvo(Alvo::ModeloLivre(id))
    }

    /// Põe a decoração com o centro da caixa do modelo em `(x_mm, y_mm)`, a base na altura
    /// `base_z_mm` e o giro em Z `rotacao_z_graus` (normalizado para [0, 360)), **num passo só** de
    /// desfazer, "Mover <nome>". Se já está assim (dentro de 1 µm e 1e-9°), não faz nada e não entra
    /// no histórico.
    ///
    /// Recusa, sem mudar nada: projeto só para leitura; valor que não é número finito ou que passa de
    /// [`LIMITE_DE_POSICAO_MM`] em módulo; objeto que não é do projeto; modelo que não está na sessão.
    pub fn posicionar_decoracao(
        &mut self,
        id: Id<ObjetoMalha>,
        x_mm: f64,
        y_mm: f64,
        base_z_mm: f64,
        rotacao_z_graus: f64,
    ) -> Result<(), ErroDecoracao> {
        self.posicionar_alvo(Alvo::Decoracao(id), x_mm, y_mm, base_z_mm, rotacao_z_graus)
    }

    /// Como [`Sessao::posicionar_decoracao`], para um modelo livre (mesmas regras e mesmo passo de desfazer).
    pub fn posicionar_modelo_livre(
        &mut self,
        id: Id<ObjetoLivre>,
        x_mm: f64,
        y_mm: f64,
        base_z_mm: f64,
        rotacao_z_graus: f64,
    ) -> Result<(), ErroDecoracao> {
        self.posicionar_alvo(
            Alvo::ModeloLivre(id),
            x_mm,
            y_mm,
            base_z_mm,
            rotacao_z_graus,
        )
    }

    fn posicionar_alvo(
        &mut self,
        alvo: Alvo,
        x_mm: f64,
        y_mm: f64,
        base_z_mm: f64,
        rotacao_z_graus: f64,
    ) -> Result<(), ErroDecoracao> {
        self.cancelar_arrasto_decoracao();
        if self.somente_leitura {
            return Err(ErroDecoracao::SomenteLeitura);
        }
        if self.edicao_livre.is_some() && matches!(alvo, Alvo::ModeloLivre(_)) {
            return Err(ErroDecoracao::NaEdicaoLivre);
        }
        if matches!(alvo, Alvo::Decoracao(m) if self.referencia_travada(m)) {
            return Err(ErroDecoracao::Travada);
        }
        conferir_mm("X", x_mm)?;
        conferir_mm("Y", y_mm)?;
        conferir_mm("altura da base", base_z_mm)?;
        if !rotacao_z_graus.is_finite() {
            return Err(ErroDecoracao::Invalido("o giro não é um número".into()));
        }
        let dados = self.dados_do_alvo(alvo)?;
        let nome = dados.nome.clone();
        // Trabalha na obra (a cota do piso do ambiente já somada); grava relativo ao piso.
        let atual = dados.na_obra;
        let centro = dados.centro;
        let giro = normalizar_graus(rotacao_z_graus);

        let agora = atual.aplicar(centro);
        let ja_esta = (agora[0] - x_mm).abs() <= TOLERANCIA_MM
            && (agora[1] - y_mm).abs() <= TOLERANCIA_MM
            && (agora[2] - base_z_mm).abs() <= TOLERANCIA_MM
            && diferenca_de_graus(angulo_em_z(&atual.rotacao), giro) <= TOLERANCIA_GRAUS;
        if ja_esta {
            return Ok(());
        }

        let nova = calcular_transformacao(&atual, centro, x_mm, y_mm, base_z_mm, giro);
        let cota = self.cota_do_alvo(alvo);
        let posicao = relativa_ao_piso(nova, cota);
        let ((), registro) = self
            .projeto
            .transacao(&format!("Mover {nome}"), move |tx| {
                gravar_no_alvo(tx, alvo, posicao)
            })
            .map_err(ErroDecoracao::Projeto)?;
        self.registrar_passo(registro);
        self.invalidar_cena();
        self.mensagem = format!("Movido: {nome}");
        Ok(())
    }

    /// Se o `id` da imagem de seleção corresponde a um objeto **já selecionado** (decoração ou modelo livre)
    /// que pode ser arrastado na vista 3D agora (ferramenta Selecionar, fora da edição isolada de móvel, projeto
    /// editável e modelo carregado). É a pergunta que o aperto do botão faz (`crates/app/src/main.rs`).
    pub fn alvo_arrastavel_no_id(&mut self, id: u32) -> Option<Alvo> {
        if self.somente_leitura
            || self.ferramenta != Ferramenta::Selecionar
            || self.edicao_movel.is_some()
            || self.edicao_livre.is_some()
        {
            return None;
        }
        let alvo = match self.objeto_do_id(id)? {
            ReferenciaObjeto::Decoracao { malha } => Alvo::Decoracao(malha),
            ReferenciaObjeto::ModeloLivre { objeto } => Alvo::ModeloLivre(objeto),
            _ => return None,
        };
        if matches!(alvo, Alvo::Decoracao(m) if self.referencia_travada(m)) {
            return None;
        }
        let item = match alvo {
            Alvo::Decoracao(d) => Item::Decoracao(d),
            Alvo::ModeloLivre(m) => Item::ModeloLivre(m),
        };
        if !self.selecao.contem(item) {
            return None;
        }
        self.posicao_do_alvo(alvo)?;
        Some(alvo)
    }

    /// Se há um arrasto de decoração (ou de modelo livre) em curso na vista 3D.
    pub fn arrastando_decoracao(&self) -> bool {
        self.arrasto_decoracao.is_some()
    }

    /// Inicia o arrasto de `id` no plano horizontal da base dela a partir do cursor `(cursor_x, cursor_y)`
    /// em pixels físicos da vista 3D.
    ///
    /// Não gera passo no histórico até [`Sessao::finalizar_arrasto_decoracao`].
    pub fn iniciar_arrasto_decoracao(
        &mut self,
        id: Id<ObjetoMalha>,
        cursor_x: f64,
        cursor_y: f64,
    ) -> Result<(), ErroDecoracao> {
        self.iniciar_arrasto(Alvo::Decoracao(id), cursor_x, cursor_y)
    }

    /// Como [`Sessao::iniciar_arrasto_decoracao`], para um alvo qualquer (decoração ou modelo livre).
    pub fn iniciar_arrasto(
        &mut self,
        alvo: Alvo,
        cursor_x: f64,
        cursor_y: f64,
    ) -> Result<(), ErroDecoracao> {
        self.cancelar_arrasto_decoracao();
        if self.somente_leitura {
            return Err(ErroDecoracao::SomenteLeitura);
        }
        if self.edicao_livre.is_some() && matches!(alvo, Alvo::ModeloLivre(_)) {
            return Err(ErroDecoracao::NaEdicaoLivre);
        }
        if matches!(alvo, Alvo::Decoracao(m) if self.referencia_travada(m)) {
            return Err(ErroDecoracao::Travada);
        }
        let dados = self.dados_do_alvo(alvo)?;
        let nome = dados.nome.clone();
        let posicao_original = dados.na_obra;
        let posicao_guardada = dados.guardada;
        let centro = dados.centro;
        let p = posicao_original.aplicar(centro);
        let giro_inicial = angulo_em_z(&posicao_original.rotacao);

        let camera = self.camera_vista();
        let ponto = ponto_no_plano_horizontal(
            &camera,
            (cursor_x, cursor_y),
            self.viewport.0,
            self.viewport.1,
            p[2],
        )
        .ok_or_else(|| {
            ErroDecoracao::Invalido("não foi possível projetar o cursor no plano do piso".into())
        })?;

        self.arrasto_decoracao = Some(ArrastoDeDecoracao {
            alvo,
            nome: nome.clone(),
            posicao_original,
            posicao_guardada,
            centro,
            x_inicial: p[0],
            y_inicial: p[1],
            base_z_mm: p[2],
            giro_inicial,
            deslocamento_xy: [p[0] - ponto[0], p[1] - ponto[1]],
            x_atual: p[0],
            y_atual: p[1],
            giro_atual: giro_inicial,
        });
        self.mensagem = format!("Arrastando {nome}: R / Shift+R gira, Esc cancela.");
        Ok(())
    }

    /// Atualiza a posição do alvo em arrasto para o ponto sob o cursor `(cursor_x, cursor_y)`
    /// no plano horizontal da base dele. Atualiza a cena em tempo real sem criar passo no histórico.
    ///
    /// Devolve `true` se a posição foi atualizada.
    pub fn atualizar_arrasto_decoracao(&mut self, cursor_x: f64, cursor_y: f64) -> bool {
        let Some((base_z_mm, deslocamento_xy)) = self
            .arrasto_decoracao
            .as_ref()
            .map(|a| (a.base_z_mm, a.deslocamento_xy))
        else {
            return false;
        };
        let camera = self.camera_vista();
        let Some(ponto) = ponto_no_plano_horizontal(
            &camera,
            (cursor_x, cursor_y),
            self.viewport.0,
            self.viewport.1,
            base_z_mm,
        ) else {
            return false;
        };
        let novo_x = ponto[0] + deslocamento_xy[0];
        let novo_y = ponto[1] + deslocamento_xy[1];
        if !novo_x.is_finite()
            || !novo_y.is_finite()
            || novo_x.abs() > LIMITE_DE_POSICAO_MM
            || novo_y.abs() > LIMITE_DE_POSICAO_MM
        {
            return false;
        }
        let Some(arrasto) = self.arrasto_decoracao.as_mut() else {
            return false;
        };
        arrasto.x_atual = novo_x;
        arrasto.y_atual = novo_y;
        let alvo = arrasto.alvo;
        let nova = calcular_transformacao(
            &arrasto.posicao_original,
            arrasto.centro,
            arrasto.x_atual,
            arrasto.y_atual,
            arrasto.base_z_mm,
            arrasto.giro_atual,
        );
        self.aplicar_previa(alvo, nova);
        true
    }

    /// Gira o alvo em arrasto em `delta_graus` (somado ao giro atual), sem criar passo intermediário no
    /// histórico. Devolve `true` se havia um arrasto ativo e o ângulo era válido.
    pub fn girar_decoracao_no_arrasto(&mut self, delta_graus: f64) -> bool {
        if !delta_graus.is_finite() {
            return false;
        }
        let Some(arrasto) = self.arrasto_decoracao.as_mut() else {
            return false;
        };
        arrasto.giro_atual = normalizar_graus(arrasto.giro_atual + delta_graus);
        let alvo = arrasto.alvo;
        let nova = calcular_transformacao(
            &arrasto.posicao_original,
            arrasto.centro,
            arrasto.x_atual,
            arrasto.y_atual,
            arrasto.base_z_mm,
            arrasto.giro_atual,
        );
        self.aplicar_previa(alvo, nova);
        true
    }

    /// Gira em `delta_graus` o alvo em arrasto (acumulando na prévia, preservando o passo único ao soltar)
    /// ou, fora de um arrasto, o único objeto selecionado (decoração ou modelo livre), num passo único de
    /// desfazer. Devolve `Ok(true)` se girou, `Ok(false)` se não há objeto ativo para girar.
    pub fn girar_decoracao_ativa(&mut self, delta_graus: f64) -> Result<bool, ErroDecoracao> {
        if !delta_graus.is_finite() {
            return Err(ErroDecoracao::Invalido("o giro não é um número".into()));
        }
        if self.arrasto_decoracao.is_some() {
            return Ok(self.girar_decoracao_no_arrasto(delta_graus));
        }
        let alvo = {
            let mut itens = self.selecao.itens();
            match (itens.next(), itens.next()) {
                (Some(Item::Decoracao(id)), None) => Alvo::Decoracao(id),
                (Some(Item::ModeloLivre(id)), None) => Alvo::ModeloLivre(id),
                _ => return Ok(false),
            }
        };
        if self.somente_leitura {
            return Err(ErroDecoracao::SomenteLeitura);
        }
        // B2c2-b: o modelo do arquiteto fora da vista não gira pela seleção (o painel digitado segue).
        if let Alvo::Decoracao(id) = alvo
            && self.malhas_fora_da_vista().contains(&id)
        {
            return Err(ErroDecoracao::Invalido(
                "o modelo do arquiteto não está à vista".into(),
            ));
        }
        let (x, y, base, giro) = self.posicao_do_alvo(alvo).ok_or(ErroDecoracao::SemModelo)?;
        self.posicionar_alvo(alvo, x, y, base, giro + delta_graus)?;
        Ok(true)
    }

    /// Conclui o arrasto em curso e grava **exatamente 1 único passo de desfazer** ("Mover <nome>")
    /// indo diretamente da posição/giro originais para a posição/giro finais.
    ///
    /// Se a posição e o giro finais coincidirem com os originais (dentro da tolerância), restaura o
    /// estado original sem criar passo no histórico e devolve `Ok(false)`.
    pub fn finalizar_arrasto_decoracao(&mut self) -> Result<bool, ErroDecoracao> {
        let Some(arrasto) = self.arrasto_decoracao.take() else {
            return Ok(false);
        };
        // Volta o projeto para a posição exata de antes do arrasto (sem histórico), para que a
        // transação abaixo gere um único Registro com `antes = posicao_guardada` e `depois = nova`.
        self.gravar_previa(arrasto.alvo, arrasto.posicao_guardada);

        let sem_mudanca = (arrasto.x_atual - arrasto.x_inicial).abs() <= TOLERANCIA_MM
            && (arrasto.y_atual - arrasto.y_inicial).abs() <= TOLERANCIA_MM
            && diferenca_de_graus(arrasto.giro_atual, arrasto.giro_inicial) <= TOLERANCIA_GRAUS;
        if sem_mudanca {
            self.mensagem.clear();
            return Ok(false);
        }

        let nova = calcular_transformacao(
            &arrasto.posicao_original,
            arrasto.centro,
            arrasto.x_atual,
            arrasto.y_atual,
            arrasto.base_z_mm,
            arrasto.giro_atual,
        );
        let cota = self.cota_do_alvo(arrasto.alvo);
        let posicao = relativa_ao_piso(nova, cota);
        let alvo = arrasto.alvo;
        let ((), registro) = self
            .projeto
            .transacao(&format!("Mover {}", arrasto.nome), move |tx| {
                gravar_no_alvo(tx, alvo, posicao)
            })
            .map_err(ErroDecoracao::Projeto)?;
        self.registrar_passo(registro);
        self.invalidar_cena();
        self.mensagem = format!("Movido: {}", arrasto.nome);
        Ok(true)
    }

    /// Cancela o arrasto em curso, restaurando a posição e o giro originais sem criar passo no
    /// histórico nem registros pendentes. Devolve `true` se havia um arrasto ativo.
    pub fn cancelar_arrasto_decoracao(&mut self) -> bool {
        let Some(arrasto) = self.arrasto_decoracao.take() else {
            return false;
        };
        self.gravar_previa(arrasto.alvo, arrasto.posicao_guardada);
        self.mensagem = "Arrasto cancelado.".into();
        true
    }

    /// Aplica uma transformação provisória no projeto em memória sem registrar no histórico nem na
    /// fila de registros do arquivo.
    ///
    /// **Não sobe a versão do projeto** (`versao_do_projeto`): durante o arrasto a planta (que só
    /// se refaz quando a versão muda) continua com a posição de antes, e a vista 3D já mostra a
    /// posição nova. Ao soltar, o registro da transação final sobe a versão e a planta se refaz
    /// com a posição certa. Escolha de revisão (M-1): aceitável, sem uma "versão de prévia" a mais
    /// para a planta olhar durante o arrasto.
    fn aplicar_previa(&mut self, alvo: Alvo, nova: Transformacao) {
        let cota = self.cota_do_alvo(alvo);
        self.gravar_previa(alvo, relativa_ao_piso(nova, cota));
    }

    /// Grava a `posicao` (já relativa ao piso) como prévia, sem histórico. Usada também para restaurar
    /// a posição guardada de antes do arrasto, sem conta nenhuma.
    fn gravar_previa(&mut self, alvo: Alvo, posicao: Transformacao) {
        let _ = self.projeto.transacao("Prévia de arrasto", move |tx| {
            gravar_no_alvo(tx, alvo, posicao)
        });
        self.invalidar_cena();
    }

    /// A cota do piso do ambiente do alvo (mm). Zero se ele não existe.
    fn cota_do_alvo(&self, alvo: Alvo) -> f64 {
        match alvo {
            Alvo::Decoracao(id) => self
                .projeto
                .obter(id)
                .map_or(0.0, |o| self.projeto.cota_do_ambiente(o.ambiente)),
            Alvo::ModeloLivre(id) => self
                .projeto
                .modelos_livres()
                .obter(id)
                .map_or(0.0, |o| self.projeto.cota_do_ambiente(o.ambiente)),
        }
    }

    /// O que o alvo precisa para ser movido (ver [`DadosDoAlvo`]). Recusa o que não existe no projeto e, para a
    /// decoração, o modelo que não está na sessão (sem caixa de referência não há giro).
    fn dados_do_alvo(&self, alvo: Alvo) -> Result<DadosDoAlvo, ErroDecoracao> {
        match alvo {
            Alvo::Decoracao(id) => {
                let objeto = self.projeto.obter(id).ok_or(ErroDecoracao::Inexistente)?;
                let cena = self
                    .importadas
                    .get(&ChaveCena::do_objeto(objeto))
                    .ok_or(ErroDecoracao::SemModelo)?;
                Ok(DadosDoAlvo {
                    nome: objeto.nome.clone(),
                    na_obra: self.projeto.posicao_da_malha_na_obra(objeto),
                    guardada: objeto.posicao,
                    centro: centro_de_referencia(cena),
                })
            }
            Alvo::ModeloLivre(id) => {
                let objeto = self
                    .projeto
                    .modelos_livres()
                    .obter(id)
                    .ok_or(ErroDecoracao::Inexistente)?;
                let malha = self
                    .malhas_livres
                    .get(&id)
                    .ok_or(ErroDecoracao::SemModelo)?;
                Ok(DadosDoAlvo {
                    nome: objeto.nome.clone(),
                    na_obra: self.projeto.posicao_do_modelo_livre_na_obra(objeto),
                    guardada: objeto.posicao,
                    centro: centro_da_malha(&malha.malha),
                })
            }
        }
    }
}

/// Grava a `posicao` de um alvo (dentro de uma transação).
fn gravar_no_alvo(
    tx: &mut modelo::Tx<'_>,
    alvo: Alvo,
    posicao: Transformacao,
) -> Result<(), modelo::Erro> {
    match alvo {
        Alvo::Decoracao(id) => tx.alterar(id, |o: &mut ObjetoMalha| o.posicao = posicao)?,
        Alvo::ModeloLivre(id) => tx.alterar(id, |o: &mut ObjetoLivre| o.posicao = posicao)?,
    }
    Ok(())
}

/// O centro de referência de um modelo livre, em mm no sistema local dele: X e Y no meio da caixa e Z no
/// mínimo (a base). Sem vértice, a origem (como a decoração sem geometria).
fn centro_da_malha(malha: &MalhaDoModeloLivre) -> [f64; 3] {
    let pontos = &malha.malha.posicoes;
    let Some(primeiro) = pontos.first() else {
        return [0.0; 3];
    };
    let (lo, hi) = pontos.iter().fold((*primeiro, *primeiro), |(lo, hi), p| {
        (
            [lo[0].min(p[0]), lo[1].min(p[1]), lo[2].min(p[2])],
            [hi[0].max(p[0]), hi[1].max(p[1]), hi[2].max(p[2])],
        )
    });
    [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0, lo[2]]
}

/// A `posicao` que se grava para uma transformação `na_obra` (mm): a relativa ao piso do ambiente,
/// que é o que o [`ObjetoMalha`] guarda (ver `ObjetoMalha::posicao`). `cota` é a do piso.
fn relativa_ao_piso(na_obra: Transformacao, cota: f64) -> Transformacao {
    let mut t = na_obra;
    t.translacao[2] -= cota;
    t
}

/// Calcula a [`Transformacao`] que coloca `centro` em `(x_mm, y_mm, base_z_mm)` com giro `giro` em
/// Z, preservando eventual inclinação presente em `atual`.
fn calcular_transformacao(
    atual: &Transformacao,
    centro: [f64; 3],
    x_mm: f64,
    y_mm: f64,
    base_z_mm: f64,
    giro: f64,
) -> Transformacao {
    let rotacao = girar_em_z(&atual.rotacao, giro);
    // A translação faz o centro de referência cair no ponto pedido: `t = ponto − R·c`.
    let no_centro = Transformacao {
        translacao: [0.0; 3],
        rotacao,
    }
    .aplicar(centro);
    Transformacao {
        translacao: [
            x_mm - no_centro[0],
            y_mm - no_centro[1],
            base_z_mm - no_centro[2],
        ],
        rotacao,
    }
}

/// Confere um valor em mm: finito e dentro de [`LIMITE_DE_POSICAO_MM`] em módulo.
fn conferir_mm(campo: &str, valor: f64) -> Result<(), ErroDecoracao> {
    if !valor.is_finite() {
        return Err(ErroDecoracao::Invalido(format!(
            "{campo}: o valor não é um número"
        )));
    }
    if valor.abs() > LIMITE_DE_POSICAO_MM {
        return Err(ErroDecoracao::Invalido(format!(
            "{campo}: {valor} mm passa do limite de 10 km"
        )));
    }
    Ok(())
}

/// O ponto de referência do giro e da posição, no referencial do modelo sem posição: X e Y no meio
/// da caixa e Z no mínimo (a base). Sem geometria, a origem (igual à importação).
fn centro_de_referencia(cena: &Cena) -> [f64; 3] {
    let caixa = caixa_da_decoracao(cena);
    if caixa.e_vazia() {
        return [0.0; 3];
    }
    [
        (caixa.min[0] + caixa.max[0]) / 2.0,
        (caixa.min[1] + caixa.max[1]) / 2.0,
        caixa.min[2],
    ]
}

/// O graus em [0, 360), com o ruído de ponto flutuante (perto de um inteiro) arredondado.
fn normalizar_graus(graus: f64) -> f64 {
    // `+ 0.0` tira o sinal de zero (−0.0 vira 0.0).
    let g = graus.rem_euclid(360.0) + 0.0;
    let inteiro = g.round();
    let g = if (g - inteiro).abs() < TOLERANCIA_GRAUS {
        inteiro
    } else {
        g
    };
    if g >= 360.0 { 0.0 } else { g }
}

/// A diferença entre dois ângulos em graus, pelo menor caminho (0 a 180).
fn diferenca_de_graus(a: f64, b: f64) -> f64 {
    let d = (a - b).rem_euclid(360.0);
    d.min(360.0 - d)
}

/// O giro em Z da rotação, em graus em [0, 360): `R = Rz(θ)·Q` com `Q[1][0] = 0`, então
/// `θ = atan2(R[1][0], R[0][0])`. Exato nos múltiplos de 90° (a matriz de [`Transformacao::rotacao_z`]).
///
/// Quando o eixo X do modelo fica (quase) vertical, `R[0][0]` e `R[1][0]` somem e o ângulo não
/// sai deles: lê pela coluna Y, `θ = atan2(−R[0][1], R[1][1])`.
fn angulo_em_z(r: &Matriz) -> f64 {
    if r[1][0].hypot(r[0][0]) < 1e-6 {
        return normalizar_graus((-r[0][1]).atan2(r[1][1]).to_degrees());
    }
    normalizar_graus(r[1][0].atan2(r[0][0]).to_degrees())
}

/// A rotação com o giro em Z trocado para `giro`, mantendo a inclinação que ela já tenha. Sem
/// inclinação (a matriz é só o giro em Z), dá a matriz exata de `Transformacao::rotacao_z(giro)`.
fn girar_em_z(atual: &Matriz, giro: f64) -> Matriz {
    let theta = angulo_em_z(atual);
    let so_em_z = Transformacao::rotacao_z(theta).rotacao;
    if matrizes_perto(atual, &so_em_z) {
        return Transformacao::rotacao_z(giro).rotacao;
    }
    // `R = Rz(θ)·Q`, então `Rz(giro)·Q = Rz(giro − θ)·R`.
    multiplicar(&Transformacao::rotacao_z(giro - theta).rotacao, atual)
}

fn matrizes_perto(a: &Matriz, b: &Matriz) -> bool {
    a.iter()
        .flatten()
        .zip(b.iter().flatten())
        .all(|(x, y)| (x - y).abs() <= TOLERANCIA_SEM_INCLINACAO)
}

fn multiplicar(a: &Matriz, b: &Matriz) -> Matriz {
    let mut m = [[0.0; 3]; 3];
    for (i, linha) in m.iter_mut().enumerate() {
        for (j, celula) in linha.iter_mut().enumerate() {
            *celula = (0..3).map(|k| a[i][k] * b[k][j]).sum();
        }
    }
    m
}

#[cfg(test)]
mod testes {
    use super::*;

    fn perto(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn normaliza_o_giro_para_zero_a_360() {
        assert!(perto(normalizar_graus(-90.0), 270.0));
        assert!(perto(normalizar_graus(450.0), 90.0));
        assert!(perto(normalizar_graus(360.0), 0.0));
        assert!(perto(normalizar_graus(-0.0), 0.0));
        assert!(perto(normalizar_graus(89.999_999_999_9), 90.0));
        assert!(normalizar_graus(-1e-15) < 360.0);
        assert_eq!(normalizar_graus(-1e-15), 0.0);
    }

    #[test]
    fn le_o_giro_de_volta_da_matriz_de_um_giro_em_z() {
        for g in [0.0, 30.0, 90.0, 180.0, 270.0, 359.0] {
            let r = Transformacao::rotacao_z(g).rotacao;
            assert!(perto(angulo_em_z(&r), g), "{g}");
        }
    }

    #[test]
    fn trocar_o_giro_de_uma_rotacao_inclinada_preserva_a_inclinacao() {
        // Rz(30°)·Rx(20°): a inclinação em X fica depois de trocar o giro em Z para 120°.
        let inclinada = multiplicar(&Transformacao::rotacao_z(30.0).rotacao, &rotacao_x(20.0));
        assert!(perto(angulo_em_z(&inclinada), 30.0));
        let nova = girar_em_z(&inclinada, 120.0);
        // A nova é Rz(120°)·Q, com o mesmo Q de antes.
        let q_antes = multiplicar(&Transformacao::rotacao_z(-30.0).rotacao, &inclinada);
        let q_depois = multiplicar(&Transformacao::rotacao_z(-120.0).rotacao, &nova);
        for (a, b) in q_antes.iter().flatten().zip(q_depois.iter().flatten()) {
            assert!(perto(*a, *b), "a inclinação mudou: {a} vs {b}");
        }
        assert!(perto(angulo_em_z(&nova), 120.0));
    }

    #[test]
    fn giro_sem_inclinacao_e_a_matriz_exata() {
        let r = girar_em_z(&Transformacao::identidade().rotacao, 90.0);
        assert_eq!(r, Transformacao::rotacao_z(90.0).rotacao);
    }

    #[test]
    fn eixo_x_vertical_le_o_giro_pela_coluna_y() {
        // Q = Ry(90°) (o eixo X do modelo fica vertical); o giro em Z tem de ser lido mesmo assim.
        let ry90: Matriz = [[0.0, 0.0, 1.0], [0.0, 1.0, 0.0], [-1.0, 0.0, 0.0]];
        assert!(perto(angulo_em_z(&ry90), 0.0));
        let girada = girar_em_z(&ry90, 90.0);
        assert!(perto(angulo_em_z(&girada), 90.0));
        // Pedir 90° de novo não gira mais.
        let de_novo = girar_em_z(&girada, 90.0);
        for (a, b) in girada.iter().flatten().zip(de_novo.iter().flatten()) {
            assert!(perto(*a, *b), "girou de novo: {a} vs {b}");
        }
    }

    fn rotacao_x(graus: f64) -> Matriz {
        let (s, c) = graus.to_radians().sin_cos();
        [[1.0, 0.0, 0.0], [0.0, c, -s], [0.0, s, c]]
    }
}
