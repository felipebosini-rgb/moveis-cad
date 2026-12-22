//! `PAREDE` e `ABERTURA`: criam **objetos do modelo** (`Parede`, `Abertura`), não linhas do desenho.
//! Cada comando é **uma transação** (um passo de desfazer). A vista gerada, recalculada depois, os
//! mostra, e a captura enxerga as pontas, os meios e as quinas deles.
//!
//! # Onde entram
//!
//! A parede pertence a um ambiente ([`Planta::definir_ambiente_de_construcao`]); sem escolha, vale
//! o ambiente do escopo da planta gerada (com o escopo de um nível, o primeiro ambiente por ordem
//! **desse nível**) e, com o desenho livre na tela, o primeiro por ordem. Sem ambiente onde cair
//! a ferramenta recusa e diz para criar um (a planta não inventa ambiente).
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
    Abertura, Ambiente, Id, LadoReferencia, Nivel, Parede, Ponto2D, PontoPlanta, SentidoAbertura,
    TipoAbertura,
};

use super::maquina::{MudancaDeParametro, PedidoDeAbertura, PedidoDeParede, limites};
use super::seletor::paredes_do_escopo;
use super::vista::QueMostrar;
use super::{Mundo, Planta};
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

impl Planta {
    pub(super) fn mudar_parametro(&mut self, m: MudancaDeParametro) {
        match m {
            MudancaDeParametro::Espessura(v) => self.construcao.espessura = v,
            MudancaDeParametro::Altura(v) => self.construcao.altura = v,
            MudancaDeParametro::Abertura(p) => self.construcao.abertura = p,
        }
    }

    /// O nível da planta gerada na tela (`None`: não há planta gerada, o desenho livre vale).
    fn escopo_da_tela(&self) -> Option<Escopo> {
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

    /// O ambiente onde a parede nova entra: o escolhido; senão o da planta na tela (o do escopo
    /// ambiente, ou o primeiro por ordem **do nível** mostrado); sem planta gerada, o primeiro
    /// por ordem. `Err` é o motivo de não haver (em português).
    fn ambiente_alvo(&self, mundo: &Mundo<'_>) -> Result<Id<Ambiente>, String> {
        let ambientes = mundo.projeto.ambientes();
        if let Some(a) = self.ambiente.filter(|a| ambientes.contem(*a)) {
            return Ok(a);
        }
        let primeiro = |nivel: Option<Option<Id<Nivel>>>| {
            ambientes
                .iter()
                .filter(|(_, a)| nivel.is_none_or(|n| a.nivel == n))
                .min_by_key(|(_, a)| (a.ordem, a.codigo))
                .map(|(id, _)| id)
        };
        match self.escopo_da_tela() {
            Some(Escopo::Ambiente(a)) if ambientes.contem(a) => Ok(a),
            Some(Escopo::Nivel(n)) => primeiro(Some(n)).ok_or_else(|| {
                "Não há ambiente neste nível: crie um ambiente nele antes de desenhar paredes."
                    .to_owned()
            }),
            _ => primeiro(None).ok_or_else(|| {
                "Não há ambiente: crie um ambiente antes de desenhar paredes.".to_owned()
            }),
        }
    }

    /// Cria as paredes dos pontos (uma por segmento) numa transação só.
    pub(super) fn criar_paredes(
        &mut self,
        mundo: &mut Mundo<'_>,
        p: &PedidoDeParede,
    ) -> Result<String, String> {
        if let Some(recusa) = self.recusa_de_construcao() {
            return Err(recusa);
        }
        let ambiente = self.ambiente_alvo(mundo)?;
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
        let nivel_do_ambiente = mundo
            .projeto
            .ambientes()
            .obter(ambiente)
            .and_then(|a| a.nivel);
        let nivel_da_tela = match self.escopo_da_tela() {
            Some(Escopo::Nivel(n)) => n,
            _ => nivel_do_ambiente,
        };
        // I3: a parede só grava nível próprio quando ele difere do nível do ambiente.
        let nivel = if nivel_da_tela == nivel_do_ambiente {
            None
        } else {
            nivel_da_tela
        };
        let (lado_referencia, fase) = (self.construcao.lado_referencia, self.construcao.fase);
        let n = segmentos.len();
        mundo.transacao("Parede", |tx| {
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
        Ok(format!("{n} parede(s) criada(s)."))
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
