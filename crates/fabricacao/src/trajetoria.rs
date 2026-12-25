//! Trajetória neutra: por onde o centro da ferramenta passa em cada chapa, em memória.
//!
//! Este módulo **não escreve G-code nem arquivo nenhum**: devolve os movimentos, iguais para
//! qualquer máquina. O pós-processador ([`crate::gcode`]) é quem converte a origem, gira a mesa e
//! escreve a linguagem da máquina.
//!
//! Unidades: micrômetros inteiros (`i64`) na chapa inteira, como no DXF por chapa (X ao longo do
//! comprimento, vista de cima). Z = 0 no topo da chapa, negativo para dentro.
//!
//! Só a face principal entra aqui: verso, faces de borda e furo de borda precisam de virar a chapa
//! ou de furar depois do corte, e isso é outro PR. Essas usinagens ficam fora da trajetória.

mod contorno;
mod furo;
mod recorte;
mod varredura;
use varredura::Varredura;

use std::collections::BTreeSet;

use modelo::{Medida, Projeto};

use crate::exportar::verificar_sem_gcode;
use crate::maquina::{ConfigCorte, ConfigMaquina, Ferramenta, SentidoDoCorte, UsoDaFresa};
use crate::maquina::{EixoDaMesa, Mesa};
use crate::peca::PecaFabricacao;
use crate::perfil::Perfil;
use crate::plano_corte::{PecaPosicionada, Plano, planejar};
use crate::plano_dxf::{
    Desenhada, Destino, Forma, P, Quadro, TipoDeCamada, furo_de_borda, ponto_na_chapa, quadro,
    recortar_poligono, retangulo_do_rasgo, um,
};
use crate::verificacao::{Nivel, Verificacao, achado_da_trajetoria, aviso_da_trajetoria};
use cavalier_contours::polyline::PlineSource;
use contorno::{Ponto, mm};

/// Chapa de um plano com a sua trajetória. `chapa` é o índice em [`Plano::chapas`](crate::plano_corte::Plano).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrajetoriaDaChapa {
    pub chapa: usize,
    pub operacoes: Vec<Operacao>,
}

/// O que a operação faz no material.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TipoDeOperacao {
    Furo,
    Rasgo,
    Rebaixo,
    Recorte,
    Contorno,
    /// Volta leve que solta a pele de uma peça pequena.
    SoltarPele,
}

/// Uma operação: uma ferramenta, uma peça, uma sequência de movimentos que começa e termina na
/// altura segura.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Operacao {
    pub tipo: TipoDeOperacao,
    /// Posição da ferramenta no cadastro da máquina.
    pub ferramenta: u32,
    /// Número da peça (`A-03-12`), ou vazio quando a operação não é de uma peça só.
    pub peca: String,
    pub movimentos: Vec<Movimento>,
}

/// Um movimento do centro da ferramenta, em micrômetros. `avanco` é em mm/min.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Movimento {
    /// Deslocamento rápido, sem tocar em nada.
    Rapido { x: i64, y: i64, z: i64 },
    /// Corte em linha reta. Com `z` diferente do inicial, é uma rampa (ou mergulho).
    Corte { x: i64, y: i64, z: i64, avanco: u32 },
    /// Arco de círculo com centro em `(cx, cy)`. `horario` é o sentido visto de cima. Com `z`
    /// diferente do inicial, é uma hélice.
    Arco {
        x: i64,
        y: i64,
        z: i64,
        cx: i64,
        cy: i64,
        horario: bool,
        avanco: u32,
    },
}

/// Resultado de [`trajetorias_do_projeto`].
#[derive(Clone, Debug, PartialEq)]
pub struct Trajetorias {
    /// O plano de corte usado. `None` quando nem o plano sai (ver `verificacoes`).
    pub plano: Option<Plano>,
    /// Uma entrada por chapa do plano, na ordem dele. Vazio quando algum achado bloqueia a
    /// trajetória (ver `verificacoes`).
    pub chapas: Vec<TrajetoriaDaChapa>,
    /// As travas `FB001`..`FB019`, `FB025`, `FB026` e `CH` (com a chapa ligada, como na exportação), e as da trajetória:
    /// `FB020`..`FB024`, `PF001`, `PF002` e `IN001` (ver o módulo de [`verificacao`](crate::verificacao)).
    pub verificacoes: Vec<Verificacao>,
}

/// Por que uma trajetória não se monta. Vira achado `FB020` quando falta ferramenta.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ErroTrajetoria {
    /// Nenhuma ferramenta do cadastro serve à operação (`FB020`).
    SemFerramenta {
        peca: String,
        operacao: String,
        motivo: String,
    },
    /// A geometria do caminho não sai (`FB021`): a fresa não cabe ou a peça se divide.
    Geometria { peca: String, motivo: String },
}

/// Contexto comum às operações de uma peça.
#[derive(Clone, Copy)]
pub(crate) struct Ctx<'a> {
    pub maquina: &'a ConfigMaquina,
    pub corte: &'a ConfigCorte,
    /// Espessura da chapa, em micrômetros.
    pub espessura: i64,
    /// Altura segura acima do topo, em micrômetros.
    pub altura_segura: i64,
    /// Maior diâmetro de fresa de contorno (o do nesting, se houver), em micrômetros.
    pub fresa_de_contorno_maxima: i64,
    /// Espaço entre duas peças da chapa (fresa mais folga no nesting, serra no plano de serra), em
    /// micrômetros.
    pub espaco_entre_pecas: i64,
    /// Liga o alívio de canto (`usinagem.alivio_de_canto` preenchido). O raio é o da fresa usada.
    pub alivio_de_canto: bool,
}

impl Ctx<'_> {
    /// Quanto o passante desce além do fundo, em micrômetros.
    pub fn passar(&self) -> i64 {
        i64::from(self.corte.passar_da_chapa.um())
    }
}

/// Uma peça já posicionada na chapa, com o quadro dela (medidas de corte) para levar os pontos
/// da usinagem até a chapa inteira. É a mesma conta que o DXF da chapa usa.
pub(crate) struct Colocada<'a> {
    pub peca: &'a PecaFabricacao,
    pub posicao: &'a PecaPosicionada,
    pub quadro: Quadro,
    pub refilo: Medida,
    /// O que o DXF da chapa desenha da face principal (`plano_dxf::planejar`), na ordem da peça:
    /// furos, rasgos, rebaixos e recortes já recortados pelo contorno de corte, em coordenadas do
    /// quadro. A trajetória parte só disso, como o DXF; as usinagens cruas não entram (I1). Fora
    /// ficam o verso, o furo de borda e o que a máquina não usina (M1, `FB006` e `FB013`).
    pub desenhadas: Vec<Desenhada>,
}

