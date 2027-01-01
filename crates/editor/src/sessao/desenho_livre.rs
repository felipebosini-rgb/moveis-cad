//! Desenho no modo de edição do modelo livre (PR 2B, parte B): a gravação de cada ação como um passo de desfazer e as
//! ferramentas de linha, retângulo, círculo e borracha por cima dela. A conta da geometria é do `modelo_livre`
//! (`desenho`); a conta dos pontos é de `plano_de_desenho`; a tela só mostra o que a sessão decide aqui.
//!
//! **Gravação.** Cada ação lê a geometria do objeto, põe o `ModeloLivre` para operar, e grava o resultado num passo
//! ("Desenhar linha", "Apagar do modelo livre", ...). Se o `ModeloLivre` não mudou, não há passo. A alteração entra no
//! diário como `DiferencaModeloLivre` (só o que mudou).
//!
//! **Linha (B3).** Clique, clique: o fim vira o início da próxima. O grupo é escolhido no primeiro trecho e vale até a
//! sequência acabar. Quando nasce uma face, a sequência acaba. Digitar a medida e Enter põe o fim a essa distância.

use std::collections::BTreeSet;
use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use modelo::{GeometriaLivre, Id, ObjetoLivre, Transformacao};
use modelo_livre::desenho::{
    self, Contexto as GrupoDoDesenho, Desenhado, LugarDoDesenho, PontoDeGrupo,
};
use modelo_livre::grupos::FiltroDeGrupo;
use modelo_livre::{AlvoRef, AlvosLivres, DVec3, ModeloLivre, de_geometria, para_geometria};
use vista3d::CameraVista;
use vista3d::matematica::V3;

use super::Sessao;
use super::edicao_livre::{Pecas, texto_do_erro_de_guia};

/// Um mebibyte, para as mensagens de tamanho.
const MIB: f64 = 1024.0 * 1024.0;
use crate::fita::EixoMundo;
use crate::inferencia::{self, AlvoDaCaptura, Captura, EstadoDaInferencia, TipoCaptura};
use crate::medida::ler_medida;
use crate::plano_de_desenho::{self, EIXOS_DO_OBJETO};
use crate::{Ferramenta, Modificadores};

/// Prazo de uma ação de desenho no núcleo. Passou disso, a ação é recusada e o modelo fica como estava.
pub(crate) const PRAZO_DA_ACAO: Duration = Duration::from_secs(5);

/// Quanto dois pontos do mesmo trecho podem ficar e ainda serem o mesmo ponto (metros do objeto).
pub(crate) const MESMO_PONTO_M: f64 = 1e-9;

/// O ponto de um trecho em andamento: em metros do objeto (exato), em mm no mundo (para a tela e a captura) e de onde
/// veio (para o grupo do desenho).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct PontoDoDesenho {
    pub(crate) objeto: DVec3,
    pub(crate) mundo: V3,
    pub(crate) alvo: AlvoDaCaptura,
}

/// Quantos lados um círculo novo tem (até a tecla `32l` mudar; fica até fechar o programa).
pub(crate) const LADOS_PADRAO_DO_CIRCULO: usize = 24;

/// O plano de um retângulo ou de um círculo, fixado no primeiro clique (B4): a origem (o início, em metros do objeto),
/// a normal sem a trava, e se ela veio da face sob o cursor.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct PlanoDoClique {
    pub(crate) origem: DVec3,
    pub(crate) normal: DVec3,
    pub(crate) da_face: bool,
}

/// A forma que um retângulo ou um círculo vai gravar, em metros do objeto.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Forma {
    Retangulo([DVec3; 4]),
    Circulo {
        centro: DVec3,
        normal: DVec3,
        u: DVec3,
        raio: f64,
        lados: usize,
    },
}

/// Quanto o caminho do mouse anda entre duas amostras da borracha, em pixels: um movimento rápido não pula uma aresta.
pub(crate) const PASSO_DA_BORRACHA_PX: f64 = 3.0;

/// O que a borracha tem marcado enquanto o botão está apertado (B5). As marcas ficam vermelhas e só saem ao soltar.
#[derive(Debug, Default)]
pub(crate) struct EstadoDaBorracha {
    /// As arestas marcadas (com o círculo inteiro, quando a aresta é de um círculo).
    pub(crate) marcadas: BTreeSet<AlvoRef>,
    /// As linhas-guia e os pontos-guia marcados, pelo id no modelo. Saem com as arestas, no mesmo passo.
    pub(crate) guias: BTreeSet<u32>,
    /// O botão está apertado com a borracha.
    pub(crate) arrastando: bool,
}

/// O que a ferramenta de desenho guarda entre um clique e outro.
#[derive(Debug, Default)]
pub(crate) struct EstadoDoDesenho {
    /// O ponto de onde sai o próximo trecho (ou a primeira aresta do retângulo e o centro do círculo).
    pub(crate) inicio: Option<PontoDoDesenho>,
    /// O grupo da sequência, escolhido no primeiro trecho gravado (`None`: ainda não escolhido).
    pub(crate) grupo: Option<GrupoDoDesenho>,
    /// O plano do retângulo ou do círculo, fixado no primeiro clique.
    pub(crate) plano: Option<PlanoDoClique>,
    /// O que a prévia mostra (linhas em mm no mundo), refeito a cada movimento e a cada tecla.
    pub(crate) previa: Vec<vista3d::Linha3d>,
    /// As medidas correntes da forma (o rodapé as diz, B4), refeitas com a prévia. `None` sem forma.
    pub(crate) medidas: Option<String>,
    /// O aperto de um arrasto com a ferramenta de desenho: o pixel e a captura feita nele (B6).
    pub(crate) aperto: Option<((f64, f64), Captura)>,
}

/// Por que a gravação de uma ação de desenho não aconteceu. O projeto não muda em nenhum dos casos.
#[derive(Debug, Clone, PartialEq)]
pub enum ErroDesenhoLivre {
    /// O projeto está aberto só para leitura.
    SomenteLeitura,
    /// O modelo livre não está no projeto.
    Inexistente,
    /// O núcleo ou a conta recusou a ação: a frase vai para quem usa.
    Recusado(String),
    /// O projeto recusou a gravação (o diário, o teto do arquivo ou outra regra do projeto).
    Projeto(String),
}

impl fmt::Display for ErroDesenhoLivre {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErroDesenhoLivre::SomenteLeitura => {
                write!(
                    f,
                    "O projeto está aberto só para leitura: nada foi alterado."
                )
            }
            ErroDesenhoLivre::Inexistente => {
                write!(f, "O modelo livre não está no projeto: nada foi alterado.")
            }
            ErroDesenhoLivre::Recusado(motivo) => write!(f, "{motivo}"),
            ErroDesenhoLivre::Projeto(motivo) => write!(f, "{motivo}"),
        }
    }
}

/// Se o soltar do botão veio de um arrasto (B6): a distância do aperto ao soltar passa de `limiar` (pixels físicos).
pub(crate) fn e_arrasto(aperto: (f64, f64), solto: (f64, f64), limiar: f64) -> bool {
    (aperto.0 - solto.0).hypot(aperto.1 - solto.1) > limiar
}

/// Onde o desenho nasce, pelos alvos do modelo e o filtro de grupo (G5a): com os que o cache já tem (quando estão em
/// dia), ou montando-os. Os dois pontos vão junto: sem alvo, o ponto que toca a caixa também dá o grupo (D1).
fn lugar_de_alvos(
    m: &ModeloLivre,
    alvos: Option<&AlvosLivres>,
    primeiro: PontoDeGrupo,
    segundo: PontoDeGrupo,
    filtro: FiltroDeGrupo,
) -> LugarDoDesenho {
    match alvos {
        Some(alvos) => desenho::lugar_do_desenho(m, alvos, primeiro, segundo, filtro),
        None => desenho::lugar_do_desenho(m, &AlvosLivres::de_modelo(m), primeiro, segundo, filtro),
    }
}

/// O grupo onde o desenho entra, para o lugar dado (G5a). `PecaNovaEm(p)` cria a peça "Peça" filha de P dentro da
/// mesma gravação do desenho: se o desenho for recusado ou não mudar nada, a peça não fica.
fn grupo_do_lugar(
    m: &mut ModeloLivre,
    lugar: LugarDoDesenho,
) -> Result<Option<u32>, desenho::ErroDesenho> {
    match lugar {
        LugarDoDesenho::Grupo(grupo) => Ok(grupo),
        LugarDoDesenho::PecaNovaEm(p) => {
            desenho::criar_peca_em(m, p, Some(PRAZO_DA_ACAO)).map(Some)
        }
    }
}

/// Um ponto da captura para o grupo do desenho: o alvo, se é do objeto em edição, e o ponto no objeto.
fn ponto_de_grupo(alvo: AlvoDaCaptura, ponto: DVec3) -> PontoDeGrupo {
    PontoDeGrupo {
        alvo: alvo_do_desenho(alvo),
        ponto,
    }
}

/// Os dois pontos que definem uma forma, para o grupo: os cantos de um retângulo (o primeiro e o oposto), ou o centro
/// e um ponto do contorno (o centro mais o raio na direção de `u`).
fn pontos_da_forma(forma: &Forma) -> (DVec3, DVec3) {
    match forma {
        Forma::Retangulo(cantos) => (cantos[0], cantos[2]),
        Forma::Circulo {
            centro, u, raio, ..
        } => (*centro, *centro + *u * *raio),
    }
}

/// O que `alvo` de uma captura é para o núcleo: uma face, aresta, ponta ou instância do objeto. Os outros (eixo, piso,
/// outro objeto) não dão grupo.
pub(crate) fn alvo_do_desenho(alvo: AlvoDaCaptura) -> Option<AlvoRef> {
    match alvo {
        AlvoDaCaptura::DoObjeto(a) => Some(a),
        _ => None,
    }
}

impl Sessao {
    /// O modelo do cache para `objeto`, e a geometria de onde saiu, se o cache está em dia com o projeto. Um modelo
    /// reparado ao abrir não serve de base para a gravação incremental: o texto da geometria não é o do modelo (a
    /// parte reparada ficaria de fora), então a gravação é a completa.
    pub(crate) fn base_em_cache(
        &self,
        objeto: Id<ObjetoLivre>,
    ) -> Option<(Arc<ModeloLivre>, GeometriaLivre)> {
        let o = self.projeto.modelos_livres().obter(objeto)?;
        self.malhas_livres
            .get(&objeto)
            .filter(|e| e.geometria == o.geometria && !e.reparada)
            .map(|e| (Arc::clone(&e.modelo), e.geometria.clone()))
    }

    /// O `ModeloLivre` da geometria que está no projeto para `objeto`. `None` se o objeto não existe ou não abre.
    ///
    /// Se o cache tem o modelo dessa geometria (a geometria do cache é a do projeto), é uma cópia dele: sem ler o JSON.
    pub(crate) fn modelo_livre_do_projeto(&self, objeto: Id<ObjetoLivre>) -> Option<ModeloLivre> {
        let o = self.projeto.modelos_livres().obter(objeto)?;
        if let Some(e) = self
            .malhas_livres
            .get(&objeto)
            .filter(|e| e.geometria == o.geometria)
        {
            return Some(ModeloLivre::clone(&e.modelo));
        }
        de_geometria(&o.geometria).ok().map(|(m, _)| m)
    }

    /// Grava uma ação de desenho: `operar` mexe no `ModeloLivre` (a porta do núcleo confere e desfaz sozinha se
    /// recusar) e, se a ação disse que mudou, o resultado entra no projeto como um passo com `nome`. Sem mudança, não
    /// há passo nem versão nova do projeto, e o resultado é `None`.
    pub(crate) fn gravar_acao_livre<T, E: fmt::Display>(
        &mut self,
        objeto: Id<ObjetoLivre>,
        nome: &str,
        operar: impl FnOnce(&mut ModeloLivre) -> Result<(T, bool), E>,
    ) -> Result<Option<T>, ErroDesenhoLivre> {
        if self.somente_leitura {
            return Err(ErroDesenhoLivre::SomenteLeitura);
        }
        let base = self.base_em_cache(objeto);
        let mut modelo = match &base {
            Some((pronto, _)) => ModeloLivre::clone(pronto),
            None => self
                .modelo_livre_do_projeto(objeto)
                .ok_or(ErroDesenhoLivre::Inexistente)?,
        };
        let (resultado, mudou) =
            operar(&mut modelo).map_err(|erro| ErroDesenhoLivre::Recusado(erro.to_string()))?;
        if !mudou {
            return Ok(None);
        }
        // Com a base do cache, só as células que mudaram são serializadas (ver `para_geometria_a_partir`).
        let nova = match &base {
            Some((antes, geometria_antes)) => {
                modelo_livre::para_geometria_a_partir(antes, geometria_antes, &modelo)
            }
            None => para_geometria(&modelo),
        }
        .map_err(|erro| ErroDesenhoLivre::Recusado(erro.to_string()))?;
        let limites = arquivo::Limites::default();
        self.gravar_geometria_livre_pronta(objeto, nova, nome, &limites, Some(modelo))?;
        Ok(Some(resultado))
    }

    /// Troca a geometria do objeto no projeto num passo de desfazer com `nome`. Só o diário da transação
    /// (`DiferencaModeloLivre`), sem copiar o objeto. Antes, o teto do arquivo: a geometria que cresce é recusada se o
    /// projeto passaria do limite (B7). Depois da gravação, a malha em cache e a escolha se põem em dia.
    #[cfg(test)]
    pub(crate) fn gravar_geometria_livre(
        &mut self,
        objeto: Id<ObjetoLivre>,
        nova: GeometriaLivre,
        nome: &str,
    ) -> Result<(), ErroDesenhoLivre> {
        let limites = arquivo::Limites::default();
        self.gravar_geometria_livre_com(objeto, nova, nome, &limites)
    }

    /// `gravar_geometria_livre` com os limites do arquivo dados (os testes usam um teto baixo).
    #[cfg(test)]
    pub(crate) fn gravar_geometria_livre_com(
        &mut self,
        objeto: Id<ObjetoLivre>,
        nova: GeometriaLivre,
        nome: &str,
        limites: &arquivo::Limites,
    ) -> Result<(), ErroDesenhoLivre> {
        self.gravar_geometria_livre_pronta(objeto, nova, nome, limites, None)
    }

