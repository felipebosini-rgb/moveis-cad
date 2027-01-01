//! Encaixar a referência do arquiteto na obra (B2a2-a). A pessoa clica num ponto do modelo do
//! arquiteto e depois no lugar dele na obra; repete com um segundo par, que só dá o giro. O programa
//! calcula (`encaixe_da_referencia`), mostra a sobra e, confirmado, grava o encaixe e trava a malha
//! numa transação só, com um passo de desfazer. Até confirmar, o projeto, a seleção e o histórico não
//! mudam.

use super::{Ferramenta, Sessao};
use crate::encaixe_da_referencia::{
    EncaixeCalculado, ErroDoEncaixe, ParDePontos, RESIDUO_SEM_AVISO_MM, encaixe_por_dois_pontos,
    encaixe_por_ponto_e_giro, normalizar_giro,
};
use crate::fita::{ContextoSnap, Snap, TOLERANCIA_PADRAO_PX, TipoSnap, achar_snap_em};
use crate::indice_da_malha::{IndiceDaMalha, IndicesDaCena, TRIANGULOS_PARA_INDICE};
use modelo::{Id, ObjetoMalha, Remessa, Transformacao};
use std::sync::{Arc, Weak};
use vista3d::{CenaVista, Linha3d, ObjetoVista, ReferenciaObjeto};

/// Cor das linhas e cruzes do encaixe (a mesma da medida).
const COR_DO_ENCAIXE: [u8; 4] = [20, 90, 220, 255];

/// O passo do encaixe: qual é o próximo clique.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PassoDoEncaixe {
    ModeloA,
    ObraA,
    ModeloB,
    ObraB,
    Pronto,
}

/// O que a tela precisa saber do encaixe em curso.
#[derive(Clone, Debug, PartialEq)]
pub struct SituacaoDoEncaixe {
    pub remessa: Id<Remessa>,
    pub nome: String,
    pub passo: PassoDoEncaixe,
    /// O giro da posição atual da malha, em graus (0 = como veio do arquivo).
    pub giro_atual: f64,
    pub calculado: Option<EncaixeCalculado>,
    /// A remessa já tem encaixe (travada ou não): "Encaixar de novo" avisa que as diferenças mudam.
    pub ja_encaixada: bool,
    /// A ferramenta atual não é `Encaixar` (o encaixe em curso espera ela voltar).
    pub parado: bool,
    /// Altura da base da malha acima do piso do ambiente, em mm (só em `Pronto`).
    pub base_ao_piso_mm: Option<f64>,
}

/// Um ponto clicado no modelo: onde ele está na obra e onde está no arquivo.
#[derive(Clone, Copy, Debug, PartialEq)]
struct PontoDoModelo {
    na_obra: [f64; 3],
    no_arquivo: [f64; 3],
}

/// O encaixe que está sendo feito. Guarda a versão do projeto do começo: se o projeto mudar por outro
/// caminho, ele acaba sozinho.
#[derive(Clone, Debug, PartialEq)]
pub struct EncaixeEmCurso {
    remessa: Id<Remessa>,
    versao: u64,
    passo: PassoDoEncaixe,
    modelo_a: Option<PontoDoModelo>,
    obra_a: Option<[f64; 3]>,
    modelo_b: Option<PontoDoModelo>,
    obra_b: Option<[f64; 3]>,
    calculado: Option<EncaixeCalculado>,
    /// O par A e um giro: sem o par B.
    pelo_giro: bool,
    cursor: Option<(f64, f64)>,
    atraido: Option<Snap>,
    /// A caixa da malha em coordenadas dela (mm), guardada ao começar o encaixe.
    caixa_local: Option<([f64; 3], [f64; 3])>,
}

/// Por que o encaixe não foi feito.
#[derive(Clone, Debug, PartialEq)]
pub enum ErroDeEncaixar {
    SomenteLeitura,
    RemessaInexistente,
    SemMalha,
    SemCena,
    SemEncaixeEmCurso,
    ParDeAFaltando,
    SemCalculo,
    PrecisaConfirmar { residuo_mm: f64 },
    Conta(ErroDoEncaixe),
    Falhou(String),
}

impl std::fmt::Display for ErroDeEncaixar {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ErroDeEncaixar::SomenteLeitura => {
                write!(f, "o projeto está aberto só para leitura")
            }
            ErroDeEncaixar::RemessaInexistente => {
                write!(f, "o modelo do arquiteto não está mais no projeto")
            }
            ErroDeEncaixar::SemMalha => {
                write!(f, "o desenho do modelo não está no projeto")
            }
            ErroDeEncaixar::SemCena => {
                write!(f, "o desenho do modelo não está na vista 3D agora")
            }
            ErroDeEncaixar::SemEncaixeEmCurso => write!(f, "não há encaixe em andamento"),
            ErroDeEncaixar::ParDeAFaltando => {
                write!(f, "marque primeiro o ponto A, no modelo e na obra")
            }
            ErroDeEncaixar::SemCalculo => write!(f, "o encaixe ainda não foi calculado"),
            ErroDeEncaixar::PrecisaConfirmar { residuo_mm } => write!(
                f,
                "a sobra é de {residuo_mm:.1} mm: confirme para gravar mesmo assim"
            ),
            ErroDeEncaixar::Conta(erro) => write!(f, "{erro}"),
            ErroDeEncaixar::Falhou(texto) => write!(f, "{texto}"),
        }
    }
}

