//! A linha de comando e a execução dos comandos: o texto digitado vira verbo, resposta ou opção;
//! as respostas e os cliques viram [`Evento`]s da [`Maquina`]; as [`Acao`]s dela são executadas
//! (**uma operação, um passo de desfazer**).

use cad2d::coordenadas::{ContextoDeCoordenada, interpretar};
use cad2d::selecao::caixa_da_primitiva;
use modelo::Ponto2D;

use super::ferramentas::Ferramenta2D;
use super::linha::{escolher_opcao, numero_de_texto};
use super::maquina::{
    Acao, ContextoDaMaquina, Evento, Fim, Maquina, ModoDePedido, PedidoDeZoom, Saida,
};
use super::verbos::{Analise, MAXIMO_DA_LINHA, ModoAlternavel, Verbo, analisar, normalizar};
use super::{AlvoDaEdicao, DestinoDoLote, Mundo, OpcaoDoPedido, Planta, executar_lote_em};

/// O contexto da máquina, montado direto dos campos (assim o `&mut` da máquina e os `&` da memória
/// convivem).
macro_rules! contexto {
    ($s:expr) => {
        ContextoDaMaquina {
            memoria: &$s.memoria,
            ultimo_ponto: $s.ultimo_ponto,
            estilo_de_cota: "Standard",
            construcao: &$s.construcao,
            escala_da_vista: $s.denominador_do_alvo(),
            comanda: $s.comanda.as_ref(),
            ligar: $s.ligar.as_ref(),
        }
    };
}
pub(super) use contexto;

impl Planta {
    // ------------------------------------------------------------------ botões

    /// Um botão da barra. Escreve o apelido na linha de comando como se tivesse sido digitado: **é
    /// o mesmo caminho** de [`Planta::linha_enter`]. Com um comando em andamento, o botão o
    /// cancela e começa o dele (como no AutoCAD).
    pub fn acionar(&mut self, mundo: &mut Mundo<'_>, f: Ferramenta2D) {
        if self.maquina.is_some() {
            self.alimentar(mundo, Evento::Esc);
        }
        self.linha_enter(mundo, f.atalho());
    }

    // ------------------------------------------------------------------ o que a tela pergunta

    /// As opções do pedido de agora (`[Desfazer/Fechar]`), para a tela mostrar como botões. Clicar
    /// numa opção é digitar a letra dela: [`Planta::linha_enter`] com [`OpcaoDoPedido::atalho`].
    /// Vazio sem comando ativo.
    pub fn opcoes_do_pedido(&self) -> Vec<OpcaoDoPedido> {
        let Some(m) = self.maquina.as_ref() else {
            return Vec::new();
        };
        let ctx = contexto!(self);
        m.pergunta(&ctx)
            .pedido
            .opcoes
            .iter()
            .map(|o| OpcaoDoPedido {
                rotulo: o.rotulo,
                atalho: o.atalho(),
            })
            .collect()
    }

    /// O pedido de agora é um texto livre (o Espaço, aí, é parte do texto e não termina a linha)?
    pub fn pedindo_texto(&self) -> bool {
        matches!(self.modo_atual(), Some(ModoDePedido::Texto))
    }

    /// Há um ponto base (o pedido mede a partir de um ponto)? Com ele, a entrada dinâmica mostra o
    /// comprimento e o ângulo junto do cursor.
    pub fn tem_ponto_base(&self) -> bool {
        self.base_do_pedido().is_some()
    }

    /// Põe a planta em dia depois de o projeto mudar por fora dela (desfazer pela barra, pelo
    /// menu ou pelo 3D): tira da seleção o que não existe mais e refaz os caches.
    pub fn sincronizar(&mut self, mundo: &Mundo<'_>) {
        self.mudancas += 1;
        self.voltar_se_o_nivel_sumiu(mundo.projeto);
        self.filtrar_selecao(mundo);
        self.conferir_primeiro_do_ligar(mundo.projeto);
        if self.ajustar_tecla_da_comanda(mundo.projeto) {
            self.pedir_de_novo();
        }
    }

    // ------------------------------------------------------------------ texto digitado

    /// O texto da linha de comando com Enter (ou Espaço): um comando, uma resposta, uma opção, ou
    /// vazio (Enter).
    pub fn linha_enter(&mut self, mundo: &mut Mundo<'_>, texto: &str) {
        let limpo: String = texto
            .chars()
            .filter(|c| !c.is_control())
            .take(MAXIMO_DA_LINHA)
            .collect();
        self.linha.guardar_digitado(&limpo);
        let eco = format!("{} {}", self.linha.prompt(), limpo);
        self.linha.ecoar(eco.trim_end().to_owned());
        if self.maquina.is_some() {
            self.responder_texto(mundo, &limpo);
        } else {
            self.interpretar_comando(mundo, &limpo);
        }
    }