    /// `gravar_geometria_livre_com`; com `pronto`, o modelo de onde saiu `nova` (a ação o tinha): o cache recebe esse
    /// modelo, sem reler o JSON. Sem ele, o cache é refeito da geometria.
    fn gravar_geometria_livre_pronta(
        &mut self,
        objeto: Id<ObjetoLivre>,
        nova: GeometriaLivre,
        nome: &str,
        limites: &arquivo::Limites,
        pronto: Option<ModeloLivre>,
    ) -> Result<(), ErroDesenhoLivre> {
        let atual = self
            .projeto
            .modelos_livres()
            .obter(objeto)
            .map(|o| o.geometria.clone())
            .ok_or(ErroDesenhoLivre::Inexistente)?;
        let (bytes_nova, bytes_atual) = (nova.bytes_json() as u64, atual.bytes_json() as u64);
        let resto = if bytes_nova > bytes_atual {
            let resto = self.resto_do_arquivo(&atual)?;
            let total = resto.saturating_add(bytes_nova);
            let limite = limites.max_total_json;
            if total > limite {
                return Err(ErroDesenhoLivre::Projeto(format!(
                    "Não há espaço no arquivo para esta forma: com ela, o projeto teria {:.1} MiB de JSON, e o limite é {:.0} MiB. Apague um desenho ou um modelo livre antes. Nada foi alterado.",
                    total as f64 / MIB,
                    limite as f64 / MIB,
                )));
            }
            Some(resto)
        } else {
            None
        };
        let versao_antes = self.versao_do_projeto();
        let para_cache = pronto.is_some().then(|| nova.clone());
        let (_, registro) = self
            .projeto
            .transacao(nome, |tx| {
                tx.alterar(objeto, |o: &mut ObjetoLivre| o.geometria = nova)
            })
            .map_err(|erro| ErroDesenhoLivre::Projeto(erro.to_string()))?;
        self.registrar_passo(registro);
        if let (Some(modelo), Some(geometria)) = (pronto, para_cache) {
            self.guardar_modelo_livre(objeto, geometria, modelo);
        }
        // O resto não muda com a gravação (é o projeto sem este objeto): a versão guardada sobe junto com a do projeto.
        if let (Some(resto), Some(_)) = (resto, self.resto_do_arquivo_guardado) {
            self.resto_do_arquivo_guardado = Some((self.versao_do_projeto(), resto));
        } else if self.versao_do_projeto() != versao_antes {
            self.resto_do_arquivo_guardado = None;
        }
        self.invalidar_cena();
        self.atualizar_malhas_livres();
        self.sincronizar_edicao_livre();
        Ok(())
    }

    /// Quanto do arquivo o projeto ocupa sem a geometria de `atual` (o objeto em edição): medido uma vez, e guardado
    /// com a versão do projeto. Refeito só quando a versão muda (desfazer, refazer ou outra mudança).
    ///
    /// A medida (`ocupacao_json_com_modelo_livre`) já conta a geometria do objeto dentro do projeto e mais uma vez à
    /// parte, então o resto são o total menos as duas cópias.
    fn resto_do_arquivo(&mut self, atual: &GeometriaLivre) -> Result<u64, ErroDesenhoLivre> {
        let versao = self.versao_do_projeto();
        if let Some((v, resto)) = self.resto_do_arquivo_guardado
            && v == versao
        {
            return Ok(resto);
        }
        let total = arquivo::ocupacao_json_com_modelo_livre(&self.projeto, atual)
            .map_err(|erro| {
                ErroDesenhoLivre::Projeto(format!(
                    "Não foi possível medir o projeto no arquivo: {erro}. Nada foi alterado."
                ))
            })?
            .total;
        let bytes_atual = atual.bytes_json() as u64;
        let resto = total.saturating_sub(bytes_atual.saturating_mul(2));
        self.resto_do_arquivo_guardado = Some((versao, resto));
        Ok(resto)
    }

    /// Esvazia o modelo livre (sem nenhuma aresta, face ou instância) num passo. Só para os testes.
    #[cfg(test)]
    pub(crate) fn esvaziar_modelo_livre_para_teste(&mut self, objeto: Id<ObjetoLivre>) {
        let vazia = para_geometria(&ModeloLivre::novo()).expect("modelo vazio");
        self.gravar_geometria_livre(objeto, vazia, "Teste")
            .expect("gravar vazio");
    }

    /// O primeiro clique de um trecho: o ponto vira o início, e a medida em andamento (a trava, a captura do alinhado)
    /// passa a partir dele.
    pub(crate) fn comecar_trecho_de_desenho(
        &mut self,
        objeto_ponto: DVec3,
        mundo: V3,
        alvo: AlvoDaCaptura,
    ) {
        if let Some(e) = self.edicao_livre.as_mut() {
            e.desenho.inicio = Some(PontoDoDesenho {
                objeto: objeto_ponto,
                mundo,
                alvo,
            });
            e.inferencia.ponto_inicial = Some(mundo);
            e.caixa.limpar();
        }
        self.mensagem.clear();
    }

    /// Acaba a sequência de desenho (o início sai, e o grupo também): a próxima linha escolhe o grupo de novo.
    pub(crate) fn acabar_sequencia_de_desenho(&mut self) {
        if let Some(e) = self.edicao_livre.as_mut() {
            e.desenho = EstadoDoDesenho::default();
            e.inferencia.ponto_inicial = None;
        }
    }

    /// O fim de um trecho vira o início do próximo (a sequência segue). Sem o modo aberto, não faz nada.
    fn avancar_trecho_de_desenho(&mut self, objeto_ponto: DVec3, alvo: AlvoDaCaptura) {
        let Some(pecas) = self.pecas_da_edicao() else {
            return;
        };
        let mundo = inferencia::mundo_de_metros(&pecas.transformacao, objeto_ponto);
        if let Some(e) = self.edicao_livre.as_mut() {
            e.desenho.inicio = Some(PontoDoDesenho {
                objeto: objeto_ponto,
                mundo,
                alvo,
            });
            e.inferencia.ponto_inicial = Some(mundo);
        }
    }

    /// Grava o trecho de `a` até `b` (metros do objeto). Devolve `true` se o trecho foi aceito (gravado, ou já existia);
    /// `false` se recusou, e então a mensagem diz por quê e o início fica como estava.
    pub(crate) fn fechar_trecho_de_desenho(
        &mut self,
        a: PontoDoDesenho,
        b: DVec3,
        alvo_b: AlvoDaCaptura,
    ) -> bool {
        let Some(objeto) = self.editando_livre() else {
            return false;
        };
        let grupo_da_sequencia = self.edicao_livre.as_ref().and_then(|e| e.desenho.grupo);
        let alvos = self.alvos_em_dia(objeto);
        let filtro = self.filtro_de_grupo();
        let resultado = self.gravar_acao_livre(objeto, "Desenhar linha", |m| {
            let grupo = match grupo_da_sequencia {
                Some(grupo) => grupo,
                None => {
                    let lugar = lugar_de_alvos(
                        m,
                        alvos.as_deref(),
                        ponto_de_grupo(a.alvo, a.objeto),
                        ponto_de_grupo(alvo_b, b),
                        filtro,
                    );
                    grupo_do_lugar(m, lugar)?
                }
            };
            desenho::desenhar_linha(m, grupo, a.objeto, b, Some(PRAZO_DA_ACAO)).map(
                |d: Desenhado| {
                    let mudou = d.mudou;
                    ((d, grupo), mudou)
                },
            )
        });
        match resultado {
            Err(erro) => {
                self.mensagem = erro.to_string();
                false
            }
            Ok(None) => {
                self.mensagem = "Essa linha já existe: nada mudou.".to_owned();
                self.avancar_trecho_de_desenho(b, alvo_b);
                true
            }
            Ok(Some((d, grupo))) => {
                if let Some(e) = self.edicao_livre.as_mut() {
                    e.desenho.grupo = Some(grupo);
                }
                if d.faces.is_empty() {
                    self.avancar_trecho_de_desenho(b, alvo_b);
                } else {
                    self.acabar_sequencia_de_desenho();
                    self.mensagem = "Face criada: a sequência acabou.".to_owned();
                }
                true
            }
        }
    }

    /// Um clique com a ferramenta Linha: o primeiro ponto começa o trecho; o segundo grava a linha.
    pub(crate) fn clicar_linha(&mut self) {
        self.garantir_captura();
        let Some(captura) = self.edicao_livre.as_ref().and_then(|e| e.captura) else {
            return;
        };
        self.clicar_linha_com(captura);
    }

    /// O clique da linha com a captura dada (a do cursor, ou a do aperto de um arrasto, B6).
    fn clicar_linha_com(&mut self, captura: Captura) {
        let Some(e) = self.edicao_livre.as_ref() else {
            return;
        };
        match e.desenho.inicio {
            None => {
                let objeto = plano_de_desenho::ponto_do_desenho(None, &captura);
                self.comecar_trecho_de_desenho(objeto, captura.ponto, captura.alvo);
                self.mensagem.clear();
            }
            Some(inicio) => {
                let b = plano_de_desenho::ponto_do_desenho(Some(inicio.objeto), &captura);
                if (b - inicio.objeto).length() < MESMO_PONTO_M {
                    self.mensagem =
                        "O segundo ponto é o mesmo do primeiro: escolha outro.".to_owned();
                    return;
                }
                self.fechar_trecho_de_desenho(inicio, b, captura.alvo);
            }
        }
    }

    /// O aperto do botão com uma ferramenta de desenho (B6): a captura do ponto do aperto é feita agora e guardada à
    /// parte, porque o soltar pode vir de outro pixel. Sem o modo, ou com a borracha, não faz nada.
    pub fn desenho_apertar(&mut self, pos: (f64, f64)) {
        if self.edicao_livre.is_none()
            || !matches!(
                self.ferramenta,
                Ferramenta::Linha
                    | Ferramenta::Retangulo
                    | Ferramenta::Circulo
                    | Ferramenta::Puxar
                    | Ferramenta::Offset
                    | Ferramenta::Mover
                    | Ferramenta::Girar
                    | Ferramenta::Escala
            )
        {
            return;
        }
        self.mover_na_edicao_livre(pos);
        if let Some(e) = self.edicao_livre.as_mut() {
            e.desenho.aperto = e.captura.map(|c| (pos, c));
            e.arrasto_do_mover = e.transformar.pegada.is_some();
        }
    }

    /// O soltar do botão com uma ferramenta de desenho (B6). Arrasto (o soltar longe do aperto, mais que `limiar_px`
    /// vezes a escala) sem início ainda vale como clique no aperto e clique na soltura; com início, ou sem arrasto,
    /// vale só o clique da soltura. `id` é a imagem sob o cursor no soltar.
    pub fn soltar_com_desenho(
        &mut self,
        id: u32,
        aperto: (f64, f64),
        solto: (f64, f64),
        mods: Modificadores,
        limiar_px: f64,
    ) {
        // O arrasto do Mover, do Girar ou da Escala que já tinha marcado o primeiro ponto e o perdeu com o botão apertado
        // (Esc, Ctrl+Z) foi cancelado: o soltar não começa outro.
        let marcou = self
            .edicao_livre
            .as_mut()
            .is_some_and(|e| std::mem::take(&mut e.arrasto_do_mover));
        if marcou && self.ferramenta.e_de_transformacao() && !self.mover_tem_pegada() {
            self.fita_mover(solto.0, solto.1);
            return;
        }
        let limiar = limiar_px * self.escala();
        if e_arrasto(aperto, solto, limiar) && self.desenho_esperando_inicio() {
            self.clicar_no_aperto_do_desenho();
        }
        // O soltar é um clique na sua própria captura (a vista pode ter mudado de pixel desde o último movimento).
        self.fita_mover(solto.0, solto.1);
        self.clicar_em(id, solto.0, solto.1, mods);
    }

    /// O primeiro clique de um arrasto com a ferramenta de desenho (B6), feito com a captura guardada no aperto.
    /// Sem aperto guardado, não faz nada.
    pub fn clicar_no_aperto_do_desenho(&mut self) {
        let Some((pos, captura)) = self
            .edicao_livre
            .as_mut()
            .and_then(|e| e.desenho.aperto.take())
        else {
            return;
        };
        match self.ferramenta {
            Ferramenta::Linha => self.clicar_linha_com(captura),
            Ferramenta::Retangulo | Ferramenta::Circulo => {
                self.clicar_retangulo_ou_circulo_com(pos, captura)
            }
            Ferramenta::Puxar => self.clicar_puxar_com(pos, Some(captura)),
            Ferramenta::Offset => self.clicar_offset_com(pos, Some(captura)),
            Ferramenta::Mover => self.clicar_mover_com(pos, Some(captura)),
            Ferramenta::Girar => self.clicar_girar_com(pos, Some(captura)),
            Ferramenta::Escala => self.clicar_escala_com(pos, Some(captura)),
            _ => {}
        }
    }

    /// Enter na caixa de medidas com uma ferramenta de desenho: despacha pela ferramenta ativa. Quem chama
    /// põe a prévia em dia depois (ver `atualizar_previa_do_desenho`).
    pub fn enter_de_desenho(&mut self) {
        match self.ferramenta {
            Ferramenta::Linha => self.enter_linha_de_desenho(),
            Ferramenta::Retangulo | Ferramenta::Circulo => self.enter_retangulo_ou_circulo(),
            Ferramenta::Puxar => self.enter_puxar(),
            Ferramenta::Offset => self.enter_offset(),
            Ferramenta::Mover => self.enter_mover(),
            Ferramenta::Girar => self.enter_girar(),
            Ferramenta::Escala => self.enter_escala(),
            Ferramenta::Selecionar
            | Ferramenta::FitaMetrica
            | Ferramenta::Orbitar
            | Ferramenta::Panoramica
            | Ferramenta::Zoom
            | Ferramenta::Borracha
            | Ferramenta::Pintar
            | Ferramenta::Encaixar => {}
        }
        self.atualizar_previa_do_desenho();
    }

    /// O Enter do campo do rodapé (B1): com uma ferramenta de desenho no modo, é o da ferramenta; senão, o da fita.
    pub fn enter_do_rodape(&mut self) {
        if self.edicao_livre.is_some() && self.ferramenta.e_de_desenho() {
            self.enter_de_desenho();
        } else {
            let _ = self.fita_enter();
        }
    }