impl Colocada<'_> {
    /// Ponto do quadro da peça (medidas de corte, em micrômetros) na chapa inteira.
    pub fn na_chapa_de_quadro(&self, p: P) -> P {
        ponto_na_chapa(&self.quadro, self.posicao, self.refilo, p)
    }
}

/// Monta a colocada de uma peça da chapa, com o que o DXF desenha dela.
pub(crate) fn colocar<'a>(
    perfil: &Perfil,
    peca: &'a PecaFabricacao,
    posicao: &'a PecaPosicionada,
    refilo: Medida,
) -> Colocada<'a> {
    let desenhadas = crate::plano_dxf::planejar(perfil, peca)
        .into_iter()
        .filter_map(|item| match item.destino {
            // Mesma filtragem do DXF da chapa (`dxf_da_chapa`): o verso e o furo de borda não são
            // desta trajetória, e a usinagem que sai do contorno de corte é a trava FB014.
            Destino::Desenha(d)
                if !d.verso && d.fora_do_contorno.is_none() && !furo_de_borda(item.usinagem) =>
            {
                Some(d)
            }
            _ => None,
        })
        .collect();
    Colocada {
        peca,
        posicao,
        quadro: quadro(perfil, peca),
        refilo,
        desenhadas,
    }
}

/// Monta a trajetória de todas as chapas do projeto.
///
/// Antes de montar, valida o perfil (perfil inválido não gera) e roda as travas da exportação
/// (`FB001`..`FB019`, `FB025`, `FB026` e `CH`) como se a saída de chapas estivesse ligada: a mesma conferência de
/// [`verificar_exportacao`](crate::exportar::verificar_exportacao), sem copiar regra e sem os achados
/// do G-code (que são estes: chamar a completa daqui não acabaria nunca). Sai trajetória só se nenhum erro bloqueia a
/// usinagem, o plano ou a própria trajetória; senão `chapas` vem vazio e as verificações dizem por
/// quê. Os avisos entram no retorno.
pub fn trajetorias_do_projeto(projeto: &Projeto, perfil: &Perfil) -> Trajetorias {
    previa_para_desenhar(projeto, perfil).em_trajetorias()
}

/// O que deu para montar da trajetória, **mesmo com erro**: só serve para desenhar.
///
/// Com erro, `chapas` está incompleto ou errado: falta o caminho da peça que não se montou e da chapa que
/// não cabe na mesa, e o que está ali pode sair da mesa ou usar furação que ninguém conferiu. Nenhum programa
/// de máquina sai daqui: quem gera G-code recebe [`Trajetorias`], que vem de
/// [`em_trajetorias`](Self::em_trajetorias) e fica sem chapa nenhuma quando há erro.
pub(crate) struct PreviaParaDesenhar {
    /// `None` quando nem o plano sai: não há o que desenhar.
    pub plano: Option<Plano>,
    /// As peças do projeto, na ordem dos índices do plano. Vazio com o perfil inválido.
    pub pecas: Vec<PecaFabricacao>,
    /// As chapas que deram para montar, na ordem do plano. Pode faltar chapa e pode faltar peça.
    pub chapas: Vec<TrajetoriaDaChapa>,
    /// O mesmo que em [`Trajetorias::verificacoes`].
    pub verificacoes: Vec<Verificacao>,
    /// Índices das peças que não se montaram ou cujo caminho sai da mesa. Os achados delas dizem o número
    /// só no texto.
    pub pecas_com_erro: BTreeSet<usize>,
}

impl PreviaParaDesenhar {
    fn sem_plano(verificacoes: Vec<Verificacao>) -> Self {
        PreviaParaDesenhar {
            plano: None,
            pecas: Vec::new(),
            chapas: Vec::new(),
            verificacoes,
            pecas_com_erro: BTreeSet::new(),
        }
    }

    /// A trajetória que vale para a máquina: com qualquer erro, sem chapa nenhuma.
    pub fn em_trajetorias(self) -> Trajetorias {
        let bloqueada = self.verificacoes.iter().any(segura_a_trajetoria);
        Trajetorias {
            plano: self.plano,
            chapas: if bloqueada { Vec::new() } else { self.chapas },
            verificacoes: self.verificacoes,
        }
    }
}

/// Se o achado segura a trajetória: um erro que bloqueia a usinagem, o plano ou a própria trajetória.
pub(crate) fn segura_a_trajetoria(v: &Verificacao) -> bool {
    v.nivel == Nivel::Erro && (v.bloqueia.chapas || v.bloqueia.plano || v.bloqueia.gcode)
}

