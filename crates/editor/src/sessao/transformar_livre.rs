//! Mover no modo de edição (2D, parte C): pega o que está escolhido (ou o que está sob o cursor), marca a partida e a
//! chegada, e move pela translação. A distância pode ser digitada, e cada movimento vira um passo de desfazer.
//! Só existe dentro do modo.

use std::collections::BTreeSet;
use std::sync::Arc;

use modelo_livre::grupos::normalizar_escolha;
use modelo_livre::transformar::{
    Copiado, ErroTransformar, OpcoesDaCopia, Previa, copiar_com, transformar,
};
use modelo_livre::{AlvoRef, AlvosLivres, DMat4, DVec3};
use vista3d::matematica::V3;

use super::Ferramenta;
use super::Sessao;
use super::desenho_livre::{MESMO_PONTO_M, PRAZO_DA_ACAO, PlanoDoClique};
use super::edicao_livre::Pecas;
use super::grupos_livres::{
    expandir_para_operar, inteiros_na_escolha, peca_bloqueada_dentro, sem_repetir,
};
use super::puxar_livre::COR_DA_PREVIA;
use crate::escolha::{self, Escolha};
use crate::fita::EixoMundo;
use crate::inferencia::{self, AlvoDaCaptura, Captura};
use crate::medida::formatar_mm;
use crate::plano_de_desenho::{EIXOS_DO_OBJETO, direcao_da_medida, ponto_do_desenho};

const NOME_DO_PASSO: &str = "Mover";
const NOME_DO_PASSO_DA_COPIA: &str = "Copiar";
const SEM_DIRECAO: &str = "Aponte a direção antes de digitar a distância.";
const DISTANCIA_ZERO: &str = "A distância é zero: nada foi movido.";
pub(crate) const COPIA_NO_MESMO_LUGAR: &str = "A cópia ficaria em cima do original.";
const COPIA_REPETIDA: &str = "Já existe um desenho igual nesse lugar. Nada foi copiado.";
const PONTO_NAO_SE_COPIA: &str =
    "Um ponto só não se copia: escolha uma face, uma aresta ou a peça inteira.";

/// O que o Mover guarda entre um clique e outro.
#[derive(Debug, Default)]
pub(crate) struct EstadoDeTransformar {
    /// Sem nada escolhido e antes do primeiro clique: o que o clique pegaria (o círculo vem inteiro; uma face curva, a superfície inteira).
    pub(crate) sob_o_cursor: BTreeSet<AlvoRef>,
    pub(crate) pegada: Option<Box<PegadaDeTransformar>>,
    /// A geometria em que o estado vale: malha nova larga tudo.
    pub(crate) alvos: Option<Arc<AlvosLivres>>,
    /// Com a cópia ligada (Ctrl apertado e solto sozinho), o destino cria uma cópia em vez de mover. Cai com o resto
    /// do estado em toda troca por `Default`, inclusive ao gravar.
    pub(crate) copia: bool,
}

#[derive(Debug)]
pub(crate) struct PegadaDeTransformar {
    pub(crate) alvos: Vec<AlvoRef>,
    /// Veio do cursor, e não da escolha: some ao gravar ou largar.
    pub(crate) temporaria: bool,
    pub(crate) partida: DVec3,    // metros, no objeto
    pub(crate) partida_mundo: V3, // mm, no mundo
    /// O que o primeiro clique capturou (o plano do segundo ponto do Girar depende disso).
    pub(crate) alvo: AlvoDaCaptura,
    /// O plano do primeiro clique, sem a trava: o do giro (os outros não o leem).
    pub(crate) plano: PlanoDoClique,
    /// O segundo ponto (metros, no objeto): a direção inicial do Girar, a referência da Escala.
    pub(crate) segundo: Option<DVec3>,
    pub(crate) previa: Previa, // calculada uma vez, no primeiro clique
    pub(crate) previa_da_copia: Previa, // idem: o que aparece com a cópia ligada
}

