//! O painel "Chapa livre" da bandeja direita (E1): a chapa de um móvel **sem receita**, como a que
//! nasce ao virar chapa o desenho livre. Toda regra (trocar o material, girar o veio) mora no
//! pacote `editor` (`Sessao::trocar_material_da_chapa_livre` e `Sessao::girar_veio_da_chapa_livre`);
//! aqui se monta o **texto** a partir do [`PainelDaChapaLivre`] e se traduz cada clique numa
//! chamada da [`Sessao`]. O painel da peça (com receita) não passa por aqui.
//!
//! A fita de cada borda (E2) sai do mesmo painel: a linha, as setas ‹ › e o realce da face na 3D.
//!
//! As funções puras e o estado têm testes sem janela; a ligação com o Slint fica no fim do arquivo.

use catalogo::CatalogoDaEmpresa;
use editor::chapa_livre::{
    MaterialDaChapaLivre, OrigemDaOpcao, PainelDaChapaLivre, ResultadoDaChapaLivre,
};
use editor::{Comum, Item, Sessao};
use modelo::{Borda, Chapa, Id, Material, Medida, Projeto, Veio};
use slint::{ComponentHandle, Model, ModelRc, VecModel};

use crate::arquivo_ui::Ctx;
use crate::movel_ui::medida_em_mm;
use crate::peca_ui::OpcaoDeMaterial;
use crate::{ChapaLivreUi, Estado, Janela, LinhaDeFitaUi, OpcaoPecaUi};

/// O aviso do material a definir: o pedido de corte trava até a pessoa escolher outro.
const AVISO_A_DEFINIR: &str =
    "Material a definir: o pedido de corte fica travado até você escolher.";

/// A frase quando não há nenhuma chapa para escolher: o projeto não tem e o catálogo também não.
/// O caminho é o do menu "Móveis", onde fica o "Catálogo da empresa…".
const SEM_CHAPAS: &str = "Nenhuma chapa no catálogo. Cadastre em Móveis > Catálogo da empresa.";

/// A frase quando não há nenhuma fita para escolher. Vale a mesma saída do menu "Móveis".
const SEM_FITAS: &str = "Nenhuma fita no catálogo. Cadastre em Móveis > Catálogo da empresa.";

/// Os rótulos das linhas da fita, na ordem de `Borda::TODAS` (C1, C2, L1, L2).
const ROTULOS_DAS_BORDAS: [&str; 4] = ["Comprimento 1", "Comprimento 2", "Largura 1", "Largura 2"];

/// A frase quando a linha ou a seta já não vale (a seleção ou a lista mudou entre o quadro e o clique).
const FITA_NAO_VALE: &str = "Essa fita não vale mais; tente de novo.";

/// O painel como a tela o desenha.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextosDaChapaLivre {
    pub titulo: String,
    pub medidas: String,
    /// O nome do material atual; "varia" quando as chapas têm materiais diferentes.
    pub material_atual: String,
    /// Vazio quando nenhuma chapa está com material a definir.
    pub aviso_a_definir: String,
    pub materiais: Vec<OpcaoDeMaterial>,
    /// A frase da lista vazia; vazio quando há alguma opção.
    pub sem_materiais: String,
    /// A posição da primeira opção de outra espessura (-1 quando não há nenhuma).
    pub indice_outras: i32,
    pub veio: String,
    pub pode_girar: bool,
    /// As quatro linhas da fita de borda, na ordem C1, C2, L1, L2.
    pub fitas: Vec<LinhaDeFitaTexto>,
    /// A frase quando não há nenhuma fita para escolher; vazia quando há.
    pub sem_fitas: String,
    /// Falso quando não há nenhuma opção de fita: as setas ficam apagadas.
    pub tem_opcoes_de_fita: bool,
    /// Alguma borda tem a mesma fita em todas as chapas: "Fita nas quatro" vale.
    pub pode_fita_nas_quatro: bool,
    /// Alguma borda tem fita: "Tirar todas" vale.
    pub pode_tirar_fitas: bool,
}

/// Uma linha da fita de borda como a tela a mostra.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinhaDeFitaTexto {
    pub rotulo: String,
    pub valor: String,
    /// "600 mm" quando a medida da borda é a mesma em todas as chapas; vazia quando varia.
    pub medida: String,
}

/// O que a bandeja guarda do painel da chapa livre entre um quadro e outro.
#[derive(Default)]
pub struct EstadoDaChapaLivre {
    /// Para que versão do projeto, seleção e geração o painel foi montado.
    chave: Option<(u64, Vec<Item>, u64)>,
    /// Sobe a cada clique ou recusa, e quando o catálogo muda: força montar o painel de novo.
    geracao: u64,
    /// A seleção que o painel mostrou por último.
    selecao: Vec<Item>,
    /// Os materiais na ordem da lista da tela: o índice de um clique é a posição aqui.
    materiais: Vec<OrigemDaOpcao>,
    erro: String,
    aviso: String,
    /// A versão do projeto logo depois da última ação do painel: se ela muda por fora (um
    /// desfazer, outra edição), o erro e o aviso da ação não valem mais.
    versao_do_ultimo: u64,
    /// Os materiais do catálogo que o painel mostrou por último: uma edição do catálogo muda a
    /// lista e monta o painel de novo.
    catalogo_visto: Option<Vec<Material>>,
    /// A linha da fita (0 a 3, na ordem da tela) com o mouse em cima, ou `None`. Quando o projeto
    /// muda, o realce da borda cai; `reacender_a_borda` acende de novo esta.
    linha_sob_o_mouse: Option<usize>,
}

impl EstadoDaChapaLivre {
    /// Compara o catálogo com o último visto: troca, inclusão ou remoção sobe a geração e monta o
    /// painel de novo. Igual não mexe em nada.
    fn conferir_catalogo(&mut self, materiais: &[Material]) {
        if self.catalogo_visto.as_deref() != Some(materiais) {
            self.catalogo_visto = Some(materiais.to_vec());
            self.geracao += 1;
        }
    }

    /// Acende de novo a borda sob o mouse, porque o projeto mudou e o realce caiu. Sem painel, a
    /// linha some e zera; com a 3D fora da tela, nada acende.
    fn reacender_a_borda(&mut self, sessao: &mut Sessao) {
        let Some(i) = self.linha_sob_o_mouse else {
            sessao.realcar_borda_da_chapa(None);
            return;
        };
        if !sessao.tem_chapa_livre_selecionada() {
            self.linha_sob_o_mouse = None;
            sessao.realcar_borda_da_chapa(None);
            return;
        }
        let borda = Borda::TODAS
            .get(i)
            .copied()
            .filter(|_| vista_3d_a_mostra(sessao));
        sessao.realcar_borda_da_chapa(borda);
    }

    /// Se a versão do projeto mudou sem ser pela ação do painel, o erro e o aviso somem (como o
    /// `conferir_versao` do painel da peça).
    fn conferir_versao(&mut self, versao: u64) {
        if self.versao_do_ultimo != versao {
            self.erro.clear();
            self.aviso.clear();
        }
    }