    /// Enter com a ferramenta Linha: a medida digitada põe o fim do trecho a essa distância do início, no eixo travado
    /// (no sentido do cursor) ou na direção do cursor. Sem medida digitada, avisa.
    pub(crate) fn enter_linha_de_desenho(&mut self) {
        self.garantir_captura();
        let Some(pecas) = self.pecas_da_edicao() else {
            return;
        };
        let Some(e) = self.edicao_livre.as_ref() else {
            return;
        };
        let Some(inicio) = e.desenho.inicio else {
            self.mensagem = "Clique no ponto inicial antes de digitar a medida.".to_owned();
            return;
        };
        let valor_mm = match e.caixa.valor_mm() {
            Ok(v) => v,
            Err(erro) => {
                self.mensagem = erro.to_string();
                return;
            }
        };
        let direcao = match e.inferencia.trava {
            Some(eixo) => {
                let d_mundo = inferencia::direcao_do_eixo(&pecas.transformacao, eixo);
                let Some(cursor) = e.cursor else {
                    self.mensagem = "Mova o cursor para indicar a direção da medida.".to_owned();
                    return;
                };
                let Some(sentido) = super::edicao_livre::sentido_do_eixo_na_tela(
                    &pecas,
                    inicio.mundo,
                    d_mundo,
                    cursor,
                ) else {
                    self.mensagem = "Mova o cursor para indicar a direção da medida.".to_owned();
                    return;
                };
                let i = match eixo {
                    crate::fita::EixoMundo::X => 0,
                    crate::fita::EixoMundo::Y => 1,
                    crate::fita::EixoMundo::Z => 2,
                };
                let mut unitario = DVec3::ZERO;
                unitario[i] = sentido;
                unitario
            }
            None => {
                let Some(captura) = e.captura else {
                    self.mensagem = "Mova o cursor para indicar a direção da medida.".to_owned();
                    return;
                };
                let v = captura.ponto_objeto - inicio.objeto;
                if v.length() < MESMO_PONTO_M {
                    self.mensagem = "Mova o cursor para indicar a direção da medida.".to_owned();
                    return;
                }
                // Sobre um eixo do objeto (capturado), a direção é o eixo unitário exato (B2): as outras coordenadas
                // do ponto ficam iguais às do início.
                plano_de_desenho::direcao_da_medida(v).unwrap_or(v)
            }
        };
        let b = inicio.objeto + direcao * (valor_mm / 1000.0);
        if self.fechar_trecho_de_desenho(inicio, b, AlvoDaCaptura::Nenhum)
            && let Some(e) = self.edicao_livre.as_mut()
        {
            e.caixa.limpar();
        }
    }
}

#[cfg(test)]
mod testes {
    use crate::{Ferramenta, Sessao};

    fn sessao_com_caixa() -> (Sessao, modelo::Id<modelo::ObjetoLivre>) {
        let mut s = Sessao::nova();
        s.definir_viewport(1000.0, 800.0);
        let id = s.inserir_modelo_livre().expect("inserir");
        (s, id)
    }

    #[test]
    fn ferramenta_de_desenho_fora_do_modo_nao_troca_e_avisa() {
        let (mut s, _) = sessao_com_caixa();
        s.definir_ferramenta(Ferramenta::Linha);
        assert_eq!(s.ferramenta(), Ferramenta::Selecionar);
        assert_eq!(
            s.status(),
            "Entre num modelo livre (duplo clique) para desenhar."
        );
    }

    #[test]
    fn ferramenta_de_desenho_no_modo_troca_e_sair_volta_a_selecionar() {
        let (mut s, id) = sessao_com_caixa();
        s.entrar_na_edicao_livre(id).expect("entrar");
        s.definir_ferramenta(Ferramenta::Retangulo);
        assert_eq!(s.ferramenta(), Ferramenta::Retangulo);
        s.fechar_modo();
        assert_eq!(
            s.ferramenta(),
            Ferramenta::Selecionar,
            "fechar o modo volta a Selecionar"
        );
        assert!(s.editando_livre().is_none());
    }

    #[test]
    fn somente_leitura_nao_deixa_entrar_na_ferramenta_de_desenho() {
        let (mut s, id) = sessao_com_caixa();
        s.entrar_na_edicao_livre(id).expect("entrar");
        s.definir_somente_leitura(true);
        s.definir_ferramenta(Ferramenta::Linha);
        assert_eq!(s.ferramenta(), Ferramenta::Selecionar);
        assert!(s.status().contains("só para leitura"), "{}", s.status());
    }

    fn pixel_de(s: &mut Sessao, p: [f64; 3]) -> (f64, f64) {
        let (w, h) = s.viewport();
        let m = s.camera_vista().matriz_visao_projecao(w / h);
        let (x, y, _) = vista3d::projetar_com(&m, p, w, h).expect("ponto visível");
        (x, y)
    }

    #[test]
    fn linha_solta_sem_face_pega_por_fora_e_o_duplo_clique_entra_no_modo() {
        let (mut s, id) = sessao_com_caixa();
        s.entrar_na_edicao_livre(id).expect("entrar");
        let caixa = {
            let cid = s
                .cena()
                .id_de(vista3d::ReferenciaObjeto::ModeloLivre { objeto: id })
                .expect("na cena");
            s.cena().objeto(cid).expect("objeto").caixa
        };
        let (a, b) = (
            [caixa.min[0], caixa.min[1], caixa.min[2]],
            [caixa.max[0], caixa.max[1], caixa.min[2]],
        );
        // Tira as faces: sobra um modelo vazio, onde uma linha no piso vira a única aresta, sem face.
        s.esvaziar_modelo_livre_para_teste(id);
        s.definir_ferramenta(Ferramenta::Linha);
        let (x0, y0) = pixel_de(&mut s, a);
        s.fita_mover(x0, y0);
        let cid = s
            .cena()
            .id_de(vista3d::ReferenciaObjeto::ModeloLivre { objeto: id })
            .expect("na cena");
        s.clicar_em(cid, x0, y0, crate::Modificadores::default());
        let (x1, y1) = pixel_de(&mut s, b);
        s.fita_mover(x1, y1);
        s.clicar_em(cid, x1, y1, crate::Modificadores::default());
        s.sair_da_edicao_livre();
        let o = s
            .projeto()
            .modelos_livres()
            .obter(id)
            .expect("com uma linha, o modelo fica");
        let (m, _) = modelo_livre::de_geometria(&o.geometria).expect("abre");
        assert_eq!(m.modelo().faces.len(), 0, "nenhuma face: é só a linha");
        // O meio da linha, por fora: o clique seleciona o modelo (a linha está ao alcance e não há sólido atrás dela).
        let meio = [
            (a[0] + b[0]) / 2.0,
            (a[1] + b[1]) / 2.0,
            (a[2] + b[2]) / 2.0,
        ];
        let (x, y) = pixel_de(&mut s, meio);
        s.clicar_em(0, x, y, crate::Modificadores::default());
        assert!(
            s.selecao()
                .itens()
                .any(|i| matches!(i, crate::selecao::Item::ModeloLivre(m) if m == id)),
            "o clique na linha solta escolhe o modelo"
        );
        s.duplo_clique_em(0, x, y);
        assert!(
            s.editando_livre().is_some(),
            "o duplo clique na linha entra no modo"
        );
    }

    #[test]
    fn modelo_vazio_nao_quebra_enquadrar_nem_a_proxima_insercao() {
        let (mut s, id) = sessao_com_caixa();
        s.entrar_na_edicao_livre(id).expect("entrar");
        s.esvaziar_modelo_livre_para_teste(id);
        s.enquadrar_tudo();
        assert!(s.cena().caixa().e_vazia() || s.cena().caixa().min.iter().all(|c| c.is_finite()));
        s.sair_da_edicao_livre();
        assert!(
            s.projeto().modelos_livres().obter(id).is_none(),
            "o vazio saiu"
        );
        let novo = s.inserir_modelo_livre();
        assert!(novo.is_ok(), "{novo:?}");
        let x = s.cena().caixa();
        assert!(x.min.iter().chain(&x.max).all(|c| c.is_finite()), "{x:?}");
    }

    #[test]
    fn abrir_tira_o_vazio_sem_historico_e_sem_marcar_alteracao() {
        let (mut s, id) = sessao_com_caixa();
        s.esvaziar_modelo_livre_para_teste(id);
        s.marcar_como_salvo();
        let versao = s.versao_do_projeto();
        s.tirar_modelos_livres_vazios_ao_abrir();
        assert!(
            s.projeto().modelos_livres().obter(id).is_none(),
            "o vazio sai"
        );
        assert_eq!(s.versao_do_projeto(), versao, "fora do histórico");
        assert!(!s.alterado(), "e o projeto não fica alterado");
    }

    #[test]
    fn somente_leitura_nao_tira_o_vazio_ao_abrir() {
        let (mut s, id) = sessao_com_caixa();
        s.esvaziar_modelo_livre_para_teste(id);
        s.definir_somente_leitura(true);
        s.tirar_modelos_livres_vazios_ao_abrir();
        assert!(s.projeto().modelos_livres().obter(id).is_some());
    }

    #[test]
    fn desfazer_a_remocao_do_vazio_desfaz_o_passo_que_esvaziou() {
        let (mut s, id) = sessao_com_caixa();
        s.entrar_na_edicao_livre(id).expect("entrar");
        let antes = s
            .projeto()
            .modelos_livres()
            .obter(id)
            .expect("objeto")
            .geometria
            .clone();
        s.esvaziar_modelo_livre_para_teste(id);
        s.sair_da_edicao_livre();
        assert!(s.projeto().modelos_livres().obter(id).is_none());
        s.desfazer();
        let o = s
            .projeto()
            .modelos_livres()
            .obter(id)
            .expect("volta com a geometria");
        assert_eq!(
            o.geometria, antes,
            "desfazer a remoção desfaz também o esvaziamento"
        );
        s.refazer();
        assert!(
            s.projeto().modelos_livres().obter(id).is_none(),
            "refazer refaz os dois: o vazio sai de novo"
        );
    }

    #[test]
    fn sair_com_modelo_vazio_tira_o_objeto_num_passo() {
        let (mut s, id) = sessao_com_caixa();
        s.entrar_na_edicao_livre(id).expect("entrar");
        s.esvaziar_modelo_livre_para_teste(id);
        let versao = s.versao_do_projeto();
        s.sair_da_edicao_livre();
        assert!(
            s.projeto().modelos_livres().obter(id).is_none(),
            "o vazio sai"
        );
        assert!(s.editando_livre().is_none());
        assert!(
            s.versao_do_projeto() > versao,
            "a saída é uma mudança do projeto"
        );
    }

    #[test]
    fn sair_com_modelo_com_geometria_nao_tira_nada() {
        let (mut s, id) = sessao_com_caixa();
        s.entrar_na_edicao_livre(id).expect("entrar");
        s.sair_da_edicao_livre();
        assert!(s.projeto().modelos_livres().obter(id).is_some());
    }

    #[test]
    fn fechar_o_modo_com_modelo_vazio_nao_tira_nada() {
        let (mut s, id) = sessao_com_caixa();
        s.entrar_na_edicao_livre(id).expect("entrar");
        s.esvaziar_modelo_livre_para_teste(id);
        s.fechar_modo();
        assert!(
            s.projeto().modelos_livres().obter(id).is_some(),
            "abrir ou fechar projeto não tira o objeto"
        );
    }

    #[test]
    fn somente_leitura_nao_tira_o_vazio_ao_sair() {
        let (mut s, id) = sessao_com_caixa();
        s.entrar_na_edicao_livre(id).expect("entrar");
        s.esvaziar_modelo_livre_para_teste(id);
        s.definir_somente_leitura(true);
        s.sair_da_edicao_livre();
        assert!(s.projeto().modelos_livres().obter(id).is_some());
    }

    #[test]
    fn entrar_em_outro_objeto_sai_do_primeiro_e_tira_o_vazio() {
        let (mut s, primeiro) = sessao_com_caixa();
        s.entrar_na_edicao_livre(primeiro).expect("entrar");
        s.esvaziar_modelo_livre_para_teste(primeiro);
        let segundo = s.inserir_modelo_livre().expect("segundo");
        s.entrar_na_edicao_livre(segundo)
            .expect("entrar no segundo");
        assert_eq!(s.editando_livre(), Some(segundo));
        assert!(s.projeto().modelos_livres().obter(primeiro).is_none());
    }
}

/// Os trechos de uma forma, em mm no mundo, para a prévia: as arestas de um retângulo, ou de um polígono de círculo.
pub(crate) fn linhas_da_forma(forma: &Forma, t: &Transformacao) -> Vec<vista3d::Linha3d> {
    let cor = [20, 90, 220, 255];
    let pontos: Vec<DVec3> = match forma {
        Forma::Retangulo(c) => c.to_vec(),
        Forma::Circulo {
            centro,
            normal,
            u,
            raio,
            lados,
        } => {
            let v = normal.cross(*u);
            (0..*lados)
                .map(|k| {
                    let ang = std::f64::consts::TAU * k as f64 / *lados as f64;
                    *centro + (*u * ang.cos() + v * ang.sin()) * *raio
                })
                .collect()
        }
    };
    let n = pontos.len();
    let mut linhas: Vec<vista3d::Linha3d> = (0..n)
        .map(|i| vista3d::Linha3d {
            a: inferencia::mundo_de_metros(t, pontos[i]),
            b: inferencia::mundo_de_metros(t, pontos[(i + 1) % n]),
            cor,
        })
        .collect();
    // O raio do círculo: do centro até o primeiro vértice (a direção do cursor, ou da medida).
    if let Forma::Circulo { centro, .. } = forma {
        linhas.push(vista3d::Linha3d {
            a: inferencia::mundo_de_metros(t, *centro),
            b: inferencia::mundo_de_metros(t, pontos[0]),
            cor: COR_DO_RAIO,
        });
    }
    linhas
}

/// Cor do raio na prévia do círculo (a mesma linha de referência da fita).
const COR_DO_RAIO: [u8; 4] = [120, 120, 120, 255];

/// As medidas correntes de uma forma, para o rodapé (B4): os dois lados do retângulo, ou o raio e os lados do círculo.
/// Em mm, com a mesma formatação da fita.
pub(crate) fn medidas_da_forma(forma: &Forma) -> String {
    let mm = |m: f64| crate::medida::formatar_mm(m * 1000.0);
    match forma {
        Forma::Retangulo(c) => format!(
            "Medidas: {} x {}",
            mm((c[1] - c[0]).length()),
            mm((c[3] - c[0]).length())
        ),
        Forma::Circulo { raio, lados, .. } => format!("Raio {}, {} lados", mm(*raio), lados),
    }
}

