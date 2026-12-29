//! `PAREDE` e `ABERTURA`: criam **objetos do modelo** (`Parede`, `Abertura`), não linhas do desenho.
//! Cada comando é **uma transação** (um passo de desfazer). A vista gerada, recalculada depois, os
//! mostra, e a captura enxerga as pontas, os meios e as quinas deles.
//!
//! # Onde entram
//!
//! A parede pertence a um ambiente ([`Planta::definir_ambiente_de_construcao`]); sem escolha, vale
//! o ambiente da planta gerada na tela (com o escopo de um nível, o ambiente que
//! [`Planta::ambiente_da_tela`] acha nesse nível, em que um ambiente sem nível conta no nível mais
//! baixo) e, com o desenho livre na tela, o primeiro do projeto por ordem. Se não há ambiente onde
//! cair, a primeira parede **cria** um (`Ambiente N`, com o nome sugerido, no nível da planta na
//! tela e com o pé-direito dele) na mesma transação da parede: um passo de desfazer tira os dois
//! (Felipe, card de 25/12/2026).
//!
//! # A abertura
//!
//! O clique escolhe a parede mais perto (até metade da espessura mais a mira) **entre as da planta
//! na tela** (o nível ou o ambiente dela; com o desenho livre, todas). A abertura fica
//! **centrada** na projeção do clique no eixo, empurrada para dentro da parede se passaria da
//! ponta. Recusa quando é maior que a parede ou cai sobre outra abertura. Só a **porta** leva
//! sentido (`SentidoAbertura`): o segundo clique diz de que lado ela abre; sem ele, abre para o lado de
//! referência. Janela e vão ficam sem sentido (`None`).

use modelo::{
    Abertura, Ambiente, ApoioDoPonto, Id, LadoReferencia, Nivel, Parede, Ponto, Ponto2D,
    PontoPlanta, Projeto, SentidoAbertura, TipoAbertura, TipoDePonto,
};

use super::maquina::{
    MudancaDeParametro, ParametrosDoPonto, PedidoDeAbertura, PedidoDeParede, limites,
};
use super::ponto_tecnico::{apoio_do_clique, conferir_altura};
use super::seletor::{escopo_padrao, paredes_do_escopo};
use super::vista::QueMostrar;
use super::{Mundo, Planta, Verbo};
use crate::selecao::{Item, ModoSelecao};
use crate::sessao::nome_de_ambiente_sugerido;
use cad2d::vistas::Escopo;

/// A abertura (peitoril + altura) não pode passar do topo da parede. É a regra do ABR e a do painel
/// de propriedades (R6): a mesma função, a mesma mensagem.
pub(crate) fn conferir_topo_da_abertura(
    peitoril: f64,
    altura: f64,
    altura_da_parede: f64,
) -> Result<(), String> {
    if peitoril + altura > altura_da_parede {
        let n = cad2d::comandos::numero_em_texto;
        return Err(format!(
            "A abertura (peitoril {} + altura {} = {} mm) passa do topo da parede ({} mm).",
            n(peitoril),
            n(altura),
            n(peitoril + altura),
            n(altura_da_parede)
        ));
    }
    Ok(())
}

/// Onde a parede nova entra: num ambiente que já existe, ou num ambiente a criar junto dela.
#[derive(Clone, Copy)]
enum AmbienteAlvo {
    /// Um ambiente do projeto.
    Existente(Id<Ambiente>),
    /// Nenhum ambiente onde cair: o da parede nasce na transação, neste nível e com este pé-direito.
    Novo {
        nivel: Option<Id<Nivel>>,
        pe_direito: f64,
    },
}

/// Pé-direito de um ambiente novo: o do nível, ou 2700 mm sem nível (decisão 3 do plano).
fn pe_direito_do_ambiente_novo(projeto: &Projeto, nivel: Option<Id<Nivel>>) -> f64 {
    nivel
        .and_then(|id| projeto.niveis().obter(id))
        .map_or(2700.0, |n| n.pe_direito)
}

impl Planta {
    pub(super) fn mudar_parametro(&mut self, m: MudancaDeParametro) {
        match m {
            MudancaDeParametro::Espessura(v) => self.construcao.espessura = v,
            MudancaDeParametro::Altura(v) => self.construcao.altura = v,
            MudancaDeParametro::Abertura(p) => self.construcao.abertura = p,
            MudancaDeParametro::Ponto(p) => self.construcao.ponto = p,
        }
    }