    /// Sem comando: o texto é um comando (ou vazio, que repete o último).
    fn interpretar_comando(&mut self, mundo: &mut Mundo<'_>, texto: &str) {
        match analisar(texto) {
            Analise::Vazia => match self.ultimo_verbo {
                Some(v) => {
                    self.linha.info(format!("Repetindo {}.", v.nome()));
                    self.iniciar_verbo(mundo, v, None);
                }
                None => self.linha.pedir("Comando:"),
            },
            Analise::Comando { verbo, resto } => self.iniciar_verbo(mundo, verbo, resto),
            Analise::Desconhecido(t) => {
                self.linha.erro(format!("Comando desconhecido: «{t}»."));
                self.linha.pedir("Comando:");
            }
        }
    }

    /// Começa um verbo. Os que não têm etapas (`U`, `ORTHO`, `SELECT ALL`) rodam na hora.
    pub(super) fn iniciar_verbo(
        &mut self,
        mundo: &mut Mundo<'_>,
        verbo: Verbo,
        resto: Option<String>,
    ) {
        if verbo.modifica() && mundo.somente_leitura {
            self.linha
                .erro("O projeto está aberto somente para leitura.");
            self.linha.pedir("Comando:");
            return;
        }
        if verbo.modifica()
            && let Some(recusa) = if matches!(
                verbo,
                Verbo::Parede
                    | Verbo::Abertura
                    | Verbo::PontoDeInstalacao
                    | Verbo::Comanda
                    | Verbo::Ligar
            ) {
                self.recusa_de_construcao()
            } else {
                self.recusa_de_edicao_fora_da_planta()
            }
        {
            self.linha.erro(recusa);
            self.linha.pedir("Comando:");
            return;
        }
        // O ponto aparece só na planta gerada: no desenho livre a recusa vem já no começo do comando.
        if verbo == Verbo::PontoDeInstalacao && self.escopo_da_tela().is_none() {
            self.linha
                .erro("Escolha a Planta no seletor: no desenho livre o ponto não aparece.");
            self.linha.pedir("Comando:");
            return;
        }
        if verbo == Verbo::Ligar {
            match self.comecar_ligar(mundo) {
                Ok(estado) => self.ligar = Some(estado),
                Err(erro) => {
                    self.linha.erro(erro);
                    self.linha.pedir("Comando:");
                    return;
                }
            }
        }
        if verbo == Verbo::Comanda {
            match self.comecar_comanda(mundo) {
                Ok(estado) => self.comanda = Some(estado),
                Err(erro) => {
                    self.linha.erro(erro);
                    self.linha.pedir("Comando:");
                    return;
                }
            }
        }
        if !matches!(verbo, Verbo::NaoFeito(_)) {
            self.ultimo_verbo = Some(verbo);
        }
        // Com objetos do modelo selecionados (e nada do desenho livre), o `E` apaga o que está
        // selecionado sem pedir outra seleção, como o Delete.
        if verbo == Verbo::Cad(cad2d::comandos::NomeDoComando::Apagar)
            && self.maquina.is_none()
            && self.selecao.esta_vazia()
            && self.apagar_objetos_do_modelo(mundo)
        {
            self.linha.pedir("Comando:");
            return;
        }
        // R12 e I1: COPIAR e GIRAR com objeto do modelo selecionado (e sem desenho livre selecionado)
        // não existem para ele ainda; o eletrodoméstico não se move, gira nem estica pela planta. A
        // planta diz isso, em vez de tratar as entidades geradas como desenho.
        if let Verbo::Cad(
            nome @ (cad2d::comandos::NomeDoComando::Copiar
            | cad2d::comandos::NomeDoComando::Girar
            | cad2d::comandos::NomeDoComando::Mover
            | cad2d::comandos::NomeDoComando::Esticar),
        ) = verbo
            && self.maquina.is_none()
            && self.selecao.esta_vazia()
            && let Some(recusa) = self.recusa_de_edicao_do_modelo(mundo, nome)
        {
            self.linha.erro(recusa);
            self.linha.pedir("Comando:");
            return;
        }
        match verbo {
            Verbo::Desfazer => {
                self.desfazer_do_projeto(mundo);
                self.linha.pedir("Comando:");
            }
            Verbo::Refazer => {
                self.refazer_do_projeto(mundo);
                self.linha.pedir("Comando:");
            }
            Verbo::SelecionarTudo => {
                self.selecionar_tudo(mundo);
                self.linha.pedir("Comando:");
            }

            Verbo::Alternar(m) => {
                self.alternar_modo(m, resto.as_deref());
                self.linha.pedir("Comando:");
            }
            Verbo::Referencia => {
                self.alternar_referencias(resto.as_deref());
                self.linha.pedir("Comando:");
            }
            Verbo::NaoFeito(nome) => {
                self.linha.aviso(format!(
                    "O comando {nome} ainda não está disponível nesta versão."
                ));
                self.linha.pedir("Comando:");
            }
            _ => {
                let maq = {
                    let ctx = contexto!(self);
                    Maquina::nova(verbo, &ctx)
                };
                self.pendente.limpar();
                self.consumiu_selecao = false;
                // A seleção prévia é a do desenho livre; sem ela, a dos objetos do modelo (as
                // entidades geradas deles, que o comando move ou estica como objetos do modelo).
                let do_modelo = self.selecao.esta_vazia();
                let ids_previa: Vec<_> = if do_modelo {
                    self.entidades_do_modelo_selecionado(mundo)
                } else {
                    self.selecao.ids().to_vec()
                };
                let previa = maq.aceita_selecao_previa()
                    && verbo != Verbo::Selecionar
                    && !ids_previa.is_empty();
                self.maquina = Some(maq);
                if previa {
                    let janela = if do_modelo {
                        self.janela_do_modelo(mundo, &ids_previa)
                    } else {
                        None
                    };
                    let ids = ids_previa;
                    self.consumiu_selecao = true;
                    self.anterior.clone_from(&ids);
                    self.alimentar(mundo, Evento::Selecionados { ids, janela });
                } else {
                    self.pedir_de_novo();
                }
                if let Some(r) = resto
                    && self.maquina.is_some()
                {
                    self.responder_texto(mundo, &r);
                }
            }
        }
    }