/// Monta tudo o que dá, com os achados, sem esvaziar as chapas quando há erro (ver
/// [`PreviaParaDesenhar`]).
pub(crate) fn previa_para_desenhar(projeto: &Projeto, perfil: &Perfil) -> PreviaParaDesenhar {
    let erros_do_perfil = perfil.validar();
    if !erros_do_perfil.is_empty() {
        return PreviaParaDesenhar::sem_plano(
            erros_do_perfil
                .iter()
                .map(|e| achado_da_trajetoria("PF001", e.to_string()))
                .collect(),
        );
    }
    let mut com_chapas = perfil.clone();
    com_chapas.identificacao.saidas.chapas = true;
    let mut verificacoes = verificar_sem_gcode(projeto, &com_chapas);
    let pecas = crate::peca::pecas_do_projeto(projeto, perfil);
    let plano = match planejar(projeto, perfil, &pecas) {
        Ok(plano) => plano,
        Err(erro) => {
            verificacoes.push(achado_da_trajetoria(
                "PF002",
                format!("o plano de corte não sai, e sem ele não há trajetória: {erro}"),
            ));
            return PreviaParaDesenhar::sem_plano(verificacoes);
        }
    };
    let (Some(maquina), Some(corte)) = (
        perfil.maquina.as_ref(),
        perfil.maquina.as_ref().and_then(|m| m.corte.as_ref()),
    ) else {
        verificacoes.push(achado_da_trajetoria(
            "PF002",
            "falta `maquina.corte` no cadastro da máquina: sem ele não há trajetória".to_owned(),
        ));
        return PreviaParaDesenhar {
            plano: Some(plano),
            pecas,
            chapas: Vec::new(),
            verificacoes,
            pecas_com_erro: BTreeSet::new(),
        };
    };
    // Sem arranjo livre não há espaço de fresa entre as peças: o plano de serra não serve à
    // trajetória (a serra não tem diâmetro).
    let Some(nesting) = plano.nesting else {
        verificacoes.push(achado_da_trajetoria(
            "PF002",
            "o plano é de serra (sem `plano.nesting`): a trajetória precisa do espaço da fresa entre as peças".to_owned(),
        ));
        return PreviaParaDesenhar {
            plano: Some(plano),
            pecas,
            chapas: Vec::new(),
            verificacoes,
            pecas_com_erro: BTreeSet::new(),
        };
    };
    let mut chapas = Vec::new();
    let mut pecas_com_erro = BTreeSet::new();
    let altura_segura = i64::from(maquina.mesa.altura_segura.um());
    let fresa_de_contorno_maxima = perfil
        .fresa_do_nesting()
        .map_or(i64::MAX, |m| i64::from(m.um()));
    let espaco_entre_pecas =
        i64::from(nesting.diametro_da_fresa.um()) + i64::from(nesting.folga.um());
    let mesa = &maquina.mesa;
    for (indice, chapa) in plano.chapas.iter().enumerate() {
        let (cx, cy) = match mesa.comprimento_da_chapa_em {
            EixoDaMesa::X => (chapa.comprimento, chapa.largura),
            _ => (chapa.largura, chapa.comprimento),
        };
        if i64::from(cx.um()) > i64::from(mesa.tamanho_x.um())
            || i64::from(cy.um()) > i64::from(mesa.tamanho_y.um())
        {
            verificacoes.push(achado_da_trajetoria(
                "FB023",
                format!(
                    "a chapa {} ({} x {} mm) não cabe na mesa ({} x {} mm)",
                    indice + 1,
                    mm(i64::from(cx.um())),
                    mm(i64::from(cy.um())),
                    mm(i64::from(mesa.tamanho_x.um())),
                    mm(i64::from(mesa.tamanho_y.um())),
                ),
            ));
            continue;
        }
        let mut marcadas: Vec<Marcada> = Vec::new();
        for posicao in &chapa.pecas {
            let peca = &pecas[posicao.indice];
            let colocada = colocar(perfil, peca, posicao, chapa.refilo);
            let ctx = Ctx {
                maquina,
                corte,
                espessura: i64::from(peca.espessura.um()),
                altura_segura,
                fresa_de_contorno_maxima,
                espaco_entre_pecas,
                alivio_de_canto: perfil.usinagem.alivio_de_canto.is_some(),
            };
            let area = colocada.quadro.comp * colocada.quadro.larg;
            let escareados = escareados_da_peca(&colocada);
            if escareados > 0 {
                verificacoes.push(aviso_da_trajetoria(
                    "FB024",
                    format!(
                        "peça {}: {escareados} furo(s) escareado(s) saem retos na trajetória: o escareado é de bancada",
                        peca.numero
                    ),
                )
                .da_peca(peca));
            }
            let ops = furos_da_peca(&ctx, &colocada).and_then(|mut ops| {
                ops.append(&mut rebaixos_e_rasgos_da_peca(&ctx, &colocada)?);
                let (mut contorno, sem_pele) = contorno_da_peca(&ctx, &colocada)?;
                ops.append(&mut contorno);
                Ok((ops, sem_pele))
            });
            match ops {
                Ok((ops, sem_pele)) => {
                    if let Some(motivo) = sem_pele {
                        verificacoes.push(aviso_da_trajetoria(
                            "FB022",
                            format!(
                                "peça {}: pequena (menos de {} cm²) {motivo}: o vácuo segura pouco e a peça pode sair do lugar ao soltar o contorno",
                                peca.numero, corte.area_da_peca_pequena
                            ),
                        )
                        .da_peca(peca));
                    }
                    let com_pele = ops.iter().any(|o| o.tipo == TipoDeOperacao::SoltarPele);
                    for op in ops {
                        marcadas.push(Marcada {
                            fase: fase_da_operacao(op.tipo, com_pele),
                            ferramenta: op.ferramenta,
                            area,
                            op,
                        });
                    }
                }
                Err(erro) => {
                    pecas_com_erro.insert(posicao.indice);
                    verificacoes.push(achado_de(&erro));
                }
            }
        }
        // Ordem da chapa: fase (furos, rasgos e rebaixos, recortes, contornos), por ferramenta, e
        // dentro da fase a peça menor antes. Empate mantém a ordem das peças (estável).
        marcadas.sort_by_key(|m| (m.fase, m.ferramenta, m.area));
        let operacoes = ordenar_furos_por_vizinho(marcadas.into_iter().map(|m| m.op).collect());
        if let Some(motivo) = fora_da_mesa(&operacoes, mesa) {
            verificacoes.push(achado_da_trajetoria(
                "FB023",
                format!("chapa {}: {motivo}", indice + 1),
            ));
            // O achado diz só a primeira peça: aqui vão todas.
            let fora: BTreeSet<&str> = operacoes
                .iter()
                .filter(|op| ponto_fora_da_mesa(op, mesa).is_some())
                .map(|op| op.peca.as_str())
                .collect();
            pecas_com_erro.extend(
                chapa
                    .pecas
                    .iter()
                    .filter(|p| fora.contains(p.numero.as_str()))
                    .map(|p| p.indice),
            );
        }
        let fundo = -(i64::from(chapa.espessura.um()) + corte_passar(corte));
        if let Some(motivo) = conferir(&operacoes, fundo, altura_segura, &maquina.ferramentas) {
            verificacoes.push(achado_interno(indice, &motivo));
        }
        chapas.push(TrajetoriaDaChapa {
            chapa: indice,
            operacoes,
        });
    }
    PreviaParaDesenhar {
        plano: Some(plano),
        pecas,
        chapas,
        verificacoes,
        pecas_com_erro,
    }
}

/// Uma operação com a chave de ordem da chapa.
struct Marcada {
    fase: (u8, u8),
    ferramenta: u32,
    area: i64,
    op: Operacao,
}

/// Fase da operação na chapa: furos (0), rasgos e rebaixos (1), recortes (2) e contornos (3).
/// Na fase de contorno, a peça pequena com pele vem antes (0), depois a volta que solta a pele
/// (1), e as demais (2).
fn fase_da_operacao(tipo: TipoDeOperacao, com_pele: bool) -> (u8, u8) {
    match tipo {
        TipoDeOperacao::Furo => (0, 0),
        TipoDeOperacao::Rasgo | TipoDeOperacao::Rebaixo => (1, 0),
        TipoDeOperacao::Recorte => (2, 0),
        TipoDeOperacao::SoltarPele => (3, 1),
        TipoDeOperacao::Contorno => (3, if com_pele { 0 } else { 2 }),
    }
}