    /// O nível da planta gerada na tela (`None`: não há planta gerada, o desenho livre vale).
    pub(super) fn escopo_da_tela(&self) -> Option<Escopo> {
        match self.que_mostrar {
            QueMostrar::Planta(escopo) => Some(escopo),
            _ => None,
        }
    }

    /// O ambiente da planta na tela (o do escopo ambiente, ou o primeiro por ordem do nível mostrado).
    /// `None` se a tela não mostra uma planta com nível ou ambiente (a regra de hoje vale então).
    pub fn ambiente_da_tela(&self, projeto: &modelo::Projeto) -> Option<Id<Ambiente>> {
        let ambientes = projeto.ambientes();
        match self.escopo_da_tela()? {
            Escopo::Ambiente(a) if ambientes.contem(a) => Some(a),
            Escopo::Nivel(n) => {
                // S3, como em `vistas/planta.rs`: ambiente sem nível é do nível mais baixo (N3).
                let mais_baixo = projeto.vista().nivel_mais_baixo();
                ambientes
                    .iter()
                    .filter(|(_, a)| {
                        a.nivel == n || (a.nivel.is_none() && n.is_some() && n == mais_baixo)
                    })
                    .min_by_key(|(_, a)| (a.ordem, a.codigo))
                    .map(|(id, _)| id)
            }
            _ => None,
        }
    }

    /// Emenda B: a planta que mostra um nível que não existe mais (um desfazer o tirou) volta ao
    /// escopo padrão, e o nível e o escopo para onde ela foi ficam em `niveis_que_sumiram`. Se o
    /// refazer traz o nível de volta e a tela ainda está no escopo para onde foi, a planta volta a
    /// ele. Se a pessoa pediu outra vista no meio, `mostrar` já esvaziou a pilha. Se a tela ficou
    /// no escopo sem nível e o padrão agora é outro (um nível voltou), a planta vai para o padrão e
    /// o escopo do topo acompanha, para não ficar no vazio. Chamada em `sincronizar`, nos desfazer e
    /// refazer da planta e no começo de `criar_paredes`.
    pub(super) fn voltar_se_o_nivel_sumiu(&mut self, projeto: &Projeto) {
        if let Some(&(nivel, foi_para)) = self.niveis_que_sumiram.last() {
            if self.que_mostrar != QueMostrar::Planta(foi_para) {
                self.niveis_que_sumiram.clear();
            } else if projeto.niveis().obter(nivel).is_some() {
                self.niveis_que_sumiram.pop();
                self.trocar_vista(QueMostrar::Planta(Escopo::Nivel(Some(nivel))));
                return;
            } else if foi_para == Escopo::Nivel(None) {
                let padrao = escopo_padrao(projeto);
                if padrao != foi_para {
                    self.trocar_vista(QueMostrar::Planta(padrao));
                    if let Some(topo) = self.niveis_que_sumiram.last_mut() {
                        topo.1 = padrao;
                    }
                    return;
                }
            }
        }
        if let QueMostrar::Planta(Escopo::Nivel(Some(nivel))) = self.que_mostrar
            && projeto.niveis().obter(nivel).is_none()
        {
            let padrao = escopo_padrao(projeto);
            self.niveis_que_sumiram.push((nivel, padrao));
            self.trocar_vista(QueMostrar::Planta(padrao));
        }
    }

    /// O ambiente onde a parede nova entra: o escolhido; senão o da planta na tela (o do escopo
    /// ambiente, ou o que [`Planta::ambiente_da_tela`] acha no nível mostrado); sem planta gerada,
    /// o primeiro do projeto por ordem. Se nada disso existe, um ambiente novo no nível mostrado.
    fn ambiente_alvo(&self, projeto: &Projeto) -> AmbienteAlvo {
        let ambientes = projeto.ambientes();
        if let Some(a) = self.ambiente.filter(|a| ambientes.contem(*a)) {
            return AmbienteAlvo::Existente(a);
        }
        match self.escopo_da_tela() {
            Some(Escopo::Nivel(nivel)) => match self.ambiente_da_tela(projeto) {
                Some(a) => AmbienteAlvo::Existente(a),
                None => AmbienteAlvo::Novo {
                    nivel,
                    pe_direito: pe_direito_do_ambiente_novo(projeto, nivel),
                },
            },
            Some(Escopo::Ambiente(a)) if ambientes.contem(a) => AmbienteAlvo::Existente(a),
            _ => {
                let primeiro = ambientes
                    .iter()
                    .min_by_key(|(_, a)| (a.ordem, a.codigo))
                    .map(|(id, _)| id);
                match primeiro {
                    Some(a) => AmbienteAlvo::Existente(a),
                    None => AmbienteAlvo::Novo {
                        nivel: None,
                        pe_direito: pe_direito_do_ambiente_novo(projeto, None),
                    },
                }
            }
        }
    }

