//! Modelo livre na sessão (PR 1C): a malha de cada objeto na vista 3D, a inserção de uma caixa e o aviso de
//! geometria que não abre.
//!
//! **Cache.** A malha de cada objeto guarda a geometria de onde saiu. Ao montar a cena, a sessão só refaz a
//! tesselação de quem mudou de geometria: mover, girar, renomear ou mexer em outra coisa não refaz nada (os
//! testes contam as tesselações). Desfazer uma mudança de geometria muda a geometria guardada e a malha vem junto.
//!
//! **Geometria que não abre.** `de_geometria` com erro: o objeto fica no projeto, não aparece na cena, e a
//! abertura avisa pelo nome. Nada é apagado e nada é gravado no projeto por causa disso.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use arquivo::{Limites, ocupacao_json_com_modelo_livre};
use modelo::{Ambiente, GeometriaLivre, Id, ObjetoLivre, Projeto, Transformacao};
use modelo_livre::{
    AlvosLivres, MalhaLivre, ModeloLivre, de_geometria, malha_do_modelo, medidas_do_modelo_mm,
};
use vista3d::matematica::Caixa3;
use vista3d::{Aparencia, MalhaDoModeloLivre, MalhaMundo, RUGOSIDADE_PADRAO_DECORACAO};

use super::Sessao;
use super::movel::FOLGA_DA_INSERCAO;
use crate::selecao::Item;

/// Lados da caixa inserida (largura, profundidade, altura), em mm.
pub const LADOS_DA_CAIXA_MM: [f64; 3] = [600.0, 600.0, 600.0];
/// Alcance, em pixels lógicos, do cursor até uma linha solta (vezes a escala da tela). Igual para a
/// escolha de linha e para a medição da câmera (ver `ancora_da_camera`).
pub(super) const ALCANCE_DA_LINHA_PX: f64 = 7.0;

/// Nome da primeira caixa; as seguintes levam número ("Modelo livre 2", ...).
const NOME_BASE: &str = "Modelo livre";

/// Cor de um triângulo sem material (a mesma da malha de decoração sem aparência).
const COR_SEM_MATERIAL: [u8; 4] = [190, 192, 200, 255];

const MIB: f64 = 1024.0 * 1024.0;

/// Malha de um modelo livre em cache: a geometria de onde saiu (para saber se mudou), a malha da cena, se a
/// malha do núcleo saiu incompleta (passou de um teto de desenho; o aviso sai na abertura) e as medidas da caixa
/// em mm, que valem mesmo com a malha incompleta.
#[derive(Clone, Debug)]
pub(crate) struct MalhaDeModeloLivre {
    pub(crate) geometria: GeometriaLivre,
    pub(crate) malha: Arc<MalhaDoModeloLivre>,
    pub(crate) incompleta: bool,
    pub(crate) medidas_mm: Option<[f64; 3]>,
    /// Os alvos do modelo (faces, arestas, pontas, instâncias) para o modo de edição. Refeitos junto da malha, só
    /// quando a geometria muda (ver `atualizar_malhas_livres`).
    pub(crate) alvos: Arc<AlvosLivres>,
    /// O modelo pronto, de onde saiu `geometria`. A ação de desenho parte dele (sem ler o JSON de novo), e depois de
    /// gravar o modelo resultante entra aqui (`guardar_modelo_livre`).
    pub(crate) modelo: Arc<ModeloLivre>,
    /// `true` quando a geometria precisou de reparo ao abrir: o `modelo` não é o que o texto de `geometria` descreve.
    /// Nesse caso a gravação não reaproveita o texto (`para_geometria_a_partir`): ele traria a parte não reparada.
    pub(crate) reparada: bool,
}

/// Geometria que não abre: a geometria de onde veio o erro (para não repetir a leitura) e o motivo.
#[derive(Clone, Debug)]
pub(crate) struct FalhaDeModeloLivre {
    pub(crate) geometria: GeometriaLivre,
    pub(crate) motivo: String,
}