/// Direção do mundo para o sistema do objeto (sem a translação), unitária.
pub(crate) fn direcao_no_objeto(t: &Transformacao, d: vista3d::matematica::V3) -> DVec3 {
    let v = t.inversa().aplicar_vetor(d);
    DVec3::new(v[0], v[1], v[2]).normalize_or_zero()
}

/// Direção, no sistema do objeto, de `ponto` (metros) para o observador, unitária (zero se o olho está no ponto). Na
/// perspectiva é `olho - ponto`. Na paralela o olho é só a origem do raio: com zoom, o alvo anda até o canto e o olho
/// sai da reta de visão do ponto, então `olho - ponto` erra. Lá vale o contrário da direção de visão, igual para todo
/// ponto.
pub(crate) fn direcao_para_o_observador(
    camera: &CameraVista,
    t: &Transformacao,
    ponto: DVec3,
) -> DVec3 {
    match camera.projecao {
        modelo::Projecao::Perspectiva { .. } => {
            (inferencia::ponto_objeto_de_mundo(t, camera.olho) - ponto).normalize_or_zero()
        }
        modelo::Projecao::Ortogonal { .. } => {
            let d = camera.direcao_de_visao();
            direcao_no_objeto(t, [-d[0], -d[1], -d[2]])
        }
    }
}

/// Índice do eixo travado (X, Y, Z do objeto), se há trava.
pub(crate) fn indice_da_trava(trava: Option<EixoMundo>) -> Option<usize> {
    trava.map(|e| match e {
        EixoMundo::X => 0,
        EixoMundo::Y => 1,
        EixoMundo::Z => 2,
    })
}

/// O plano que vale agora: a trava de eixo (se há) é a normal; senão, a que o primeiro clique fixou. Devolve a origem,
/// a normal e, se o plano veio de uma face e a trava não o mudou, a normal da face (a orientação dela vale).
fn plano_atual(plano: PlanoDoClique, trava: Option<EixoMundo>) -> (DVec3, DVec3, Option<DVec3>) {
    match indice_da_trava(trava) {
        Some(i) => (plano.origem, EIXOS_DO_OBJETO[i], None),
        None => (
            plano.origem,
            plano.normal,
            plano.da_face.then_some(plano.normal),
        ),
    }
}

/// Se a captura aponta para geometria ou guia (o ponto dela vale); as outras (face, piso, eixo) valem pelo raio.
pub(crate) fn captura_exata(tipo: TipoCaptura) -> bool {
    matches!(
        tipo,
        TipoCaptura::Ponta
            | TipoCaptura::Origem
            | TipoCaptura::Meio
            | TipoCaptura::Aresta
            | TipoCaptura::Alinhado
            | TipoCaptura::PontoGuia
            | TipoCaptura::Guia
    )
}

/// O segundo ponto de um retângulo ou círculo, no plano (B4): ponta, meio, aresta, origem e alinhado são projetados no
/// plano; o resto (face, piso, o que sobrar) é o raio do cursor cortando o plano. `captura` é a do cursor em `pos`, sem
/// trava nem ponto inicial (quem chama a faz). `None` se o raio não corta o plano (paralelo, atrás da câmera ou a mais
/// de 100 m).
pub(crate) fn segundo_ponto_no_plano(
    pecas: &Pecas,
    pos: (f64, f64),
    captura: Option<&Captura>,
    origem: DVec3,
    normal: DVec3,
    t: &Transformacao,
) -> Option<DVec3> {
    if let Some(c) = captura
        && captura_exata(c.tipo)
    {
        return Some(plano_de_desenho::projetar_no_plano(
            c.ponto_objeto,
            origem,
            normal,
        ));
    }
    let raio = pecas
        .camera
        .raio_do_pixel(pos.0, pos.1, pecas.viewport.0, pecas.viewport.1)?;
    let olho = inferencia::ponto_objeto_de_mundo(t, raio.origem);
    let direcao = direcao_no_objeto(t, raio.direcao);
    plano_de_desenho::intersecao_raio_plano(olho, direcao, origem, normal, ALCANCE_DO_DESENHO_M)
}

/// Até onde o cursor conta para um ponto do plano (metros, a partir da câmera). Além disso, não há prévia.
const ALCANCE_DO_DESENHO_M: f64 = 100.0;

/// A normal da face que vale como plano do segundo ponto (B4, rodada 5), ou `None` se o plano guardado fica.
///
/// O primeiro clique no canto da caixa pode acertar a face da frente, e não a de cima: o plano guardado é o dela, e o
/// segundo canto (no topo) cairia numa aresta. Então, sem trava, vale a face do objeto em edição que contém o ponto
/// inicial e o segundo ponto capturado (não o projetado), quando este está fora do plano guardado. Só se procura quando
/// o ponto inicial está numa ponta, numa aresta ou numa guia. Da ponta e da aresta, só nas faces que as tocam; a guia não
/// diz em que faces está (um ponto-guia a 300 mm do canto está na aresta, e ela é de duas faces), e vale qualquer uma.
///
/// Havendo mais de uma, vale a que está de frente para o observador (ver `direcao_para_o_observador`); entre as de
/// frente, a de menor id. Se a única que contém os dois pontos está de costas, ela vale mesmo assim: é uma folha solta
/// vista pelo avesso, e o plano guardado não serve para ela.
fn normal_da_face_do_segundo_ponto(
    pecas: &Pecas,
    inicio: PontoDoDesenho,
    plano: PlanoDoClique,
    captura: &Captura,
) -> Option<DVec3> {
    let q = captura.ponto_objeto;
    // Já está no plano guardado (1e-3 mm): nada muda.
    if (q - plano.origem).dot(plano.normal).abs() <= plano_de_desenho::TOLERANCIA_DO_PLANO_M {
        return None;
    }
    let candidatas: Vec<&modelo_livre::alvos::AlvoFace> = match inicio.alvo {
        AlvoDaCaptura::Guia(_) => pecas.alvos.faces.iter().collect(),
        alvo => {
            let vertices = match alvo_do_desenho(alvo)? {
                AlvoRef::Vertice(v) => vec![v],
                AlvoRef::Aresta(a) => pecas.alvos.aresta(a)?.vertices.to_vec(),
                AlvoRef::Face(_) | AlvoRef::Instancia(_) | AlvoRef::Grupo(_) => return None,
            };
            vertices
                .into_iter()
                .flat_map(|v| pecas.alvos.faces_que_tocam(v))
                .collect()
        }
    };
    // A chave: (de costas para o observador, id). Falso vem antes, então as de frente ganham; no empate, a de menor id.
    let para_o_observador =
        direcao_para_o_observador(&pecas.camera, &pecas.transformacao, inicio.objeto);
    let mut melhor: Option<((bool, u32), DVec3)> = None;
    for f in candidatas {
        if !plano_de_desenho::esta_na_face(&f.triangulos, inicio.objeto)
            || !plano_de_desenho::esta_na_face(&f.triangulos, q)
        {
            continue;
        }
        let chave = (f.normal.dot(para_o_observador) <= 0.0, f.id);
        if melhor.is_none_or(|(k, _)| chave < k) {
            melhor = Some((chave, f.normal));
        }
    }
    melhor.map(|(_, normal)| normal)
}

/// O plano e o segundo ponto de um retângulo ou círculo com o cursor em `pos` (B4, rodada 5). É a conta da ferramenta
/// inteira: a prévia, o clique, o arrasto e o Enter (com o cursor) passam por aqui, para o que se vê ser o que se grava.
/// Devolve a origem, a normal, a normal da face (se o plano veio de uma) e o segundo ponto (`None` sem ponto no plano).
/// Com trava de eixo, a trava manda e não se procura face.
pub(crate) fn plano_e_segundo_ponto(
    pecas: &Pecas,
    pos: (f64, f64),
    inicio: PontoDoDesenho,
    plano: PlanoDoClique,
    trava: Option<EixoMundo>,
) -> (DVec3, DVec3, Option<DVec3>, Option<DVec3>) {
    let livre = EstadoDaInferencia::default();
    let captura = inferencia::capturar(&pecas.contexto(), &livre, pos);
    let (origem, normal, da_face) = match (trava, captura.as_ref()) {
        (None, Some(c)) => match normal_da_face_do_segundo_ponto(pecas, inicio, plano, c) {
            Some(n) => (plano.origem, n, Some(n)),
            None => plano_atual(plano, None),
        },
        _ => plano_atual(plano, trava),
    };
    let p2 = segundo_ponto_no_plano(
        pecas,
        pos,
        captura.as_ref(),
        origem,
        normal,
        &pecas.transformacao,
    );
    (origem, normal, da_face, p2)
}

/// Separa "600;400" ou "600x400" em duas medidas, em mm. Um número só, ou texto que não se lê, é recusado com a frase
/// de B4.
fn medidas_do_retangulo_digitadas(texto: &str) -> Result<(f64, f64), String> {
    const AJUDA: &str = "Digite as duas medidas, por exemplo 600;400.";
    let partes: Vec<&str> = texto.split([';', 'x', 'X']).collect();
    if partes.len() != 2 || partes.iter().any(|p| p.trim().is_empty()) {
        return Err(AJUDA.to_owned());
    }
    let mut medidas = [0.0; 2];
    for (k, parte) in partes.iter().enumerate() {
        medidas[k] = ler_medida(parte.trim()).map_err(|e| e.to_string())?;
    }
    Ok((medidas[0], medidas[1]))
}

/// Monta a forma de um retângulo ou círculo no plano (B4). Com `texto` digitado, as medidas dele mandam (o sentido vem
/// do cursor, `p2`, quando há); sem texto, a forma vai até o cursor (`p2`). `Err` com a frase para quem usa.
#[allow(clippy::too_many_arguments)]
fn montar_forma(
    ferramenta: Ferramenta,
    origem: DVec3,
    normal: DVec3,
    da_face: Option<DVec3>,
    p2: Option<DVec3>,
    texto: &str,
    subida: DVec3,
    vista: DVec3,
    lados: usize,
) -> Result<Forma, String> {
    let (u, v) = plano_de_desenho::lados_do_plano(normal, subida);
    let desejada = plano_de_desenho::normal_desejada(normal, da_face, subida, vista);
    let d = p2.map(|p| p - origem);
    let sinal = |x: Option<f64>| {
        if x.is_some_and(|x| x < 0.0) {
            -1.0
        } else {
            1.0
        }
    };
    let dir_circulo = |d: Option<DVec3>| {
        d.map(|d| (d - normal * d.dot(normal)).normalize_or_zero())
            .filter(|x| *x != DVec3::ZERO)
            .unwrap_or(u)
    };
    match ferramenta {
        Ferramenta::Retangulo => {
            let (a, b) = if texto.trim().is_empty() {
                let d = d.ok_or_else(|| "Aponte para o segundo canto.".to_owned())?;
                (d.dot(u), d.dot(v))
            } else {
                let (l1, l2) = medidas_do_retangulo_digitadas(texto)?;
                (
                    sinal(d.map(|d| d.dot(u))) * l1 / 1000.0,
                    sinal(d.map(|d| d.dot(v))) * l2 / 1000.0,
                )
            };
            Ok(Forma::Retangulo(plano_de_desenho::cantos_do_retangulo(
                origem, u, v, a, b, desejada,
            )))
        }
        _ => {
            let (raio, u_circulo) = if texto.trim().is_empty() {
                let d = d.ok_or_else(|| "Aponte para o raio do círculo.".to_owned())?;
                let no_plano = d - normal * d.dot(normal);
                (no_plano.length(), dir_circulo(Some(d)))
            } else {
                let raio = ler_medida(texto.trim()).map_err(|e| e.to_string())? / 1000.0;
                (raio, dir_circulo(d))
            };
            if !raio.is_finite() || raio <= 0.0 {
                return Err("O raio do círculo tem de ser maior que zero.".to_owned());
            }
            Ok(Forma::Circulo {
                centro: origem,
                normal: desejada,
                u: u_circulo,
                raio,
                lados,
            })
        }
    }
}

/// Vista e subida no sistema do objeto, a partir de `origem`: para a orientação da face (B4).
fn vista_e_subida(pecas: &Pecas, t: &Transformacao, origem: DVec3) -> (DVec3, DVec3) {
    let vista = direcao_para_o_observador(&pecas.camera, t, origem);
    let subida = direcao_no_objeto(t, [0.0, 0.0, 1.0]);
    (vista, subida)
}

/// O plano do primeiro clique (B4): a face sob o cursor, se o ponto capturado está nela; senão, o da vista. É o de baixo,
/// sem a trava: a trava, se houver, vale por cima em `plano_atual`, e soltá-la volta a este plano.
pub(crate) fn plano_do_clique(pecas: &Pecas, pos: (f64, f64), captura: &Captura) -> PlanoDoClique {
    let t = pecas.transformacao;
    let origem = plano_de_desenho::ponto_do_desenho(None, captura);
    let vista = direcao_para_o_observador(&pecas.camera, &t, origem);
    // A face sob o cursor vale se o ponto capturado está nela (1e-6 m, ou 1e-3 mm).
    let face =
        inferencia::face_sob_o_cursor(&pecas.contexto(), pos).and_then(|(acerto, n_mundo)| {
            let folga = (captura.ponto[0] - acerto.ponto[0]) * n_mundo[0]
                + (captura.ponto[1] - acerto.ponto[1]) * n_mundo[1]
                + (captura.ponto[2] - acerto.ponto[2]) * n_mundo[2];
            (folga.abs() <= 1e-3).then(|| direcao_no_objeto(&t, n_mundo))
        });
    PlanoDoClique {
        origem,
        normal: plano_de_desenho::normal_do_plano(None, face, vista),
        da_face: face.is_some(),
    }
}

impl Sessao {
    /// Um clique com Retângulo ou Círculo. O primeiro fixa o plano (B4) e o início; o segundo grava a forma. Sem o
    /// segundo ponto no plano (sem interseção, atrás da câmera ou longe demais), o clique não faz nada.
    pub(crate) fn clicar_retangulo_ou_circulo(&mut self, pos: (f64, f64)) {
        self.garantir_captura();
        let Some(captura) = self.edicao_livre.as_ref().and_then(|e| e.captura) else {
            return;
        };
        self.clicar_retangulo_ou_circulo_com(pos, captura);
    }