    /// Cria as paredes dos pontos (uma por segmento) numa transação só. Sem ambiente onde cair, a
    /// mesma transação cria o ambiente antes das paredes (um passo de desfazer tira os dois).
    pub(super) fn criar_paredes(
        &mut self,
        mundo: &mut Mundo<'_>,
        p: &PedidoDeParede,
    ) -> Result<String, String> {
        if let Some(recusa) = self.recusa_de_construcao() {
            return Err(recusa);
        }
        self.voltar_se_o_nivel_sumiu(mundo.projeto);
        let alvo = self.ambiente_alvo(mundo.projeto);
        let mut segmentos: Vec<(Ponto2D, Ponto2D)> =
            p.pontos.windows(2).map(|w| (w[0], w[1])).collect();
        if p.fechar
            && p.pontos.len() >= 3
            && let (Some(&ultimo), Some(&primeiro)) = (p.pontos.last(), p.pontos.first())
        {
            segmentos.push((ultimo, primeiro));
        }
        // Pontos repetidos (clique duplo) são só ignorados; segmento de verdade tem de ter um
        // comprimento com sentido físico.
        segmentos.retain(|(a, b)| (a.x - b.x).hypot(a.y - b.y) > 0.0);
        if segmentos.is_empty() {
            return Err("A parede precisa de dois pontos diferentes.".to_owned());
        }
        let (minimo, maximo) = limites::COMPRIMENTO_DA_PAREDE;
        for (a, b) in &segmentos {
            let c = (a.x - b.x).hypot(a.y - b.y);
            if c < minimo || c > maximo {
                let n = cad2d::comandos::numero_em_texto;
                return Err(if c < minimo {
                    format!(
                        "A parede tem {} mm: precisa ter pelo menos {} mm.",
                        n(c),
                        n(minimo)
                    )
                } else {
                    format!(
                        "A parede tem {} mm: pode ter no máximo {} mm.",
                        n(c),
                        n(maximo)
                    )
                });
            }
        }
        limites::conferir("A espessura", p.espessura, limites::ESPESSURA)?;
        limites::conferir("A altura da parede", p.altura, limites::ALTURA_DA_PAREDE)?;
        let nivel_do_ambiente = match alvo {
            AmbienteAlvo::Existente(ambiente) => mundo
                .projeto
                .ambientes()
                .obter(ambiente)
                .and_then(|a| a.nivel),
            AmbienteAlvo::Novo { nivel, .. } => nivel,
        };
        let nivel_da_tela = match self.escopo_da_tela() {
            Some(Escopo::Nivel(n)) => n,
            _ => nivel_do_ambiente,
        };
        // I3: ambiente sem nível conta no nível mais baixo (`efetivo`). A parede só grava nível
        // próprio quando a tela mostra outro nível que não o do ambiente nem o efetivo dele.
        let efetivo = nivel_do_ambiente.or_else(|| mundo.projeto.vista().nivel_mais_baixo());
        let nivel = if nivel_da_tela == nivel_do_ambiente || nivel_da_tela == efetivo {
            None
        } else {
            nivel_da_tela
        };
        let (lado_referencia, fase) = (self.construcao.lado_referencia, self.construcao.fase);
        let n = segmentos.len();
        // O ambiente novo leva o nome sugerido e a ordem depois da última; o código vem da transação.
        let nome_novo = nome_de_ambiente_sugerido(mundo.projeto);
        let ordem_nova = mundo
            .projeto
            .ambientes()
            .iter()
            .map(|(_, a)| a.ordem.saturating_add(1))
            .max()
            .unwrap_or(0);
        mundo.transacao("Parede", |tx| {
            let ambiente = match alvo {
                AmbienteAlvo::Existente(a) => a,
                AmbienteAlvo::Novo {
                    nivel: nivel_novo,
                    pe_direito,
                } => tx.inserir(Ambiente {
                    nome: nome_novo.clone(),
                    pe_direito,
                    ordem: ordem_nova,
                    nivel: nivel_novo,
                    etiquetas: Vec::new(),
                    codigo: 0,
                }),
            };
            for (a, b) in &segmentos {
                tx.inserir(Parede {
                    ambiente,
                    nivel,
                    inicio: PontoPlanta { x: a.x, y: a.y },
                    fim: PontoPlanta { x: b.x, y: b.y },
                    espessura: p.espessura,
                    altura: p.altura,
                    lado_referencia,
                    fase,
                    etiquetas: Vec::new(),
                    material_face_esquerda: None,
                    material_face_direita: None,
                });
            }
            Ok(())
        })?;
        self.mudancas += 1;
        let aviso = match alvo {
            AmbienteAlvo::Novo { .. } => {
                format!(" Criado o {nome_novo}: o nome se troca em Ambientes.")
            }
            AmbienteAlvo::Existente(_) => String::new(),
        };
        // Com mais de um ambiente no projeto, a mensagem diz em qual entraram as paredes.
        let em_qual = match alvo {
            AmbienteAlvo::Existente(a) if mundo.projeto.ambientes().len() > 1 => mundo
                .projeto
                .ambientes()
                .obter(a)
                .map_or(String::new(), |amb| format!(" em {}", amb.nome)),
            _ => String::new(),
        };
        Ok(format!("{n} parede(s) criada(s){em_qual}.{aviso}"))
    }