/// O que uma ação diz: o nome do passo de desfazer e as frases do rodapé.
pub(crate) struct FrasesDaAcao {
    pub(crate) nome: &'static str,
    /// Nada andou.
    pub(crate) nada: &'static str,
    /// No lugar da frase de `Entorta`, que fala em mover.
    pub(crate) entorta: Option<&'static str>,
    pub(crate) feito: String,
    pub(crate) copiado: String,
}

/// O deslocamento do cursor, em metros do objeto. Já vem com a trava (a captura é projetada no eixo), e nasce no objeto:
/// a captura já fez a conta da cota e da transformação, então basta a diferença de dois pontos do objeto.
pub(crate) fn delta_do_cursor(partida: DVec3, captura: &Captura) -> DVec3 {
    ponto_do_desenho(Some(partida), captura) - partida
}

/// O deslocamento da caixa, em metros do objeto, com o sinal da medida. `None`: não há direção. Com trava, vale o eixo
/// do objeto no sentido em que o cursor está na tela; sem trava, a direção da partida até a captura.
fn delta_digitado(
    pecas: &Pecas,
    pegada: &PegadaDeTransformar,
    trava: Option<EixoMundo>,
    captura: Option<&Captura>,
    cursor: Option<(f64, f64)>,
    mm: f64,
) -> Option<DVec3> {
    let direcao = match trava {
        Some(eixo) => {
            let d_mundo = inferencia::direcao_do_eixo(&pecas.transformacao, eixo);
            let sentido = super::edicao_livre::sentido_do_eixo_na_tela(
                pecas,
                pegada.partida_mundo,
                d_mundo,
                cursor?,
            )?;
            let i = match eixo {
                EixoMundo::X => 0,
                EixoMundo::Y => 1,
                EixoMundo::Z => 2,
            };
            EIXOS_DO_OBJETO[i] * sentido
        }
        None => {
            let v = captura?.ponto_objeto - pegada.partida;
            if v.length() < MESMO_PONTO_M {
                return None;
            }
            direcao_da_medida(v)?
        }
    };
    Some(direcao * (mm / 1000.0))
}

/// A frase do que foi feito, com quantas faces deixaram de ser planas e viraram triângulos.
fn com_as_dobras(feito: &str, dobradas: usize) -> String {
    let texto = feito.trim_end_matches('.');
    match dobradas {
        0 => feito.to_owned(),
        1 => format!("{texto} (1 face dobrada)."),
        n => format!("{texto} ({n} faces dobradas)."),
    }
}

/// O passo e o que o Ctrl faz a seguir: copiar, ou voltar ao `verbo` da ferramenta com a cópia ligada.
pub(crate) fn com_o_ctrl(texto: &str, copia: bool, verbo: &str) -> String {
    let ctrl = if copia { verbo } else { "copiar" };
    format!("{texto} Ctrl: {ctrl}.")
}

/// As linhas da prévia, no mundo (mm): `leva` move só as pontas marcadas. Com a cópia, o original não estica: só
/// aparece o que vai ser copiado.
pub(crate) fn linhas_da_previa(
    t: &modelo::Transformacao,
    pegada: &PegadaDeTransformar,
    copia: bool,
    leva: impl Fn(DVec3) -> DVec3,
) -> Vec<vista3d::Linha3d> {
    let previa = if copia {
        &pegada.previa_da_copia
    } else {
        &pegada.previa
    };
    previa
        .segmentos
        .iter()
        .map(|([a, b], [anda_a, anda_b])| {
            linha_no_mundo(
                t,
                if *anda_a { leva(*a) } else { *a },
                if *anda_b { leva(*b) } else { *b },
            )
        })
        .collect()
}