    /// O clique do retângulo ou do círculo com a captura dada (a do cursor em `pos`, ou a do aperto de um arrasto).
    fn clicar_retangulo_ou_circulo_com(&mut self, pos: (f64, f64), captura: Captura) {
        let Some(pecas) = self.pecas_da_edicao() else {
            return;
        };
        let Some(e) = self.edicao_livre.as_ref() else {
            return;
        };
        let (inicio, plano, trava) = (e.desenho.inicio, e.desenho.plano, e.inferencia.trava);
        let t = pecas.transformacao;
        match inicio {
            None => {
                let plano = plano_do_clique(&pecas, pos, &captura);
                self.comecar_trecho_de_desenho(plano.origem, captura.ponto, captura.alvo);
                if let Some(e) = self.edicao_livre.as_mut() {
                    e.desenho.plano = Some(plano);
                }
                self.mensagem.clear();
            }
            Some(inicio) => {
                let Some(plano) = plano else {
                    return;
                };
                let (origem, normal, da_face, p2) =
                    plano_e_segundo_ponto(&pecas, pos, inicio, plano, trava);
                let Some(p2) = p2 else {
                    self.mensagem = "Sem ponto no plano: aponte para o desenho.".to_owned();
                    return;
                };
                let (vista, subida) = vista_e_subida(&pecas, &t, origem);
                let lados = self.lados_do_circulo;
                match montar_forma(
                    self.ferramenta,
                    origem,
                    normal,
                    da_face,
                    Some(p2),
                    "",
                    subida,
                    vista,
                    lados,
                ) {
                    Ok(forma) => self.gravar_forma(forma, inicio, captura.alvo),
                    Err(erro) => self.mensagem = erro,
                }
            }
        }
    }

    /// Grava a forma de um retângulo ou círculo como um passo. A forma é de um passo: a sequência acaba depois de
    /// gravada (ou de já existir). Recusada, o início fica e a mensagem diz por quê.
    fn gravar_forma(&mut self, forma: Forma, inicio: PontoDoDesenho, alvo_p2: AlvoDaCaptura) {
        let Some(objeto) = self.editando_livre() else {
            return;
        };
        let (nome, rotulo, titulo) = match forma {
            Forma::Retangulo(_) => ("Desenhar retângulo", "retângulo", "Retângulo"),
            Forma::Circulo { .. } => ("Desenhar círculo", "círculo", "Círculo"),
        };
        let grupo_da_sequencia = self.edicao_livre.as_ref().and_then(|e| e.desenho.grupo);
        let (ponto_a, ponto_b) = pontos_da_forma(&forma);
        let alvos = self.alvos_em_dia(objeto);
        let filtro = self.filtro_de_grupo();
        let resultado = self.gravar_acao_livre(objeto, nome, |m| {
            let grupo = match grupo_da_sequencia {
                Some(grupo) => grupo,
                None => {
                    let lugar = lugar_de_alvos(
                        m,
                        alvos.as_deref(),
                        ponto_de_grupo(inicio.alvo, ponto_a),
                        ponto_de_grupo(alvo_p2, ponto_b),
                        filtro,
                    );
                    grupo_do_lugar(m, lugar)?
                }
            };
            let r = match forma {
                Forma::Retangulo(cantos) => {
                    desenho::desenhar_retangulo(m, grupo, cantos, Some(PRAZO_DA_ACAO))
                }
                Forma::Circulo {
                    centro,
                    normal,
                    u,
                    raio,
                    lados,
                } => desenho::desenhar_circulo(
                    m,
                    grupo,
                    centro,
                    normal,
                    u,
                    raio,
                    lados,
                    Some(PRAZO_DA_ACAO),
                ),
            };
            r.map(|d: Desenhado| {
                let mudou = d.mudou;
                ((d, grupo), mudou)
            })
        });
        match resultado {
            Err(erro) => self.mensagem = erro.to_string(),
            Ok(None) => {
                self.acabar_sequencia_de_desenho();
                self.mensagem = format!("Esse {rotulo} já existe: nada mudou.");
            }
            Ok(Some((_, grupo))) => {
                if let Some(e) = self.edicao_livre.as_mut() {
                    e.desenho.grupo = Some(grupo);
                }
                self.acabar_sequencia_de_desenho();
                self.mensagem = format!("{titulo} desenhado.");
            }
        }
    }

    /// Enter com Retângulo ou Círculo: a medida digitada põe a forma (`600;400` ou o raio). `32l` ou `32s` muda o número
    /// de lados do círculo. Sem início, avisa.
    pub(crate) fn enter_retangulo_ou_circulo(&mut self) {
        self.garantir_captura();
        let Some(pecas) = self.pecas_da_edicao() else {
            return;
        };
        let Some(e) = self.edicao_livre.as_ref() else {
            return;
        };
        let texto = e.caixa.texto().trim().to_owned();
        let ferramenta = self.ferramenta;
        // `32l` e `32s`: o número de lados do círculo (3 a 360), que fica até fechar o programa. Vale antes do centro,
        // como o rodapé oferece (a medida de forma é que precisa do primeiro ponto).
        if ferramenta == Ferramenta::Circulo
            && let Some(numero) = texto.strip_suffix(['l', 's', 'L', 'S'])
        {
            match numero.trim().parse::<usize>() {
                Ok(n) if (3..=360).contains(&n) => {
                    self.lados_do_circulo = n;
                    if let Some(e) = self.edicao_livre.as_mut() {
                        e.caixa.limpar();
                    }
                    self.mensagem = format!("Círculo com {n} lados.");
                }
                _ => self.mensagem = "O círculo tem de ter de 3 a 360 lados.".to_owned(),
            }
            return;
        }
        let (Some(inicio), Some(plano)) = (e.desenho.inicio, e.desenho.plano) else {
            self.mensagem = "Clique no ponto inicial antes de digitar a medida.".to_owned();
            return;
        };
        let cursor = e.cursor;
        let trava = e.inferencia.trava;
        let t = pecas.transformacao;
        let (origem, normal, da_face, p2) = match cursor {
            Some(pos) => plano_e_segundo_ponto(&pecas, pos, inicio, plano, trava),
            None => {
                let (origem, normal, da_face) = plano_atual(plano, trava);
                (origem, normal, da_face, None)
            }
        };
        let (vista, subida) = vista_e_subida(&pecas, &t, origem);
        let lados = self.lados_do_circulo;
        match montar_forma(
            ferramenta, origem, normal, da_face, p2, &texto, subida, vista, lados,
        ) {
            Ok(forma) => {
                if let Some(e) = self.edicao_livre.as_mut() {
                    e.caixa.limpar();
                }
                self.gravar_forma(forma, inicio, AlvoDaCaptura::Nenhum);
            }
            Err(erro) => self.mensagem = erro,
        }
    }

    /// A prévia de um retângulo ou círculo: a forma até o cursor, ou a da medida digitada (quando ela se lê). Sem
    /// início, ou sem plano, não há prévia. Refeita a cada movimento e a cada tecla da caixa.
    pub(crate) fn atualizar_previa_do_desenho(&mut self) {
        if self.ferramenta == Ferramenta::Puxar {
            self.atualizar_previa_do_puxar();
            return;
        }
        if self.ferramenta == Ferramenta::Offset {
            self.atualizar_previa_do_offset();
            return;
        }
        if self.ferramenta.e_de_transformacao() {
            self.atualizar_previa_da_transformacao();
            return;
        }
        let Some(e) = self.edicao_livre.as_ref() else {
            return;
        };
        let (Some(inicio), Some(plano)) = (e.desenho.inicio, e.desenho.plano) else {
            if let Some(e) = self.edicao_livre.as_mut() {
                e.desenho.previa.clear();
            }
            return;
        };
        let texto = e.caixa.texto().trim().to_owned();
        let cursor = e.cursor;
        let trava = e.inferencia.trava;
        let ferramenta = self.ferramenta;
        let lados = self.lados_do_circulo;
        let (previa, medidas) = match self.pecas_da_edicao() {
            Some(pecas) => {
                let t = pecas.transformacao;
                let (origem, normal, da_face, p2) = match cursor {
                    Some(pos) => plano_e_segundo_ponto(&pecas, pos, inicio, plano, trava),
                    None => {
                        let (origem, normal, da_face) = plano_atual(plano, trava);
                        (origem, normal, da_face, None)
                    }
                };
                let (vista, subida) = vista_e_subida(&pecas, &t, origem);
                match montar_forma(
                    ferramenta, origem, normal, da_face, p2, &texto, subida, vista, lados,
                ) {
                    Ok(forma) => (linhas_da_forma(&forma, &t), Some(medidas_da_forma(&forma))),
                    Err(_) => (Vec::new(), None),
                }
            }
            None => (Vec::new(), None),
        };
        if let Some(e) = self.edicao_livre.as_mut() {
            e.desenho.previa = previa;
            e.desenho.medidas = medidas;
        }
    }
}

#[cfg(test)]
mod teto_do_arquivo {
    use super::*;

    fn sessao_com_caixa() -> (Sessao, Id<ObjetoLivre>) {
        let mut s = Sessao::nova();
        let id = s.inserir_modelo_livre().expect("inserir");
        (s, id)
    }

    /// Uma geometria com uma aresta a mais que a caixa (um desenho de linha), montada pelo núcleo.
    fn caixa_com_linha(s: &Sessao, id: Id<ObjetoLivre>) -> GeometriaLivre {
        let mut m = s.modelo_livre_do_projeto(id).expect("abre");
        desenho::desenhar_linha(
            &mut m,
            None,
            DVec3::new(0.1, 0.1, 0.1),
            DVec3::new(0.2, 0.1, 0.1),
            Some(PRAZO_DA_ACAO),
        )
        .expect("linha");
        para_geometria(&m).expect("geometria")
    }

    #[test]
    fn geometria_que_cresce_e_recusada_quando_passa_do_teto_e_o_projeto_nao_muda() {
        let (mut s, id) = sessao_com_caixa();
        let antes = s
            .projeto()
            .modelos_livres()
            .obter(id)
            .expect("objeto")
            .geometria
            .clone();
        let versao = s.versao_do_projeto();
        let nova = caixa_com_linha(&s, id);
        // O arquivo depois da troca: o projeto sem o objeto mais a geometria nova. Um byte a menos que isso recusa.
        let medido = arquivo::ocupacao_json_com_modelo_livre(s.projeto(), &antes)
            .expect("medida")
            .total;
        let depois_da_troca = medido - 2 * antes.bytes_json() as u64 + nova.bytes_json() as u64;
        let apertado = arquivo::Limites {
            max_total_json: depois_da_troca - 1,
            ..arquivo::Limites::default()
        };
        let erro = s
            .gravar_geometria_livre_com(id, nova.clone(), "Desenhar linha", &apertado)
            .expect_err("recusada");
        assert!(
            erro.to_string().contains("Não há espaço no arquivo"),
            "{erro}"
        );
        assert_eq!(s.versao_do_projeto(), versao, "o projeto não mudou");
        assert_eq!(
            s.projeto()
                .modelos_livres()
                .obter(id)
                .expect("objeto")
                .geometria,
            antes
        );
        // No limite exato, a mesma gravação passa.
        let exato = arquivo::Limites {
            max_total_json: depois_da_troca,
            ..arquivo::Limites::default()
        };
        s.gravar_geometria_livre_com(id, nova, "Desenhar linha", &exato)
            .expect("no limite exato passa");
    }

    #[test]
    fn geometria_que_encolhe_passa_mesmo_com_teto_baixo() {
        let (mut s, id) = sessao_com_caixa();
        let limites = arquivo::Limites {
            max_total_json: 1,
            ..arquivo::Limites::default()
        };
        let vazia = para_geometria(&ModeloLivre::novo()).expect("vazia");
        s.gravar_geometria_livre_com(id, vazia, "Teste", &limites)
            .expect("encolher não cresce o arquivo");
        assert!(s.projeto().modelos_livres().obter(id).is_some());
    }

    #[test]
    fn resto_do_arquivo_e_medido_uma_vez_por_versao() {
        let (mut s, id) = sessao_com_caixa();
        let atual = s
            .projeto()
            .modelos_livres()
            .obter(id)
            .expect("objeto")
            .geometria
            .clone();
        let nova = caixa_com_linha(&s, id);
        let limites = arquivo::Limites::default();
        s.gravar_geometria_livre_com(id, nova.clone(), "Desenhar linha", &limites)
            .expect("gravar");
        let guardado = s
            .resto_do_arquivo_guardado
            .expect("guardado depois da gravação");
        assert_eq!(
            guardado.0,
            s.versao_do_projeto(),
            "a versão guardada sobe com a do projeto"
        );
        // O resto guardado é o projeto sem o objeto: o total medido, menos as duas cópias da geometria.
        let total = arquivo::ocupacao_json_com_modelo_livre(s.projeto(), &nova)
            .expect("medida")
            .total;
        assert_eq!(guardado.1, total - 2 * nova.bytes_json() as u64);
        let _ = atual;
    }
}

/// O círculo inteiro de uma aresta: as arestas do mesmo `curva` no mesmo grupo (B4, B5). Aresta sem curva dá só ela.
pub(crate) fn arestas_do_mesmo_circulo(
    alvos: &modelo_livre::AlvosLivres,
    aresta: AlvoRef,
) -> Vec<AlvoRef> {
    let AlvoRef::Aresta(id) = aresta else {
        return vec![aresta];
    };
    let Some(a) = alvos.aresta(id) else {
        return vec![aresta];
    };
    match a.curva {
        Some(c) => alvos
            .arestas
            .iter()
            .filter(|b| b.curva == Some(c) && b.grupo == a.grupo && !b.soft)
            .map(|b| AlvoRef::Aresta(b.id))
            .collect(),
        None => vec![aresta],
    }
}

/// O que um clique pega: numa face, a superfície inteira dela (a face e o que se alcança por aresta macia do mesmo
/// grupo, `AlvosLivres::superficie`); no resto, o círculo inteiro (`arestas_do_mesmo_circulo`). A Borracha não usa
/// esta função: ela continua com o círculo.
pub(crate) fn alvos_do_clique(alvos: &modelo_livre::AlvosLivres, a: AlvoRef) -> Vec<AlvoRef> {
    match a {
        AlvoRef::Face(id) => alvos
            .superficie(id)
            .into_iter()
            .map(AlvoRef::Face)
            .collect(),
        _ => arestas_do_mesmo_circulo(alvos, a),
    }
}

