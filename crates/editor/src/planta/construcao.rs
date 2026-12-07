//! `PAREDE` e `ABERTURA`: criam **objetos do modelo** (`Parede`, `Abertura`), não linhas do desenho.
//! Cada comando é **uma transação** (um passo de desfazer). A vista gerada, recalculada depois, os
//! mostra, e a captura enxerga as pontas, os meios e as quinas deles.
//!
//! # Onde entram
//!
//! A parede pertence a um ambiente ([`Planta::definir_ambiente_de_construcao`]); sem escolha, vale
//! o ambiente do escopo da planta gerada e, sem ele, o primeiro por ordem. Sem nenhum ambiente a
//! ferramenta recusa e diz para criar um (a planta não inventa ambiente).
//!
//! # A abertura
//!
//! O clique escolhe a parede mais perto (até metade da espessura mais a mira). A abertura fica
//! **centrada** na projeção do clique no eixo, empurrada para dentro da parede se passaria da
//! ponta. Recusa quando é maior que a parede ou cai sobre outra abertura. Só a **porta** leva
//! sentido (`SentidoAbertura`): o segundo clique diz de que lado ela abre; sem ele, abre para o lado de
//! referência. Janela e vão ficam sem sentido (`None`).

use modelo::{
    Abertura, Ambiente, Id, LadoReferencia, Parede, Ponto2D, PontoPlanta, SentidoAbertura,
    TipoAbertura,
};

use super::maquina::{MudancaDeParametro, PedidoDeAbertura, PedidoDeParede};
use super::vista::QueMostrar;
use super::{Mundo, Planta};
use cad2d::vistas::Escopo;

impl Planta {
    pub(super) fn mudar_parametro(&mut self, m: MudancaDeParametro) {
        match m {
            MudancaDeParametro::Espessura(v) => self.construcao.espessura = v,
            MudancaDeParametro::Altura(v) => self.construcao.altura = v,
            MudancaDeParametro::Abertura(p) => self.construcao.abertura = p,
        }
    }

    /// `PAREDE` e `ABERTURA` criam objetos do **modelo**, em coordenadas da planta. Só valem com
    /// o desenho livre ou a planta gerada na tela: a elevação, o corte e o detalhe usam outras
    /// coordenadas (x ao longo da parede, y = altura...), que não são as da planta. `Some` é a
    /// recusa, já em português.
    pub(super) fn recusa_de_construcao_fora_da_planta(&self) -> Option<String> {
        match self.que_mostrar {
            QueMostrar::Desenho | QueMostrar::Planta(_) => None,
            outra => Some(format!(
                "PAREDE e ABERTURA só valem na Planta (ou no desenho livre): a vista «{}» usa \
                 outras coordenadas. Escolha «Planta» no seletor.",
                outra.rotulo()
            )),
        }
    }

    fn ambiente_alvo(&self, mundo: &Mundo<'_>) -> Option<Id<Ambiente>> {
        let ambientes = mundo.projeto.ambientes();
        self.ambiente
            .filter(|a| ambientes.contem(*a))
            .or_else(|| match self.que_mostrar {
                QueMostrar::Planta(Escopo::Ambiente(a)) if ambientes.contem(a) => Some(a),
                _ => None,
            })
            .or_else(|| {
                ambientes
                    .iter()
                    .min_by_key(|(_, a)| a.ordem)
                    .map(|(id, _)| id)
            })
    }

    /// Cria as paredes dos pontos (uma por segmento) numa transação só.
    pub(super) fn criar_paredes(
        &mut self,
        mundo: &mut Mundo<'_>,
        p: &PedidoDeParede,
    ) -> Result<String, String> {
        if let Some(recusa) = self.recusa_de_construcao_fora_da_planta() {
            return Err(recusa);
        }
        let ambiente = self
            .ambiente_alvo(mundo)
            .ok_or("Não há ambiente: crie um ambiente antes de desenhar paredes.")?;
        let mut segmentos: Vec<(Ponto2D, Ponto2D)> =
            p.pontos.windows(2).map(|w| (w[0], w[1])).collect();
        if p.fechar
            && p.pontos.len() >= 3
            && let (Some(&ultimo), Some(&primeiro)) = (p.pontos.last(), p.pontos.first())
        {
            segmentos.push((ultimo, primeiro));
        }
        segmentos.retain(|(a, b)| (a.x - b.x).hypot(a.y - b.y) > 0.0);
        if segmentos.is_empty() {
            return Err("A parede precisa de dois pontos diferentes.".to_owned());
        }
        let (lado_referencia, fase) = (self.construcao.lado_referencia, self.construcao.fase);
        let n = segmentos.len();
        mundo.transacao("Parede", |tx| {
            for (a, b) in &segmentos {
                tx.inserir(Parede {
                    ambiente,
                    inicio: PontoPlanta { x: a.x, y: a.y },
                    fim: PontoPlanta { x: b.x, y: b.y },
                    espessura: p.espessura,
                    altura: p.altura,
                    lado_referencia,
                    fase,
                    etiquetas: Vec::new(),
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
        if let Some(recusa) = self.recusa_de_construcao_fora_da_planta() {
            return Err(recusa);
        }
        let tol_clique = self.visao.em_unidades(self.modos.mira_em_pixels() + 10.0);
        // A parede mais perto (distância do clique ao eixo, descontada a meia espessura).
        let mut melhor: Option<(Id<Parede>, f64)> = None;
        for (id, w) in mundo.projeto.paredes().iter() {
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