impl EncaixeEmCurso {
    fn novo(remessa: Id<Remessa>, versao: u64) -> Self {
        EncaixeEmCurso {
            remessa,
            versao,
            passo: PassoDoEncaixe::ModeloA,
            modelo_a: None,
            obra_a: None,
            modelo_b: None,
            obra_b: None,
            calculado: None,
            pelo_giro: false,
            cursor: None,
            atraido: None,
            caixa_local: None,
        }
    }

    /// O par A, se já tem os dois pontos.
    fn par_a(&self) -> Option<ParDePontos> {
        let modelo = self.modelo_a?;
        let obra = self.obra_a?;
        Some(ParDePontos {
            no_arquivo: modelo.no_arquivo,
            na_obra: obra,
        })
    }

    /// O par B, se já tem os dois pontos.
    fn par_b(&self) -> Option<ParDePontos> {
        let modelo = self.modelo_b?;
        let obra = self.obra_b?;
        Some(ParDePontos {
            no_arquivo: modelo.no_arquivo,
            na_obra: obra,
        })
    }
}

/// O texto da barra de status para cada passo.
fn mensagem_do_passo(passo: PassoDoEncaixe) -> &'static str {
    match passo {
        PassoDoEncaixe::ModeloA => "Clique num ponto do modelo do arquiteto.",
        PassoDoEncaixe::ObraA => "Clique no lugar desse ponto na obra.",
        PassoDoEncaixe::ModeloB => "Clique no segundo ponto do modelo do arquiteto.",
        PassoDoEncaixe::ObraB => "Clique no lugar desse segundo ponto na obra.",
        PassoDoEncaixe::Pronto => "Confira a sobra e confirme o encaixe.",
    }
}

/// Se o passo é de clique no modelo (e não na obra).
fn e_passo_do_modelo(passo: PassoDoEncaixe) -> bool {
    matches!(passo, PassoDoEncaixe::ModeloA | PassoDoEncaixe::ModeloB)
}

/// Se o tipo de atração serve num ponto do modelo: vértice, ponto médio, aresta ou face.
fn tipo_serve_no_modelo(tipo: TipoSnap) -> bool {
    matches!(
        tipo,
        TipoSnap::PontoFinal | TipoSnap::PontoMedio | TipoSnap::Aresta | TipoSnap::Face
    )
}

/// O giro de uma posição, em graus, em [0, 360), lido da rotação em Z.
fn giro_da_posicao(posicao: &Transformacao) -> f64 {
    let r = &posicao.rotacao;
    normalizar_giro(r[1][0].atan2(r[0][0]).to_degrees())
}

/// Uma cruz de três linhas no ponto, com braços de `raio` mm.
fn cruz(ponto: [f64; 3], raio: f64, cor: [u8; 4]) -> Vec<Linha3d> {
    (0..3)
        .map(|eixo| {
            let mut a = ponto;
            let mut b = ponto;
            a[eixo] -= raio;
            b[eixo] += raio;
            Linha3d { a, b, cor }
        })
        .collect()
}

/// A cor da cruz do ponto atraído, por tipo (a mesma da fita).
fn cor_do_tipo(tipo: TipoSnap) -> [u8; 4] {
    match tipo {
        TipoSnap::PontoFinal => [20, 170, 60, 255],
        TipoSnap::PontoMedio => [0, 170, 190, 255],
        TipoSnap::Aresta => [220, 40, 40, 255],
        TipoSnap::Eixo(e) => e.cor(),
        TipoSnap::Face => [90, 90, 120, 255],
        TipoSnap::Piso => [130, 130, 130, 255],
    }
}

/// As doze arestas de uma caixa, em linhas, já transformadas pelo `m`.
fn arestas_da_caixa(min: [f64; 3], max: [f64; 3], m: &Transformacao, cor: [u8; 4]) -> Vec<Linha3d> {
    let mut linhas = Vec::with_capacity(12);
    for eixo in 0..3 {
        let (outro_1, outro_2) = match eixo {
            0 => (1, 2),
            1 => (0, 2),
            _ => (0, 1),
        };
        for mascara in 0..4u8 {
            let mut inicio = [0.0; 3];
            inicio[eixo] = min[eixo];
            inicio[outro_1] = if mascara & 1 == 0 {
                min[outro_1]
            } else {
                max[outro_1]
            };
            inicio[outro_2] = if mascara & 2 == 0 {
                min[outro_2]
            } else {
                max[outro_2]
            };
            let mut fim = inicio;
            fim[eixo] = max[eixo];
            linhas.push(Linha3d {
                a: m.aplicar(inicio),
                b: m.aplicar(fim),
                cor,
            });
        }
    }
    linhas
}