    /// Cria a abertura na parede mais perto de `p.na_parede`.
    pub(super) fn criar_abertura(
        &mut self,
        mundo: &mut Mundo<'_>,
        p: &PedidoDeAbertura,
    ) -> Result<String, String> {
        if let Some(recusa) = self.recusa_de_construcao() {
            return Err(recusa);
        }
        let tol_clique = self.visao.em_unidades(self.modos.mira_em_pixels() + 10.0);
        // A parede mais perto (distância do clique ao eixo, descontada a meia espessura).
        let mut melhor: Option<(Id<Parede>, f64)> = None;
        // Só as paredes da planta na tela (o nível ou o ambiente dela): paredes empilhadas de outros
        // andares, no mesmo eixo, não entram na disputa. Com o desenho livre na tela, valem todas.
        let candidatas: Vec<(Id<Parede>, &Parede)> = match self.escopo_da_tela() {
            Some(escopo) => paredes_do_escopo(mundo.projeto, escopo),
            None => mundo.projeto.paredes().iter().collect(),
        };
        for (id, w) in candidatas {
            let (ax, ay) = (w.inicio.x, w.inicio.y);
            let (dx, dy) = (w.fim.x - ax, w.fim.y - ay);
            let c2 = dx * dx + dy * dy;
            if c2 <= 0.0 {
                continue;
            }
            let t = (((p.na_parede.x - ax) * dx + (p.na_parede.y - ay) * dy) / c2).clamp(0.0, 1.0);
            let d = (p.na_parede.x - (ax + t * dx)).hypot(p.na_parede.y - (ay + t * dy));
            let folga = d - w.espessura / 2.0;
            if folga <= tol_clique && melhor.is_none_or(|(_, m)| folga < m) {
                melhor = Some((id, folga));
            }
        }
        let (id, _) = melhor.ok_or("Clique sobre uma parede.")?;
        let w = mundo
            .projeto
            .paredes()
            .obter(id)
            .ok_or("A parede sumiu.")?
            .clone();
        let (dx, dy) = (w.fim.x - w.inicio.x, w.fim.y - w.inicio.y);
        let comprimento = dx.hypot(dy);
        let par = p.parametros;
        if par.largura > comprimento {
            return Err(format!(
                "A abertura ({} mm) é maior que a parede ({} mm).",
                cad2d::comandos::numero_em_texto(par.largura),
                cad2d::comandos::numero_em_texto(comprimento)
            ));
        }
        // A abertura tem de caber na altura da parede (porta de 2100 mm numa parede de 900 mm não).
        conferir_topo_da_abertura(par.peitoril, par.altura, w.altura)?;
        let s =
            ((p.na_parede.x - w.inicio.x) * dx + (p.na_parede.y - w.inicio.y) * dy) / comprimento;
        let posicao = (s - par.largura / 2.0).clamp(0.0, comprimento - par.largura);
        // Não pode cair em cima de outra abertura da mesma parede.
        let sobrepoe = mundo.projeto.aberturas().iter().any(|(_, o)| {
            o.parede == id && posicao < o.posicao + o.largura && o.posicao < posicao + par.largura
        });
        if sobrepoe {
            return Err("Já existe uma abertura nesse trecho da parede.".to_owned());
        }
        let sentido = (par.tipo == TipoAbertura::Porta).then(|| {
            let esquerda_e_referencia = w.lado_referencia != LadoReferencia::Direito;
            let abre_para_referencia = match p.do_lado {
                Some(q) => {
                    let lado_esquerdo = dx * (q.y - w.inicio.y) - dy * (q.x - w.inicio.x) > 0.0;
                    lado_esquerdo == esquerda_e_referencia
                }
                None => true,
            };
            SentidoAbertura {
                dobradica: par.dobradica,
                abre_para_referencia,
            }
        });
        let fase = self.construcao.fase;
        let (nome, criada) = match par.tipo {
            TipoAbertura::Porta => ("Porta", "Porta criada"),
            TipoAbertura::Janela => ("Janela", "Janela criada"),
            TipoAbertura::Vao => ("Vão", "Vão criado"),
        };
        mundo.transacao(nome, |tx| {
            tx.inserir(Abertura {
                parede: id,
                tipo: par.tipo,
                posicao,
                largura: par.largura,
                altura: par.altura,
                peitoril: par.peitoril,
                sentido,
                fase,
                etiquetas: Vec::new(),
                detalhe: None,
            });
            Ok(())
        })?;
        self.mudancas += 1;
        Ok(format!(
            "{criada} a {} mm do início da parede.",
            cad2d::comandos::numero_em_texto(posicao)
        ))
    }
}