impl Sessao {
    /// Apaga do modelo livre os alvos e as guias dados, num passo ("Apagar do modelo livre"). Sem nada que mude, avisa.
    /// A escolha que sobra fica (`sincronizar_edicao_livre` tira o que não existe mais). Os alvos vazios não chamam
    /// `desenho::apagar` (ele recusa lista vazia); as guias vazias não chamam `apagar_guias`.
    pub(crate) fn apagar_alvos_livres(&mut self, alvos: &[AlvoRef], guias: &[u32]) {
        let Some(objeto) = self.editando_livre() else {
            return;
        };
        let aberto = self.grupo_em_edicao();
        // O que era de P antes do apagar (faces, arestas soltas e instâncias): a frase "ficou vazio" depende disso.
        let de_p: Vec<AlvoRef> = match (aberto, self.malhas_livres.get(&objeto)) {
            (Some(p), Some(malha)) => super::grupos_livres::tudo_do_grupo(&malha.alvos, p)
                .into_iter()
                .filter(|a| {
                    matches!(
                        a,
                        AlvoRef::Face(_) | AlvoRef::Aresta(_) | AlvoRef::Instancia(_)
                    )
                })
                .collect(),
            _ => Vec::new(),
        };
        let resultado = self.gravar_acao_livre(objeto, "Apagar do modelo livre", |m| {
            let mut mudou = false;
            let geometria = if alvos.is_empty() {
                None
            } else {
                let a =
                    desenho::apagar(m, alvos, Some(PRAZO_DA_ACAO)).map_err(|e| e.to_string())?;
                mudou |= a.mudou;
                Some(a)
            };
            let tiradas = if guias.is_empty() {
                0
            } else {
                let n =
                    modelo_livre::guias::apagar_guias(m, guias).map_err(texto_do_erro_de_guia)?;
                mudou |= n > 0;
                n
            };
            Ok::<_, String>(((geometria, tiradas), mudou))
        });
        match resultado {
            Err(erro) => self.mensagem = erro.to_string(),
            Ok(None) => self.mensagem = "Nada para apagar aqui.".to_owned(),
            Ok(Some((geometria, tiradas))) => {
                // Tudo o que era de P saiu? Só então a frase diz que o grupo ficou vazio (item 4 do G4).
                let sumiu_tudo = de_p.iter().all(|x| {
                    geometria.as_ref().is_some_and(|a| match x {
                        AlvoRef::Face(f) => a.faces.contains(f),
                        AlvoRef::Aresta(r) => a.arestas.contains(r),
                        AlvoRef::Instancia(i) => a.instancias.contains(i),
                        _ => true,
                    })
                });
                let n = geometria
                    .map_or(0, |a| a.faces.len() + a.arestas.len() + a.instancias.len())
                    + tiradas;
                // Saiu alguma guia: as medidas da sessão saem junto (senão o traço ficaria onde a guia sumiu).
                if tiradas > 0 {
                    self.limpar_guias();
                }
                self.mensagem = if n == 0 {
                    "Apagado.".to_owned()
                } else {
                    format!("Apagado: {n} item(ns) do modelo.")
                };
                // O grupo aberto sumiu (o Delete apagou tudo dentro): sai dele (G4a). Se P ainda existe, segue aberto
                // e a frase é a de apagado. A frase de "vazio" só sai se P ficou sem nada (`sumiu_tudo`).
                if aberto.is_some_and(|p| {
                    self.modelo_da_edicao()
                        .is_none_or(|m| !m.modelo().groups.contains_key(&p))
                }) {
                    self.largar_operacoes();
                    if let Some(e) = self.edicao_livre.as_mut() {
                        e.grupo_em_edicao = None;
                    }
                    if sumiu_tudo {
                        self.mensagem = "O grupo ficou vazio e foi removido.".to_owned();
                    }
                }
            }
        }
    }

    /// Delete com Selecionar: apaga o que está escolhido, num passo. Nada escolhido: aviso, e nada sai (B5).
    pub fn apagar_escolhidos_livres(&mut self) {
        let escolhidos: Vec<AlvoRef> = match self.edicao_livre.as_ref() {
            Some(e) => e.escolhidos.iter().copied().collect(),
            None => return,
        };
        if escolhidos.is_empty() {
            self.mensagem =
                "Nada escolhido para apagar: clique numa aresta, numa face ou no objeto."
                    .to_owned();
            return;
        }
        self.apagar_alvos_livres(&escolhidos, &[]);
    }

    /// Com uma ferramenta de desenho, ainda não há o início do trecho: o próximo clique é o primeiro ponto (B6).
    pub fn desenho_esperando_inicio(&self) -> bool {
        let ferramenta = self.ferramenta;
        self.edicao_livre
            .as_ref()
            .is_some_and(|e| match ferramenta {
                Ferramenta::Puxar => e.puxar.pegada.is_none(),
                Ferramenta::Offset => e.offset.pegada.is_none(),
                Ferramenta::Mover | Ferramenta::Girar | Ferramenta::Escala => {
                    e.transformar.pegada.is_none()
                }
                _ => e.desenho.inicio.is_none(),
            })
    }

    /// O botão da borracha apertado no pixel `pos`: marca a aresta sob o cursor (com o círculo dela). Cancelada, não
    /// marca. Antes, tira a frase de recusa de um aperto anterior (G5b): ela não pode sobrar sobre um aperto novo.
    pub fn borracha_apertar(&mut self, pos: (f64, f64)) {
        if let Some(e) = self.edicao_livre.as_mut() {
            e.borracha.arrastando = true;
        }
        if Self::frases_de_recusa_da_borracha().contains(&self.mensagem) {
            self.mensagem.clear();
        }
        self.borracha_marcar_em(pos);
    }

    /// As duas frases de recusa da borracha (G5b): a do grupo aberto e a do grupo fechado, com o Delete.
    fn frases_de_recusa_da_borracha() -> [String; 2] {
        [
            super::grupos_livres::FRASE_FORA_DO_GRUPO.to_owned(),
            format!(
                "{} Delete apaga o grupo inteiro.",
                super::grupos_livres::FRASE_GRUPO_FECHADO
            ),
        ]
    }

    /// O cursor andou com o botão apertado, de `de` a `ate`: amostra o caminho a cada `PASSO_DA_BORRACHA_PX` e marca o
    /// que cair sob a borracha. Sem o arrasto da borracha, não faz nada.
    pub fn borracha_arrastar(&mut self, de: (f64, f64), ate: (f64, f64)) {
        let arrastando = self
            .edicao_livre
            .as_ref()
            .is_some_and(|e| e.borracha.arrastando);
        if !arrastando {
            return;
        }
        let (dx, dy) = (ate.0 - de.0, ate.1 - de.1);
        let comprimento = dx.hypot(dy);
        let passos = (comprimento / PASSO_DA_BORRACHA_PX).ceil().max(1.0) as usize;
        for k in 1..=passos {
            let f = k as f64 / passos as f64;
            self.borracha_marcar_em((de.0 + dx * f, de.1 + dy * f));
        }
    }

    /// O botão soltou: as marcas (arestas e guias) viram um passo (uma ação, um Ctrl+Z). Sem marcas, nada muda.
    pub fn borracha_soltar(&mut self) {
        let (marcadas, guias): (Vec<AlvoRef>, Vec<u32>) = match self.edicao_livre.as_mut() {
            Some(e) => {
                e.borracha.arrastando = false;
                (
                    std::mem::take(&mut e.borracha.marcadas)
                        .into_iter()
                        .collect(),
                    std::mem::take(&mut e.borracha.guias).into_iter().collect(),
                )
            }
            None => return,
        };
        if !marcadas.is_empty() || !guias.is_empty() {
            self.apagar_alvos_livres(&marcadas, &guias);
        }
    }

    /// Cancela o arrasto da borracha: as marcas somem e o arrasto acaba (Esc, câmera, troca de ferramenta, desfazer e
    /// sair cancelam). Soltar o botão depois disso não apaga nada.
    pub fn cancelar_borracha(&mut self) {
        if let Some(e) = self.edicao_livre.as_mut() {
            e.borracha.marcadas.clear();
            e.borracha.guias.clear();
            e.borracha.arrastando = false;
        }
    }

    /// Marca a aresta sob `pos` e o círculo dela (se a aresta é de um círculo). Sem aresta ali, marca a linha-guia ou o
    /// ponto-guia sob o cursor (ver `guia_sob_o_cursor`).
    fn borracha_marcar_em(&mut self, pos: (f64, f64)) {
        let Some(pecas) = self.pecas_da_edicao() else {
            return;
        };
        let regra = self.regra_de_grupo();
        let Some(e) = self.edicao_livre.as_mut() else {
            return;
        };
        if !e.borracha.arrastando {
            return;
        }
        // Com grupo fechado, a recusa da borracha diz também que o Delete apaga o grupo inteiro (G5b).
        let frase = match regra {
            crate::escolha::RegraDeGrupo::Aberto(_) => {
                super::grupos_livres::FRASE_FORA_DO_GRUPO.to_owned()
            }
            _ => format!(
                "{} Delete apaga o grupo inteiro.",
                super::grupos_livres::FRASE_GRUPO_FECHADO
            ),
        };
        let marcou = match crate::escolha::aresta_sob_a_borracha(&pecas.contexto(), regra, pos) {
            crate::escolha::ArestaSob::Aresta(aresta) => {
                for a in arestas_do_mesmo_circulo(&pecas.alvos, aresta) {
                    if regra.editavel(&pecas.alvos, a) {
                        e.borracha.marcadas.insert(a);
                    }
                }
                true
            }
            crate::escolha::ArestaSob::Nada => match guia_sob_o_cursor(&pecas, pos) {
                Some(id) => {
                    e.borracha.guias.insert(id);
                    true
                }
                None => false,
            },
            crate::escolha::ArestaSob::Recusada => match guia_sob_o_cursor(&pecas, pos) {
                Some(id) => {
                    e.borracha.guias.insert(id);
                    true
                }
                None => {
                    self.mensagem = frase.clone();
                    false
                }
            },
        };
        if marcou
            && (self.mensagem == frase
                || self.mensagem == super::grupos_livres::FRASE_FORA_DO_GRUPO)
        {
            self.mensagem.clear();
        }
    }
}

/// A linha-guia ou o ponto-guia que a borracha pega sob o cursor. A conta é a da captura (`candidatos_das_guias`): a
/// linha pelo raio do cursor, o ponto pela projeção, dentro de `TOLERANCIA_CAPTURA_PX` (vezes a escala). Sem oclusão e
/// sem corte: a borracha pega a guia que está atrás da peça. Entre várias: o ponto-guia antes da linha; depois a mais
/// perto (em centésimos de pixel); depois a de menor id. `None` se nenhuma está ao alcance.
fn guia_sob_o_cursor(pecas: &Pecas, cursor: (f64, f64)) -> Option<u32> {
    let ctx = pecas.contexto();
    let tol = inferencia::TOLERANCIA_CAPTURA_PX * pecas.escala;
    let t = &pecas.transformacao;
    inferencia::com_contexto(&ctx, cursor, |_snap, proj, raio| {
        let mut melhor: Option<(u8, i64, u32)> = None;
        for g in &pecas.alvos.guias {
            let p = inferencia::mundo_de_metros(t, g.ponto);
            let (ordem, ponto_da_guia) = match g.direcao {
                None => (0u8, Some(p)),
                Some(dir) => {
                    let dir_mundo =
                        vista3d::matematica::normalizar(t.aplicar_vetor(dir.to_array()));
                    (1u8, crate::fita::raio_reta(raio, p, dir_mundo))
                }
            };
            let Some(q) = ponto_da_guia else {
                continue;
            };
            let Some(px) = proj.px(q) else {
                continue;
            };
            let d = crate::fita::dist2(px, cursor);
            if d > tol {
                continue;
            }
            let chave = (ordem, (d * 100.0).round() as i64, g.id);
            if melhor.is_none_or(|m| chave < m) {
                melhor = Some(chave);
            }
        }
        melhor.map(|(_, _, id)| id)
    })
    .flatten()
}

#[cfg(test)]
mod testes_do_modelo_vazio_e_das_linhas {
    use super::*;
    use crate::Ferramenta;

    fn sessao_com_caixa() -> (Sessao, Id<ObjetoLivre>) {
        let mut s = Sessao::nova();
        s.definir_viewport(1000.0, 800.0);
        let id = s.inserir_modelo_livre().expect("inserir");
        s.enquadrar_selecao();
        (s, id)
    }

    /// Uma geometria com as linhas dadas (metros, sem face), montada pelo núcleo.
    fn geometria_de_linhas(linhas: &[(DVec3, DVec3)]) -> GeometriaLivre {
        let mut m = ModeloLivre::novo();
        for (a, b) in linhas {
            desenho::desenhar_linha(&mut m, None, *a, *b, Some(PRAZO_DA_ACAO)).expect("linha");
        }
        para_geometria(&m).expect("geometria")
    }

    fn pixel_do_mundo(s: &mut Sessao, p: V3) -> (f64, f64) {
        let (w, h) = s.viewport();
        let m = s.camera_vista().matriz_visao_projecao(w / h);
        let (x, y, _) = vista3d::projetar_com(&m, p, w, h).expect("ponto visível");
        (x, y)
    }

    fn clicar_no_mundo(s: &mut Sessao, id: Id<ObjetoLivre>, p: V3) {
        let (x, y) = pixel_do_mundo(s, p);
        s.fita_mover(x, y);
        let cid = s
            .cena()
            .id_de(vista3d::ReferenciaObjeto::ModeloLivre { objeto: id })
            .unwrap_or(0);
        s.clicar_em(cid, x, y, crate::Modificadores::default());
    }

    #[test]
    fn apagar_tudo_nao_fecha_o_modo_e_da_para_desenhar_de_novo_do_zero() {
        let (mut s, id) = sessao_com_caixa();
        s.entrar_na_edicao_livre(id).expect("entrar");
        s.esvaziar_modelo_livre_para_teste(id);
        assert!(s.editando_livre().is_some(), "apagar tudo não fecha o modo");
        s.definir_ferramenta(Ferramenta::Linha);
        assert_eq!(s.ferramenta(), Ferramenta::Linha);
        // Dois cliques no plano do piso (o objeto vazio não tem geometria para capturar).
        let a = [0.1, 0.1, 0.0];
        let b = [0.4, 0.1, 0.0];
        clicar_no_mundo(&mut s, id, [a[0] * 1000.0, a[1] * 1000.0, 0.0]);
        clicar_no_mundo(&mut s, id, [b[0] * 1000.0, b[1] * 1000.0, 0.0]);
        let o = s
            .projeto()
            .modelos_livres()
            .obter(id)
            .expect("o objeto fica");
        let (m, _) = de_geometria(&o.geometria).expect("abre");
        assert_eq!(
            m.modelo().edges.len(),
            1,
            "uma linha gravada do zero: {}",
            s.status()
        );
    }