/// Ordena os furos de cada ferramenta pelo vizinho mais próximo, a partir do canto do zero da chapa.
/// O resto da ordem não muda: só se mexe dentro de cada corrida de furos da mesma ferramenta.
fn ordenar_furos_por_vizinho(ops: Vec<Operacao>) -> Vec<Operacao> {
    let mut saida = Vec::with_capacity(ops.len());
    let mut corrida: Vec<Operacao> = Vec::new();
    for op in ops {
        let mesma_corrida = corrida
            .first()
            .is_some_and(|f| f.ferramenta == op.ferramenta);
        if op.tipo == TipoDeOperacao::Furo && (corrida.is_empty() || mesma_corrida) {
            corrida.push(op);
        } else {
            saida.extend(vizinho_mais_proximo(std::mem::take(&mut corrida)));
            if op.tipo == TipoDeOperacao::Furo {
                corrida.push(op);
            } else {
                saida.push(op);
            }
        }
    }
    saida.extend(vizinho_mais_proximo(corrida));
    saida
}

/// Os furos na ordem do vizinho mais próximo, partindo do canto do zero (0, 0). Empate de distância:
/// o de menor x, e depois o de menor y (a ordem não depende da entrada).
fn vizinho_mais_proximo(mut pendentes: Vec<Operacao>) -> Vec<Operacao> {
    let mut ordem = Vec::with_capacity(pendentes.len());
    let mut atual = (0i64, 0i64);
    while !pendentes.is_empty() {
        let escolhido = pendentes
            .iter()
            .enumerate()
            .min_by_key(|(_, op)| {
                let (x, y) = centro_da_operacao(op);
                let (dx, dy) = (i128::from(x - atual.0), i128::from(y - atual.1));
                (dx * dx + dy * dy, x, y)
            })
            .map(|(i, _)| i);
        let Some(i) = escolhido else {
            break;
        };
        let op = pendentes.remove(i);
        atual = centro_da_operacao(&op);
        ordem.push(op);
    }
    ordem
}

/// O centro de um furo: o do arco (hélice), ou o ponto do primeiro rápido (o mergulho começa no
/// próprio centro).
fn centro_da_operacao(op: &Operacao) -> (i64, i64) {
    if let Some(Movimento::Arco { cx, cy, .. }) = op
        .movimentos
        .iter()
        .find(|m| matches!(m, Movimento::Arco { .. }))
    {
        return (*cx, *cy);
    }
    match op.movimentos.first() {
        Some(Movimento::Rapido { x, y, .. }) => (*x, *y),
        _ => (0, 0),
    }
}

/// Quanto a fresa passa da chapa, em micrômetros.
fn corte_passar(corte: &ConfigCorte) -> i64 {
    i64::from(corte.passar_da_chapa.um())
}

/// O primeiro movimento que tira a fresa da mesa (o centro fora de `0..tamanho`), em mm na chapa.
fn fora_da_mesa(ops: &[Operacao], mesa: &Mesa) -> Option<String> {
    ops.iter().find_map(|op| {
        let (x, y) = ponto_fora_da_mesa(op, mesa)?;
        Some(format!(
            "a fresa sai da mesa na peça {} ({} x {} mm): aumente o refilo, que é menor que o raio da fresa",
            op.peca,
            mm(x),
            mm(y)
        ))
    })
}

/// O primeiro ponto da operação fora da mesa, na chapa.
fn ponto_fora_da_mesa(op: &Operacao, mesa: &Mesa) -> Option<P> {
    // As coordenadas são da chapa, com o comprimento no x. Com o comprimento no eixo Y da mesa, o x
    // da chapa vai para o Y da mesa: os limites trocam (a conferência de caber usa o mesmo mapa).
    let (tx, ty) = match mesa.comprimento_da_chapa_em {
        EixoDaMesa::X => (
            i64::from(mesa.tamanho_x.um()),
            i64::from(mesa.tamanho_y.um()),
        ),
        EixoDaMesa::Y => (
            i64::from(mesa.tamanho_y.um()),
            i64::from(mesa.tamanho_x.um()),
        ),
    };
    op.movimentos
        .iter()
        .map(ponto_do_movimento)
        .find(|&(x, y)| x < 0 || y < 0 || x > tx || y > ty)
}

/// Onde o movimento acaba, visto de cima.
fn ponto_do_movimento(m: &Movimento) -> P {
    match *m {
        Movimento::Rapido { x, y, .. }
        | Movimento::Corte { x, y, .. }
        | Movimento::Arco { x, y, .. } => (x, y),
    }
}

/// Conferência final de uma chapa: nenhum movimento abaixo de `fundo` (µm), nenhum rápido abaixo
/// da altura segura, e nenhum arco que acaba onde começou (G2/G3 leria volta inteira). Um desvio é
/// erro interno: a trajetória não sai.
fn conferir(
    ops: &[Operacao],
    fundo: i64,
    altura_segura: i64,
    ferramentas: &[Ferramenta],
) -> Option<String> {
    for op in ops {
        let Some(entrada) = ferramentas
            .iter()
            .find(|f| f.posicao == op.ferramenta)
            .map(|f| f.avanco_de_entrada)
        else {
            return Some(format!(
                "ferramenta {} da peça {} fora do cadastro",
                op.ferramenta, op.peca
            ));
        };
        let mut anterior: Option<(i64, i64)> = None;
        let mut z_anterior: Option<i64> = None;
        for m in &op.movimentos {
            if let Movimento::Arco { x, y, .. } = *m
                && anterior == Some((x, y))
            {
                return Some(format!(
                    "arco que acaba onde começou (volta inteira) na peça {}",
                    op.peca
                ));
            }
            let (x, y) = match *m {
                Movimento::Rapido { x, y, .. }
                | Movimento::Corte { x, y, .. }
                | Movimento::Arco { x, y, .. } => (x, y),
            };
            anterior = Some((x, y));
            let z = match *m {
                Movimento::Rapido { z, .. } => {
                    if z < altura_segura {
                        return Some(format!(
                            "rápido abaixo da altura segura na peça {}",
                            op.peca
                        ));
                    }
                    z
                }
                Movimento::Corte { z, .. } | Movimento::Arco { z, .. } => z,
            };
            // Toda descida usa o avanço de entrada da ferramenta (R6): outro avanço é erro interno.
            if let Movimento::Corte { avanco, .. } | Movimento::Arco { avanco, .. } = *m
                && z_anterior.is_some_and(|za| z < za)
                && avanco > entrada
            {
                return Some(format!(
                    "descida a avanço {avanco} acima do de entrada da ferramenta ({entrada}) na peça {}",
                    op.peca
                ));
            }
            z_anterior = Some(z);
            if z < fundo {
                return Some(format!(
                    "movimento a {} mm, abaixo do fundo, na peça {}",
                    mm(z),
                    op.peca
                ));
            }
        }
    }
    None
}