    /// O texto digitado como resposta ao pedido de agora.
    fn responder_texto(&mut self, mundo: &mut Mundo<'_>, texto: &str) {
        let t = texto.trim();
        let Some(pergunta) = self.maquina.as_ref().map(|m| {
            let ctx = contexto!(self);
            m.pergunta(&ctx)
        }) else {
            return;
        };
        if t.is_empty() {
            self.enter(mundo);
            return;
        }
        // 1. As opções do pedido (a letra maiúscula, o rótulo, o sinônimo em inglês).
        if !pergunta.pedido.opcoes.is_empty()
            && let Some(i) = escolher_opcao(t, &pergunta.pedido.opcoes)
        {
            self.alimentar(mundo, Evento::Opcao(i));
            return;
        }
        match pergunta.modo {
            ModoDePedido::Ponto { base } => self.responder_ponto(mundo, t, base),
            ModoDePedido::Distancia { base } | ModoDePedido::Angulo { base } => {
                match numero_de_texto(t) {
                    Ok(v) => self.alimentar(mundo, Evento::Numero(v)),
                    Err(e) => {
                        // Pode ser um ponto (a distância ou o ângulo até ele).
                        if interpretar(t).is_ok() {
                            self.responder_ponto(mundo, t, base);
                        } else {
                            self.linha.erro(e);
                        }
                    }
                }
            }
            ModoDePedido::Numero => match numero_de_texto(t) {
                Ok(v) => self.alimentar(mundo, Evento::Numero(v)),
                Err(e) => self.linha.erro(e),
            },
            ModoDePedido::Texto => {
                // O texto vale como foi digitado (sem as pontas em branco).
                self.alimentar(mundo, Evento::Texto(t.to_owned()));
            }
            ModoDePedido::Objetos => self.responder_selecao(mundo, t),
            ModoDePedido::Objeto => {
                self.linha.aviso("Clique no objeto na tela.");
            }
            ModoDePedido::Opcao => {
                self.linha
                    .erro(format!("Escolha uma das opções: {}.", pergunta.texto()));
            }
        }
    }