impl Sessao {
    /// Começa um encaixe da referência `remessa` na obra. Recusa o que não dá para encaixar; antes
    /// de começar, sai do modo, cancela o arrasto da decoração e sai da edição do móvel.
    pub fn comecar_a_encaixar(&mut self, remessa: Id<Remessa>) -> Result<(), ErroDeEncaixar> {
        if self.somente_leitura {
            return Err(ErroDeEncaixar::SomenteLeitura);
        }
        let malha = self
            .projeto
            .remessas()
            .obter(remessa)
            .ok_or(ErroDeEncaixar::RemessaInexistente)?
            .malha
            .ok_or(ErroDeEncaixar::SemMalha)?;
        if !self.malha_esta_na_cena(malha) {
            return Err(ErroDeEncaixar::SemCena);
        }
        self.sair_do_modo_antes_de_agir();
        self.cancelar_arrasto_decoracao();
        self.sair_da_edicao_do_movel();
        self.mostrar_modelo_do_arquiteto = true;
        let versao = self.versao_do_projeto;
        let mut em_curso = EncaixeEmCurso::novo(remessa, versao);
        em_curso.caixa_local = self.caixa_local_da_malha(malha);
        self.encaixe_em_curso = Some(Box::new(em_curso));
        self.definir_ferramenta(Ferramenta::Encaixar);
        self.mensagem = mensagem_do_passo(PassoDoEncaixe::ModeloA).to_owned();
        Ok(())
    }

    /// A situação do encaixe em curso, se há um e o projeto não mudou por outro caminho.
    pub fn encaixando(&self) -> Option<SituacaoDoEncaixe> {
        let e = self.encaixe_em_curso.as_deref()?;
        if e.versao != self.versao_do_projeto {
            return None;
        }
        let r = self.projeto.remessas().obter(e.remessa)?;
        let giro_atual = r
            .malha
            .and_then(|m| self.projeto.malhas().obter(m))
            .map(|objeto| giro_da_posicao(&objeto.posicao))
            .unwrap_or(0.0);
        Some(SituacaoDoEncaixe {
            remessa: e.remessa,
            nome: r.arquivo.nome.clone(),
            passo: e.passo,
            giro_atual,
            calculado: e.calculado,
            ja_encaixada: r.encaixe.is_some(),
            parado: self.ferramenta != Ferramenta::Encaixar,
            base_ao_piso_mm: e
                .calculado
                .filter(|_| e.passo == PassoDoEncaixe::Pronto)
                .and_then(|c| self.base_ao_piso(e, &c)),
        })
    }

    /// Encaixa pelo par A e um giro absoluto (0 = como veio do arquivo). Sem sobra: o resíduo é zero.
    pub fn encaixar_pelo_giro(&mut self, giro_graus: f64) -> Result<(), ErroDeEncaixar> {
        if !self.encaixe_vigente() {
            return Err(ErroDeEncaixar::SemEncaixeEmCurso);
        }
        let par = self
            .encaixe_em_curso
            .as_deref()
            .and_then(EncaixeEmCurso::par_a)
            .ok_or(ErroDeEncaixar::ParDeAFaltando)?;
        let encaixe = encaixe_por_ponto_e_giro(&par, giro_graus).map_err(ErroDeEncaixar::Conta)?;
        let calculado = EncaixeCalculado {
            encaixe,
            giro_graus: normalizar_giro(giro_graus),
            residuo_mm: 0.0,
            distancia_no_arquivo: 0.0,
            distancia_na_obra: 0.0,
            desnivel_mm: 0.0,
        };
        if let Some(e) = self.encaixe_em_curso.as_deref_mut() {
            e.modelo_b = None;
            e.obra_b = None;
            e.calculado = Some(calculado);
            e.pelo_giro = true;
            e.passo = PassoDoEncaixe::Pronto;
        }
        self.mensagem = mensagem_do_passo(PassoDoEncaixe::Pronto).to_owned();
        Ok(())
    }