/// O achado de um erro interno: a conferência final da trajetória achou um movimento que não podia
/// sair. Não é uma trava de cadastro nem de geometria (`FB021`): é um defeito do programa, e a
/// trajetória não sai (`IN001`).
fn achado_interno(indice: usize, motivo: &str) -> Verificacao {
    achado_da_trajetoria(
        "IN001",
        format!(
            "erro interno na chapa {}: {motivo}. A trajetória não sai; é defeito do programa, não do cadastro",
            indice + 1
        ),
    )
}

/// O achado (`FB020`) de um erro da trajetória.
fn achado_de(erro: &ErroTrajetoria) -> Verificacao {
    match erro {
        ErroTrajetoria::SemFerramenta {
            peca,
            operacao,
            motivo,
        } => achado_da_trajetoria("FB020", format!("peça {peca}, {operacao}: {motivo}")),
        ErroTrajetoria::Geometria { peca, motivo } => achado_da_trajetoria(
            "FB021",
            format!("peça {peca}: {motivo}. Para sair, use fresa menor ou alargue o desenho."),
        ),
    }
}

/// As fresas de contorno que servem à peça (diâmetro até o do nesting, comprimento para a
/// profundidade), na ordem do cadastro. Sem nenhuma, `FB020`.
fn fresas_de_contorno<'a>(
    ctx: &Ctx<'a>,
    prof: i64,
    peca: &str,
) -> Result<Vec<&'a Ferramenta>, ErroTrajetoria> {
    let fresas: Vec<&'a Ferramenta> = ctx
        .maquina
        .fresas_para(UsoDaFresa::Contorno)
        .filter(|f| {
            i64::from(f.diametro.um()) <= ctx.fresa_de_contorno_maxima
                && i64::from(f.comprimento_util.um()) >= prof
        })
        .collect();
    if fresas.is_empty() {
        return Err(ErroTrajetoria::SemFerramenta {
            peca: peca.to_owned(),
            operacao: "contorno".to_owned(),
            motivo: format!(
                "nenhuma fresa de contorno do cadastro serve (diâmetro até o do nesting, comprimento para {} mm)",
                mm(prof)
            ),
        });
    }
    Ok(fresas)
}