    /// Texto num "Selecione objetos": uma palavra (`W`, `ALL`...) ou, com a janela esperando um
    /// canto, uma coordenada.
    fn responder_selecao(&mut self, mundo: &mut Mundo<'_>, t: &str) {
        if self.pendente.aguardando.is_some()
            && let Ok(e) = interpretar(t)
        {
            let ctx = self.contexto_de_coordenada(mundo, None);
            match e.resolver(&ctx) {
                Ok(p) => {
                    let m = self.pendente_clicar(mundo, p, false);
                    self.linha.info(m);
                }
                Err(e) => self.linha.erro(e.to_string()),
            }
            self.pedir_de_novo();
            return;
        }
        match self.palavra_de_selecao(mundo, t) {
            Some(m) => {
                self.linha.info(m);
                self.pedir_de_novo();
            }
            None => self
                .linha
                .erro("Selecione com o mouse, ou use W, C, ALL, L, P, R, A ou U (Enter termina)."),
        }
    }

    fn contexto_de_coordenada(
        &self,
        mundo: &Mundo<'_>,
        base: Option<Ponto2D>,
    ) -> ContextoDeCoordenada {
        let _ = mundo;
        let mm = self
            .cache_livre
            .as_ref()
            .map_or(1.0, |(_, c)| c.mm_por_unidade);
        // A distância direta respeita o ortogonal e o polar.
        let cursor = self.cursor.map(|c| {
            self.modos
                .entrada
                .modos
                .restringir(base.or(self.ultimo_ponto), c)
        });
        ContextoDeCoordenada {
            ultimo_ponto: base.or(self.ultimo_ponto),
            cursor,
            mm_por_unidade: mm,
        }
    }

    /// Texto num pedido de ponto: um passe de captura (`END`), `@` ou uma coordenada.
    fn responder_ponto(&mut self, mundo: &mut Mundo<'_>, t: &str, base: Option<Ponto2D>) {
        // O ZOOM lê `2`, `0,5x` como fator, não como distância: o texto vai como veio.
        if self.comando_ativo() == Some(Verbo::Zoom)
            && !self.maquina.as_ref().is_some_and(Maquina::em_sub)
        {
            self.alimentar(mundo, Evento::Texto(t.to_owned()));
            return;
        }
        if t == "@" {
            if matches!(
                self.comando_ativo(),
                Some(Verbo::Cad(cad2d::comandos::NomeDoComando::Quebrar))
            ) {
                self.alimentar(mundo, Evento::Texto("@".to_owned()));
                return;
            }
            match base.or(self.ultimo_ponto) {
                Some(p) => self.dar_ponto(
                    mundo,
                    p,
                    None,
                    None,
                    super::mover_movel::ComoVeioOPonto::Digitado,
                ),
                None => self.linha.erro("Ainda não há um último ponto."),
            }
            return;
        }
        // Só letras: um passe-substituto de captura (`END`, `MID`, `NON`...) para o próximo clique.
        if t.chars().all(|c| c.is_ascii_alphabetic() || c == ',') {
            match self.modos.entrada.digitar_passe(t) {
                Ok(_) => self.linha.info(format!("Captura: {}.", t.to_uppercase())),
                Err(e) => self.linha.erro(e.to_string()),
            }
            return;
        }
        let ctx = self.contexto_de_coordenada(mundo, base);
        match interpretar(t).and_then(|e| e.resolver(&ctx)) {
            Ok(p) => self.dar_ponto(
                mundo,
                p,
                None,
                None,
                super::mover_movel::ComoVeioOPonto::Digitado,
            ),
            Err(e) => self.linha.erro(e.to_string()),
        }
    }

    /// O modo do pedido de agora.
    pub(super) fn modo_atual(&self) -> Option<ModoDePedido> {
        self.maquina.as_ref().map(|m| {
            let ctx = contexto!(self);
            m.pergunta(&ctx).modo
        })
    }

    /// Entrega um ponto à máquina e lembra dele como o último. Onde o pedido espera uma distância
    /// ou um ângulo, o ponto vira o número (a distância ou o ângulo da base até ele).
    pub(super) fn dar_ponto(
        &mut self,
        mundo: &mut Mundo<'_>,
        ponto: Ponto2D,
        entidade: Option<modelo::Id<modelo::Entidade2D>>,
        objeto: Option<modelo::LigacaoObjeto>,
        como: super::mover_movel::ComoVeioOPonto,
    ) {
        self.ponto_digitado = como == super::mover_movel::ComoVeioOPonto::Digitado;
        match self.modo_atual() {
            Some(ModoDePedido::Distancia { base: Some(b) }) => {
                self.alimentar(mundo, Evento::Numero(super::modos::polar(b, ponto).0));
            }
            Some(ModoDePedido::Angulo { base: Some(b) }) => {
                self.alimentar(mundo, Evento::Numero(super::modos::polar(b, ponto).1));
            }
            Some(ModoDePedido::Distancia { base: None } | ModoDePedido::Angulo { base: None }) => {
                self.linha
                    .aviso("Digite o valor (ou marque primeiro o ponto de onde medir).");
            }
            _ => {
                self.ultimo_ponto = Some(ponto);
                self.dinamica.limpar();
                self.alimentar(
                    mundo,
                    Evento::Ponto {
                        ponto,
                        entidade,
                        objeto,
                    },
                );
            }
        }
    }