    /// Troca de seleção: a mensagem da chapa anterior some.
    fn selecionar(&mut self, selecao: Vec<Item>) {
        if self.selecao != selecao {
            self.selecao = selecao;
            self.geracao += 1;
            self.erro.clear();
            self.aviso.clear();
        }
    }

    /// Guarda o resultado de uma ação: a recusa vai para o erro; os avisos (todos), para a tela.
    fn registrar(&mut self, resultado: Result<ResultadoDaChapaLivre, String>) {
        self.geracao += 1;
        match resultado {
            Ok(r) => {
                self.erro.clear();
                self.aviso = r.avisos.join(" ");
            }
            Err(erro) => {
                self.erro = erro;
                self.aviso.clear();
            }
        }
    }
}

/// O nome do material atual, ou "varia" quando as chapas têm materiais diferentes.
fn texto_do_material(material: Comum<Id<Material>>, projeto: &Projeto) -> String {
    match material {
        Comum::Igual(id) => projeto
            .obter(id)
            .map_or_else(String::new, |m| m.nome.clone()),
        Comum::Diverge => "varia".to_owned(),
        Comum::NaoSeAplica => String::new(),
    }
}

/// "Veio: no comprimento", "Veio: na largura", "Sem veio", ou "Veio: varia" quando as chapas têm
/// veios diferentes.
fn texto_do_veio(veio: Comum<Veio>) -> String {
    match veio {
        Comum::Igual(Veio::Comprimento) => "Veio: no comprimento".to_owned(),
        Comum::Igual(Veio::Largura) => "Veio: na largura".to_owned(),
        Comum::Igual(Veio::Indiferente) => "Sem veio".to_owned(),
        Comum::Diverge => "Veio: varia".to_owned(),
        Comum::NaoSeAplica => String::new(),
    }
}

/// O detalhe de uma opção: a espessura, quando é de outra, e "do catálogo" quando vem do catálogo.
fn detalhe_da_opcao(m: &MaterialDaChapaLivre) -> String {
    let mut partes = Vec::new();
    if m.muda_espessura {
        partes.push(format!("{} mm", medida_em_mm(m.espessura)));
    }
    if matches!(m.origem, OrigemDaOpcao::Catalogo(_)) {
        partes.push("do catálogo".to_owned());
    }
    partes.join(", ")
}

/// O painel como a tela o desenha. A lista vem na ordem do `painel.materiais` (a da mesma espessura
/// primeiro; as outras depois do rótulo "Outra espessura"), e o material atual aparece marcado.
pub fn textos(painel: &PainelDaChapaLivre, projeto: &Projeto) -> TextosDaChapaLivre {
    let materiais = painel
        .materiais
        .iter()
        .map(|m| OpcaoDeMaterial {
            texto: m.nome.clone(),
            detalhe: detalhe_da_opcao(m),
            ativo: matches!(painel.material, Comum::Igual(atual) if m.origem == OrigemDaOpcao::Projeto(atual)),
        })
        .collect();
    TextosDaChapaLivre {
        titulo: painel.titulo.clone(),
        medidas: painel.medidas.clone(),
        material_atual: texto_do_material(painel.material, projeto),
        aviso_a_definir: if painel.a_definir > 0 {
            AVISO_A_DEFINIR.to_owned()
        } else {
            String::new()
        },
        materiais,
        sem_materiais: if painel.materiais.is_empty() {
            SEM_CHAPAS.to_owned()
        } else {
            String::new()
        },
        indice_outras: painel
            .materiais
            .iter()
            .position(|m| m.muda_espessura)
            .and_then(|i| i32::try_from(i).ok())
            .unwrap_or(-1),
        veio: texto_do_veio(painel.veio),
        pode_girar: painel.pode_girar,
        fitas: linhas_das_fitas(painel, projeto),
        sem_fitas: if painel.opcoes_de_fita.is_empty() {
            SEM_FITAS.to_owned()
        } else {
            String::new()
        },
        tem_opcoes_de_fita: !painel.opcoes_de_fita.is_empty(),
        pode_fita_nas_quatro: painel
            .fitas
            .iter()
            .any(|f| matches!(f, Comum::Igual(Some(_)))),
        pode_tirar_fitas: painel
            .fitas
            .iter()
            .any(|f| !matches!(f, Comum::Igual(None) | Comum::NaoSeAplica)),
    }
}

/// O nome da fita de uma borda: "Sem fita"; o nome quando é a mesma fita em todas as chapas; "varia"
/// quando elas têm fitas diferentes.
fn texto_da_fita(fita: Comum<Option<Id<Material>>>, projeto: &Projeto) -> String {
    match fita {
        Comum::Igual(Some(id)) => projeto
            .obter(id)
            .map_or_else(String::new, |m| m.nome.clone()),
        Comum::Igual(None) => "Sem fita".to_owned(),
        Comum::Diverge => "varia".to_owned(),
        Comum::NaoSeAplica => String::new(),
    }
}

/// A medida da borda nas chapas: o comprimento para C1 e C2, a largura para L1 e L2. Vazia quando as
/// chapas têm medidas diferentes.
fn medida_da_borda(borda: Borda, chapas: &[Id<Chapa>], projeto: &Projeto) -> String {
    let medidas: Vec<Medida> = chapas
        .iter()
        .filter_map(|id| projeto.obter(*id))
        .map(|c| match borda {
            Borda::C1 | Borda::C2 => c.comprimento,
            Borda::L1 | Borda::L2 => c.largura,
        })
        .collect();
    match medidas.first() {
        Some(primeira) if medidas.iter().all(|m| m == primeira) => {
            format!("{} mm", medida_em_mm(*primeira))
        }
        _ => String::new(),
    }
}

/// As linhas da fita de borda, na ordem da tela (C1, C2, L1, L2).
fn linhas_das_fitas(painel: &PainelDaChapaLivre, projeto: &Projeto) -> Vec<LinhaDeFitaTexto> {
    Borda::TODAS
        .into_iter()
        .zip(painel.fitas)
        .zip(ROTULOS_DAS_BORDAS)
        .map(|((borda, fita), rotulo)| LinhaDeFitaTexto {
            rotulo: rotulo.to_owned(),
            valor: texto_da_fita(fita, projeto),
            medida: medida_da_borda(borda, &painel.chapas, projeto),
        })
        .collect()
}

/// Troca o material das chapas livres selecionadas pelo índice da lista mostrada (`ids` é a lista
/// da última montagem do painel). O catálogo é o da empresa, para as opções que vêm dele.
pub fn trocar_pelo_indice(
    sessao: &mut Sessao,
    ids: &[OrigemDaOpcao],
    catalogo: Option<&CatalogoDaEmpresa>,
    indice: usize,
) -> Result<ResultadoDaChapaLivre, String> {
    let origem = ids
        .get(indice)
        .ok_or("Esse material não vale mais; tente de novo.")?;
    sessao
        .escolher_material_da_chapa_livre(origem, catalogo)
        .map_err(|e| e.to_string())
}