/// A primeira fresa, na ordem dada, com que `tentar` sai. Um erro de geometria passa para a próxima;
/// o último deles é o que vale se nenhuma sai (é o `FB021`). Erro de ferramenta para na hora.
fn primeira_fresa_que_serve<'a, T>(
    fresas: &[&'a Ferramenta],
    peca: &str,
    tentar: impl Fn(&'a Ferramenta) -> Result<T, ErroTrajetoria>,
) -> Result<T, ErroTrajetoria> {
    let mut ultimo = None;
    for &f in fresas {
        match tentar(f) {
            Ok(saida) => return Ok(saida),
            Err(erro @ ErroTrajetoria::Geometria { .. }) => ultimo = Some(erro),
            Err(erro) => return Err(erro),
        }
    }
    Err(ultimo.unwrap_or(ErroTrajetoria::SemFerramenta {
        peca: peca.to_owned(),
        operacao: "contorno".to_owned(),
        motivo: "nenhuma fresa de contorno do cadastro serve".to_owned(),
    }))
}

/// O recorte interno com a fresa `ferramenta`: a fresa tem de alcançar todo o miolo e o caminho não
/// pode se partir. `horario` é o sentido do caminho (o do miolo, oposto ao do contorno).
fn recorte_interno(
    ctx: &Ctx,
    ferramenta: &Ferramenta,
    interno: &[Ponto],
    peca: &str,
    prof: i64,
    horario: bool,
) -> Result<Operacao, ErroTrajetoria> {
    let geometria = |motivo: String| ErroTrajetoria::Geometria {
        peca: peca.to_owned(),
        motivo,
    };
    let raio = mm(i64::from(ferramenta.diametro.um())) / 2.0;
    let desenho = contorno::poligono(interno);
    varredura::conferir_abertura(&desenho, &desenho, raio).map_err(geometria)?;
    let caminho = contorno::caminho_conferido(&desenho, raio, false, horario).map_err(geometria)?;
    let caminho = if ctx.alivio_de_canto {
        contorno::com_alivio_de_canto(&caminho, raio, raio, interno)
    } else {
        caminho
    };
    Ok(contorno::operacao(
        ctx,
        TipoDeOperacao::Recorte,
        ferramenta,
        peca,
        &caminho,
        0,
        prof,
    ))
}

/// Os recortes da peça na chapa inteira, em mm (já recortados pelo contorno de corte).
fn recortes_da_peca(c: &Colocada) -> Vec<Vec<Ponto>> {
    c.desenhadas
        .iter()
        .filter(|d| d.camada == TipoDeCamada::Recorte)
        .filter_map(|d| area_no_quadro(c, d))
        .map(|pontos| pontos.into_iter().map(|p| na_chapa_mm(c, p)).collect())
        .collect()
}

/// O contorno da peça e os recortes internos. O contorno é o retângulo menos os recortes de borda
/// (booleana), deslocado um raio para fora. Cada recorte interno tem o próprio caminho, um raio
/// para dentro dele. Peça pequena com pele: a primeira volta para em `espessura - pele` (a pele
/// fica presa à chapa) e uma volta leve, até o fundo, a solta. Se a pele não é menor que a chapa,
/// a peça sai sem pele, e o motivo vem no segundo valor (`FB022`).
fn contorno_da_peca(
    ctx: &Ctx,
    c: &Colocada,
) -> Result<(Vec<Operacao>, Option<String>), ErroTrajetoria> {
    let prof = ctx.espessura + ctx.passar();
    let pele = i64::from(ctx.corte.pele.um());
    let peca = c.peca.numero.clone();
    let fresas = fresas_de_contorno(ctx, prof, &peca)?;
    let horario_externo = ctx.corte.sentido == SentidoDoCorte::Concordante;
    let geometria = |motivo: String| ErroTrajetoria::Geometria {
        peca: peca.clone(),
        motivo,
    };

    let retangulo = contorno::retangulo_da_peca(c);
    let (de_borda, internos): (Vec<_>, Vec<_>) = recortes_da_peca(c)
        .into_iter()
        .partition(|r| recorte::toca_a_borda(r, &retangulo));
    // O contorno inteiro usa uma fresa só: a primeira que faz todos os entalhes de borda dele (R5). O
    // que a fresa não alcança é medido na linha da peça, não no entalhe (R1), e só passa se é canto
    // aceito pela classificação da varredura.
    let linha = recorte::contorno_menos_recortes(&retangulo, &de_borda).map_err(geometria)?;
    let ferramenta = primeira_fresa_que_serve(&fresas, &peca, |f| {
        let raio_f = mm(i64::from(f.diametro.um())) / 2.0;
        varredura::conferir_fecho(&linha, raio_f).map_err(geometria)?;
        Ok(f)
    })?;
    let raio = mm(i64::from(ferramenta.diametro.um())) / 2.0;
    let area_cm2 = linha.area().abs() / 100.0;
    let laco =
        contorno::caminho_conferido(&linha, raio, true, horario_externo).map_err(geometria)?;
    let laco = if ctx.alivio_de_canto {
        let vertices: Vec<Ponto> = linha.vertex_data.iter().map(|v| (v.x, v.y)).collect();
        let reais = varredura::fora_da_borda(&vertices, &retangulo);
        contorno::com_alivio_de_canto(&laco, raio, raio, &reais)
    } else {
        laco
    };

    let pequena =
        ctx.corte.area_da_peca_pequena > 0 && area_cm2 < f64::from(ctx.corte.area_da_peca_pequena);
    let espessura = ctx.espessura;
    let (mut ops, sem_pele) = if pequena && pele == 0 {
        (
            vec![contorno::operacao(
                ctx,
                TipoDeOperacao::Contorno,
                ferramenta,
                &peca,
                &laco,
                0,
                prof,
            )],
            Some("sem pele".to_owned()),
        )
    } else if pequena && pele >= espessura {
        (
            vec![contorno::operacao(
                ctx,
                TipoDeOperacao::Contorno,
                ferramenta,
                &peca,
                &laco,
                0,
                prof,
            )],
            Some(format!(
                "com pele de {} mm, que não é menor que a chapa de {} mm (sai sem pele)",
                mm(pele),
                mm(espessura)
            )),
        )
    } else if pequena && pele > 0 {
        (
            vec![
                contorno::operacao(
                    ctx,
                    TipoDeOperacao::Contorno,
                    ferramenta,
                    &peca,
                    &laco,
                    0,
                    espessura - pele,
                ),
                contorno::operacao(
                    ctx,
                    TipoDeOperacao::SoltarPele,
                    ferramenta,
                    &peca,
                    &laco,
                    espessura - pele,
                    prof,
                ),
            ],
            None,
        )
    } else {
        (
            vec![contorno::operacao(
                ctx,
                TipoDeOperacao::Contorno,
                ferramenta,
                &peca,
                &laco,
                0,
                prof,
            )],
            None,
        )
    };
    for interno in &internos {
        let area_miolo_cm2 = contorno::poligono(interno).area().abs() / 100.0;
        if ctx.corte.area_da_peca_pequena > 0
            && area_miolo_cm2 < f64::from(ctx.corte.area_da_peca_pequena)
        {
            // Miolo pequeno: a varredura tira o miolo inteiro, para não sobrar peça solta. Tenta as
            // fresas de contorno em ordem, como o rebaixo (R5).
            ops.push(primeira_fresa_que_serve(&fresas, &peca, |f| {
                varredura::operacao(
                    ctx,
                    f,
                    Varredura {
                        tipo: TipoDeOperacao::Recorte,
                        peca: &peca,
                        area: interno,
                        retangulo: &retangulo,
                        prof,
                        horario: !horario_externo,
                    },
                )
            })?);
            continue;
        }
        ops.push(primeira_fresa_que_serve(&fresas, &peca, |f| {
            recorte_interno(ctx, f, interno, &peca, prof, !horario_externo)
        })?);
    }
    Ok((ops, sem_pele))
}

/// Como a peça sai da chapa, em micrômetros da chapa: o contorno (o retângulo menos os recortes de borda) e
/// os recortes de dentro. É a mesma linha que [`contorno_da_peca`] desloca. Se a linha não se monta (a peça
/// tem `FB021`), o contorno é o retângulo, e todos os recortes vêm à parte, para se ver onde está o problema.
pub(crate) fn linhas_da_peca(c: &Colocada) -> (Vec<P>, Vec<Vec<P>>) {
    let em_um = |pontos: &[Ponto]| pontos.iter().copied().map(contorno::ponto_um).collect();
    let retangulo = contorno::retangulo_da_peca(c);
    let recortes = recortes_da_peca(c);
    let (de_borda, internos): (Vec<_>, Vec<_>) = recortes
        .iter()
        .cloned()
        .partition(|r| recorte::toca_a_borda(r, &retangulo));
    match recorte::contorno_menos_recortes(&retangulo, &de_borda) {
        Ok(linha) => {
            let pontos: Vec<Ponto> = linha.vertex_data.iter().map(|v| (v.x, v.y)).collect();
            (em_um(&pontos), internos.iter().map(|r| em_um(r)).collect())
        }
        Err(_) => (
            em_um(&retangulo),
            recortes.iter().map(|r| em_um(r)).collect(),
        ),
    }
}

/// Ponto do quadro da peça (µm) levado à chapa inteira, em mm.
fn na_chapa_mm(c: &Colocada, p: P) -> Ponto {
    let (x, y) = c.na_chapa_de_quadro(p);
    (mm(x), mm(y))
}

/// A área de um rasgo, rebaixo ou recorte no quadro da peça (µm), já recortada pelo contorno de
/// corte. O rasgo de serra vem como o eixo recortado: a área volta a ser o retângulo da fresa,
/// recortado do mesmo jeito. Furo não tem área (`None`).
fn area_no_quadro(c: &Colocada, d: &Desenhada) -> Option<Vec<P>> {
    match &d.forma {
        Forma::Poligono(pontos) => Some(pontos.clone()),
        Forma::Linha { a, b, .. } => {
            let largura = um(d.variaveis.largura?);
            recortar_poligono(&c.quadro, &retangulo_do_rasgo(*a, *b, largura))
        }
        Forma::Circulo { .. } => None,
    }
}

/// As fresas do uso que cabem numa área (rasgo ou rebaixo), na ordem do cadastro: diâmetro até
/// `largura` (mm) e comprimento para a profundidade. Numa área `aberta` na borda a fresa entra por fora
/// da peça, então a largura não limita: quem decide é a conferência da área que ela alcança. Sem fresa do uso, `FB020`; se todas são mais
/// largas que a área, `FB021`; se nenhuma tem comprimento, `FB020`.
fn fresas_de_area<'a>(
    ctx: &Ctx<'a>,
    uso: UsoDaFresa,
    largura: f64,
    aberta: bool,
    prof: i64,
    peca: &str,
    nome: &str,
) -> Result<Vec<&'a Ferramenta>, ErroTrajetoria> {
    let fresas: Vec<&Ferramenta> = ctx.maquina.fresas_para(uso).collect();
    if fresas.is_empty() {
        // Se a fresa serviria e só falta marcar o uso, a mensagem diz qual é (R7).
        let sem_uso = ctx.maquina.ferramentas.iter().find(|f| {
            f.tipo == crate::maquina::TipoFerramenta::Fresa
                && !f.usos.contains(&uso)
                && mm(i64::from(f.diametro.um())) <= largura + varredura::TOLERANCIA_MM
                && i64::from(f.comprimento_util.um()) >= prof
        });
        let dica = sem_uso.map_or(String::new(), |f| {
            format!(
                "; a fresa {} (posição {}) serve: basta marcar o uso {nome} nela",
                f.nome, f.posicao
            )
        });
        return Err(ErroTrajetoria::SemFerramenta {
            peca: peca.to_owned(),
            operacao: nome.to_owned(),
            motivo: format!(
                "nenhuma fresa do uso {nome} serve ao {nome} de {} mm de largura e {} mm de profundidade{dica}",
                largura,
                mm(prof)
            ),
        });
    }
    let cabem: Vec<&Ferramenta> = fresas
        .into_iter()
        .filter(|f| aberta || mm(i64::from(f.diametro.um())) <= largura + varredura::TOLERANCIA_MM)
        .collect();
    if cabem.is_empty() {
        return Err(ErroTrajetoria::Geometria {
            peca: peca.to_owned(),
            motivo: format!(
                "nenhuma fresa cabe no {nome} de {:.3} mm: todas são mais largas",
                largura
            ),
        });
    }
    let servem: Vec<&Ferramenta> = cabem
        .into_iter()
        .filter(|f| i64::from(f.comprimento_util.um()) >= prof)
        .collect();
    if servem.is_empty() {
        return Err(ErroTrajetoria::SemFerramenta {
            peca: peca.to_owned(),
            operacao: nome.to_owned(),
            motivo: format!(
                "nenhuma fresa do {nome} tem comprimento para {} mm",
                mm(prof)
            ),
        });
    }
    Ok(servem)
}