    /// Enter (ou Espaço) fora do texto: termina o pedido, aceita o valor atual ou repete o último
    /// comando.
    pub(super) fn enter(&mut self, mundo: &mut Mundo<'_>) {
        let Some(m) = self.maquina.as_ref() else {
            self.interpretar_comando(mundo, "");
            return;
        };
        let modo = {
            let ctx = contexto!(self);
            m.pergunta(&ctx).modo
        };
        if modo == ModoDePedido::Objetos {
            if self.pendente.aguardando.take().is_some() {
                self.linha.info("Janela cancelada.");
                self.pedir_de_novo();
                return;
            }
            self.consumiu_selecao = true;
            let ev = self.pendente_terminar();
            if let Evento::Selecionados { ids, .. } = &ev
                && !ids.is_empty()
            {
                self.anterior.clone_from(ids);
            }
            self.alimentar(mundo, ev);
        } else {
            self.alimentar(mundo, Evento::Enter);
        }
    }

    // ------------------------------------------------------------------ máquina

    /// Um evento para a máquina do comando ativo.
    pub(super) fn alimentar(&mut self, mundo: &mut Mundo<'_>, ev: Evento) {
        let escala_da_vista = self.denominador_do_alvo();
        let Some(maq) = self.maquina.as_mut() else {
            return;
        };
        let saida = {
            let ctx = ContextoDaMaquina {
                memoria: &self.memoria,
                ultimo_ponto: self.ultimo_ponto,
                estilo_de_cota: "Standard",
                construcao: &self.construcao,
                escala_da_vista,
                comanda: self.comanda.as_ref(),
                ligar: self.ligar.as_ref(),
            };
            maq.avancar(ev, &ctx)
        };
        self.processar_saida(mundo, saida);
    }

    fn processar_saida(&mut self, mundo: &mut Mundo<'_>, saida: Saida) {
        for a in saida.avisos {
            self.linha.aviso(a);
        }
        for acao in saida.acoes {
            self.aplicar_acao(mundo, acao);
            if self.maquina.is_none() {
                break;
            }
        }
        match saida.fim {
            Fim::Continua => self.pedir_de_novo(),
            Fim::Terminou => self.terminar(false),
            Fim::Cancelou => self.terminar(true),
        }
    }

    /// Escreve o pedido de agora na linha de comando.
    pub(super) fn pedir_de_novo(&mut self) {
        let Some(m) = self.maquina.as_ref() else {
            return;
        };
        let texto = match self.pendente.aguardando {
            Some(a) if a.primeiro.is_none() => "Primeiro canto da janela:".to_owned(),
            Some(_) => "Canto oposto da janela:".to_owned(),
            None => {
                let ctx = contexto!(self);
                let mut t = m.pergunta(&ctx).texto();
                if self.pendente.removendo {
                    t = format!("Tire objetos: {t}");
                }
                t
            }
        };
        self.linha.pedir(texto);
    }

    /// O comando acabou (ou foi cancelado): volta a "Comando:".
    pub(super) fn terminar(&mut self, cancelou: bool) {
        self.maquina = None;
        self.pendente.limpar();
        self.modos.entrada.cancelar_passe();
        self.dinamica.limpar();
        if cancelou {
            self.linha.info("*Cancelar*");
        } else if self.consumiu_selecao {
            self.selecao.limpar();
        }
        self.consumiu_selecao = false;
        self.linha.pedir("Comando:");
    }