    /// Grava o encaixe e trava a malha, numa transação só. Com sobra maior que
    /// [`RESIDUO_SEM_AVISO_MM`] e sem `aceita_a_sobra`, não muda nada e pede confirmação.
    pub fn confirmar_encaixe(&mut self, aceita_a_sobra: bool) -> Result<(), ErroDeEncaixar> {
        if self.somente_leitura {
            return Err(ErroDeEncaixar::SomenteLeitura);
        }
        if !self.encaixe_vigente() {
            return Err(ErroDeEncaixar::SemEncaixeEmCurso);
        }
        let (remessa, calculado) = match self.encaixe_em_curso.as_deref() {
            Some(e) => (e.remessa, e.calculado.ok_or(ErroDeEncaixar::SemCalculo)?),
            None => return Err(ErroDeEncaixar::SemEncaixeEmCurso),
        };
        if calculado.residuo_mm > RESIDUO_SEM_AVISO_MM && !aceita_a_sobra {
            return Err(ErroDeEncaixar::PrecisaConfirmar {
                residuo_mm: calculado.residuo_mm,
            });
        }
        let r = self
            .projeto
            .remessas()
            .obter(remessa)
            .ok_or(ErroDeEncaixar::RemessaInexistente)?;
        let nome = r.arquivo.nome.clone();
        let ja_neste_encaixe = r.travada && r.encaixe == Some(calculado.encaixe);
        if !ja_neste_encaixe {
            let texto = format!("Encaixar projeto do arquiteto {nome}");
            let encaixe = calculado.encaixe;
            self.aplicar_no_projeto(|projeto| {
                projeto.transacao(&texto, |tx| {
                    tx.alterar(remessa, |r| {
                        r.encaixe = Some(encaixe);
                        r.travada = true;
                    })?;
                    Ok(())
                })
            })
            .map_err(ErroDeEncaixar::Falhou)?;
        }
        self.encaixe_em_curso = None;
        self.definir_ferramenta(Ferramenta::Selecionar);
        self.invalidar_cena();
        self.mostrar_modelo_do_arquiteto = true;
        self.mensagem = format!("Projeto do arquiteto encaixado e travado: {nome}");
        Ok(())
    }

    /// Cancela o encaixe em curso sem mudar o projeto. Se a ferramenta era `Encaixar`, volta para
    /// Selecionar. Devolve se havia um encaixe.
    pub fn cancelar_encaixe(&mut self) -> bool {
        if self.encaixe_em_curso.take().is_none() {
            return false;
        }
        self.definir_ferramenta(Ferramenta::Selecionar);
        true
    }

    /// Esc com pontos: desfaz o último ponto. Em `Pronto` (com o giro ou com o par B), volta ao
    /// passo do par B.
    pub fn voltar_um_ponto_do_encaixe(&mut self) {
        if !self.encaixe_vigente() {
            return;
        }
        let Some(e) = self.encaixe_em_curso.as_deref_mut() else {
            return;
        };
        match e.passo {
            PassoDoEncaixe::Pronto if e.pelo_giro => {
                e.modelo_b = None;
                e.obra_b = None;
                e.pelo_giro = false;
                e.calculado = None;
                e.passo = PassoDoEncaixe::ModeloB;
            }
            PassoDoEncaixe::Pronto => {
                e.calculado = None;
                e.obra_b = None;
                e.passo = PassoDoEncaixe::ObraB;
            }
            PassoDoEncaixe::ObraB => {
                e.modelo_b = None;
                e.passo = PassoDoEncaixe::ModeloB;
            }
            PassoDoEncaixe::ModeloB => {
                e.obra_a = None;
                e.passo = PassoDoEncaixe::ObraA;
            }
            PassoDoEncaixe::ObraA => {
                e.modelo_a = None;
                e.passo = PassoDoEncaixe::ModeloA;
            }
            PassoDoEncaixe::ModeloA => return,
        }
        let passo = e.passo;
        self.mensagem = mensagem_do_passo(passo).to_owned();
    }

    /// Acaba o encaixe em curso (ao entrar em outro modo de edição) e volta a ferramenta para Selecionar.
    pub(crate) fn acabar_o_encaixe_em_curso(&mut self) {
        if self.encaixe_em_curso.take().is_some() {
            self.definir_ferramenta(Ferramenta::Selecionar);
        }
    }

    /// Depois de desfazer, refazer, planta ou prancha: se o projeto mudou e havia encaixe, cancela-o e avisa.
    /// Desfazer e refazer mantêm a mensagem do passo (`Desfeito: ...`); planta, prancha e troca de modo põem só o aviso.
    pub(crate) fn encaixe_cancelado_pela_mudanca(
        &mut self,
        versao_antes: u64,
        manter_a_mensagem: bool,
    ) {
        if self.versao_do_projeto == versao_antes {
            return;
        }
        self.cancelar_encaixe_com_aviso(manter_a_mensagem);
    }

    /// Cancela o encaixe em curso, volta a ferramenta para Selecionar e avisa na mensagem. Sem encaixe, não faz nada.
    pub(crate) fn cancelar_encaixe_com_aviso(&mut self, manter_a_mensagem: bool) {
        if self.encaixe_em_curso.is_none() {
            return;
        }
        let antes = std::mem::take(&mut self.mensagem);
        self.encaixe_em_curso = None;
        self.definir_ferramenta(Ferramenta::Selecionar);
        const AVISO: &str = "O encaixe em andamento foi cancelado.";
        self.mensagem = if manter_a_mensagem && !antes.is_empty() {
            format!("{antes} {AVISO}")
        } else {
            AVISO.to_owned()
        };
    }