/// "Girar veio" nas chapas livres selecionadas.
pub fn girar(sessao: &mut Sessao) -> Result<ResultadoDaChapaLivre, String> {
    sessao
        .girar_veio_da_chapa_livre()
        .map_err(|e| e.to_string())
}

/// A fita que a seta põe a seguir, dada a atual. A ordem é "Sem fita" (`None`) e depois as opções, com
/// volta: a seta ‹ (`direcao` negativa) da primeira vai para a última. "Varia" anda como "Sem fita".
fn proxima_fita(
    atual: Comum<Option<Id<Material>>>,
    opcoes: &[(OrigemDaOpcao, String)],
    direcao: i32,
) -> Option<OrigemDaOpcao> {
    let posicao = match atual {
        Comum::Igual(Some(id)) => opcoes
            .iter()
            .position(|(origem, _)| *origem == OrigemDaOpcao::Projeto(id))
            .map_or(0, |i| i + 1),
        _ => 0,
    };
    let total = opcoes.len() + 1;
    let passo = if direcao < 0 { total - 1 } else { 1 };
    let nova = (posicao + passo) % total;
    (nova > 0).then(|| opcoes[nova - 1].0.clone())
}

/// Põe, na borda da linha `linha` (0 a 3, na ordem da tela), a fita que a seta anda: `direcao` -1 é
/// ‹ e 1 é ›. A escolha e o passo de desfazer são de `Sessao::escolher_fita_da_chapa_livre`.
pub fn fita_anda(
    sessao: &mut Sessao,
    catalogo: Option<&CatalogoDaEmpresa>,
    linha: i32,
    direcao: i32,
) -> Result<ResultadoDaChapaLivre, String> {
    let i = usize::try_from(linha).map_err(|_| FITA_NAO_VALE)?;
    let borda = *Borda::TODAS.get(i).ok_or(FITA_NAO_VALE)?;
    let painel = sessao
        .chapa_livre_do_painel(catalogo)
        .ok_or(FITA_NAO_VALE)?;
    let atual = *painel.fitas.get(i).ok_or(FITA_NAO_VALE)?;
    let alvo = proxima_fita(atual, &painel.opcoes_de_fita, direcao);
    sessao
        .escolher_fita_da_chapa_livre(&[borda], alvo.as_ref(), catalogo)
        .map_err(|e| e.to_string())
}

/// "Fita nas quatro": repete a primeira fita que alguma borda tem em todas as chapas (na ordem C1, C2,
/// L1, L2). Se nenhuma tem, não muda nada.
pub fn fita_nas_quatro(
    sessao: &mut Sessao,
    catalogo: Option<&CatalogoDaEmpresa>,
) -> Result<ResultadoDaChapaLivre, String> {
    let painel = sessao
        .chapa_livre_do_painel(catalogo)
        .ok_or(FITA_NAO_VALE)?;
    let primeira = painel.fitas.iter().find_map(|fita| match fita {
        Comum::Igual(Some(id)) => Some(*id),
        _ => None,
    });
    let Some(id) = primeira else {
        return Ok(ResultadoDaChapaLivre::default());
    };
    sessao
        .escolher_fita_da_chapa_livre(&Borda::TODAS, Some(&OrigemDaOpcao::Projeto(id)), catalogo)
        .map_err(|e| e.to_string())
}

/// "Tirar todas": tira a fita das quatro bordas das chapas livres selecionadas.
pub fn tirar_fitas(
    sessao: &mut Sessao,
    catalogo: Option<&CatalogoDaEmpresa>,
) -> Result<ResultadoDaChapaLivre, String> {
    sessao
        .escolher_fita_da_chapa_livre(&Borda::TODAS, None, catalogo)
        .map_err(|e| e.to_string())
}

/// Acende a face da borda da linha em que o mouse está (-1 apaga). Com a 3D fora da tela, nada acende.
pub fn realcar_da_linha(sessao: &mut Sessao, linha: i32) {
    let mostra = vista_3d_a_mostra(sessao);
    let borda = usize::try_from(linha)
        .ok()
        .and_then(|i| Borda::TODAS.get(i).copied())
        .filter(|_| mostra);
    sessao.realcar_borda_da_chapa(borda);
}

/// A vista 3D está à mostra (a aba grande ou a dividida com a Planta), como em `virar_chapa_ui`.
fn vista_3d_a_mostra(sessao: &Sessao) -> bool {
    sessao.abas().esta_visivel(editor::Aba::Vista3d)
}

// ------------------------------------------------------------------------------------------
// A ligação com a janela (Slint).
// ------------------------------------------------------------------------------------------

/// As linhas da fita como a janela as recebe.
fn linhas_de_fita_ui(fitas: &[LinhaDeFitaTexto]) -> Vec<LinhaDeFitaUi> {
    fitas
        .iter()
        .map(|l| LinhaDeFitaUi {
            rotulo: l.rotulo.as_str().into(),
            valor: l.valor.as_str().into(),
            medida: l.medida.as_str().into(),
        })
        .collect()
}

/// Atualiza as linhas da fita sem trocar o modelo quando o número de linhas não muda: a linha em
/// que o mouse está continua a mesma e recebe a saída (o realce some). Só troca as linhas que
/// mudaram. Devolve `None` quando as linhas já foram postas; devolve o modelo novo quando o número
/// muda.
fn atualizar_fitas(
    atual: ModelRc<LinhaDeFitaUi>,
    novas: Vec<LinhaDeFitaUi>,
) -> Option<ModelRc<LinhaDeFitaUi>> {
    if atual.row_count() != novas.len() {
        return Some(ModelRc::new(VecModel::from(novas)));
    }
    for (i, nova) in novas.into_iter().enumerate() {
        if atual.row_data(i).as_ref() != Some(&nova) {
            atual.set_row_data(i, nova);
        }
    }
    None
}