impl Planta {
    /// Põe o tipo e a altura do ponto de instalação de agora. Se o comando `PTO` está ativo, o pedido é
    /// refeito (a tela pode trocar os dois no meio do comando). Altura não finita, negativa ou acima de
    /// 20000 mm vira `None`; se nada muda, não faz nada.
    pub fn definir_ponto_novo(&mut self, tipo: TipoDePonto, altura: Option<f64>) {
        let altura =
            altura.filter(|a| a.is_finite() && *a >= 0.0 && *a <= limites::ALTURA_DO_PONTO.1);
        let novo = ParametrosDoPonto { tipo, altura };
        if self.construcao.ponto == novo {
            return;
        }
        self.construcao.ponto = novo;
        if self.comando_ativo() == Some(Verbo::PontoDeInstalacao) {
            self.pedir_de_novo();
        }
    }

    /// Cria o ponto de instalação no clique `clique`, numa transação só (um passo de desfazer). A
    /// recusa e a mensagem de cada caso estão aqui; o passo é contado no comando por quem chama.
    pub(super) fn criar_ponto_de_instalacao(
        &mut self,
        mundo: &mut Mundo<'_>,
        clique: Ponto2D,
    ) -> Result<String, String> {
        if let Some(recusa) = self.recusa_de_construcao() {
            return Err(recusa);
        }
        let Some(escopo) = self.escopo_da_tela() else {
            return Err(
                "Escolha a Planta no seletor: no desenho livre o ponto não aparece.".to_owned(),
            );
        };
        let ParametrosDoPonto { tipo, altura } = self.construcao.ponto;
        let tolerancia = self.meio_lado();
        let apoio = apoio_do_clique(mundo.projeto, escopo, tipo, clique, tolerancia)?;
        conferir_altura(mundo.projeto, &apoio, altura)?;
        let nome_do_comodo = |id| {
            mundo
                .projeto
                .comodos()
                .obter(id)
                .map_or(String::new(), |c| c.nome.clone())
        };
        let onde = match &apoio {
            ApoioDoPonto::Parede { .. } => "na parede".to_owned(),
            ApoioDoPonto::Piso { comodo, .. } => format!("no piso de {}", nome_do_comodo(*comodo)),
            ApoioDoPonto::Forro { comodo, .. } => {
                format!("no forro de {}", nome_do_comodo(*comodo))
            }
        };
        let fase = self.construcao.fase;
        let id = mundo.transacao("Criar ponto", move |tx| {
            Ok(tx.inserir(Ponto {
                tipo,
                apoio,
                altura,
                cano: Vec::new(),
                potencia_w: None,
                comandos: Vec::new(),
                circuito: None,
                observacao: String::new(),
                fase,
                etiquetas: Vec::new(),
            }))
        })?;
        self.mudancas += 1;
        let em_vigor = self.instalacoes(mundo.projeto);
        let fora = em_vigor.conteudo().is_some_and(|c| {
            !c.mostra_ponto(tipo, mundo.projeto.meta().dados_e_tv_em_folha_propria)
        });
        if let Some(selecao) = mundo.selecao_do_modelo.as_deref_mut() {
            selecao.limpar();
            if !fora {
                selecao.clicar_objeto_do_modelo(Item::Ponto(id), ModoSelecao::Somar);
            }
        }
        self.selecao.limpar();
        let mut mensagem = format!("{}: ponto criado {onde}.", tipo.nome());
        if fora {
            mensagem = format!(
                "{mensagem} Não aparece em {}: volte a \"Só símbolos\" para ver.",
                em_vigor.rotulo()
            );
        }
        Ok(mensagem)
    }
}