/// Por que o modelo livre não foi inserido. O projeto não muda.
#[derive(Debug)]
pub enum ErroModeloLivre {
    /// O projeto está aberto só para leitura.
    SomenteLeitura,
    /// A caixa não coube no arquivo com o que já há no projeto.
    Espaco(String),
    /// O núcleo não montou a caixa (a caixa padrão não deveria falhar; o motivo vem junto se falhar).
    Geometria(String),
    /// O projeto recusou a mudança.
    Projeto(modelo::Erro),
    /// O modelo livre não está no projeto.
    Inexistente,
    /// O modelo livre está aberto no modo de edição: apagar fica para fora do modo (Esc sai).
    NaEdicao,
}

impl std::fmt::Display for ErroModeloLivre {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ErroModeloLivre::SomenteLeitura => write!(f, "o projeto está aberto só para leitura"),
            ErroModeloLivre::Espaco(motivo) => write!(f, "{motivo}"),
            ErroModeloLivre::Geometria(motivo) => {
                write!(f, "não foi possível montar o modelo livre: {motivo}")
            }
            ErroModeloLivre::Projeto(e) => write!(f, "o projeto recusou a mudança: {e}"),
            ErroModeloLivre::Inexistente => write!(f, "o modelo livre não está no projeto"),
            ErroModeloLivre::NaEdicao => {
                write!(f, "saia da edição do modelo livre (Esc) antes de apagá-lo")
            }
        }
    }
}

/// Nome do passo que tira o modelo livre vazio ao sair do modo. Desfazê-lo desfaz também o passo anterior, que
/// esvaziou o objeto (ver `Sessao::desfazer`).
pub(crate) const NOME_DO_PASSO_DO_VAZIO: &str = "Apagar modelo livre vazio";

impl Sessao {
    /// Refaz as malhas dos modelos livres cuja geometria mudou (e só essas), e tira as que não existem mais.
    /// Geometria que não abre vai para `falhas_livres`.
    pub(crate) fn atualizar_malhas_livres(&mut self) {
        let projeto = &self.projeto;
        self.malhas_livres.retain(|id, e| {
            projeto
                .modelos_livres()
                .obter(*id)
                .is_some_and(|o| o.geometria == e.geometria)
        });
        self.falhas_livres.retain(|id, f| {
            projeto
                .modelos_livres()
                .obter(*id)
                .is_some_and(|o| o.geometria == f.geometria)
        });
        let mut refazer = Vec::new();
        for (id, objeto) in projeto.modelos_livres().iter() {
            let ja_pronto = self
                .malhas_livres
                .get(&id)
                .is_some_and(|e| e.geometria == objeto.geometria)
                || self
                    .falhas_livres
                    .get(&id)
                    .is_some_and(|f| f.geometria == objeto.geometria);
            if !ja_pronto {
                refazer.push((id, objeto.geometria.clone()));
            }
        }
        for (id, geometria) in refazer {
            match de_geometria(&geometria) {
                Ok((modelo, reparos)) => {
                    let malha_livre = malha_do_modelo(&modelo);
                    let incompleta = malha_livre.incompleta;
                    let medidas_mm = medidas_do_modelo_mm(&modelo);
                    let alvos = Arc::new(AlvosLivres::de_modelo(&modelo));
                    let malha = converter(&malha_livre);
                    self.tesselacoes_livres = self.tesselacoes_livres.saturating_add(1);
                    self.falhas_livres.remove(&id);
                    self.malhas_livres.insert(
                        id,
                        MalhaDeModeloLivre {
                            geometria,
                            malha: Arc::new(malha),
                            incompleta,
                            medidas_mm,
                            alvos,
                            modelo: Arc::new(modelo),
                            reparada: !reparos.is_empty(),
                        },
                    );
                }
                Err(erro) => {
                    self.malhas_livres.remove(&id);
                    self.falhas_livres.insert(
                        id,
                        FalhaDeModeloLivre {
                            geometria,
                            motivo: erro.to_string(),
                        },
                    );
                }
            }
        }
        // O modo de edição sai sozinho se o objeto sumiu ou não abre mais (e tira o que não existe da escolha).
        self.sincronizar_edicao_livre();
    }