    #[test]
    fn linhas_da_forma_tem_o_contorno_e_o_raio() {
        let t = Transformacao::default();
        let centro = DVec3::new(0.0, 0.0, 0.0);
        let circulo = Forma::Circulo {
            centro,
            normal: DVec3::Z,
            u: DVec3::X,
            raio: 0.2,
            lados: 8,
        };
        let linhas = linhas_da_forma(&circulo, &t);
        assert_eq!(linhas.len(), 9, "8 lados e o raio");
        let retangulo =
            Forma::Retangulo([DVec3::ZERO, DVec3::X, DVec3::new(1.0, 1.0, 0.0), DVec3::Y]);
        assert_eq!(linhas_da_forma(&retangulo, &t).len(), 4);
    }

    #[test]
    fn medidas_do_rodape_dizem_os_lados_e_o_raio() {
        let retangulo = Forma::Retangulo([
            DVec3::ZERO,
            DVec3::new(0.6, 0.0, 0.0),
            DVec3::new(0.6, 0.4, 0.0),
            DVec3::new(0.0, 0.4, 0.0),
        ]);
        assert_eq!(medidas_da_forma(&retangulo), "Medidas: 600 mm x 400 mm");
        let circulo = Forma::Circulo {
            centro: DVec3::ZERO,
            normal: DVec3::Z,
            u: DVec3::X,
            raio: 0.3,
            lados: 24,
        };
        assert_eq!(medidas_da_forma(&circulo), "Raio 300 mm, 24 lados");
    }

    #[test]
    fn e_arrasto_so_passa_do_limiar() {
        assert!(
            !e_arrasto((0.0, 0.0), (4.0, 0.0), 4.0),
            "no limiar não é arrasto"
        );
        assert!(e_arrasto((0.0, 0.0), (4.1, 0.0), 4.0));
        assert!(!e_arrasto((5.0, 5.0), (5.0, 5.0), 4.0));
    }

    #[test]
    fn uma_linha_so_de_arestas_fica_na_caixa_e_a_insercao_vai_para_depois_dela() {
        let (mut s, id) = sessao_com_caixa();
        let geo = geometria_de_linhas(&[(DVec3::new(0.1, 0.1, 0.1), DVec3::new(0.5, 0.1, 0.1))]);
        s.gravar_geometria_livre(id, geo, "Teste").expect("gravar");
        let cid = s
            .cena()
            .id_de(vista3d::ReferenciaObjeto::ModeloLivre { objeto: id })
            .expect("na cena");
        let caixa = s.cena().objeto(cid).expect("objeto").caixa;
        // As pontas (100 mm e 500 mm em x) estão na caixa: ela não é vazia nem começa na origem.
        assert!(
            caixa.min[0] <= 100.0 + 1e-6 && caixa.max[0] >= 500.0 - 1e-6,
            "{caixa:?}"
        );
        let novo = s.inserir_modelo_livre().expect("segundo");
        let cid2 = s
            .cena()
            .id_de(vista3d::ReferenciaObjeto::ModeloLivre { objeto: novo })
            .expect("na cena");
        let caixa2 = s.cena().objeto(cid2).expect("objeto").caixa;
        assert!(
            caixa2.min[0] >= caixa.max[0] - 1e-6,
            "a inserção seguinte fica depois das pontas da linha: {caixa2:?} {caixa:?}"
        );
        assert!(
            s.cena()
                .caixa()
                .min
                .iter()
                .chain(&s.cena().caixa().max)
                .all(|c| c.is_finite())
        );
    }

    #[test]
    fn linha_atras_de_solido_nao_se_pega_e_a_da_frente_sim() {
        let (mut s, id) = sessao_com_caixa();
        // A caixa de 600 mm mais uma linha solta dentro dela (atrás da face da frente, do lado de fora).
        let mut m = s.modelo_livre_do_projeto(id).expect("abre");
        desenho::desenhar_linha(
            &mut m,
            None,
            DVec3::new(0.3, 0.3, 0.2),
            DVec3::new(0.3, 0.3, 0.4),
            Some(PRAZO_DA_ACAO),
        )
        .expect("linha");
        let geo = para_geometria(&m).expect("geometria");
        s.gravar_geometria_livre(id, geo, "Teste").expect("gravar");
        s.entrar_na_edicao_livre(id).expect("entrar");
        // O meio da linha de dentro: a face da frente o tapa, e a escolha não pode pegar a linha.
        let p = mundo_do_objeto(&mut s, id, [300.0, 300.0, 300.0]);
        let (x, y) = pixel_do_mundo(&mut s, p);
        let cid = s
            .cena()
            .id_de(vista3d::ReferenciaObjeto::ModeloLivre { objeto: id })
            .expect("na cena");
        s.clicar_em(cid, x, y, crate::Modificadores::default());
        assert!(
            !s.escolhidos_livres()
                .iter()
                .any(|a| matches!(a, modelo_livre::AlvoRef::Aresta(_))),
            "a linha de dentro, atrás da face, não é escolhida: {:?}",
            s.escolhidos_livres()
        );
    }

    /// Tempo de cada clique que de fato desenha, e de cada movimento com a prévia, com N linhas soltas no modelo (B10).
    /// Só faz sentido em release: `cargo test --release -p editor --lib tempo_de_clique_que_desenha -- --ignored
    /// --nocapture`. As entidades são linhas soltas acima da caixa; os cliques desenham no topo da caixa.
    #[test]
    #[ignore = "medição: rode em release com --ignored --nocapture"]
    fn tempo_de_clique_que_desenha_e_de_movimento_com_5_e_20_mil_entidades() {
        use std::time::Instant;
        for n in [5_000usize, 20_000] {
            let (mut s, id) = sessao_com_caixa();
            let linhas: Vec<(DVec3, DVec3)> = (0..n)
                .map(|i| {
                    let y = 0.01 + (i as f64) * (0.58 / n as f64);
                    (DVec3::new(0.02, y, 1.0), DVec3::new(0.58, y, 1.0))
                })
                .collect();
            // As N linhas numa só operação do núcleo (a montagem por `desenhar_linha` repete a cópia do modelo a cada uma).
            let t0 = Instant::now();
            let mut m = ModeloLivre::novo();
            m.operar(None, |modelo| {
                for (a, b) in &linhas {
                    modelo.draw_line(*a, *b)?;
                }
                Ok(())
            })
            .expect("linhas");
            let geo = para_geometria(&m).expect("geometria");
            s.gravar_geometria_livre(id, geo, "Teste").expect("gravar");
            println!(
                "MONTAGEM {n} entidades: {:.0} ms",
                t0.elapsed().as_secs_f64() * 1000.0
            );
            s.entrar_na_edicao_livre(id).expect("entrar");
            s.definir_ferramenta(Ferramenta::Linha);
            let cid = s
                .cena()
                .id_de(vista3d::ReferenciaObjeto::ModeloLivre { objeto: id })
                .expect("na cena");
            let mut cliques = Vec::new();
            let mut moves = Vec::new();
            let arestas_antes = contagem_de_arestas(&s, id);
            for k in 0..60usize {
                s.acabar_sequencia_de_desenho();
                let x_mm = 60.0 + 480.0 * ((k * 37) % 60) as f64 / 60.0;
                let a = mundo_do_objeto(&mut s, id, [x_mm, 60.0 + (k % 5) as f64 * 90.0, 600.0]);
                let b = mundo_do_objeto(&mut s, id, [x_mm, 540.0 - (k % 4) as f64 * 60.0, 600.0]);
                let (xa, ya) = pixel_do_mundo(&mut s, a);
                s.fita_mover(xa, ya);
                s.clicar_em(cid, xa, ya, crate::Modificadores::default());
                let (xb, yb) = pixel_do_mundo(&mut s, b);
                for j in 0..4 {
                    let t = Instant::now();
                    s.fita_mover(xb + j as f64, yb);
                    moves.push(t.elapsed().as_secs_f64() * 1000.0);
                }
                s.fita_mover(xb, yb);
                let t = Instant::now();
                s.clicar_em(cid, xb, yb, crate::Modificadores::default());
                cliques.push(t.elapsed().as_secs_f64() * 1000.0);
            }
            assert!(
                contagem_de_arestas(&s, id) > arestas_antes,
                "as linhas do teste foram gravadas"
            );
            let resumo = |v: &mut Vec<f64>| {
                v.sort_by(f64::total_cmp);
                let media = v.iter().sum::<f64>() / v.len() as f64;
                (media, v[v.len() * 95 / 100], v[v.len() - 1])
            };
            let (cm, cp95, cmax) = resumo(&mut cliques);
            let (mm, mp95, mmax) = resumo(&mut moves);
            println!(
                "CLIQUE QUE DESENHA, {n} entidades: média {cm:.2} ms, p95 {cp95:.2} ms, máx {cmax:.2} ms ({} cliques)",
                cliques.len()
            );
            println!(
                "MOVIMENTO COM PRÉVIA, {n} entidades: média {mm:.2} ms, p95 {mp95:.2} ms, máx {mmax:.2} ms ({} movimentos)",
                moves.len()
            );
            s.sair_da_edicao_livre();
        }
    }

    /// O cache guarda o modelo de cada geometria gravada: depois de cada ação (desenhar, apagar, desfazer e refazer),
    /// o modelo do cache é o da geometria do projeto, lido de novo do JSON (igualdade pela geometria e pelo texto
    /// do modelo), e a geometria do cache é a do projeto.
    #[test]
    fn modelo_do_cache_e_o_da_geometria_gravada_depois_de_cada_acao() {
        let (mut s, id) = sessao_com_caixa();
        let geo = modelo_livre::caixa_em_mm([600.0, 400.0, 750.0]).expect("caixa");
        s.gravar_geometria_livre(id, geo, "Caixa").expect("gravar");
        // Um cache que não bate com o projeto (desfazer, por exemplo) só é refeito pela próxima leitura: enquanto isso,
        // ele não vale, e a leitura do modelo cai no JSON. Quando o cache bate, o modelo dele é o da geometria.
        let conferir = |s: &mut Sessao, quadro: &str| {
            let geometria = s
                .projeto()
                .modelos_livres()
                .obter(id)
                .expect("objeto")
                .geometria
                .clone();
            let (de_projeto, _) = de_geometria(&geometria).expect("abre");
            if let Some(e) = s
                .malhas_livres
                .get(&id)
                .filter(|e| e.geometria == geometria)
            {
                assert_eq!(
                    serde_json::to_string(e.modelo.modelo()).unwrap(),
                    serde_json::to_string(de_projeto.modelo()).unwrap(),
                    "{quadro}: o modelo do cache não é o da geometria gravada"
                );
            }
            s.atualizar_modelos_livres();
            let e = s.malhas_livres.get(&id).expect("o cache tem o objeto");
            assert!(
                e.geometria == geometria,
                "{quadro}: a geometria do cache não é a do projeto"
            );
            assert_eq!(
                serde_json::to_string(e.modelo.modelo()).unwrap(),
                serde_json::to_string(de_projeto.modelo()).unwrap(),
                "{quadro}: o modelo do cache não é o da geometria gravada"
            );
            assert_eq!(
                para_geometria(&e.modelo).expect("volta"),
                geometria,
                "{quadro}: o modelo do cache não volta à geometria gravada"
            );
        };
        conferir(&mut s, "caixa");
        let trecho = [
            (DVec3::new(0.1, 0.1, 1.0), DVec3::new(0.2, 0.1, 1.0)),
            (DVec3::new(0.2, 0.1, 1.0), DVec3::new(0.15, 0.2, 1.0)),
        ];
        for (a, b) in trecho {
            s.gravar_acao_livre(id, "Desenhar linha", |m| {
                desenho::desenhar_linha(m, None, a, b, Some(PRAZO_DA_ACAO)).map(|d| ((), d.mudou))
            })
            .expect("linha");
        }
        conferir(&mut s, "duas linhas");
        s.gravar_acao_livre(id, "Desenhar linha", |m| {
            desenho::desenhar_linha(
                m,
                None,
                DVec3::new(0.15, 0.2, 1.0),
                DVec3::new(0.1, 0.1, 1.0),
                Some(PRAZO_DA_ACAO),
            )
            .map(|d| ((), d.mudou))
        })
        .expect("fecha o triângulo");
        conferir(&mut s, "triângulo fechado");
        let g = *s
            .modelo_livre_do_projeto(id)
            .expect("abre")
            .modelo()
            .groups
            .keys()
            .next()
            .expect("o grupo da caixa");
        s.gravar_acao_livre(id, "Desenhar retângulo", |m| {
            desenho::desenhar_retangulo(
                m,
                Some(g),
                [
                    DVec3::new(0.2, 0.1, 0.75),
                    DVec3::new(0.4, 0.1, 0.75),
                    DVec3::new(0.4, 0.2, 0.75),
                    DVec3::new(0.2, 0.2, 0.75),
                ],
                Some(PRAZO_DA_ACAO),
            )
            .map(|d| ((), d.mudou))
        })
        .expect("retângulo no topo");
        conferir(&mut s, "retângulo no topo");
        let face = *s
            .modelo_livre_do_projeto(id)
            .expect("abre")
            .modelo()
            .faces
            .keys()
            .next()
            .expect("uma face");
        s.apagar_alvos_livres(&[AlvoRef::Face(face)], &[]);
        conferir(&mut s, "apagar uma face");
        s.desfazer();
        conferir(&mut s, "desfazer");
        s.refazer();
        conferir(&mut s, "refazer");
        s.desfazer();
        s.desfazer();
        conferir(&mut s, "desfazer duas vezes");
        s.refazer();
        conferir(&mut s, "refazer uma vez");
    }