    /// Se o encaixe em curso ainda vale. Se o projeto mudou por outro caminho desde o começo, tira o
    /// encaixe e volta a ferramenta para Selecionar.
    fn encaixe_vigente(&mut self) -> bool {
        match self.encaixe_em_curso.as_deref() {
            Some(e) if e.versao == self.versao_do_projeto => true,
            Some(_) => {
                self.encaixe_em_curso = None;
                self.definir_ferramenta(Ferramenta::Selecionar);
                false
            }
            None => false,
        }
    }

    /// Se a malha tem objeto na cena da obra (sem ela não há o que atrair). Usa a da obra: o modelo
    /// pode estar fora da vista (menu Exibir, Realista ou passo da obra) e mesmo assim se encaixa.
    fn malha_esta_na_cena(&mut self, malha: Id<ObjetoMalha>) -> bool {
        self.cena_da_obra()
            .objetos
            .iter()
            .any(|o| eh_a_malha(o, malha))
    }

    /// Os índices de blocos dos objetos grandes da cena (mais de `TRIANGULOS_PARA_INDICE` triângulos).
    /// Guarda até duas cenas, pela identidade delas (`Weak::ptr_eq`): esconder e mostrar o modelo não
    /// refazem o índice da malha grande.
    pub(crate) fn indices_da_cena(&mut self, cena: &Arc<CenaVista>) -> Arc<IndicesDaCena> {
        // Cenas já soltas (sem Arc vivo) não valem: saem antes da busca.
        self.indices_da_malha_em_cache
            .retain(|(c, _)| c.strong_count() > 0);
        let quem = Arc::downgrade(cena);
        if let Some(posicao) = self
            .indices_da_malha_em_cache
            .iter()
            .position(|(c, _)| Weak::ptr_eq(c, &quem))
        {
            // Acerto: a entrada vai para o fim (a menos usada fica na frente).
            let entrada = self.indices_da_malha_em_cache.remove(posicao);
            let indices = Arc::clone(&entrada.1);
            self.indices_da_malha_em_cache.push(entrada);
            return indices;
        }
        let indices: IndicesDaCena = cena
            .objetos
            .iter()
            .filter(|o| o.malha.triangulos.len() > TRIANGULOS_PARA_INDICE)
            .map(|o| (o.id, Arc::new(IndiceDaMalha::montar(&o.malha))))
            .collect();
        let indices = Arc::new(indices);
        if self.indices_da_malha_em_cache.len() >= 2 {
            // Ao passar de duas, sai a primeira: é a menos usada.
            self.indices_da_malha_em_cache.remove(0);
        }
        self.indices_da_malha_em_cache
            .push((quem, Arc::clone(&indices)));
        indices
    }

    /// A atração do encaixe: no passo do modelo, só a malha da remessa (vértice, ponto médio, aresta
    /// ou face); no passo da obra, tudo menos a malha, que não atrapalha a obra.
    fn atracao_do_encaixe(&mut self, cursor: (f64, f64), modelo: bool) -> Option<Snap> {
        let remessa = self.encaixe_em_curso.as_deref()?.remessa;
        let malha = self.projeto.remessas().obter(remessa)?.malha?;
        let origem = self
            .encaixe_em_curso
            .as_deref()
            .and_then(|e| match e.passo {
                PassoDoEncaixe::ObraB | PassoDoEncaixe::Pronto => e.obra_a,
                _ => None,
            });
        let cena = self.cena();
        let indices = self.indices_da_cena(&cena);
        let camera = self.camera_vista();
        let ctx = ContextoSnap {
            cena: &cena,
            camera: &camera,
            largura: self.viewport.0,
            altura: self.viewport.1,
            tolerancia_px: TOLERANCIA_PADRAO_PX * self.escala,
            origem_eixos: origem,
            corte: self.corte_3d(),
        };
        if modelo {
            let snap = achar_snap_em(&ctx, cursor, &|o| eh_a_malha(o, malha), &indices)?;
            tipo_serve_no_modelo(snap.tipo).then_some(snap)
        } else {
            achar_snap_em(&ctx, cursor, &|o| !eh_a_malha(o, malha), &indices)
        }
    }

    /// Ponto do modelo, em coordenadas do arquivo: `inversa(posição da malha na obra)(p) + deslocamento`.
    fn ponto_do_modelo_no_arquivo(
        &self,
        remessa: Id<Remessa>,
        na_obra: [f64; 3],
    ) -> Option<[f64; 3]> {
        let r = self.projeto.remessas().obter(remessa)?;
        let objeto = self.projeto.malhas().obter(r.malha?)?;
        let guardado = self
            .projeto
            .posicao_da_malha_na_obra(objeto)
            .inversa()
            .aplicar(na_obra);
        let d = r.deslocamento;
        Some([guardado[0] + d.x, guardado[1] + d.y, guardado[2] + d.z])
    }

