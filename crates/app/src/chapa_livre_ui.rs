//! O painel "Chapa livre" da bandeja direita (E1): a chapa de um móvel **sem receita**, como a que
//! nasce ao virar chapa o desenho livre. Toda regra (trocar o material, girar o veio) mora no
//! pacote `editor` (`Sessao::trocar_material_da_chapa_livre` e `Sessao::girar_veio_da_chapa_livre`);
//! aqui se monta o **texto** a partir do [`PainelDaChapaLivre`] e se traduz cada clique numa
//! chamada da [`Sessao`]. O painel da peça (com receita) não passa por aqui.
//!
//! As funções puras e o estado têm testes sem janela; a ligação com o Slint fica no fim do arquivo.

use editor::chapa_livre::{OrigemDaOpcao, PainelDaChapaLivre, ResultadoDaChapaLivre};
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
    /// Sobe a cada clique ou recusa: força montar o painel de novo.
    geracao: u64,
    /// A seleção que o painel mostrou por último.
    selecao: Vec<Item>,
    /// Os materiais na ordem da lista da tela: o índice de um clique é a posição aqui.
    materiais: Vec<OrigemDaOpcao>,
    erro: String,
    aviso: String,
}

impl EstadoDaChapaLivre {
    /// Troca de seleção: a mensagem da chapa anterior some.
    fn selecionar(&mut self, selecao: Vec<Item>) {
        if self.selecao != selecao {
            self.selecao = selecao;
            self.geracao += 1;
            self.erro.clear();
            self.aviso.clear();
        }
    }

    /// Guarda o resultado de uma ação: a recusa vai para o erro; o aviso, para a tela.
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

/// "Veio: no comprimento", "Veio: na largura", ou "varia" quando as chapas têm veios diferentes.
fn texto_do_veio(veio: Comum<Veio>) -> String {
    match veio {
        Comum::Igual(Veio::Comprimento) => "Veio: no comprimento".to_owned(),
        Comum::Igual(Veio::Largura) => "Veio: na largura".to_owned(),
        Comum::Igual(Veio::Indiferente) => "Veio: indiferente".to_owned(),
        Comum::Diverge => "Veio: varia".to_owned(),
        Comum::NaoSeAplica => String::new(),
    }
}

/// O painel como a tela o desenha. A lista vem na ordem do `painel.materiais` (a da mesma espessura
/// primeiro; as outras depois do rótulo "Outra espessura"), e o material atual aparece marcado.
pub fn textos(painel: &PainelDaChapaLivre, projeto: &Projeto) -> TextosDaChapaLivre {
    let materiais = painel
        .materiais
        .iter()
        .map(|m| OpcaoDeMaterial {
            texto: m.nome.clone(),
            detalhe: if m.muda_espessura {
                format!("{} mm", medida_em_mm(m.espessura))
            } else {
                String::new()
            },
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
/// da última montagem do painel).
pub fn trocar_pelo_indice(
    sessao: &mut Sessao,
    ids: &[OrigemDaOpcao],
    indice: usize,
) -> Result<ResultadoDaChapaLivre, String> {
    let origem = ids
        .get(indice)
        .ok_or("Esse material não vale mais; tente de novo.")?;
    sessao
        .escolher_material_da_chapa_livre(origem, None)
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
    let Some(painel) = e.projeto.sessao.chapa_livre_do_painel(None) else {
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
            crate::redesenhar(app, e);
        });
    }

    {
        let ctx = ctx.clone();
        ui.on_material(move |i| {
            rodar(&ctx, |e| {
                let i = usize::try_from(i).map_err(|_| "Material desconhecido.".to_owned())?;
                trocar_pelo_indice(&mut e.projeto.sessao, &e.chapa_livre.materiais, i)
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
        trocar_pelo_indice(&mut s, &ids, 1).expect("troca pelo Preto 25");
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
        trocar_pelo_indice(&mut s, &ids, 0).expect("troca pelo Branco 18");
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