    fn aplicar_acao(&mut self, mundo: &mut Mundo<'_>, acao: Acao) {
        match acao {
            Acao::Executar { .. } if self.recusa_de_edicao_fora_da_planta().is_some() => {
                // A vista mudou no meio do comando: o que foi pedido usa outras coordenadas.
                if let Some(recusa) = self.recusa_de_edicao_fora_da_planta() {
                    self.linha.erro(recusa);
                }
            }
            Acao::Executar { nome, comandos } => {
                // Mover ou esticar objetos do modelo (a seleção é da sessão): o modelo muda, não o
                // desenho livre.
                if self.executar_no_modelo(mundo, &comandos) {
                    return;
                }
                let destino = match self.alvo {
                    AlvoDaEdicao::Livre => DestinoDoLote::Livre(self.desenho_livre(mundo.projeto)),
                    AlvoDaEdicao::Papel { desenho, folha } => {
                        DestinoDoLote::Papel { desenho, folha }
                    }
                    AlvoDaEdicao::Vista { vista, denominador } => {
                        DestinoDoLote::Vista { vista, denominador }
                    }
                };
                match executar_lote_em(mundo, destino, nome, &comandos, &mut self.memoria) {
                    Ok(ex) => {
                        self.mudancas += 1;
                        if self.alvo.e_livre() {
                            self.desenho_escolhido = Some(ex.desenho);
                        }
                        if !ex.ids_afetados.is_empty() {
                            self.ultimo_criado = ex.ids_afetados;
                        }
                        for a in ex.avisos {
                            self.linha.aviso(a);
                        }
                        let topo = mundo.historico.id_do_topo();
                        if let Some(m) = self.maquina.as_mut() {
                            m.contar_gravada(topo);
                        }
                        self.filtrar_selecao(mundo);
                    }
                    Err(m) => self.linha.erro(m),
                }
            }
            Acao::Memoria(m) => Maquina::aplicar_memoria(m, &mut self.memoria),
            Acao::DesfazerPasso => {
                self.desfazer_passo_do_comando(mundo, "Não há o que desfazer neste comando.")
            }
            Acao::Zoom(p) => self.zoom(mundo, p),
            Acao::DeslocarVista(a, b) => {
                self.vistas.guardar(&self.visao);
                let c = self.visao.centro;
                self.visao
                    .definir_centro(Ponto2D::novo(c.x - (b.x - a.x), c.y - (b.y - a.y)));
            }
            Acao::DefinirSelecao(ids) => {
                self.selecao.limpar();
                self.selecao.somar_varias(&ids);
                self.linha.info(format!(
                    "{} objeto(s) selecionado(s).",
                    self.selecao.quantidade()
                ));
            }
            Acao::Parametro(m) => self.mudar_parametro(m),
            Acao::Parede(p) => match self.criar_paredes(mundo, &p) {
                Ok(m) => self.linha.info(m),
                Err(e) => self.linha.erro(e),
            },
            Acao::Abertura(p) => match self.criar_abertura(mundo, &p) {
                Ok(m) => self.linha.info(m),
                Err(e) => self.linha.erro(e),
            },
            Acao::Comanda(p) => self.clicar_na_comanda(mundo, p),
            Acao::Ligar(p) => self.clicar_no_ligar(mundo, p),
            Acao::TeclaDaComanda(t) => self.escolher_tecla_texto(mundo, &t),
            Acao::PontoDeInstalacao(ponto) => match self.criar_ponto_de_instalacao(mundo, ponto) {
                Ok(m) => {
                    // Um passo de desfazer por ponto: o comando continua e o Ctrl+Z tira só o último.
                    let topo = mundo.historico.id_do_topo();
                    if let Some(maq) = self.maquina.as_mut() {
                        maq.contar_gravada(topo);
                    }
                    self.linha.info(m);
                }
                Err(e) => self.linha.erro(e),
            },
        }
    }

    /// Tira da seleção o que não existe mais.
    pub(super) fn filtrar_selecao(&mut self, mundo: &Mundo<'_>) {
        if self.selecao.esta_vazia() {
            return;
        }
        // Sempre o gravado: religar não cria nem apaga entidade, e a seleção é de entidades gravadas.
        if let Some(d) = self
            .desenho_livre(mundo.projeto)
            .and_then(|d| mundo.projeto.desenhos().obter(d))
        {
            self.selecao.filtrar(&d.documento);
        } else {
            self.selecao.limpar();
        }
    }

    // ------------------------------------------------------------------ desfazer e refazer

    /// A opção `Desfazer` do comando e o Ctrl+Z com comando ativo: desfaz o último passo que o
    /// comando gravou, **e só se ele ainda é o topo do histórico**. Se um desfazer de fora (a
    /// barra, a vista 3D) já o tirou, o passo de baixo é de antes do comando e não é tocado: avisa
    /// com `sem_passo`.
    pub(super) fn desfazer_passo_do_comando(&mut self, mundo: &mut Mundo<'_>, sem_passo: &str) {
        // Ligar (E6b, regra 6): com o primeiro ponto escolhido, o Ctrl+Z só o solta.
        if self.comando_ativo() == Some(Verbo::Ligar)
            && self.ligar.as_ref().is_some_and(|l| l.primeiro.is_some())
        {
            self.soltar_primeiro_do_ligar();
            self.linha.info("Primeiro ponto solto.");
            self.pedir_de_novo();
            return;
        }
        let topo = mundo.historico.id_do_topo();
        let vale = self
            .maquina
            .as_mut()
            .is_some_and(|m| m.alinhar_com_o_topo(topo));
        if !vale {
            self.linha.aviso(sem_passo);
            return;
        }
        self.desfazer_do_projeto(mundo);
        if mundo.historico.id_do_topo() != topo
            && let Some(m) = self.maquina.as_mut()
        {
            m.descontar_gravada();
        }
    }