    /// Um clique no cursor (pixels) no passo atual do encaixe. O segundo ponto de cada par tem de
    /// estar a pelo menos [`BASE_MINIMA_MM`] do primeiro, no modelo (3º clique) e na obra (4º).
    fn clicar_no_encaixe(&mut self, cursor: (f64, f64)) {
        if !self.encaixe_vigente() {
            return;
        }
        let Some((passo, remessa, modelo_a, obra_a)) = self
            .encaixe_em_curso
            .as_deref()
            .map(|e| (e.passo, e.remessa, e.modelo_a, e.obra_a))
        else {
            return;
        };
        if passo == PassoDoEncaixe::Pronto {
            return;
        }
        let modelo = e_passo_do_modelo(passo);
        let Some(snap) = self.atracao_do_encaixe(cursor, modelo) else {
            self.mensagem = if modelo {
                "Clique num ponto do modelo do arquiteto.".to_owned()
            } else {
                "Clique num ponto da obra.".to_owned()
            };
            return;
        };
        let p = snap.ponto;
        let no_arquivo = if modelo {
            match self.ponto_do_modelo_no_arquivo(remessa, p) {
                Some(arquivo) => Some(arquivo),
                None => return,
            }
        } else {
            None
        };
        // Perto demais do ponto A: recusa, e o passo fica onde está.
        let muito_perto = match (passo, no_arquivo, modelo_a, obra_a) {
            (PassoDoEncaixe::ModeloB, Some(arquivo), Some(a), _) => {
                !crate::encaixe_da_referencia::longe_o_bastante(a.no_arquivo, arquivo)
            }
            (PassoDoEncaixe::ObraB, _, _, Some(a)) => {
                !crate::encaixe_da_referencia::longe_o_bastante(a, p)
            }
            _ => false,
        };
        if muito_perto {
            let erro = ErroDoEncaixe::PontosPertoDemais {
                no_arquivo: passo == PassoDoEncaixe::ModeloB,
            };
            self.mensagem = erro.to_string();
            return;
        }
        if let Some(e) = self.encaixe_em_curso.as_deref_mut() {
            e.atraido = Some(snap);
            match (passo, no_arquivo) {
                (PassoDoEncaixe::ModeloA, Some(arquivo)) => {
                    e.modelo_a = Some(PontoDoModelo {
                        na_obra: p,
                        no_arquivo: arquivo,
                    });
                    e.passo = PassoDoEncaixe::ObraA;
                }
                (PassoDoEncaixe::ObraA, _) => {
                    e.obra_a = Some(p);
                    e.passo = PassoDoEncaixe::ModeloB;
                }
                (PassoDoEncaixe::ModeloB, Some(arquivo)) => {
                    e.modelo_b = Some(PontoDoModelo {
                        na_obra: p,
                        no_arquivo: arquivo,
                    });
                    e.passo = PassoDoEncaixe::ObraB;
                }
                (PassoDoEncaixe::ObraB, _) => {
                    e.obra_b = Some(p);
                }
                _ => return,
            }
        }
        self.calcular_se_pronto();
    }

    /// Com os dois pares, faz a conta. Erro volta ao passo do ponto que causou: o par B da obra, ou o
    /// do modelo se o erro é no arquivo.
    fn calcular_se_pronto(&mut self) {
        let Some(e) = self.encaixe_em_curso.as_deref_mut() else {
            return;
        };
        if e.passo != PassoDoEncaixe::ObraB || e.obra_b.is_none() {
            self.mensagem = mensagem_do_passo(e.passo).to_owned();
            return;
        }
        let (Some(a), Some(b)) = (e.par_a(), e.par_b()) else {
            return;
        };
        match encaixe_por_dois_pontos(&a, &b) {
            Ok(calculado) => {
                e.calculado = Some(calculado);
                e.passo = PassoDoEncaixe::Pronto;
                self.mensagem = mensagem_do_passo(PassoDoEncaixe::Pronto).to_owned();
            }
            Err(erro) => {
                let no_modelo =
                    matches!(erro, ErroDoEncaixe::PontosPertoDemais { no_arquivo: true });
                if no_modelo {
                    e.modelo_b = None;
                    e.obra_b = None;
                    e.passo = PassoDoEncaixe::ModeloB;
                } else {
                    e.obra_b = None;
                    e.passo = PassoDoEncaixe::ObraB;
                }
                self.mensagem = erro.to_string();
            }
        }
    }