    /// Guarda no cache o modelo `modelo` de `geometria` (a geometria que acabou de ir para o projeto), com a malha e os
    /// alvos feitos dele. Não relê o JSON: é o modelo que a ação deixou (ver `gravar_geometria_livre_pronta`).
    pub(crate) fn guardar_modelo_livre(
        &mut self,
        id: Id<ObjetoLivre>,
        geometria: GeometriaLivre,
        modelo: ModeloLivre,
    ) {
        let malha_livre = malha_do_modelo(&modelo);
        let incompleta = malha_livre.incompleta;
        let medidas_mm = medidas_do_modelo_mm(&modelo);
        let alvos = Arc::new(AlvosLivres::de_modelo(&modelo));
        let malha = converter(&malha_livre);
        self.tesselacoes_livres = self.tesselacoes_livres.saturating_add(1);
        self.falhas_livres.remove(&id);
        self.malhas_livres.insert(
            id,
            MalhaDeModeloLivre {
                geometria,
                malha: Arc::new(malha),
                incompleta,
                medidas_mm,
                alvos,
                modelo: Arc::new(modelo),
                reparada: false,
            },
        );
    }

    /// Os alvos do modelo do objeto, se o cache está em dia com o projeto (a geometria do cache é a do projeto).
    pub(crate) fn alvos_em_dia(&self, id: Id<ObjetoLivre>) -> Option<Arc<AlvosLivres>> {
        let objeto = self.projeto.modelos_livres().obter(id)?;
        self.malhas_livres
            .get(&id)
            .filter(|e| e.geometria == objeto.geometria)
            .map(|e| Arc::clone(&e.alvos))
    }

    /// Põe em dia as malhas dos modelos livres (as que mudaram de geometria, e só essas). A bandeja chama antes
    /// de ler as medidas, para elas saírem mesmo quando a cena ainda não foi montada depois de uma mudança.
    pub fn atualizar_modelos_livres(&mut self) {
        self.atualizar_malhas_livres();
    }

    /// Os modelos livres do projeto cuja malha saiu incompleta (passa de um teto do núcleo): o nome de cada um.
    /// O aviso sai na abertura (`AvisoAoAbrir::ModeloLivreMalhaIncompleta`).
    pub fn modelos_livres_com_malha_incompleta(&self) -> Vec<String> {
        self.malhas_livres
            .iter()
            .filter(|(_, e)| e.incompleta)
            .filter_map(|(id, _)| self.projeto.modelos_livres().obter(*id))
            .map(|o| o.nome.clone())
            .collect()
    }

    /// As malhas dos modelos livres para `CenaVista::montar_com_cache`, já em dia.
    pub(crate) fn malhas_livres_para_cena(
        &mut self,
    ) -> BTreeMap<Id<ObjetoLivre>, Arc<MalhaDoModeloLivre>> {
        self.atualizar_malhas_livres();
        self.malhas_livres
            .iter()
            .map(|(id, e)| (*id, Arc::clone(&e.malha)))
            .collect()
    }

    /// Quantas vezes a malha de um modelo livre foi refeita desde que a sessão existe. Para os testes do cache.
    pub fn tesselacoes_de_modelos_livres(&self) -> u64 {
        self.tesselacoes_livres
    }

    /// A malha de um modelo livre como a cena a usa, se ele abre (o cache já está em dia).
    pub fn malha_do_modelo_livre(&self, id: Id<ObjetoLivre>) -> Option<Arc<MalhaDoModeloLivre>> {
        self.malhas_livres.get(&id).map(|e| Arc::clone(&e.malha))
    }

    /// As medidas da caixa do modelo livre, em mm (X, Y, Z), do cache (quem chama põe o cache em dia antes:
    /// `atualizar_modelos_livres`). Valem também com a malha incompleta. `None` só se o modelo não abre.
    pub fn medidas_do_modelo_livre(&self, id: Id<ObjetoLivre>) -> Option<[f64; 3]> {
        self.malhas_livres.get(&id)?.medidas_mm
    }

    /// Os modelos livres do projeto que não abrem, com o nome e o motivo de cada um (o aviso da abertura).
    pub fn modelos_livres_ilegiveis(&self) -> Vec<(String, String)> {
        self.falhas_livres
            .iter()
            .filter_map(|(id, f)| {
                self.projeto
                    .modelos_livres()
                    .obter(*id)
                    .map(|o| (o.nome.clone(), f.motivo.clone()))
            })
            .collect()
    }