/// Copia o painel da chapa livre para a janela (só refaz o que mudou).
pub fn espelhar(app: &Janela, e: &mut Estado) {
    let selecao: Vec<Item> = e.projeto.sessao.selecao().itens().collect();
    e.chapa_livre.selecionar(selecao.clone());
    e.chapa_livre
        .conferir_versao(e.projeto.sessao.versao_do_projeto());
    // Uma edição do catálogo (um material trocado, por exemplo) monta o painel de novo.
    e.chapa_livre
        .conferir_catalogo(e.catalogo.catalogo().materiais.as_slice());
    // O projeto mudou e o realce da face caiu: a borda sob o mouse, se houver, acende de novo.
    e.chapa_livre.reacender_a_borda(&mut e.projeto.sessao);
    let chave = (
        e.projeto.sessao.versao_do_projeto(),
        selecao,
        e.chapa_livre.geracao,
    );
    if e.chapa_livre.chave.as_ref() == Some(&chave) {
        return;
    }
    e.chapa_livre.chave = Some(chave);
    let ui = app.global::<ChapaLivreUi>();
    let catalogo = e.catalogo.catalogo();
    let Some(painel) = e.projeto.sessao.chapa_livre_do_painel(Some(catalogo)) else {
        e.chapa_livre.materiais.clear();
        ui.set_ativo(false);
        return;
    };
    let t = textos(&painel, e.projeto.sessao.projeto());
    e.chapa_livre.materiais = painel.materiais.iter().map(|m| m.origem.clone()).collect();
    ui.set_ativo(true);
    ui.set_titulo(t.titulo.as_str().into());
    ui.set_medidas(t.medidas.as_str().into());
    ui.set_material_atual(t.material_atual.as_str().into());
    ui.set_aviso_a_definir(t.aviso_a_definir.as_str().into());
    ui.set_sem_materiais(t.sem_materiais.as_str().into());
    ui.set_materiais(ModelRc::new(VecModel::from(
        t.materiais
            .iter()
            .map(|m| OpcaoPecaUi {
                texto: m.texto.as_str().into(),
                detalhe: m.detalhe.as_str().into(),
                ativo: m.ativo,
            })
            .collect::<Vec<_>>(),
    )));
    ui.set_indice_outras(t.indice_outras);
    ui.set_veio(t.veio.as_str().into());
    ui.set_pode_girar(t.pode_girar);
    if let Some(modelo) = atualizar_fitas(ui.get_fitas(), linhas_de_fita_ui(&t.fitas)) {
        ui.set_fitas(modelo);
    }
    ui.set_sem_fitas(t.sem_fitas.as_str().into());
    ui.set_tem_opcoes_de_fita(t.tem_opcoes_de_fita);
    ui.set_pode_fita_nas_quatro(t.pode_fita_nas_quatro);
    ui.set_pode_tirar_fitas(t.pode_tirar_fitas);
    ui.set_erro(e.chapa_livre.erro.as_str().into());
    ui.set_aviso(e.chapa_livre.aviso.as_str().into());
}