    /// Ctrl+Z e `U` sem comando: um passo do histórico do projeto.
    pub fn desfazer_do_projeto(&mut self, mundo: &mut Mundo<'_>) {
        match mundo.desfazer() {
            Ok(Some(nome)) => {
                self.mudancas += 1;
                self.linha.info(format!("Desfeito: {nome}."));
                self.voltar_se_o_nivel_sumiu(mundo.projeto);
                self.filtrar_selecao(mundo);
                self.conferir_primeiro_do_ligar(mundo.projeto);
                if self.ajustar_tecla_da_comanda(mundo.projeto) {
                    self.pedir_de_novo();
                }
            }
            Ok(None) => self.linha.aviso("Não há o que desfazer."),
            Err(e) => self.linha.erro(e),
        }
    }

    /// Ctrl+Y e `REDO`.
    pub fn refazer_do_projeto(&mut self, mundo: &mut Mundo<'_>) {
        match mundo.refazer() {
            Ok(Some(nome)) => {
                self.mudancas += 1;
                self.linha.info(format!("Refeito: {nome}."));
                self.voltar_se_o_nivel_sumiu(mundo.projeto);
                self.filtrar_selecao(mundo);
                self.conferir_primeiro_do_ligar(mundo.projeto);
                if self.ajustar_tecla_da_comanda(mundo.projeto) {
                    self.pedir_de_novo();
                }
            }
            Ok(None) => self.linha.aviso("Não há o que refazer."),
            Err(e) => self.linha.erro(e),
        }
    }

    pub(super) fn selecionar_tudo(&mut self, mundo: &mut Mundo<'_>) {
        let d = self.dados_do_cenario(mundo);
        let c = d.cenario(mundo);
        self.selecao.selecionar_tudo(&c);
        self.linha.info(format!(
            "{} objeto(s) selecionado(s).",
            self.selecao.quantidade()
        ));
    }

    // ------------------------------------------------------------------ modos

    fn alternar_modo(&mut self, m: ModoAlternavel, arg: Option<&str>) {
        let quer = arg.map(normalizar).and_then(|a| match a.as_str() {
            "ON" | "LIG" | "LIGADO" | "LIGAR" | "S" | "SIM" | "1" => Some(true),
            "OFF" | "DESL" | "DESLIGADO" | "DESLIGAR" | "N" | "NAO" | "0" => Some(false),
            _ => None,
        });
        let agora = self.modo_ligado(m);
        let novo = quer.unwrap_or(!agora);
        if novo != agora {
            self.trocar_modo(m);
        }
        self.linha.info(format!(
            "{}: {}.",
            m.nome(),
            if novo { "ligado" } else { "desligado" }
        ));
    }

    /// `REF [ON|OFF]`: liga ou desliga o desenho de referência por trás da vista gerada (sem
    /// argumento, inverte). Só muda o que se mostra: o modelo e o desenho livre ficam como estão.
    fn alternar_referencias(&mut self, arg: Option<&str>) {
        let quer = arg.map(normalizar).and_then(|a| match a.as_str() {
            "ON" | "LIG" | "LIGADO" | "LIGAR" | "S" | "SIM" | "1" => Some(true),
            "OFF" | "DESL" | "DESLIGADO" | "DESLIGAR" | "N" | "NAO" | "0" => Some(false),
            _ => None,
        });
        let novo = quer.unwrap_or(!self.mostrar_referencias);
        self.mostrar_referencias = novo;
        self.linha.info(format!(
            "Desenho de referência: {}.",
            if novo { "ligado" } else { "desligado" }
        ));
    }

    /// O modo está ligado?
    pub fn modo_ligado(&self, m: ModoAlternavel) -> bool {
        let e = &self.modos.entrada.modos;
        match m {
            ModoAlternavel::Ortogonal => e.ortogonal(),
            ModoAlternavel::Polar => e.polar(),
            ModoAlternavel::Captura => e.captura_permanente,
            ModoAlternavel::Grade => e.grade_visivel,
            ModoAlternavel::Salto => e.salto(),
            ModoAlternavel::Rastreamento => e.rastreamento,
            ModoAlternavel::EntradaDinamica => self.dinamica.ligada,
        }
    }