    /// Atualiza a atração do encaixe com o cursor (pixels).
    fn encaixe_mover(&mut self, cursor: (f64, f64)) -> Option<Snap> {
        if !self.encaixe_vigente() {
            return None;
        }
        let passo = self.encaixe_em_curso.as_deref()?.passo;
        let snap = if passo == PassoDoEncaixe::Pronto {
            None
        } else {
            self.atracao_do_encaixe(cursor, e_passo_do_modelo(passo))
        };
        if let Some(e) = self.encaixe_em_curso.as_deref_mut() {
            e.cursor = Some(cursor);
            e.atraido = snap;
        }
        snap
    }

    /// O clique da ferramenta com o cursor guardado pelo último movimento (para o `clicar` sem
    /// coordenadas).
    pub(crate) fn clicar_encaixe_no_cursor(&mut self) {
        if let Some(cursor) = self.encaixe_em_curso.as_deref().and_then(|e| e.cursor) {
            self.clicar_no_encaixe(cursor);
        }
    }

    /// Clique com a ferramenta `Encaixar` no pixel `(x, y)`.
    pub(crate) fn clicar_encaixe(&mut self, x: f64, y: f64) {
        self.clicar_no_encaixe((x, y));
    }

    /// Movimento do cursor com a ferramenta `Encaixar`.
    pub(crate) fn mover_encaixe(&mut self, x: f64, y: f64) -> Option<Snap> {
        self.encaixe_mover((x, y))
    }

    /// Esc com a ferramenta `Encaixar`: sem pontos, cancela; com pontos, volta um.
    pub(crate) fn esc_no_encaixe(&mut self) {
        if !self.encaixe_vigente() {
            return;
        }
        let sem_pontos = self
            .encaixe_em_curso
            .as_deref()
            .is_none_or(|e| e.passo == PassoDoEncaixe::ModeloA);
        if sem_pontos {
            self.cancelar_encaixe();
        } else {
            self.voltar_um_ponto_do_encaixe();
        }
    }

    /// As linhas do encaixe em curso: a cruz do ponto atraído, uma cruz em cada ponto já clicado, uma
    /// linha ligando os dois de cada par, e, em `Pronto`, a caixa do modelo na posição nova.
    pub(crate) fn linhas_do_encaixe(&self) -> Vec<Linha3d> {
        let Some(e) = self.encaixe_em_curso.as_deref() else {
            return Vec::new();
        };
        if e.versao != self.versao_do_projeto {
            return Vec::new();
        }
        let raio = self.camera.altura_visivel() / self.viewport.1 * 7.0;
        let mut linhas = Vec::new();
        if let Some(s) = e.atraido {
            linhas.extend(cruz(s.ponto, raio, cor_do_tipo(s.tipo)));
        }
        for (modelo, obra) in [
            (e.modelo_a.map(|m| m.na_obra), e.obra_a),
            (e.modelo_b.map(|m| m.na_obra), e.obra_b),
        ] {
            if let Some(p) = modelo {
                linhas.extend(cruz(p, raio, COR_DO_ENCAIXE));
            }
            if let Some(p) = obra {
                linhas.extend(cruz(p, raio, COR_DO_ENCAIXE));
            }
            if let (Some(m), Some(o)) = (modelo, obra) {
                linhas.push(Linha3d {
                    a: m,
                    b: o,
                    cor: COR_DO_ENCAIXE,
                });
            }
        }
        if let Some(calculado) = e.calculado.filter(|_| e.passo == PassoDoEncaixe::Pronto) {
            linhas.extend(self.caixa_do_modelo_no_encaixe(e, &calculado.encaixe));
            linhas.extend(ab_do_modelo_no_encaixe(e, &calculado.encaixe, raio));
        }
        linhas
    }

    /// A caixa do modelo, guardada ao começar o encaixe, levada para a posição nova:
    /// `encaixe ∘ translação(deslocamento)`.
    fn caixa_do_modelo_no_encaixe(
        &self,
        e: &EncaixeEmCurso,
        encaixe: &Transformacao,
    ) -> Vec<Linha3d> {
        let Some((min, max)) = e.caixa_local else {
            return Vec::new();
        };
        let Some(r) = self.projeto.remessas().obter(e.remessa) else {
            return Vec::new();
        };
        let d = r.deslocamento;
        let novo = encaixe.compor(&Transformacao::translacao(d.x, d.y, d.z));
        arestas_da_caixa(min, max, &novo, AZUL_DA_CAIXA)
    }

    /// A caixa da malha em coordenadas dela: os vértices da cena levados de volta pela posição atual.
    fn caixa_local_da_malha(&mut self, malha: Id<ObjetoMalha>) -> Option<([f64; 3], [f64; 3])> {
        let objeto = self.projeto.malhas().obter(malha)?;
        let inversa = self.projeto.posicao_da_malha_na_obra(objeto).inversa();
        let cena = self.cena_da_obra();
        let visto = cena.objetos.iter().find(|o| eh_a_malha(o, malha))?;
        let mut pontos = visto.malha.posicoes.iter().map(|p| inversa.aplicar(*p));
        let primeiro = pontos.next()?;
        let (mut min, mut max) = (primeiro, primeiro);
        for p in pontos {
            for i in 0..3 {
                min[i] = min[i].min(p[i]);
                max[i] = max[i].max(p[i]);
            }
        }
        Some((min, max))
    }