/// Varredura de um rasgo ou rebaixo: a primeira fresa do uso (ver [`fresas_de_area`]) que a
/// varredura alcança a área. Se nenhuma alcança, o `FB021` da última tentativa.
#[allow(clippy::too_many_arguments)]
fn varrer_area(
    ctx: &Ctx,
    uso: UsoDaFresa,
    largura: f64,
    prof: i64,
    peca: &str,
    nome: &str,
    tipo: TipoDeOperacao,
    area: &[Ponto],
    retangulo: &[Ponto],
    horario: bool,
) -> Result<Operacao, ErroTrajetoria> {
    let mut ultimo = None;
    // O rasgo reto tem de caber na largura dele mesmo aberto na ponta.
    let aberta = uso == UsoDaFresa::Rebaixo && recorte::toca_a_borda(area, retangulo);
    for fresa in fresas_de_area(ctx, uso, largura, aberta, prof, peca, nome)? {
        let v = Varredura {
            tipo,
            peca,
            area,
            retangulo,
            prof,
            horario,
        };
        match varredura::operacao(ctx, fresa, v) {
            Ok(op) => return Ok(op),
            Err(erro @ ErroTrajetoria::Geometria { .. }) => ultimo = Some(erro),
            Err(erro) => return Err(erro),
        }
    }
    Err(ultimo.unwrap_or_else(|| ErroTrajetoria::SemFerramenta {
        peca: peca.to_owned(),
        operacao: nome.to_owned(),
        motivo: "nenhuma fresa do uso alcança a área".to_owned(),
    }))
}

/// Os rasgos e rebaixos da face principal de uma peça, na ordem da peça, como o DXF os desenha
/// (recortados pelo contorno de corte). Os de outras faces ficam para a virada da chapa (outro PR).
fn rebaixos_e_rasgos_da_peca(ctx: &Ctx, c: &Colocada) -> Result<Vec<Operacao>, ErroTrajetoria> {
    let peca = c.peca.numero.clone();
    let retangulo = contorno::retangulo_da_peca(c);
    let horario = ctx.corte.sentido != SentidoDoCorte::Concordante;
    let mut ops = Vec::new();
    for d in &c.desenhadas {
        if !matches!(d.camada, TipoDeCamada::Rasgo | TipoDeCamada::Rebaixo) {
            continue;
        }
        // Sem profundidade ou área, o DXF não os teria desenhado: `planejar` sempre as põe.
        let Some(prof) = d.variaveis.profundidade.map(|m| i64::from(m.um())) else {
            continue;
        };
        let Some(area_do_quadro) = area_no_quadro(c, d) else {
            continue;
        };
        let area: Vec<Ponto> = area_do_quadro.iter().map(|&p| na_chapa_mm(c, p)).collect();
        if d.camada == TipoDeCamada::Rasgo {
            let Some(largura) = d.variaveis.largura else {
                continue;
            };
            ops.push(varrer_area(
                ctx,
                UsoDaFresa::Rasgo,
                mm(i64::from(largura.um())),
                prof,
                &peca,
                "rasgo",
                TipoDeOperacao::Rasgo,
                &area,
                &retangulo,
                horario,
            )?);
        } else {
            ops.push(varrer_area(
                ctx,
                UsoDaFresa::Rebaixo,
                menor_lado(&area),
                prof,
                &peca,
                "rebaixo",
                TipoDeOperacao::Rebaixo,
                &area,
                &retangulo,
                horario,
            )?);
        }
    }
    Ok(ops)
}

/// O menor lado da caixa de uma área (mm): a fresa do rebaixo tem de caber nele.
fn menor_lado(area: &[Ponto]) -> f64 {
    let (x0, y0, x1, y1) = area.iter().fold(
        (f64::MAX, f64::MAX, f64::MIN, f64::MIN),
        |(a, b, c, d), &(x, y)| (a.min(x), b.min(y), c.max(x), d.max(y)),
    );
    (x1 - x0).min(y1 - y0)
}

/// Quantos furos escareados a face principal da peça tem, como o DXF os desenha. A trajetória os
/// faz retos (o escareado é de bancada), e o `FB024` avisa uma vez por peça.
fn escareados_da_peca(c: &Colocada) -> usize {
    c.desenhadas
        .iter()
        .filter(|d| d.camada == TipoDeCamada::FuroEscareado)
        .count()
}

