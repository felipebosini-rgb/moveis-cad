//! O painel "Chapa livre" da bandeja direita (E1): a chapa de um móvel **sem receita**, como a que
//! nasce ao virar chapa o desenho livre. Toda regra (trocar o material, girar o veio) mora no
//! pacote `editor` (`Sessao::trocar_material_da_chapa_livre` e `Sessao::girar_veio_da_chapa_livre`);
//! aqui se monta o **texto** a partir do [`PainelDaChapaLivre`] e se traduz cada clique numa
//! chamada da [`Sessao`]. O painel da peça (com receita) não passa por aqui.
//!
//! As funções puras e o estado têm testes sem janela; a ligação com o Slint fica no fim do arquivo.

use catalogo::CatalogoDaEmpresa;
use editor::chapa_livre::{
    MaterialDaChapaLivre, OrigemDaOpcao, PainelDaChapaLivre, ResultadoDaChapaLivre,
};
use editor::{Comum, Item, Sessao};
use modelo::{Id, Material, Projeto, Veio};
use slint::{ComponentHandle, ModelRc, VecModel};

use crate::arquivo_ui::Ctx;
use crate::movel_ui::medida_em_mm;
use crate::peca_ui::OpcaoDeMaterial;
use crate::{ChapaLivreUi, Estado, Janela, OpcaoPecaUi};

/// O aviso do material a definir: o pedido de corte trava até a pessoa escolher outro.
const AVISO_A_DEFINIR: &str =
    "Material a definir: o pedido de corte fica travado até você escolher.";

/// A frase quando não há nenhuma chapa para escolher: o projeto não tem e o catálogo também não.
/// O caminho é o do menu "Móveis", onde fica o "Catálogo da empresa…".
const SEM_CHAPAS: &str = "Nenhuma chapa no catálogo. Cadastre em Móveis > Catálogo da empresa.";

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
}

impl EstadoDaChapaLivre {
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
    }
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

// ------------------------------------------------------------------------------------------
// A ligação com a janela (Slint).
// ------------------------------------------------------------------------------------------

/// Copia o painel da chapa livre para a janela (só refaz o que mudou).
pub fn espelhar(app: &Janela, e: &mut Estado) {
    let selecao: Vec<Item> = e.projeto.sessao.selecao().itens().collect();
    e.chapa_livre.selecionar(selecao.clone());
    e.chapa_livre
        .conferir_versao(e.projeto.sessao.versao_do_projeto());
    // Uma edição do catálogo (um material trocado, por exemplo) monta o painel de novo.
    let materiais_do_catalogo = e.catalogo.catalogo().materiais.as_slice();
    if e.chapa_livre.catalogo_visto.as_deref() != Some(materiais_do_catalogo) {
        e.chapa_livre.catalogo_visto = Some(materiais_do_catalogo.to_vec());
        e.chapa_livre.geracao += 1;
    }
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
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::virar_chapa_ui::testes::{
        abrir_no_modo, chapa, desenho_com, projeto_com, sessao_do_desenho,
    };
    use editor::ModoSelecao;
    use fabricacao::{pecas_do_projeto, perfis_de_fabrica, verificar};
    use modelo::{Chapa, Medida, Movel};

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