    /// A base da malha (a menor altura dos cantos da caixa no encaixe) menos a cota do piso do ambiente.
    fn base_ao_piso(&self, e: &EncaixeEmCurso, calculado: &EncaixeCalculado) -> Option<f64> {
        let (min, max) = e.caixa_local?;
        let r = self.projeto.remessas().obter(e.remessa)?;
        let objeto = self.projeto.malhas().obter(r.malha?)?;
        let d = r.deslocamento;
        let novo = calculado
            .encaixe
            .compor(&Transformacao::translacao(d.x, d.y, d.z));
        let zmin = cantos_da_caixa(min, max)
            .iter()
            .map(|c| novo.aplicar(*c)[2])
            .fold(f64::INFINITY, f64::min);
        Some(zmin - self.projeto.cota_do_ambiente(objeto.ambiente))
    }
}

/// Em `Pronto`, a linha azul entre os pontos A e B do modelo na posição nova (`encaixe` aplicado a
/// `no_arquivo`), com uma cruz em cada um. Com o giro digitado (sem par B), só a cruz do A.
fn ab_do_modelo_no_encaixe(e: &EncaixeEmCurso, encaixe: &Transformacao, raio: f64) -> Vec<Linha3d> {
    let Some(a) = e.modelo_a else {
        return Vec::new();
    };
    let pa = encaixe.aplicar(a.no_arquivo);
    let mut linhas = cruz(pa, raio, COR_DO_ENCAIXE);
    if let Some(b) = e.modelo_b {
        let pb = encaixe.aplicar(b.no_arquivo);
        linhas.extend(cruz(pb, raio, COR_DO_ENCAIXE));
        linhas.push(Linha3d {
            a: pa,
            b: pb,
            cor: AZUL_DA_CAIXA,
        });
    }
    linhas
}

/// Os oito cantos de uma caixa alinhada aos eixos.
fn cantos_da_caixa(min: [f64; 3], max: [f64; 3]) -> [[f64; 3]; 8] {
    std::array::from_fn(|i| {
        let mut p = [0.0; 3];
        for (eixo, v) in p.iter_mut().enumerate() {
            *v = if (i >> eixo) & 1 == 0 {
                min[eixo]
            } else {
                max[eixo]
            };
        }
        p
    })
}

/// Cor da caixa do modelo no encaixe: o azul da seleção, como nas outras caixas de destaque.
const AZUL_DA_CAIXA: [u8; 4] = crate::planta::desenho2d::AZUL_DA_SELECAO;

/// Se o objeto da cena é a malha `malha` (a decoração do arquiteto).
fn eh_a_malha(o: &ObjetoVista, malha: Id<ObjetoMalha>) -> bool {
    matches!(o.referencia, ReferenciaObjeto::Decoracao { malha: m } if m == malha)
}

#[cfg(test)]
mod testes_do_indice {
    use super::*;

    fn cena() -> Arc<CenaVista> {
        Arc::new(CenaVista::default())
    }

    /// A, B (solta), A, C: a cena morta sai, e o índice de A continua o mesmo `Arc`.
    #[test]
    fn cena_solta_sai_e_a_acertada_fica() {
        let mut s = Sessao::nova();
        let a = cena();
        let ia = s.indices_da_cena(&a);
        let b = cena();
        let _ib = s.indices_da_cena(&b);
        drop(b);
        let ia2 = s.indices_da_cena(&a);
        assert!(Arc::ptr_eq(&ia, &ia2));
        let c = cena();
        let _ic = s.indices_da_cena(&c);
        assert!(Arc::ptr_eq(&ia, &s.indices_da_cena(&a)), "A fica no fim");
    }

    /// A, B viva, A, C: a menos usada (B) sai; A, que acertou depois, fica.
    #[test]
    fn com_b_viva_a_menos_usada_sai_e_a_acertada_fica() {
        let mut s = Sessao::nova();
        let a = cena();
        let ia = s.indices_da_cena(&a);
        let b = cena();
        let ib = s.indices_da_cena(&b);
        assert!(Arc::ptr_eq(&ia, &s.indices_da_cena(&a)));
        let c = cena();
        let _ic = s.indices_da_cena(&c);
        assert!(Arc::ptr_eq(&ia, &s.indices_da_cena(&a)), "A fica");
        assert!(
            !Arc::ptr_eq(&ib, &s.indices_da_cena(&b)),
            "B saiu e foi recalculada"
        );
    }
}