/// Os furos da face principal de uma peça, na ordem da peça, como o DXF os desenha.
fn furos_da_peca(ctx: &Ctx, c: &Colocada) -> Result<Vec<Operacao>, ErroTrajetoria> {
    let mut ops = Vec::new();
    for d in &c.desenhadas {
        let Forma::Circulo { centro, diametro } = &d.forma else {
            continue;
        };
        // Sem profundidade, o DXF não teria o furo: `planejar` sempre a põe.
        let Some(profundidade) = d.variaveis.profundidade else {
            continue;
        };
        // Passante desce até a espessura mais o passar da chapa; o resto, até a profundidade.
        let prof = if d.variaveis.passante == Some(true) {
            ctx.espessura + ctx.passar()
        } else {
            i64::from(profundidade.um())
        };
        ops.push(furo::operacao(
            ctx,
            &c.peca.numero,
            c.na_chapa_de_quadro(*centro),
            *diametro,
            prof,
        )?);
    }
    Ok(ops)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn erro_interno_da_conferencia_e_in001_e_nao_fb021() {
        let fora = Operacao {
            tipo: TipoDeOperacao::Contorno,
            ferramenta: 1,
            peca: "A".to_owned(),
            movimentos: vec![Movimento::Corte {
                x: 0,
                y: 0,
                z: -30_000,
                avanco: 1_000,
            }],
        };
        let motivo = conferir(&[fora], -18_500, 10_000, &[fresa_de_descida(1, 3_000)])
            .expect("o movimento fundo passa do fundo");
        let achado = achado_interno(0, &motivo);
        assert_eq!(achado.codigo, "IN001");
        assert_eq!(achado.nivel, Nivel::Erro);
        assert_eq!(achado.bloqueia, crate::verificacao::Saidas::SO_GCODE);
        assert!(achado.mensagem.contains("chapa 1"), "{}", achado.mensagem);
    }

    #[test]
    fn arco_que_acaba_onde_comeca_e_erro_interno() {
        // Um arco de fim igual ao início é volta inteira para G2/G3: a conferência não deixa sair.
        let volta = Operacao {
            tipo: TipoDeOperacao::Contorno,
            ferramenta: 1,
            peca: "A".to_owned(),
            movimentos: vec![
                Movimento::Rapido {
                    x: 0,
                    y: 0,
                    z: 10_000,
                },
                Movimento::Corte {
                    x: 0,
                    y: 0,
                    z: 0,
                    avanco: 3_000,
                },
                Movimento::Arco {
                    x: 0,
                    y: 0,
                    z: -1_000,
                    cx: 5_000,
                    cy: 0,
                    horario: false,
                    avanco: 6_000,
                },
            ],
        };
        let motivo = conferir(&[volta], -18_500, 10_000, &[fresa_de_descida(1, 3_000)])
            .expect("volta inteira");
        assert!(motivo.contains("volta inteira"), "{motivo}");
    }

    fn furo_em(x: i64, y: i64) -> Operacao {
        Operacao {
            tipo: TipoDeOperacao::Furo,
            ferramenta: 2,
            peca: "A".to_owned(),
            movimentos: vec![Movimento::Rapido { x, y, z: 10_000 }],
        }
    }

    fn centros(ops: &[Operacao]) -> Vec<(i64, i64)> {
        ops.iter().map(centro_da_operacao).collect()
    }

    #[test]
    fn furos_seguem_o_vizinho_mais_proximo_a_partir_do_zero() {
        let ops = vec![furo_em(900, 0), furo_em(100, 0), furo_em(120, 0)];
        assert_eq!(
            centros(&vizinho_mais_proximo(ops)),
            vec![(100, 0), (120, 0), (900, 0)]
        );
    }

    #[test]
    fn empate_de_distancia_vai_pelo_menor_x_e_depois_pelo_menor_y() {
        // (0, 100) e (100, 0) estão à mesma distância do zero: o de menor x vem primeiro.
        let ops = vec![furo_em(100, 0), furo_em(0, 100)];
        assert_eq!(
            centros(&vizinho_mais_proximo(ops)),
            vec![(0, 100), (100, 0)]
        );
        // Mesmo x: o de menor y.
        let ops = vec![furo_em(50, 80), furo_em(50, 20)];
        assert_eq!(
            centros(&vizinho_mais_proximo(ops)),
            vec![(50, 20), (50, 80)]
        );
    }

    #[test]
    fn so_se_mexe_dentro_da_corrida_de_furos_da_mesma_ferramenta() {
        let mut rasgo = furo_em(900, 0);
        rasgo.tipo = TipoDeOperacao::Rasgo;
        let outra = Operacao {
            ferramenta: 3,
            ..furo_em(10, 0)
        };
        let ops = vec![furo_em(500, 0), furo_em(100, 0), rasgo, outra];
        let ordenadas = ordenar_furos_por_vizinho(ops);
        assert_eq!(
            centros(&ordenadas),
            vec![(100, 0), (500, 0), (900, 0), (10, 0)]
        );
        assert_eq!(ordenadas[2].tipo, TipoDeOperacao::Rasgo);
    }

    /// Uma fresa de contorno do cadastro, com o avanço de descida `entrada` e o de corte de 6000.
    fn fresa_de_descida(posicao: u32, entrada: u32) -> Ferramenta {
        Ferramenta {
            posicao,
            nome: "Fresa de teste".to_owned(),
            tipo: crate::maquina::TipoFerramenta::Fresa,
            diametro: Medida::de_um(6_000),
            comprimento_util: Medida::de_um(20_000),
            profundidade_por_passada: Medida::de_um(5_000),
            avanco_de_entrada: entrada,
            avanco_de_corte: 6_000,
            rotacao: 18_000,
            usos: vec![UsoDaFresa::Contorno],
        }
    }

    #[test]
    fn conferencia_final_recusa_descida_a_avanco_de_corte_numa_trajetoria_adulterada() {
        // R6: a conferência final confere que toda descida usa o avanço de entrada da ferramenta. Uma
        // trajetória pronta, com uma descida adulterada para o avanço de corte, não sai (IN001). A mesma
        // sem a adulteração sai.
        let ferramentas = [fresa_de_descida(1, 3_000)];
        let mut op = Operacao {
            tipo: TipoDeOperacao::Contorno,
            ferramenta: 1,
            peca: "A".to_owned(),
            movimentos: vec![
                Movimento::Rapido {
                    x: 0,
                    y: 0,
                    z: 10_000,
                },
                Movimento::Corte {
                    x: 0,
                    y: 0,
                    z: 0,
                    avanco: 3_000,
                },
                Movimento::Corte {
                    x: 5_000,
                    y: 0,
                    z: -1_000,
                    avanco: 3_000,
                },
            ],
        };
        assert_eq!(
            conferir(std::slice::from_ref(&op), -18_500, 10_000, &ferramentas),
            None
        );
        op.movimentos[2] = Movimento::Corte {
            x: 5_000,
            y: 0,
            z: -1_000,
            avanco: 6_000,
        };
        let motivo = conferir(std::slice::from_ref(&op), -18_500, 10_000, &ferramentas)
            .expect("a descida a avanço de corte tem de ser recusada");
        assert!(motivo.contains("avanço"), "{motivo}");
        assert_eq!(achado_interno(0, &motivo).codigo, "IN001");
    }
}