    /// Tempo por etapa de um clique que desenha, com N entidades (rodada 2 do 2B): a captura (o movimento que a
    /// antecede), o clique inteiro e, dentro dele, cada passo replicado com as mesmas entradas: ler o modelo do
    /// projeto, a operação, a volta para a geometria, a gravação, a malha em cache e os alvos. Só em release:
    /// `cargo test --release -p editor --lib tempo_por_etapa -- --ignored --nocapture`.
    #[test]
    #[ignore = "medição: rode em release com --ignored --nocapture"]
    fn tempo_por_etapa_do_clique_que_desenha() {
        use std::time::Instant;
        fn ms(t: Instant) -> f64 {
            t.elapsed().as_secs_f64() * 1000.0
        }
        for n in [5_000usize, 20_000] {
            let (mut s, id) = sessao_com_caixa();
            let linhas: Vec<(DVec3, DVec3)> = (0..n)
                .map(|i| {
                    let y = 0.01 + (i as f64) * (0.58 / n as f64);
                    (DVec3::new(0.02, y, 1.0), DVec3::new(0.58, y, 1.0))
                })
                .collect();
            let mut m = ModeloLivre::novo();
            m.operar(None, |modelo| {
                for (a, b) in &linhas {
                    modelo.draw_line(*a, *b)?;
                }
                Ok(())
            })
            .expect("linhas");
            let geo = para_geometria(&m).expect("geometria");
            s.gravar_geometria_livre(id, geo, "Teste").expect("gravar");
            s.entrar_na_edicao_livre(id).expect("entrar");
            s.definir_ferramenta(Ferramenta::Linha);
            let cid = s
                .cena()
                .id_de(vista3d::ReferenciaObjeto::ModeloLivre { objeto: id })
                .expect("na cena");
            let (mut mover, mut clique) = (Vec::new(), Vec::new());
            let (mut ler, mut operar, mut volta, mut gravar, mut malha, mut alvos) = (
                Vec::new(),
                Vec::new(),
                Vec::new(),
                Vec::new(),
                Vec::new(),
                Vec::new(),
            );
            for k in 0..20usize {
                s.acabar_sequencia_de_desenho();
                let x_mm = 60.0 + 480.0 * ((k * 37) % 20) as f64 / 20.0;
                let a = mundo_do_objeto(&mut s, id, [x_mm, 60.0 + (k % 5) as f64 * 90.0, 600.0]);
                let b = mundo_do_objeto(&mut s, id, [x_mm, 540.0 - (k % 4) as f64 * 60.0, 600.0]);
                let (xa, ya) = pixel_do_mundo(&mut s, a);
                s.fita_mover(xa, ya);
                s.clicar_em(cid, xa, ya, crate::Modificadores::default());
                let (xb, yb) = pixel_do_mundo(&mut s, b);
                // a captura do segundo ponto: o movimento que antecede o clique
                let t = Instant::now();
                s.fita_mover(xb, yb);
                mover.push(ms(t));
                let t = Instant::now();
                s.clicar_em(cid, xb, yb, crate::Modificadores::default());
                clique.push(ms(t));
                // as etapas, com a mesma entrada: a geometria que está no projeto agora, e a linha de a até b
                let t = Instant::now();
                let mut lido = s.modelo_livre_do_projeto(id).expect("abre");
                ler.push(ms(t));
                let t = Instant::now();
                let (a, b) = (
                    DVec3::new(0.02, 0.02 + (k as f64) * 0.001, 0.75),
                    DVec3::new(0.3, 0.02 + (k as f64) * 0.001, 0.75),
                );
                let g = desenho::contexto_do_desenho(
                    &lido,
                    PontoDeGrupo {
                        alvo: None,
                        ponto: a,
                    },
                    PontoDeGrupo {
                        alvo: None,
                        ponto: b,
                    },
                );
                let _ = desenho::desenhar_linha(&mut lido, g, a, b, Some(PRAZO_DA_ACAO));
                operar.push(ms(t));
                let t = Instant::now();
                let geo = para_geometria(&lido).expect("volta");
                volta.push(ms(t));
                let geo_gravada = geo.clone();
                let t = Instant::now();
                s.gravar_geometria_livre(id, geo_gravada, "Teste")
                    .expect("gravar");
                gravar.push(ms(t));
                let t = Instant::now();
                let _ = modelo_livre::malha_do_modelo(&lido);
                malha.push(ms(t));
                let t = Instant::now();
                let _ = modelo_livre::AlvosLivres::de_modelo(&lido);
                alvos.push(ms(t));
            }
            let resumo = |v: &mut Vec<f64>| {
                v.sort_by(f64::total_cmp);
                let media = v.iter().sum::<f64>() / v.len() as f64;
                (media, v[v.len() * 95 / 100])
            };
            for (nome, v) in [
                ("captura (movimento antes do clique)", &mut mover),
                ("clique que desenha, inteiro", &mut clique),
                ("  ler o modelo do projeto", &mut ler),
                ("  operação (desenhar_linha, sem a volta)", &mut operar),
                ("  volta para a geometria", &mut volta),
                ("  gravar (projeto + malha + alvos)", &mut gravar),
                ("  malha_do_modelo (só a conta)", &mut malha),
                ("  AlvosLivres::de_modelo (só a conta)", &mut alvos),
            ] {
                let (media, p95) = resumo(v);
                println!("ETAPA {n} entidades, {nome}: média {media:.1} ms, p95 {p95:.1} ms");
            }
            s.sair_da_edicao_livre();
        }
    }

    /// Quantas arestas o modelo livre do projeto tem.
    fn contagem_de_arestas(s: &Sessao, id: Id<ObjetoLivre>) -> usize {
        let o = s.projeto().modelos_livres().obter(id).expect("objeto");
        let (m, _) = de_geometria(&o.geometria).expect("abre");
        m.modelo().edges.len()
    }

    /// Fora do modo, a linha solta de um objeto só de linhas, atrás do sólido de outro objeto, não é escolhida: a
    /// caixa tapa a linha. Na frente do sólido, a linha vale (B8). Os dois objetos ficam no mesmo lugar.
    #[test]
    fn linha_atras_de_solido_fora_do_modo_nao_e_escolhida_e_a_da_frente_e() {
        let (mut s, solido) = sessao_com_caixa();
        let so_linhas = s.inserir_modelo_livre().expect("segundo");
        s.posicionar_modelo_livre(solido, 0.0, 0.0, 0.0, 0.0)
            .expect("posicionar");
        s.posicionar_modelo_livre(so_linhas, 0.0, 0.0, 0.0, 0.0)
            .expect("posicionar");
        // Dentro da caixa do sólido (atrás da face da frente): a linha que a caixa tapa.
        let atras = geometria_de_linhas(&[(DVec3::new(0.3, 0.3, 0.2), DVec3::new(0.3, 0.3, 0.4))]);
        s.gravar_geometria_livre(so_linhas, atras, "Teste")
            .expect("gravar");
        s.enquadrar_tudo();
        let meio = mundo_do_objeto(&mut s, so_linhas, [300.0, 300.0, 300.0]);
        let (x, y) = pixel_do_mundo(&mut s, meio);
        // O id da imagem sob o cursor é o do sólido (a tela o daria pelo triângulo acertado).
        let cid = s
            .cena()
            .id_de(vista3d::ReferenciaObjeto::ModeloLivre { objeto: solido })
            .expect("sólido na cena");
        s.clicar_em(cid, x, y, crate::Modificadores::default());
        let escolhidos: Vec<_> = s.selecao().itens().collect();
        assert!(
            escolhidos
                .iter()
                .any(|i| matches!(i, crate::selecao::Item::ModeloLivre(o) if *o == solido)),
            "a caixa tapa a linha: o sólido é o escolhido: {escolhidos:?}"
        );
        assert!(
            !escolhidos
                .iter()
                .any(|i| matches!(i, crate::selecao::Item::ModeloLivre(o) if *o == so_linhas)),
            "a linha de dentro não é escolhida"
        );
        // Agora uma linha na frente da face (do lado de fora, sem sólido entre ela e a câmera): vale.
        let frente =
            geometria_de_linhas(&[(DVec3::new(-0.2, -0.2, 0.3), DVec3::new(-0.2, -0.2, 0.5))]);
        s.gravar_geometria_livre(so_linhas, frente, "Teste")
            .expect("gravar");
        s.enquadrar_tudo();
        let fora = mundo_do_objeto(&mut s, so_linhas, [-200.0, -200.0, 400.0]);
        let (x, y) = pixel_do_mundo(&mut s, fora);
        // Nenhuma imagem sob o cursor (a linha não é triângulo): só a linha pode ser escolhida.
        s.clicar_em(0, x, y, crate::Modificadores::default());
        let escolhidos: Vec<_> = s.selecao().itens().collect();
        assert!(
            escolhidos
                .iter()
                .any(|i| matches!(i, crate::selecao::Item::ModeloLivre(o) if *o == so_linhas)),
            "a linha da frente é escolhida: {escolhidos:?}"
        );
    }

    /// A1, pela sessão: a caixa gravada e um retângulo clicado no piso, longe dela, sem alvo. O retângulo sai solto e
    /// as seis faces da caixa seguem no grupo dela (um contorno aberto ali deixaria o sólido aberto).
    #[test]
    fn retangulo_clicado_no_piso_longe_da_caixa_sai_solto() {
        let (mut s, id) = sessao_com_caixa();
        let caixa = modelo_livre::caixa_em_mm([600.0, 400.0, 750.0]).expect("caixa");
        s.gravar_geometria_livre(id, caixa, "Teste")
            .expect("gravar");
        s.enquadrar_tudo();
        s.entrar_na_edicao_livre(id).expect("entrar");
        s.definir_ferramenta(Ferramenta::Retangulo);
        clicar_no_mundo(&mut s, id, [900.0, 0.0, 0.0]);
        clicar_no_mundo(&mut s, id, [1100.0, 200.0, 0.0]);
        let o = s.projeto().modelos_livres().obter(id).expect("objeto");
        let (m, _) = de_geometria(&o.geometria).expect("abre");
        let modelo = m.modelo();
        let no_grupo = modelo.faces.values().filter(|f| f.group.is_some()).count();
        let soltas = modelo.faces.values().filter(|f| f.group.is_none()).count();
        assert_eq!(no_grupo, 6, "as seis faces da caixa: {}", s.status());
        assert_eq!(soltas, 1, "o retângulo saiu solto: {}", s.status());
    }

    /// D1, pela sessão: o início da linha veio de outro objeto (sem alvo do objeto em edição), mas o ponto cai na aresta
    /// de baixo da caixa. A linha que sai dele entra no grupo da caixa, e as seis faces seguem nele.
    #[test]
    fn linha_que_comeca_na_aresta_da_caixa_vinda_de_outro_objeto_entra_no_grupo() {
        let (mut s, id) = sessao_com_caixa();
        let caixa = modelo_livre::caixa_em_mm([600.0, 400.0, 750.0]).expect("caixa");
        s.gravar_geometria_livre(id, caixa, "Teste")
            .expect("gravar");
        s.enquadrar_tudo();
        s.entrar_na_edicao_livre(id).expect("entrar");
        let inicio = PontoDoDesenho {
            objeto: DVec3::new(0.3, 0.0, 0.0),
            mundo: mundo_do_objeto(&mut s, id, [300.0, 0.0, 0.0]),
            alvo: AlvoDaCaptura::OutroObjeto(7),
        };
        let fim = DVec3::new(0.3, -0.2, 0.0);
        assert!(
            s.fechar_trecho_de_desenho(inicio, fim, AlvoDaCaptura::Nenhum),
            "{}",
            s.status()
        );
        let o = s.projeto().modelos_livres().obter(id).expect("objeto");
        let (m, _) = de_geometria(&o.geometria).expect("abre");
        let modelo = m.modelo();
        let grupo = modelo
            .faces
            .values()
            .find_map(|f| f.group)
            .expect("a caixa tem grupo");
        assert_eq!(
            modelo
                .faces
                .values()
                .filter(|f| f.group == Some(grupo))
                .count(),
            6,
            "as seis faces da caixa seguem no grupo"
        );
        assert!(
            modelo.edges.values().any(|e| e.group == Some(grupo)
                && (modelo.p(e.a).distance(fim) < 1e-9 || modelo.p(e.b).distance(fim) < 1e-9)),
            "a linha devia estar no grupo da caixa: {}",
            s.status()
        );
    }

    /// D1, pela sessão: um retângulo no piso com o lado de baixo sobre a aresta da caixa, sem alvo do objeto em edição.
    /// O retângulo entra no grupo da caixa (o grupo não fica sólido: lacuna, ver `tests/desenho.rs`).
    #[test]
    fn retangulo_no_piso_sobre_a_aresta_da_caixa_entra_no_grupo() {
        let (mut s, id) = sessao_com_caixa();
        let caixa = modelo_livre::caixa_em_mm([600.0, 400.0, 750.0]).expect("caixa");
        s.gravar_geometria_livre(id, caixa, "Teste")
            .expect("gravar");
        s.enquadrar_tudo();
        s.entrar_na_edicao_livre(id).expect("entrar");
        let cantos = [
            DVec3::new(0.1, -0.2, 0.0),
            DVec3::new(0.4, -0.2, 0.0),
            DVec3::new(0.4, 0.0, 0.0),
            DVec3::new(0.1, 0.0, 0.0),
        ];
        let inicio = PontoDoDesenho {
            objeto: cantos[0],
            mundo: mundo_do_objeto(&mut s, id, [100.0, -200.0, 0.0]),
            alvo: AlvoDaCaptura::Nenhum,
        };
        s.gravar_forma(Forma::Retangulo(cantos), inicio, AlvoDaCaptura::Nenhum);
        let o = s.projeto().modelos_livres().obter(id).expect("objeto");
        let (m, _) = de_geometria(&o.geometria).expect("abre");
        let modelo = m.modelo();
        let grupo = modelo
            .faces
            .values()
            .find_map(|f| f.group)
            .expect("a caixa tem grupo");
        assert!(
            modelo.faces.iter().any(
                |(id, f)| f.group == Some(grupo) && (modelo.face_area(*id) - 0.06).abs() < 1e-9
            ),
            "o retângulo devia estar no grupo da caixa: {}",
            s.status()
        );
    }

    /// O ponto do objeto (mm locais) no mundo (mm), com a posição do projeto.
    fn mundo_do_objeto(s: &mut Sessao, id: Id<ObjetoLivre>, local_mm: [f64; 3]) -> V3 {
        let o = s.projeto().modelos_livres().obter(id).expect("objeto");
        vista3d::cena::posicao_do_modelo_livre(s.projeto(), o).aplicar(local_mm)
    }
}