/// Uma linha da prévia, de dois pontos do objeto (metros).
pub(crate) fn linha_no_mundo(t: &modelo::Transformacao, a: DVec3, b: DVec3) -> vista3d::Linha3d {
    vista3d::Linha3d {
        a: inferencia::mundo_de_metros(t, a),
        b: inferencia::mundo_de_metros(t, b),
        cor: COR_DA_PREVIA,
    }
}

/// O que o Mover pegaria sob o cursor sem escolha: a mesma conta do clique do Selecionar, com a superfície da face
/// ou o círculo inteiro (`alvos_do_clique`). Fora de alvo, vazio.
pub(crate) fn sob_o_cursor(
    pecas: &Pecas,
    regra: escolha::RegraDeGrupo,
    pos: (f64, f64),
) -> BTreeSet<AlvoRef> {
    match escolha::escolher_com_regra(&pecas.contexto(), regra, pos).0 {
        Escolha::Alvo(alvo @ AlvoRef::Grupo(_)) => BTreeSet::from([alvo]),
        Escolha::Alvo(alvo) => super::desenho_livre::alvos_do_clique(&pecas.alvos, alvo)
            .into_iter()
            .collect(),
        Escolha::Outro(_) | Escolha::Nada | Escolha::Fora(_) | Escolha::Tampa => BTreeSet::new(),
    }
}

impl Sessao {
    /// O que o Mover pega no próximo clique e mostra destacado: a pegada temporária, ou o que está sob o cursor antes
    /// do primeiro clique. Com a escolha, vazio (a escolha já está destacada).
    pub fn pegos_para_mover(&self) -> BTreeSet<AlvoRef> {
        let Some(e) = self.edicao_livre.as_ref() else {
            return BTreeSet::new();
        };
        match e.transformar.pegada.as_deref() {
            Some(pegada) if pegada.temporaria => pegada.alvos.iter().copied().collect(),
            Some(_) => BTreeSet::new(),
            None if e.escolhidos.is_empty() => e.transformar.sob_o_cursor.clone(),
            None => BTreeSet::new(),
        }
    }

    /// Se a cópia está ligada no Mover, no Girar ou na Escala (o Ctrl apertado e solto sozinho liga e desliga).
    pub fn copia_ligada(&self) -> bool {
        self.edicao_livre
            .as_ref()
            .is_some_and(|e| e.transformar.copia)
    }

    /// Liga ou desliga a cópia. Só faz algo no modo, com Mover, Girar ou Escala; vale antes e depois do primeiro clique.
    pub fn alternar_copia_livre(&mut self) {
        if !self.ferramenta.e_de_transformacao() {
            return;
        }
        let Some(e) = self.edicao_livre.as_mut() else {
            return;
        };
        e.transformar.copia = !e.transformar.copia;
        self.mensagem.clear();
        self.atualizar_previa_da_transformacao();
    }

    /// A prévia da ferramenta ativa (Mover, Girar ou Escala).
    pub(crate) fn atualizar_previa_da_transformacao(&mut self) {
        match self.ferramenta {
            Ferramenta::Girar => self.atualizar_previa_do_girar(),
            Ferramenta::Escala => self.atualizar_previa_da_escala(),
            _ => self.atualizar_previa_do_mover(),
        }
    }

    /// O rodapé da ferramenta ativa (Mover, Girar ou Escala).
    pub(crate) fn texto_do_passo_da_transformacao(&self) -> String {
        match self.ferramenta {
            Ferramenta::Girar => self.texto_do_passo_do_girar(),
            Ferramenta::Escala => self.texto_do_passo_da_escala(),
            _ => self.texto_do_passo_do_mover(),
        }
    }