    /// Insere uma caixa de 600 × 600 × 600 mm como modelo livre, no ambiente de menor ordem (ou num ambiente
    /// "Ambiente 1", se não há nenhum). Base no piso (z = 0 do ambiente), X ao lado da obra como a inserção de
    /// móvel (X 0 se não há nada), Y 0. Fica selecionada. Um passo de desfazer: "Inserir modelo livre".
    pub fn inserir_modelo_livre(&mut self) -> Result<Id<ObjetoLivre>, ErroModeloLivre> {
        self.inserir_modelo_livre_com_limites(&Limites::default())
    }

    /// `inserir_modelo_livre` com os limites do arquivo dados (os testes usam limites menores).
    pub fn inserir_modelo_livre_com_limites(
        &mut self,
        limites: &Limites,
    ) -> Result<Id<ObjetoLivre>, ErroModeloLivre> {
        self.sair_do_modo_antes_de_agir();
        self.cancelar_arrasto_decoracao();
        if self.somente_leitura {
            return Err(ErroModeloLivre::SomenteLeitura);
        }
        let geometria = modelo_livre::caixa_em_mm(LADOS_DA_CAIXA_MM)
            .map_err(|e| ErroModeloLivre::Geometria(e.to_string()))?;
        self.conferir_espaco_do_modelo(&geometria, limites)?;

        let nome = nome_livre(&self.projeto);
        let x = self.x_da_insercao();
        let ambiente_existente = self
            .projeto
            .ambientes()
            .iter()
            .min_by_key(|(_, a)| a.ordem)
            .map(|(id, _)| id);
        let posicao = Transformacao {
            translacao: [x, 0.0, 0.0],
            rotacao: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        };
        let (id, registro) = self
            .projeto
            .transacao("Inserir modelo livre", |tx| {
                let ambiente = match ambiente_existente {
                    Some(a) => a,
                    None => tx.inserir(Ambiente {
                        codigo: 0,
                        nome: "Ambiente 1".into(),
                        pe_direito: 2700.0,
                        ordem: 0,
                        nivel: None,
                        etiquetas: vec![],
                    }),
                };
                Ok(tx.inserir(ObjetoLivre {
                    ambiente,
                    nome: nome.clone(),
                    posicao,
                    geometria: geometria.clone(),
                    etiquetas: Vec::new(),
                }))
            })
            .map_err(ErroModeloLivre::Projeto)?;
        self.registrar_passo(registro);
        self.invalidar_cena();
        self.atualizar_malhas_livres();
        // Como o móvel novo (`inserir_movel_de_partida`): a caixa fica ao lado da obra, fora da edição do móvel
        // isolado, para aparecer na vista.
        self.sair_da_edicao_do_movel();
        self.selecao.selecionar_so(Item::ModeloLivre(id));
        self.mensagem = format!("Inserido: {nome}");
        Ok(id)
    }

    /// Apaga um modelo livre do projeto, num passo só de desfazer ("Apagar modelo livre"). Recusa, sem mudar nada,
    /// projeto só para leitura e objeto que não está no projeto.
    pub fn apagar_modelo_livre(&mut self, id: Id<ObjetoLivre>) -> Result<(), ErroModeloLivre> {
        self.cancelar_arrasto_decoracao();
        if self.somente_leitura {
            return Err(ErroModeloLivre::SomenteLeitura);
        }
        if self.projeto.modelos_livres().obter(id).is_none() {
            return Err(ErroModeloLivre::Inexistente);
        }
        if self.editando_livre() == Some(id) {
            return Err(ErroModeloLivre::NaEdicao);
        }
        self.apagar_modelo_livre_com_nome(id, "Apagar modelo livre")?;
        self.mensagem = "Modelo livre apagado.".into();
        Ok(())
    }