/// Liga os callbacks do painel.
pub fn ligar(ctx: &Ctx) {
    let Some(app) = ctx.app.upgrade() else {
        return;
    };
    let ui = app.global::<ChapaLivreUi>();

    /// Roda `f` sobre a sessão e guarda o resultado para a próxima montagem do painel.
    fn rodar(ctx: &Ctx, f: impl FnOnce(&mut Estado) -> Result<ResultadoDaChapaLivre, String>) {
        ctx.com_estado_e_janela(|app, e| {
            let resultado = f(e);
            e.chapa_livre.registrar(resultado);
            e.chapa_livre.versao_do_ultimo = e.projeto.sessao.versao_do_projeto();
            crate::redesenhar(app, e);
        });
    }

    {
        let ctx = ctx.clone();
        ui.on_material(move |i| {
            rodar(&ctx, |e| {
                let i = usize::try_from(i).map_err(|_| "Material desconhecido.".to_owned())?;
                trocar_pelo_indice(
                    &mut e.projeto.sessao,
                    &e.chapa_livre.materiais,
                    Some(e.catalogo.catalogo()),
                    i,
                )
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_girar_veio(move || {
            rodar(&ctx, |e| girar(&mut e.projeto.sessao));
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_fita_anda(move |linha, direcao| {
            rodar(&ctx, |e| {
                fita_anda(
                    &mut e.projeto.sessao,
                    Some(e.catalogo.catalogo()),
                    linha,
                    direcao,
                )
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_fita_nas_quatro(move || {
            rodar(&ctx, |e| {
                fita_nas_quatro(&mut e.projeto.sessao, Some(e.catalogo.catalogo()))
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_tirar_fitas(move || {
            rodar(&ctx, |e| {
                tirar_fitas(&mut e.projeto.sessao, Some(e.catalogo.catalogo()))
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_realcar_borda(move |linha| {
            ctx.com_estado_e_janela(|app, e| {
                e.chapa_livre.linha_sob_o_mouse = usize::try_from(linha).ok();
                realcar_da_linha(&mut e.projeto.sessao, linha);
                crate::redesenhar(app, e);
            });
        });
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::virar_chapa_ui::testes::{
        abrir_no_modo, chapa, desenho_com, projeto_com, sessao_do_desenho,
    };
    use editor::ModoSelecao;
    use fabricacao::perfil::DescontoFita;
    use fabricacao::{pecas_do_projeto, perfis_de_fabrica, verificar};
    use modelo::{Chapa, Medida, Movel, TipoMaterial};

    /// Milímetros como `Medida` (valores de teste, sempre válidos).
    fn mm(v: f64) -> Medida {
        Medida::de_mm(v).expect("medida")
    }

    /// A fita de 1 mm: com o perfil que desconta a partir de 1 mm, a fita desconta 1 mm.
    fn fita_de_um_mm(nome: &str, codigo: &str) -> Material {
        let mut m = fita(nome, codigo);
        if let TipoMaterial::Fita { espessura, .. } = &mut m.tipo {
            *espessura = mm(1.0);
        }
        m
    }

    /// O perfil de fábrica com a fita descontando a partir de 1 mm.
    fn perfil_que_desconta_a_fita() -> fabricacao::perfil::Perfil {
        let mut perfil = perfis_de_fabrica().remove(0);
        perfil.medidas.desconto_fita = DescontoFita::DescontaAPartirDe(mm(1.0));
        perfil
    }

    #[test]
    fn fita_em_c1_desconta_na_largura_e_a_peca_leva_o_codigo_da_fita() {
        let (mut s, _, id_chapa, ids) = chapa_livre(
            vec![
                chapa("Branco 18", "BR18", 18.0, false),
                fita_de_um_mm("Fita 1 mm", "F1MM"),
            ],
            true,
        );
        fita_anda(&mut s, None, 0, 1).expect("› põe a fita em C1");
        let perfil = perfil_que_desconta_a_fita();
        let pecas = pecas_do_projeto(s.projeto(), &perfil);
        let peca = pecas
            .iter()
            .find(|p| p.chapa == id_chapa)
            .expect("a peça da chapa");
        assert_eq!(
            peca.fitas.c1.map(|f| f.material),
            Some(ids[1]),
            "C1 leva a fita"
        );
        assert!(
            peca.fitas.c2.is_none() && peca.fitas.l1.is_none() && peca.fitas.l2.is_none(),
            "só C1 tem fita"
        );
        assert_eq!(peca.comprimento_final, mm(600.0));
        assert_eq!(peca.largura_final, mm(400.0));
        assert_eq!(peca.largura_corte, mm(399.0), "C1 desconta 1 mm na largura");
        assert_eq!(
            peca.comprimento_corte,
            mm(600.0),
            "C1 não desconta no comprimento"
        );
        let codigo = s
            .projeto()
            .materiais()
            .obter(ids[1])
            .map(|m| m.codigo.clone());
        assert_eq!(
            codigo.as_deref(),
            Some("F1MM"),
            "a fita tem o código do material"
        );
    }

    #[test]
    fn fita_em_l1_desconta_no_comprimento_e_nao_na_largura() {
        let (mut s, _, id_chapa, ids) = chapa_livre(
            vec![
                chapa("Branco 18", "BR18", 18.0, false),
                fita_de_um_mm("Fita 1 mm", "F1MM"),
            ],
            true,
        );
        fita_anda(&mut s, None, 2, 1).expect("› põe a fita em L1");
        let perfil = perfil_que_desconta_a_fita();
        let pecas = pecas_do_projeto(s.projeto(), &perfil);
        let peca = pecas
            .iter()
            .find(|p| p.chapa == id_chapa)
            .expect("a peça da chapa");
        assert_eq!(
            peca.fitas.l1.map(|f| f.material),
            Some(ids[1]),
            "L1 leva a fita"
        );
        assert!(
            peca.fitas.c1.is_none() && peca.fitas.c2.is_none() && peca.fitas.l2.is_none(),
            "só L1 tem fita"
        );
        assert_eq!(
            peca.comprimento_corte,
            mm(599.0),
            "L1 desconta 1 mm no comprimento"
        );
        assert_eq!(peca.largura_corte, mm(400.0), "L1 não desconta na largura");
    }

    #[test]
    fn o_catalogo_igual_nao_sobe_a_geracao_e_trocado_incluido_ou_removido_sobe() {
        let branco = chapa("Branco 18", "BR18", 18.0, false);
        let mut estado = EstadoDaChapaLivre::default();
        estado.conferir_catalogo(std::slice::from_ref(&branco));
        let base = estado.geracao;
        estado.conferir_catalogo(std::slice::from_ref(&branco));
        assert_eq!(estado.geracao, base, "igual: não sobe");
        let mut trocado = branco.clone();
        trocado.nome = "Branco 18 novo".into();
        estado.conferir_catalogo(&[trocado.clone()]);
        assert_eq!(estado.geracao, base + 1, "trocado sobe");
        let preto = chapa("Preto 25", "PT25", 25.0, false);
        estado.conferir_catalogo(&[trocado.clone(), preto]);
        assert_eq!(estado.geracao, base + 2, "incluído sobe");
        estado.conferir_catalogo(&[]);
        assert_eq!(estado.geracao, base + 3, "removido sobe");
    }

    #[test]
    fn a_borda_sob_o_mouse_acende_de_novo_com_o_painel_e_some_sem_ele_ou_sem_a_3d() {
        let (mut s, _, _, _) = chapa_livre(vec![chapa("Branco 18", "BR18", 18.0, false)], true);
        let mut estado = EstadoDaChapaLivre {
            linha_sob_o_mouse: Some(0),
            ..EstadoDaChapaLivre::default()
        };
        // O projeto mudou por fora: o realce da borda cai.
        s.realcar_borda_da_chapa(None);
        assert!(s.destaques_livres().is_empty());
        estado.reacender_a_borda(&mut s);
        assert!(
            !s.destaques_livres().is_empty(),
            "C1 acende de novo com o painel"
        );
        s.abas_mut().selecionar(editor::Aba::Planta);
        estado.reacender_a_borda(&mut s);
        assert!(
            s.destaques_livres().is_empty(),
            "com a Planta grande, a 3D não mostra o realce"
        );
        assert_eq!(
            estado.linha_sob_o_mouse,
            Some(0),
            "a linha fica com o mouse"
        );
        // Sem chapa livre (o desenho ainda não foi virado), a linha some e o realce apaga.
        let (p, _) = projeto_com(Vec::new());
        let m = desenho_com(&[0.0], None);
        let (mut sem_painel, _, _) = sessao_do_desenho(p, &m, false);
        estado.reacender_a_borda(&mut sem_painel);
        assert_eq!(estado.linha_sob_o_mouse, None, "sem painel, a linha zera");
        assert!(sem_painel.destaques_livres().is_empty());
    }

    /// Uma linha da fita de texto, com o valor dado (rótulo e medida fixos).
    fn linha_de_fita(valor: &str) -> LinhaDeFitaTexto {
        LinhaDeFitaTexto {
            rotulo: "Comprimento 1".to_owned(),
            valor: valor.to_owned(),
            medida: "600 mm".to_owned(),
        }
    }

    #[test]
    fn atualizar_fitas_troca_os_valores_no_mesmo_modelo_quando_o_numero_nao_muda() {
        let antes = ModelRc::new(VecModel::from(linhas_de_fita_ui(&[
            linha_de_fita("Sem fita"),
            linha_de_fita("Sem fita"),
            linha_de_fita("Sem fita"),
            linha_de_fita("Sem fita"),
        ])));
        let novas = linhas_de_fita_ui(&[
            linha_de_fita("Fita A"),
            linha_de_fita("Sem fita"),
            linha_de_fita("Sem fita"),
            linha_de_fita("Sem fita"),
        ]);
        assert!(
            atualizar_fitas(antes.clone(), novas.clone()).is_none(),
            "mesmo número de linhas: o modelo fica e nada é devolvido"
        );
        assert_eq!(antes.row_count(), 4, "o mesmo modelo, com 4 linhas");
        assert_eq!(
            antes.row_data(0),
            Some(novas[0].clone()),
            "a linha 0 recebe o valor novo"
        );
        assert_eq!(antes.row_data(1), Some(novas[1].clone()));
    }

    #[test]
    fn atualizar_fitas_devolve_o_modelo_novo_quando_o_numero_de_linhas_muda() {
        let vazio = ModelRc::new(VecModel::from(Vec::<LinhaDeFitaUi>::new()));
        let novas = linhas_de_fita_ui(&[
            linha_de_fita("Sem fita"),
            linha_de_fita("Sem fita"),
            linha_de_fita("Sem fita"),
            linha_de_fita("Sem fita"),
        ]);
        let novo = atualizar_fitas(vazio, novas).expect("com 0 linhas, devolve o modelo novo");
        assert_eq!(novo.row_count(), 4);
    }

    /// Uma caixa de 600 × 400 × 18 mm virada em chapa, num móvel sem receita, com a chapa
    /// selecionada. Com `pintada`, a chapa sai com o primeiro material do projeto; sem ela, com o
    /// provisório. Devolve a sessão, o móvel, a chapa e os ids dos materiais do projeto.
    fn chapa_livre(
        materiais: Vec<Material>,
        pintada: bool,
    ) -> (Sessao, Id<Movel>, Id<Chapa>, Vec<Id<Material>>) {
        let (p, ids) = projeto_com(materiais);
        let m = desenho_com(&[0.0], pintada.then(|| ids[0]));
        let (mut s, objeto, _) = sessao_do_desenho(p, &m, false);
        let mut e = abrir_no_modo(&mut s, objeto);
        assert!(e.confirmar(&mut s), "confirma a conversão");
        let movel = s
            .projeto()
            .moveis()
            .iter()
            .next()
            .map(|(id, _)| id)
            .expect("o móvel da chapa");
        let id_chapa = s
            .projeto()
            .chapas_do_movel(movel)
            .map(|(id, _)| id)
            .next()
            .expect("a chapa do móvel");
        s.selecionar_chapa(movel, id_chapa);
        (s, movel, id_chapa, ids)
    }

    /// Um catálogo só com estas chapas (o resto vazio).
    fn catalogo_com(materiais: Vec<Material>) -> CatalogoDaEmpresa {
        CatalogoDaEmpresa {
            materiais,
            ..CatalogoDaEmpresa::default()
        }
    }

    /// A posição, na lista mostrada, da opção do catálogo com esse código.
    fn posicao_do_catalogo(painel: &PainelDaChapaLivre, codigo: &str) -> usize {
        painel
            .materiais
            .iter()
            .position(|m| m.origem == OrigemDaOpcao::Catalogo(codigo.to_owned()))
            .expect("a opção do catálogo")
    }

    #[test]
    fn painel_mostra_medidas_e_o_aviso_do_provisorio_e_nao_lista_o_provisorio() {
        let (mut s, _, _, _) = chapa_livre(vec![chapa("Branco 18", "BR18", 18.0, false)], false);
        let painel = s
            .chapa_livre_do_painel(None)
            .expect("painel da chapa livre");
        let t = textos(&painel, s.projeto());
        assert_eq!(t.medidas, "600 × 400 × 18 mm");
        assert_eq!(t.aviso_a_definir, AVISO_A_DEFINIR);
        assert_eq!(t.materiais.len(), 1, "o provisório não entra na lista");
        assert_eq!(t.indice_outras, -1, "sem outra espessura, sem rótulo");
        assert!(!t.pode_girar, "o material não tem veio");
        assert!(
            s.pecas_do_painel().is_none(),
            "móvel sem receita: o painel da peça fica fechado"
        );
    }

    #[test]
    fn materiais_de_outra_espessura_vem_depois_do_indice_e_trocar_pela_posicao_muda_a_espessura() {
        let (mut s, _, id_chapa, _) = chapa_livre(
            vec![
                chapa("Branco 18", "BR18", 18.0, false),
                chapa("Preto 25", "PT25", 25.0, false),
            ],
            true,
        );
        let painel = s.chapa_livre_do_painel(None).expect("painel");
        let t = textos(&painel, s.projeto());
        assert_eq!(t.indice_outras, 1, "o Preto 25 é de outra espessura");
        assert_eq!(t.materiais[0].texto, "Branco 18");
        assert!(t.materiais[0].ativo, "a chapa já está com o Branco 18");
        assert_eq!(t.materiais[1].detalhe, "25 mm");
        let ids: Vec<OrigemDaOpcao> = painel.materiais.iter().map(|m| m.origem.clone()).collect();
        trocar_pelo_indice(&mut s, &ids, None, 1).expect("troca pelo Preto 25");
        let espessura = s.projeto().obter(id_chapa).expect("chapa").espessura;
        assert_eq!(espessura, Medida::de_mm(25.0).expect("medida"));
    }

    #[test]
    fn trocar_o_provisorio_pela_lista_tira_a_fb026_da_lista_de_corte() {
        let perfil = perfis_de_fabrica().remove(0);
        let (mut s, _, _, _) = chapa_livre(vec![chapa("Branco 18", "BR18", 18.0, false)], false);
        let achados = verificar(
            s.projeto(),
            &perfil,
            &pecas_do_projeto(s.projeto(), &perfil),
        );
        assert!(
            achados.iter().any(|v| v.codigo == "FB026"),
            "provisório: FB026"
        );
        let painel = s.chapa_livre_do_painel(None).expect("painel");
        let ids: Vec<OrigemDaOpcao> = painel.materiais.iter().map(|m| m.origem.clone()).collect();
        trocar_pelo_indice(&mut s, &ids, None, 0).expect("troca pelo Branco 18");
        let pecas = pecas_do_projeto(s.projeto(), &perfil);
        let achados = verificar(s.projeto(), &perfil, &pecas);
        assert!(
            !achados.iter().any(|v| v.codigo == "FB026"),
            "com material: sem FB026"
        );
    }

    #[test]
    fn girar_o_veio_muda_o_texto_do_veio() {
        let (mut s, _, _, _) = chapa_livre(vec![chapa("Carvalho 18", "CV18", 18.0, true)], true);
        let antes = textos(&s.chapa_livre_do_painel(None).expect("painel"), s.projeto()).veio;
        assert!(!antes.is_empty(), "o material com veio mostra o veio");
        girar(&mut s).expect("gira o veio");
        let depois = textos(&s.chapa_livre_do_painel(None).expect("painel"), s.projeto()).veio;
        assert_ne!(antes, depois);
    }

    #[test]
    fn o_texto_do_veio_e_exato_antes_e_depois_de_girar() {
        let (mut s, _, _, _) = chapa_livre(vec![chapa("Carvalho 18", "CV18", 18.0, true)], true);
        let t = textos(&s.chapa_livre_do_painel(None).expect("painel"), s.projeto());
        assert_eq!(t.veio, "Veio: no comprimento");
        girar(&mut s).expect("gira o veio");
        let depois = textos(&s.chapa_livre_do_painel(None).expect("painel"), s.projeto());
        assert_eq!(depois.veio, "Veio: na largura");
    }

    #[test]
    fn material_sem_veio_mostra_sem_veio_e_nao_gira() {
        let (s, _, _, _) = chapa_livre(vec![chapa("Branco 18", "BR18", 18.0, false)], true);
        let t = textos(&s.chapa_livre_do_painel(None).expect("painel"), s.projeto());
        assert_eq!(t.veio, "Sem veio");
        assert!(!t.pode_girar);
    }

    #[test]
    fn erro_e_aviso_da_acao_vao_para_o_painel_e_a_acao_seguinte_limpa_o_erro() {
        let mut estado = EstadoDaChapaLivre::default();
        estado.registrar(Err("A peça tem usinagem.".to_owned()));
        assert_eq!(estado.erro, "A peça tem usinagem.");
        estado.registrar(Ok(ResultadoDaChapaLivre {
            mudou: true,
            avisos: vec!["A espessura passou de 18 para 25 mm.".to_owned()],
        }));
        assert_eq!(estado.erro, "");
        assert_eq!(estado.aviso, "A espessura passou de 18 para 25 mm.");
    }

    #[test]
    fn todos_os_avisos_da_acao_aparecem_na_tela() {
        let mut estado = EstadoDaChapaLivre::default();
        estado.registrar(Ok(ResultadoDaChapaLivre {
            mudou: true,
            avisos: vec![
                "A espessura passou de 18 para 25 mm.".to_owned(),
                "Aviso de teste do acervo.".to_owned(),
            ],
        }));
        assert_eq!(
            estado.aviso,
            "A espessura passou de 18 para 25 mm. Aviso de teste do acervo."
        );
    }

    #[test]
    fn trocar_25_por_18_e_desfazer_tira_o_aviso_da_tela() {
        // A caixa do desenho tem 18 mm: a chapa nasce com 18 mm. Primeiro vai para 25 mm (Preto 25
        // do catálogo); a troca medida é a volta para 18 mm, pelo Branco 18 que já está no projeto.
        let cat = catalogo_com(vec![chapa("Preto 25", "PT25", 25.0, false)]);
        let (mut s, _, _, ids_do_projeto) =
            chapa_livre(vec![chapa("Branco 18", "BR18", 18.0, false)], true);
        let painel = s.chapa_livre_do_painel(Some(&cat)).expect("painel");
        let ids: Vec<OrigemDaOpcao> = painel.materiais.iter().map(|m| m.origem.clone()).collect();
        let indice = posicao_do_catalogo(&painel, "PT25");
        trocar_pelo_indice(&mut s, &ids, Some(&cat), indice).expect("vai para 25 mm");
        let painel = s.chapa_livre_do_painel(Some(&cat)).expect("painel");
        let ids: Vec<OrigemDaOpcao> = painel.materiais.iter().map(|m| m.origem.clone()).collect();
        let indice = ids
            .iter()
            .position(|o| *o == OrigemDaOpcao::Projeto(ids_do_projeto[0]))
            .expect("o Branco 18 do projeto");
        let mut estado = EstadoDaChapaLivre::default();
        let resultado = trocar_pelo_indice(&mut s, &ids, Some(&cat), indice);
        estado.registrar(resultado);
        estado.versao_do_ultimo = s.versao_do_projeto();
        estado.conferir_versao(s.versao_do_projeto());
        assert!(
            estado.aviso.contains("passou de 25 para 18"),
            "a troca mostra o aviso da espessura: aviso {:?}, erro {:?}",
            estado.aviso,
            estado.erro
        );
        s.desfazer();
        estado.conferir_versao(s.versao_do_projeto());
        assert_eq!(estado.aviso, "", "o aviso da troca some depois de desfazer");
    }

    #[test]
    fn opcao_do_catalogo_aparece_com_o_detalhe_e_escolher_troca_o_material() {
        let cat = catalogo_com(vec![
            chapa("Cinza 18", "CZ18", 18.0, false),
            chapa("Preto 25", "PT25", 25.0, false),
        ]);
        let (mut s, _, _, _) = chapa_livre(vec![chapa("Branco 18", "BR18", 18.0, false)], true);
        let painel = s.chapa_livre_do_painel(Some(&cat)).expect("painel");
        let t = textos(&painel, s.projeto());
        let detalhe = |nome: &str| {
            t.materiais
                .iter()
                .find(|m| m.texto == nome)
                .map(|m| m.detalhe.clone())
        };
        assert_eq!(detalhe("Cinza 18").as_deref(), Some("do catálogo"));
        assert_eq!(detalhe("Preto 25").as_deref(), Some("25 mm, do catálogo"));
        assert_eq!(
            detalhe("Branco 18").as_deref(),
            Some(""),
            "o do projeto não leva o detalhe do catálogo"
        );
        assert_eq!(
            t.sem_materiais, "",
            "com opções, a frase da lista vazia não aparece"
        );
        let ids: Vec<OrigemDaOpcao> = painel.materiais.iter().map(|m| m.origem.clone()).collect();
        let indice = posicao_do_catalogo(&painel, "CZ18");
        trocar_pelo_indice(&mut s, &ids, Some(&cat), indice).expect("troca pelo Cinza 18");
        let depois = textos(
            &s.chapa_livre_do_painel(Some(&cat)).expect("painel"),
            s.projeto(),
        );
        assert_eq!(depois.material_atual, "Cinza 18");
    }

    #[test]
    fn lista_vazia_mostra_a_frase_do_catalogo() {
        let (s, _, _, _) = chapa_livre(vec![], false);
        let painel = s
            .chapa_livre_do_painel(Some(&catalogo_com(vec![])))
            .expect("painel");
        let t = textos(&painel, s.projeto());
        assert!(t.materiais.is_empty(), "nenhuma opção");
        assert_eq!(t.sem_materiais, SEM_CHAPAS);
    }

    #[test]
    fn duas_chapas_mostram_a_contagem_e_varia_no_material_e_no_veio() {
        let (p, ids) = projeto_com(vec![
            chapa("Branco 18", "BR18", 18.0, false),
            chapa("Carvalho 18", "CV18", 18.0, true),
        ]);
        let m = desenho_com(&[0.0, 1000.0], Some(ids[0]));
        let (mut s, objeto, _) = sessao_do_desenho(p, &m, false);
        let mut e = abrir_no_modo(&mut s, objeto);
        assert!(e.confirmar(&mut s), "confirma a conversão");
        let movel = s
            .projeto()
            .moveis()
            .iter()
            .next()
            .map(|(id, _)| id)
            .expect("o móvel das chapas");
        let chapas: Vec<Id<Chapa>> = s
            .projeto()
            .chapas_do_movel(movel)
            .map(|(id, _)| id)
            .collect();
        assert_eq!(chapas.len(), 2, "duas chapas");
        s.selecionar_chapa(movel, chapas[0]);
        s.escolher_material_da_chapa_livre(&OrigemDaOpcao::Projeto(ids[1]), None)
            .expect("troca a primeira pelo Carvalho 18");
        s.selecionar_chapas(movel, &chapas, ModoSelecao::Substituir);
        let t = textos(&s.chapa_livre_do_painel(None).expect("painel"), s.projeto());
        assert_eq!(t.titulo, "2 chapas");
        assert_eq!(t.material_atual, "varia");
        assert_eq!(t.veio, "Veio: varia");
    }

    /// Uma fita de 22 mm por 0,45 mm, sem combinação com chapa.
    fn fita(nome: &str, codigo: &str) -> Material {
        Material {
            nome: nome.into(),
            codigo: codigo.into(),
            revisao: 1,
            codigos_externos: Default::default(),
            tipo: TipoMaterial::Fita {
                largura: Medida::de_decimos(220),
                espessura: Medida::de_um(450),
                combina_com: None,
            },
            cor: None,
            textura: None,
            aparencia: None,
        }
    }

    /// As linhas da fita de borda, como a tela as mostra.
    fn linhas(s: &Sessao, catalogo: Option<&CatalogoDaEmpresa>) -> Vec<LinhaDeFitaTexto> {
        let painel = s.chapa_livre_do_painel(catalogo).expect("painel");
        textos(&painel, s.projeto()).fitas
    }

    /// A origem, na lista do painel, da fita com esse nome.
    fn origem_da_fita(s: &Sessao, nome: &str) -> OrigemDaOpcao {
        s.chapa_livre_do_painel(None)
            .expect("painel")
            .opcoes_de_fita
            .into_iter()
            .find(|(_, texto)| texto == nome)
            .map(|(origem, _)| origem)
            .expect("a fita na lista")
    }

    fn id_do_projeto(origem: &OrigemDaOpcao) -> Id<Material> {
        match origem {
            OrigemDaOpcao::Projeto(id) => *id,
            OrigemDaOpcao::Catalogo(_) => panic!("a fita devia estar no projeto"),
        }
    }

    #[test]
    fn a_seta_anda_pelas_fitas_com_volta_por_sem_fita_e_varia_anda_a_partir_dele() {
        let (s, _, _, _) = chapa_livre(
            vec![
                chapa("Branco 18", "BR18", 18.0, false),
                fita("Fita A", "FTA"),
                fita("Fita B", "FTB"),
            ],
            true,
        );
        let painel = s.chapa_livre_do_painel(None).expect("painel");
        let opcoes = &painel.opcoes_de_fita;
        assert_eq!(opcoes.len(), 2, "duas fitas no projeto");
        let ida = id_do_projeto(&opcoes[0].0);
        let idb = id_do_projeto(&opcoes[1].0);
        let na_posicao = |i: usize| Some(opcoes[i].0.clone());
        assert_eq!(
            proxima_fita(Comum::Igual(None), opcoes, 1),
            na_posicao(0),
            "› sai de Sem fita"
        );
        assert_eq!(
            proxima_fita(Comum::Igual(Some(ida)), opcoes, 1),
            na_posicao(1),
            "› anda para a segunda"
        );
        assert_eq!(
            proxima_fita(Comum::Igual(Some(idb)), opcoes, 1),
            None,
            "a volta passa por Sem fita"
        );
        assert_eq!(
            proxima_fita(Comum::Igual(None), opcoes, -1),
            na_posicao(1),
            "‹ de Sem fita vai para a última"
        );
        assert_eq!(
            proxima_fita(Comum::Igual(Some(ida)), opcoes, -1),
            None,
            "‹ da primeira vai para Sem fita"
        );
        assert_eq!(
            proxima_fita(Comum::Diverge, opcoes, 1),
            na_posicao(0),
            "varia anda a partir de Sem fita"
        );
        assert_eq!(
            proxima_fita(Comum::Diverge, opcoes, -1),
            na_posicao(1),
            "varia com ‹ vai para a última"
        );
        assert_eq!(
            proxima_fita(Comum::Igual(None), &[], 1),
            None,
            "sem opções, a seta fica em Sem fita"
        );
    }

    #[test]
    fn as_linhas_da_fita_mostram_sem_fita_o_nome_e_a_medida_da_borda() {
        let (mut s, _, _, _) = chapa_livre(
            vec![
                chapa("Branco 18", "BR18", 18.0, false),
                fita("Fita A", "FTA"),
            ],
            true,
        );
        let antes = linhas(&s, None);
        assert_eq!(antes.len(), 4, "quatro bordas");
        assert_eq!(
            antes[0],
            LinhaDeFitaTexto {
                rotulo: "Comprimento 1".to_owned(),
                valor: "Sem fita".to_owned(),
                medida: "600 mm".to_owned(),
            }
        );
        assert_eq!(antes[1].rotulo, "Comprimento 2");
        assert_eq!(
            antes[2],
            LinhaDeFitaTexto {
                rotulo: "Largura 1".to_owned(),
                valor: "Sem fita".to_owned(),
                medida: "400 mm".to_owned(),
            }
        );
        assert_eq!(antes[3].rotulo, "Largura 2");
        let origem = origem_da_fita(&s, "Fita A");
        s.escolher_fita_da_chapa_livre(&[Borda::C1], Some(&origem), None)
            .expect("põe a fita em C1");
        let depois = linhas(&s, None);
        assert_eq!(depois[0].valor, "Fita A");
        assert_eq!(depois[1].valor, "Sem fita", "só C1 tem fita");
    }

    #[test]
    fn a_seta_da_linha_poe_a_fita_num_passo_e_fita_nas_quatro_repete_a_primeira_com_fita() {
        let (mut s, _, _, _) = chapa_livre(
            vec![
                chapa("Branco 18", "BR18", 18.0, false),
                fita("Fita A", "FTA"),
            ],
            true,
        );
        let t = textos(&s.chapa_livre_do_painel(None).expect("painel"), s.projeto());
        assert!(
            !t.pode_fita_nas_quatro && !t.pode_tirar_fitas,
            "sem fita, nenhum dos dois botões vale"
        );
        fita_anda(&mut s, None, 1, 1).expect("› na segunda borda (C2)");
        let depois = linhas(&s, None);
        assert_eq!(depois[1].valor, "Fita A");
        assert_eq!(depois[0].valor, "Sem fita", "só C2 tem fita");
        let t = textos(&s.chapa_livre_do_painel(None).expect("painel"), s.projeto());
        assert!(t.pode_fita_nas_quatro && t.pode_tirar_fitas);
        fita_nas_quatro(&mut s, None).expect("fita nas quatro");
        assert!(
            linhas(&s, None).iter().all(|l| l.valor == "Fita A"),
            "a primeira com fita (C2) vai para as quatro"
        );
        tirar_fitas(&mut s, None).expect("tirar todas");
        assert!(linhas(&s, None).iter().all(|l| l.valor == "Sem fita"));
        let t = textos(&s.chapa_livre_do_painel(None).expect("painel"), s.projeto());
        assert!(!t.pode_tirar_fitas, "sem fita, Tirar todas apaga");
    }

    #[test]
    fn a_fita_do_catalogo_entra_com_a_seta_num_passo_so_e_desfazer_tira_as_duas() {
        let cat = catalogo_com(vec![fita("Fita do catálogo", "FCAT")]);
        let (mut s, _, _, _) = chapa_livre(vec![chapa("Branco 18", "BR18", 18.0, false)], true);
        let materiais_antes = s.projeto().materiais().iter().count();
        fita_anda(&mut s, Some(&cat), 0, 1).expect("› traz a fita e põe em C1");
        assert_eq!(linhas(&s, Some(&cat))[0].valor, "Fita do catálogo");
        assert!(
            s.projeto().materiais().iter().count() > materiais_antes,
            "a cópia entrou"
        );
        s.desfazer();
        assert_eq!(linhas(&s, Some(&cat))[0].valor, "Sem fita");
        assert_eq!(
            s.projeto().materiais().iter().count(),
            materiais_antes,
            "desfazer tira a cópia e a fita"
        );
    }

    #[test]
    fn o_realce_da_linha_so_acende_com_a_3d_a_mostrar() {
        let (mut s, _, _, _) = chapa_livre(vec![chapa("Branco 18", "BR18", 18.0, false)], true);
        assert!(vista_3d_a_mostra(&s), "a 3D grande (a inicial) mostra a 3D");
        realcar_da_linha(&mut s, 0);
        assert!(!s.destaques_livres().is_empty(), "C1 acende a face na 3D");
        realcar_da_linha(&mut s, -1);
        assert!(s.destaques_livres().is_empty(), "sair da linha apaga");
        s.abas_mut().selecionar(editor::Aba::Planta);
        realcar_da_linha(&mut s, 0);
        assert!(
            s.destaques_livres().is_empty(),
            "com a Planta grande, a 3D não mostra o realce"
        );
    }

    /// A ligação na bandeja fica no principal.slint: o painel só aparece com `ativo` e nunca junto com
    /// o da peça (a seleção de chapa de móvel sem receita não é de peça).
    #[test]
    fn painel_da_chapa_livre_so_aparece_sem_o_da_peca() {
        let principal = include_str!("../ui/principal.slint");
        assert!(
            principal.contains(
                "if ChapaLivreUi.ativo && !PecaUi.ativo && !GaveteiroUi.ativo: PainelDaChapaLivre { }"
            ),
            "o painel da chapa livre precisa da condição com !PecaUi.ativo"
        );
    }
}