    /// A frase de distância zero: com a cópia ligada, a cópia cairia em cima do original.
    fn frase_da_distancia_zero(&self) -> &'static str {
        if self.copia_ligada() {
            COPIA_NO_MESMO_LUGAR
        } else {
            DISTANCIA_ZERO
        }
    }

    /// Um clique com Mover: a captura é a do cursor.
    pub(crate) fn clicar_mover(&mut self, pos: (f64, f64)) {
        self.garantir_captura();
        let captura = self.edicao_livre.as_ref().and_then(|e| e.captura);
        self.clicar_mover_com(pos, captura);
    }

    /// O clique do Mover com a captura dada (a do cursor, ou a do aperto de um arrasto). Sem pegada, pega o escolhido
    /// ou o que está sob o cursor e marca a partida. Com pegada, o clique é o destino e grava.
    pub(crate) fn clicar_mover_com(&mut self, pos: (f64, f64), captura: Option<Captura>) {
        if self.mover_tem_pegada() {
            // Com a partida marcada, o clique é o destino. Sem captura, não faz nada (como a Linha); o clique usa o
            // cursor mesmo com número na caixa.
            let Some(captura) = captura else {
                return;
            };
            let Some(partida) = self
                .edicao_livre
                .as_ref()
                .and_then(|e| e.transformar.pegada.as_deref())
                .map(|p| p.partida)
            else {
                return;
            };
            self.gravar_mover(delta_do_cursor(partida, &captura));
            return;
        }
        if !self.pegar_o_alvo(pos, captura) {
            return;
        }
        if let Some(e) = self.edicao_livre.as_mut() {
            e.inferencia.ponto_inicial = e.transformar.pegada.as_deref().map(|p| p.partida_mundo);
        }
        self.atualizar_previa_do_mover();
    }

    /// O primeiro clique do Mover, do Girar e da Escala: pega o que está escolhido, ou o que está sob o
    /// cursor, e guarda o ponto (a partida). `false` se nada foi pego. Quem chama põe a `ponto_inicial`, se quiser.
    pub(crate) fn pegar_o_alvo(&mut self, pos: (f64, f64), captura: Option<Captura>) -> bool {
        let regra = self.regra_de_grupo();
        let Some(pecas) = self.pecas_da_edicao() else {
            return false;
        };
        let Some(e) = self.edicao_livre.as_ref() else {
            return false;
        };
        let (alvos, temporaria): (Vec<AlvoRef>, bool) = if e.escolhidos.is_empty() {
            (sob_o_cursor(&pecas, regra, pos).into_iter().collect(), true)
        } else {
            (e.escolhidos.iter().copied().collect(), false)
        };
        if alvos.is_empty() {
            // Com grupo aberto, o cursor fora dele não pega nada: a frase manda fechar antes (G4a).
            if self.grupo_em_edicao().is_some()
                && matches!(
                    escolha::escolher_com_regra(&pecas.contexto(), regra, pos).0,
                    Escolha::Fora(_)
                )
            {
                self.mensagem =
                    "Isso está fora do grupo aberto. Para sair dele, feche o grupo.".to_owned();
                return false;
            }
            let verbo = match self.ferramenta {
                Ferramenta::Girar => "girar",
                Ferramenta::Escala => "escalar",
                _ => "mover",
            };
            self.mensagem =
                format!("Clique em cima do que quer {verbo}, ou escolha antes com Selecionar.");
            return false;
        }
        // Sem captura, o clique não faz nada (como a Linha).
        let Some(captura) = captura else {
            return false;
        };
        let Some(objeto) = self.editando_livre() else {
            return false;
        };
        // O modelo pronto da malha (um Arc): nunca se abre o modelo por movimento.
        let Some(malha) = self.malhas_livres.get(&objeto) else {
            return false;
        };
        let modelo = Arc::clone(&malha.modelo);
        let partida = ponto_do_desenho(None, &captura);
        let partida_mundo = captura.ponto;
        // A prévia desenha o que de fato anda: cada grupo da escolha vira as peças dele.
        let (expandidos, _) = expandir_para_operar(&modelo, &alvos);
        let previa = modelo_livre::transformar::previa(&modelo, &expandidos);
        let previa_da_copia = modelo_livre::transformar::previa_da_copia(&modelo, &expandidos);
        if let Some(e) = self.edicao_livre.as_mut() {
            e.transformar.pegada = Some(Box::new(PegadaDeTransformar {
                alvos,
                temporaria,
                partida,
                partida_mundo,
                alvo: captura.alvo,
                plano: super::girar_escala_livre::plano_do_giro(&pecas, pos, &captura),
                segundo: None,
                previa,
                previa_da_copia,
            }));
            e.transformar.sob_o_cursor.clear();
            e.caixa.limpar();
        }
        self.mensagem.clear();
        true
    }

    /// Grava o Mover de `delta` (metros do objeto) sobre os alvos da pegada, num passo "Mover". Recusado, a pegada e a
    /// caixa ficam e a mensagem diz por quê (a frase do erro, sem outra). Gravado, a partida, a caixa e a trava saem; a
    /// escolha fica como estava e a ferramenta segue ativa.
    fn gravar_mover(&mut self, delta: DVec3) -> bool {
        if delta.length() < MESMO_PONTO_M {
            self.mensagem = self.frase_da_distancia_zero().to_owned();
            return false;
        }
        let d = formatar_mm(delta.length() * 1000.0);
        self.gravar_matriz(
            DMat4::from_translation(delta),
            FrasesDaAcao {
                nome: NOME_DO_PASSO,
                nada: DISTANCIA_ZERO,
                entorta: None,
                feito: format!("Movido {d}."),
                copiado: format!("Copiado a {d}."),
            },
        )
    }

    /// Aplica `matriz` (metros do objeto) aos alvos da pegada, num passo; com a cópia ligada, copia, num passo "Copiar".
    /// Recusado ou sem mudança, a pegada, a caixa e a cópia ficam, e a mensagem diz por quê. Gravado, tudo volta ao
    /// começo (a trava, a caixa, a cópia), a escolha fica (ou passa a ser o que nasceu) e a ferramenta segue ativa.
    pub(crate) fn gravar_matriz(&mut self, matriz: DMat4, frases: FrasesDaAcao) -> bool {
        let Some(objeto) = self.editando_livre() else {
            return false;
        };
        let Some(alvos) = self
            .edicao_livre
            .as_ref()
            .and_then(|e| e.transformar.pegada.as_deref())
            .map(|p| p.alvos.clone())
        else {
            return false;
        };
        let copia = self.copia_ligada();
        if copia && alvos.iter().all(|a| matches!(a, AlvoRef::Vertice(_))) {
            self.mensagem = PONTO_NAO_SE_COPIA.to_owned();
            return false;
        }
        // Os grupos do usuário que a escolha leva inteiros: cada um se copia com o que há dentro (ver `copiar_com`).
        let escolha: BTreeSet<AlvoRef> = alvos.iter().copied().collect();
        // Com grupo aberto, a cópia não cria grupo novo: as peças copiadas ficam em P (G4a).
        let aberto = self.grupo_em_edicao();
        let inteiros: Vec<u32> = if aberto.is_some() {
            Vec::new()
        } else {
            self.malhas_livres
                .get(&objeto)
                .map(|m| inteiros_na_escolha(&m.alvos, &escolha))
                .unwrap_or_default()
        };
        // Os alvos que nasceram, na cópia; `None` quando não é cópia (a escolha fica como estava).
        let resultado = if copia {
            self.gravar_acao_livre(objeto, NOME_DO_PASSO_DA_COPIA, |m| {
                // Os grupos da escolha vão inteiros para a cópia (`copiar_com`); peça bloqueada dentro recusa antes.
                let (todos, do_grupo) = expandir_para_operar(m, &alvos);
                if peca_bloqueada_dentro(m, &do_grupo) {
                    return Err(ErroTransformar::PecaBloqueadaNoGrupo);
                }
                let grupos = sem_repetir(&do_grupo, &inteiros);
                let opcoes = OpcoesDaCopia {
                    grupos: &grupos,
                    ..Default::default()
                };
                copiar_com(m, &todos, matriz, opcoes, Some(PRAZO_DA_ACAO))
                    .map(|Copiado { mudou, alvos, .. }| ((Some(alvos), 0), mudou))
            })
        } else {
            self.gravar_acao_livre(objeto, frases.nome, |m| {
                // Um grupo da escolha vira as peças dele; peça bloqueada dentro recusa antes.
                let (todos, do_grupo) = expandir_para_operar(m, &alvos);
                if peca_bloqueada_dentro(m, &do_grupo) {
                    return Err(ErroTransformar::PecaBloqueadaNoGrupo.to_string());
                }
                transformar(m, &todos, matriz, Some(PRAZO_DA_ACAO))
                    .map(|r| ((None, r.dobradas), r.mudou))
                    .map_err(|erro| match (&erro, frases.entorta) {
                        (ErroTransformar::Entorta, Some(frase)) => frase.to_owned(),
                        _ => erro.to_string(),
                    })
            })
        };
        match resultado {
            Err(erro) => {
                self.mensagem = erro.to_string();
                false
            }
            Ok(None) => {
                self.mensagem = if copia { COPIA_REPETIDA } else { frases.nada }.to_owned();
                false
            }
            Ok(Some((nascidos, dobradas))) => {
                // Com a chave, a cópia que nasce vai para o grupo de cima (`Grupo(novo)`), como o clique faz.
                let nascidos = match (nascidos, self.malhas_livres.get(&objeto)) {
                    (Some(nascidos), Some(malha)) if self.clique_em_grupo => {
                        let nascidos: BTreeSet<AlvoRef> = nascidos.into_iter().collect();
                        Some(normalizar_escolha(&malha.alvos, aberto, &nascidos).1)
                    }
                    (nascidos, _) => nascidos.map(|v| v.into_iter().collect::<BTreeSet<AlvoRef>>()),
                };
                // A gravação já largou o estado pelo `Default` (a cópia se desliga): a escolha nova entra depois.
                if let Some(e) = self.edicao_livre.as_mut() {
                    e.transformar = Default::default();
                    e.desenho = Default::default();
                    e.inferencia = Default::default();
                    e.caixa.limpar();
                    if let Some(nascidos) = nascidos {
                        e.escolhidos = nascidos.into_iter().collect();
                    }
                }
                self.mensagem = if copia {
                    frases.copiado
                } else {
                    com_as_dobras(&frases.feito, dobradas)
                };
                true
            }
        }
    }

    /// O rodapé do Mover: sem pegada, o passo da partida; com ela, a distância corrente e o passo do destino. Como no
    /// Puxar, a frase da recusa (que já é a mensagem) não se repete.
    pub(crate) fn texto_do_passo_do_mover(&self) -> String {
        let Some(e) = self.edicao_livre.as_ref() else {
            return String::new();
        };
        let copia = e.transformar.copia;
        let texto = match e.transformar.pegada.is_some() {
            false if copia && e.escolhidos.is_empty() => {
                "Copiar: clique no que quer copiar. O ponto do clique é a partida. Esc sai."
                    .to_owned()
            }
            false if e.escolhidos.is_empty() => {
                "Clique no que quer mover: o ponto do clique é a partida. Esc sai.".to_owned()
            }
            false if copia => "Copiar: clique no ponto de partida. Esc sai.".to_owned(),
            false => "Clique no ponto de partida. Esc sai.".to_owned(),
            true => self.medidas_e_proximo(
                e.desenho.medidas.as_deref(),
                "Clique no destino, ou digite a distância e tecle Enter. Esc cancela.",
            ),
        };
        com_o_ctrl(&texto, copia, "mover")
    }

    /// As medidas correntes e o próximo passo. A frase de recusa, que já é a mensagem, não se repete.
    pub(crate) fn medidas_e_proximo(&self, medidas: Option<&str>, proximo: &str) -> String {
        match medidas {
            Some(m) if self.mensagem.trim_end_matches('.') != m.trim_end_matches('.') => {
                // A frase de recusa já termina em ponto.
                let ponto = if m.ends_with('.') { "" } else { "." };
                format!("{m}{ponto} {proximo}")
            }
            _ => proximo.to_owned(),
        }
    }

    /// Se o Mover tem a partida marcada (a pegada), à espera do destino.
    pub fn mover_tem_pegada(&self) -> bool {
        self.edicao_livre
            .as_ref()
            .is_some_and(|e| e.transformar.pegada.is_some())
    }

    /// O Enter do Mover. Sem partida, pede o clique antes. Com a caixa vazia, vale como o clique no cursor. Com número,
    /// é a distância na direção (ou no eixo travado) e grava. Zero e direção ausente têm frase própria.
    pub(crate) fn enter_mover(&mut self) {
        self.garantir_captura();
        if !self.mover_tem_pegada() {
            self.mensagem = "Clique no ponto de partida antes de digitar a distância.".to_owned();
            return;
        }
        let Some(pecas) = self.pecas_da_edicao() else {
            return;
        };
        let Some(e) = self.edicao_livre.as_ref() else {
            return;
        };
        let Some(pegada) = e.transformar.pegada.as_deref() else {
            return;
        };
        if e.caixa.vazia() {
            // Sem número, o Enter é o clique no cursor (como no Puxar). Sem cursor ou captura, não há direção.
            let (Some(pos), Some(captura)) = (e.cursor, e.captura) else {
                self.mensagem = SEM_DIRECAO.to_owned();
                return;
            };
            self.clicar_mover_com(pos, Some(captura));
            return;
        }
        let mm = match e.caixa.valor_com_sinal_mm() {
            Ok(mm) => mm,
            Err(erro) => {
                self.mensagem = erro.to_string();
                return;
            }
        };
        if mm.abs() < 1e-6 {
            self.mensagem = self.frase_da_distancia_zero().to_owned();
            return;
        }
        let Some(delta) = delta_digitado(
            &pecas,
            pegada,
            e.inferencia.trava,
            e.captura.as_ref(),
            e.cursor,
            mm,
        ) else {
            self.mensagem = SEM_DIRECAO.to_owned();
            return;
        };
        self.gravar_mover(delta);
    }

    /// A prévia e o rodapé do Mover com a pegada. O cursor dá o deslocamento, e a caixa, se lê, manda (mesma conta do
    /// Enter). Os segmentos da `Previa` andam só nas pontas marcadas, e saem no mundo, em mm. Sem pegada, zera tudo.
    pub(crate) fn atualizar_previa_do_mover(&mut self) {
        if !self.mover_tem_pegada() {
            if let Some(e) = self.edicao_livre.as_mut() {
                e.desenho.previa.clear();
                e.desenho.medidas = None;
            }
            return;
        }
        let Some(pecas) = self.pecas_da_edicao() else {
            return;
        };
        let Some(e) = self.edicao_livre.as_ref() else {
            return;
        };
        let Some(pegada) = e.transformar.pegada.as_deref() else {
            return;
        };
        let captura = e.captura;
        // Com a cópia, o original não estica: só aparece o que vai ser copiado.
        let copia = e.transformar.copia;
        let verbo = if copia { "Copiar" } else { "Mover" };
        let do_cursor = captura
            .as_ref()
            .map_or(DVec3::ZERO, |c| delta_do_cursor(pegada.partida, c));
        let (delta, medidas) = if e.caixa.vazia() {
            (
                do_cursor,
                format!("{verbo}: {}", formatar_mm(do_cursor.length() * 1000.0)),
            )
        } else {
            match e.caixa.valor_com_sinal_mm() {
                Ok(mm) => match delta_digitado(
                    &pecas,
                    pegada,
                    e.inferencia.trava,
                    captura.as_ref(),
                    e.cursor,
                    mm,
                ) {
                    Some(d) => (d, format!("{verbo}: {}", formatar_mm(d.length() * 1000.0))),
                    None => (do_cursor, SEM_DIRECAO.to_owned()),
                },
                Err(_) => (do_cursor, "Medida não entendida.".to_owned()),
            }
        };
        let linhas = linhas_da_previa(&pecas.transformacao, pegada, copia, |p| p + delta);
        if let Some(e) = self.edicao_livre.as_mut() {
            e.desenho.previa = linhas;
            e.desenho.medidas = Some(medidas);
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::sessao::Ferramenta;

    /// Uma sessão com uma caixa de 600 x 560 x 720 mm, já em edição, na origem e em perspectiva.
    fn sessao_com_caixa() -> (Sessao, modelo::Id<modelo::ObjetoLivre>) {
        let mut s = Sessao::nova();
        s.definir_viewport(1000.0, 800.0);
        let id = s.inserir_modelo_livre().unwrap();
        let modelo =
            modelo_livre::de_geometria(&modelo_livre::caixa_em_mm([600.0, 560.0, 720.0]).unwrap())
                .unwrap()
                .0;
        let geometria = modelo_livre::para_geometria(&modelo).unwrap();
        let mut projeto = s.projeto().clone();
        projeto
            .transacao("t", |tx| {
                tx.alterar(id, |o: &mut modelo::ObjetoLivre| {
                    o.geometria = geometria.clone()
                })?;
                Ok(())
            })
            .unwrap();
        let mut s = Sessao::com_projeto(projeto);
        s.definir_viewport(1000.0, 800.0);
        s.atualizar_modelos_livres();
        let cena = s
            .cena()
            .id_de(vista3d::ReferenciaObjeto::ModeloLivre { objeto: id })
            .unwrap();
        s.duplo_clique(cena);
        (s, id)
    }

    /// O pixel do centro do topo da caixa de prova (metros, no objeto: 0,3; 0,28; 0,72).
    fn pixel_do_topo(s: &mut Sessao, id: modelo::Id<modelo::ObjetoLivre>) -> (f64, f64) {
        let t = vista3d::cena::posicao_do_modelo_livre(
            s.projeto(),
            s.projeto().modelos_livres().obter(id).unwrap(),
        );
        let (w, h) = s.viewport();
        let matriz = s.camera_vista().matriz_visao_projecao(w / h);
        let (x, y, _) = vista3d::projetar_com(
            &matriz,
            crate::inferencia::mundo_de_metros(&t, modelo_livre::DVec3::new(0.3, 0.28, 0.72)),
            w,
            h,
        )
        .unwrap();
        (x, y)
    }

    #[test]
    fn geometria_nova_no_meio_do_mover_larga_a_pegada() {
        // A pegada guarda a malha em que foi pega: uma malha nova (outra geometria no objeto) a larga, com a partida.
        let (mut s, id) = sessao_com_caixa();
        s.definir_ferramenta(Ferramenta::Mover);
        let topo = pixel_do_topo(&mut s, id);
        s.fita_mover(topo.0, topo.1);
        s.clicar_em(0, topo.0, topo.1, crate::Modificadores::default());
        assert!(
            s.edicao_livre
                .as_ref()
                .is_some_and(|e| e.transformar.pegada.is_some()),
            "o topo não foi pego"
        );
        let outra = modelo_livre::caixa_em_mm([400.0, 400.0, 400.0]).expect("caixa");
        s.gravar_geometria_livre(id, outra, "Outra")
            .expect("gravar");
        let e = s.edicao_livre.as_ref().expect("modo");
        assert!(
            e.transformar.pegada.is_none(),
            "a pegada sobreviveu a uma malha nova"
        );
        assert!(
            e.inferencia.ponto_inicial.is_none(),
            "a partida sobreviveu a uma malha nova"
        );
    }
}