    /// Tira o modelo livre do projeto num passo de desfazer com o nome dado ("Apagar modelo livre", ou "Apagar modelo
    /// livre vazio" ao sair do modo). Quem chama confere o modo e o projeto só para leitura.
    /// A linha solta de um modelo livre sob o cursor (7 px, na escala da tela), se ela está na frente do sólido que o
    /// raio atinge (B8). Sem linha ao alcance, ou com um sólido mais perto, `None`: o id da imagem decide. A linha
    /// só aparece fora de sólidos ou sem sólido atrás dela, por isso não pega nada de dentro de uma peça.
    pub(crate) fn linha_livre_na_frente(
        &mut self,
        pos: (f64, f64),
    ) -> Option<vista3d::ReferenciaObjeto> {
        // Tolerância de profundidade: uma linha sobre a face que a sustenta conta como na frente (mm).
        const TOLERANCIA_MM: f64 = 0.5;
        let (w, h) = self.viewport;
        let camera = self.camera_vista();
        let m = camera.matriz_visao_projecao(w / h);
        let raio = camera.raio_do_pixel(pos.0, pos.1, w, h)?;
        let alcance = ALCANCE_DA_LINHA_PX * self.escala;
        let cena = self.cena();
        // O corte retira o que está acima (ou abaixo) do plano: a linha e o sólido que a tapa contam só o que ele deixa,
        // como na inferência (`crate::inferencia`, que usa o mesmo `retirado`).
        let corte = self.corte_3d();
        // Candidatas: (distância em pixels, referência, a, b), todas ao alcance.
        let mut candidatas: Vec<(f64, vista3d::ReferenciaObjeto, [f64; 3], [f64; 3])> = Vec::new();
        for o in &cena.objetos {
            if !matches!(o.referencia, vista3d::ReferenciaObjeto::ModeloLivre { .. }) {
                continue;
            }
            for [i, j] in o.soltas.iter().copied() {
                let (a, b) = (o.malha.posicoes[i as usize], o.malha.posicoes[j as usize]);
                let (Some(pa), Some(pb)) = (
                    vista3d::projetar_com(&m, a, w, h),
                    vista3d::projetar_com(&m, b, w, h),
                ) else {
                    continue;
                };
                if crate::fita::retirado(&corte, a) && crate::fita::retirado(&corte, b) {
                    continue;
                }
                let (ax, ay, bx, by) = (pa.0, pa.1, pb.0, pb.1);
                let (dx, dy) = (bx - ax, by - ay);
                let len2 = dx * dx + dy * dy;
                let u = if len2 > 0.0 {
                    (((pos.0 - ax) * dx + (pos.1 - ay) * dy) / len2).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let d = ((ax + dx * u - pos.0).powi(2) + (ay + dy * u - pos.1).powi(2)).sqrt();
                if d <= alcance {
                    candidatas.push((d, o.referencia, a, b));
                }
            }
        }
        if candidatas.is_empty() {
            return None;
        }
        // O sólido mais perto do raio, de todo o conteúdo da cena (a profundidade em mm, ao longo do raio).
        let mut solido: Option<f64> = None;
        for o in &cena.objetos {
            if crate::fita::raio_caixa(&raio, o.caixa.min, o.caixa.max).is_none() {
                continue;
            }
            for i in 0..o.malha.triangulos.len() {
                let v = o.malha.vertices_do_triangulo(i);
                let Some(t) = crate::fita::raio_triangulo(&raio, &v) else {
                    continue;
                };
                // O acerto que o corte retira não tapa a linha.
                let no_acerto = vista3d::matematica::somar(
                    raio.origem,
                    vista3d::matematica::escalar(raio.direcao, t),
                );
                if !crate::fita::retirado(&corte, no_acerto) && solido.is_none_or(|s| t < s) {
                    solido = Some(t);
                }
            }
        }
        candidatas.sort_by(|x, y| x.0.total_cmp(&y.0));
        let o = raio.origem;
        let d = raio.direcao;
        candidatas
            .into_iter()
            .find(|(_, _, a, b)| {
                // Profundidade do ponto do segmento que o cursor pega (o mesmo parâmetro da tela, aqui em 3D).
                let (pa, pb) = (
                    vista3d::projetar_com(&m, *a, w, h),
                    vista3d::projetar_com(&m, *b, w, h),
                );
                let (Some(pa), Some(pb)) = (pa, pb) else {
                    return false;
                };
                let (dx, dy) = (pb.0 - pa.0, pb.1 - pa.1);
                let len2 = dx * dx + dy * dy;
                let u = if len2 > 0.0 {
                    (((pos.0 - pa.0) * dx + (pos.1 - pa.1) * dy) / len2).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let ponto = [
                    a[0] + (b[0] - a[0]) * u,
                    a[1] + (b[1] - a[1]) * u,
                    a[2] + (b[2] - a[2]) * u,
                ];
                // O trecho que o corte tira não é o que o cursor pega.
                if crate::fita::retirado(&corte, ponto) {
                    return false;
                }
                let p = [ponto[0] - o[0], ponto[1] - o[1], ponto[2] - o[2]];
                let t = p[0] * d[0] + p[1] * d[1] + p[2] * d[2];
                solido.is_none_or(|s| t <= s + TOLERANCIA_MM)
            })
            .map(|(_, r, _, _)| r)
    }

    /// Ao abrir o arquivo, tira os modelos livres sem geometria (B8). Não entra no histórico e não marca o projeto
    /// como alterado: não há nada neles a perder. Somente leitura não tira nada.
    pub fn tirar_modelos_livres_vazios_ao_abrir(&mut self) {
        if self.somente_leitura {
            return;
        }
        let vazios: Vec<Id<ObjetoLivre>> = self
            .projeto
            .modelos_livres()
            .iter()
            .map(|(id, _)| id)
            .filter(|id| self.modelo_livre_esta_vazio(*id))
            .collect();
        for id in &vazios {
            // O registro da transação não vai ao histórico: a versão do projeto não sobe, e nada fica para desfazer.
            let _ = self
                .projeto
                .transacao(NOME_DO_PASSO_DO_VAZIO, |tx| tx.remover(*id).map(|_| ()));
            self.malhas_livres.remove(id);
            self.falhas_livres.remove(id);
        }
        if !vazios.is_empty() {
            self.invalidar_cena();
        }
    }

    pub(crate) fn apagar_modelo_livre_com_nome(
        &mut self,
        id: Id<ObjetoLivre>,
        nome_do_passo: &str,
    ) -> Result<(), ErroModeloLivre> {
        let (_, registro) = self
            .projeto
            .transacao(nome_do_passo, |tx| tx.remover(id).map(|_| ()))
            .map_err(ErroModeloLivre::Projeto)?;
        self.registrar_passo(registro);
        self.malhas_livres.remove(&id);
        self.falhas_livres.remove(&id);
        self.invalidar_cena();
        self.selecao.manter_so(|item| item != Item::ModeloLivre(id));
        Ok(())
    }

    /// X da inserção: a folga depois da obra (sem as paredes, que são a envoltória), ou 0 se não há nada.
    fn x_da_insercao(&mut self) -> f64 {
        let cena = self.cena_da_obra();
        let obra = cena
            .objetos
            .iter()
            .filter(|o| {
                !matches!(
                    o.referencia,
                    vista3d::ReferenciaObjeto::Parede { .. }
                        | vista3d::ReferenciaObjeto::Abertura { .. }
                )
            })
            .fold(Caixa3::VAZIA, |c, o| c.uniao(o.caixa));
        if obra.e_vazia() {
            0.0
        } else {
            obra.max[0] + FOLGA_DA_INSERCAO
        }
    }

    /// Recusa a inserção se a entrada ou o total do arquivo não comportam o modelo com o que já há.
    fn conferir_espaco_do_modelo(
        &self,
        geometria: &GeometriaLivre,
        limites: &Limites,
    ) -> Result<(), ErroModeloLivre> {
        let ocupacao =
            ocupacao_json_com_modelo_livre(&self.projeto, geometria).map_err(|erro| {
                ErroModeloLivre::Espaco(format!(
                    "Não foi possível medir o modelo livre no arquivo: {erro}. Nada foi inserido."
                ))
            })?;
        if ocupacao.desenho > limites.max_entrada_json {
            return Err(ErroModeloLivre::Espaco(format!(
                "O modelo livre ocuparia {:.1} MiB no arquivo; uma entrada aceita até {:.0} MiB. Nada foi inserido.",
                ocupacao.desenho as f64 / MIB,
                limites.max_entrada_json as f64 / MIB,
            )));
        }
        if ocupacao.total > limites.max_total_json {
            return Err(ErroModeloLivre::Espaco(format!(
                "Não há espaço no arquivo para mais um modelo livre: com ele, o projeto teria {:.1} MiB de JSON \
                 (os desenhos 2D e os outros modelos contam), e o limite é {:.0} MiB. Apague um desenho ou um \
                 modelo livre antes. Nada foi inserido.",
                ocupacao.total as f64 / MIB,
                limites.max_total_json as f64 / MIB,
            )));
        }
        Ok(())
    }
}

/// O primeiro nome livre da série "Modelo livre", "Modelo livre 2", "Modelo livre 3"...
fn nome_livre(projeto: &Projeto) -> String {
    let usados: BTreeSet<&str> = projeto
        .modelos_livres()
        .iter()
        .map(|(_, o)| o.nome.as_str())
        .collect();
    if !usados.contains(NOME_BASE) {
        return NOME_BASE.to_string();
    }
    (2..)
        .map(|n| format!("{NOME_BASE} {n}"))
        .find(|nome| !usados.contains(nome.as_str()))
        .unwrap_or_else(|| NOME_BASE.to_string())
}

/// Converte a malha do `modelo_livre` (mm) para a da cena: aparência por material (índice + 1 em
/// `aparencias`), cor por triângulo e arestas. Textura e emissão não entram nesta etapa.
fn converter(malha: &MalhaLivre) -> MalhaDoModeloLivre {
    let aparencias: Vec<Aparencia> = malha.materiais.iter().map(aparencia_do_material).collect();
    let mut cores = Vec::with_capacity(malha.triangulos.len());
    let mut ids = Vec::with_capacity(malha.triangulos.len());
    let mut triangulos = Vec::with_capacity(malha.triangulos.len());
    for t in &malha.triangulos {
        triangulos.push(t.vertices);
        match t
            .material
            .and_then(|m| malha.materiais.get(m as usize).map(|mat| (m, mat)))
        {
            Some((m, mat)) => {
                cores.push(cor_rgba(mat.cor, mat.opacidade));
                ids.push(m + 1);
            }
            None => {
                cores.push(COR_SEM_MATERIAL);
                ids.push(0);
            }
        }
    }
    MalhaDoModeloLivre {
        malha: MalhaMundo {
            posicoes: malha.vertices.clone(),
            triangulos,
            cores,
            aparencias: ids,
            uvs: malha.uvs.clone(),
            arestas: malha.arestas.clone(),
        },
        // O material do projeto de cada aparência (a mesma ordem de `materiais`): a cena lê a cor e a
        // aparência dele. Nome que não é de material do projeto vale `None`.
        do_projeto: malha
            .materiais
            .iter()
            .map(|m| modelo::material_do_projeto_pelo_nome(&m.nome))
            .collect(),
        aparencias,
        soltas: malha.soltas.clone(),
    }
}

/// A aparência de um material do modelo livre: cor, acabamento e transparência do vidro.
fn aparencia_do_material(m: &modelo_livre::MaterialLivre) -> Aparencia {
    let [r, g, b, a] = cor_rgba(m.cor, m.opacidade);
    let mut ap = Aparencia::opaca(
        &m.nome,
        [r, g, b],
        m.rugosidade
            .unwrap_or(RUGOSIDADE_PADRAO_DECORACAO)
            .clamp(0.0, 1.0),
        m.metalico.unwrap_or(0.0).clamp(0.0, 1.0),
    );
    ap.cor_base[3] = a;
    if m.vidro {
        ap.transparencia = (1.0 - m.opacidade).clamp(0.15, 0.95);
    }
    ap
}

/// Cor 0 a 1 e opacidade 0 a 1 em RGBA de 8 bits.
fn cor_rgba(cor: [f32; 3], opacidade: f32) -> [u8; 4] {
    let canal = |x: f32| (x.clamp(0.0, 1.0) * 255.0).round() as u8;
    [
        canal(cor[0]),
        canal(cor[1]),
        canal(cor[2]),
        canal(opacidade),
    ]
}