    /// Liga ou desliga o modo (F8, F10, F3, F7, F9, F11, F12). Ortogonal e polar se excluem
    /// (regra do `cad2d`).
    pub fn trocar_modo(&mut self, m: ModoAlternavel) {
        let e = &mut self.modos.entrada.modos;
        match m {
            ModoAlternavel::Ortogonal => e.alternar_ortogonal(),
            ModoAlternavel::Polar => e.alternar_polar(),
            ModoAlternavel::Captura => e.alternar_captura_permanente(),
            ModoAlternavel::Grade => e.alternar_grade_visivel(),
            ModoAlternavel::Salto => e.alternar_salto(),
            ModoAlternavel::Rastreamento => e.alternar_rastreamento(),
            ModoAlternavel::EntradaDinamica => self.dinamica.alternar(),
        }
    }

    // ------------------------------------------------------------------ vista

    /// Enquadra tudo o que se vê (o desenho livre e a vista gerada).
    pub fn enquadrar_tudo(&mut self, mundo: &Mundo<'_>) {
        self.zoom_extensao(mundo, true);
    }

    fn zoom_extensao(&mut self, mundo: &Mundo<'_>, guardar: bool) {
        self.garantir_caches(mundo);
        let mut caixa: Option<(Ponto2D, Ponto2D)> = None;
        let mut somar = |c: Option<(Ponto2D, Ponto2D)>| {
            if let Some((a, b)) = c {
                caixa = Some(match caixa {
                    None => (a, b),
                    Some((m, n)) => (
                        Ponto2D::novo(m.x.min(a.x), m.y.min(a.y)),
                        Ponto2D::novo(n.x.max(b.x), n.y.max(b.y)),
                    ),
                });
            }
        };
        somar(
            self.cache_livre
                .as_ref()
                .and_then(|(_, c)| c.exibicao.limites()),
        );
        somar(
            self.cache_gerada
                .as_ref()
                .and_then(|(_, v)| v.exibicao.limites()),
        );
        if let Some(area) = self.area_de_enquadramento {
            caixa = Some(area);
        }
        match caixa {
            Some(c) => {
                if guardar {
                    self.vistas.guardar(&self.visao);
                }
                self.visao.enquadrar(c);
            }
            None => self.linha.aviso("Não há o que enquadrar."),
        }
    }

    fn zoom(&mut self, mundo: &Mundo<'_>, p: PedidoDeZoom) {
        match p {
            PedidoDeZoom::Extensao => self.zoom_extensao(mundo, true),
            PedidoDeZoom::Janela(a, b) => {
                self.vistas.guardar(&self.visao);
                self.visao.enquadrar((
                    Ponto2D::novo(a.x.min(b.x), a.y.min(b.y)),
                    Ponto2D::novo(a.x.max(b.x), a.y.max(b.y)),
                ));
            }
            PedidoDeZoom::Anterior => {
                if !self.vistas.voltar(&mut self.visao) {
                    self.linha.aviso("Não há vista anterior.");
                }
            }
            PedidoDeZoom::Objeto => {
                self.garantir_caches(mundo);
                let ids = self.selecao.ids().to_vec();
                if ids.is_empty() {
                    self.linha
                        .aviso("Selecione objetos antes de usar Zoom Objeto.");
                    return;
                }
                let mut caixa: Option<(Ponto2D, Ponto2D)> = None;
                if let Some((_, c)) = &self.cache_livre {
                    for pr in &c.exibicao.primitivas {
                        if pr.origem.is_some_and(|o| ids.contains(&o))
                            && let Some((a, b)) = caixa_da_primitiva(pr)
                        {
                            caixa = Some(match caixa {
                                None => (a, b),
                                Some((m, n)) => (
                                    Ponto2D::novo(m.x.min(a.x), m.y.min(a.y)),
                                    Ponto2D::novo(n.x.max(b.x), n.y.max(b.y)),
                                ),
                            });
                        }
                    }
                }
                match caixa {
                    Some(c) => {
                        self.vistas.guardar(&self.visao);
                        self.visao.enquadrar(c);
                    }
                    None => self.linha.aviso("Não há o que enquadrar na seleção."),
                }
            }
            PedidoDeZoom::Fator(f) => {
                self.vistas.guardar(&self.visao);
                self.visao.aproximar(f);
            }
        }
    }
}
