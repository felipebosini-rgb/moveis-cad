//! Bindings do painel "Peso do projeto" (etapa Q8a) entre a sessão (`editor::peso`) e a tela Slint
//! (`peso_projeto.slint`).

use std::rc::Rc;

use editor::ErroQuarentena;
use editor::peso::{
    FaixaDePeso, LIMITE_INICIAL_LISTA, PedidoDeReducaoTexturas, PesoDoProjeto, VersaoReduzida,
    formatar_mb, peso_do_projeto,
};
use modelo::{Id, ObjetoMalha, Recurso};
use slint::{ComponentHandle, ModelRc, VecModel};
use vista3d::limite_de_malha::triangulos_em_texto;

use crate::arquivo_ui::Ctx;
use crate::{Estado, Janela, LinhaPesoUi, PesoProjetoUi};

/// Estado local da tela "Peso do projeto" (não altera o projeto).
#[derive(Default)]
pub struct EstadoDoPesoProjeto {
    pub aberta: bool,
    pub mostrar_todos: bool,
    pub mensagem: String,
    /// Mapeamento do índice visível na lista Slint para o recurso do grupo.
    recursos_visiveis: Vec<Id<Recurso>>,
    /// Última chave espelhada `(versao_do_projeto, aberta, mostrar_todos)` para evitar trabalho
    /// repetido a cada redesenho.
    pub(crate) ultima_chave: Option<(u64, bool, bool)>,
}

/// Liga os callbacks do painel `PesoProjetoUi` ao estado da janela.
pub fn ligar(ctx: &Ctx) {
    let Some(app) = ctx.app.upgrade() else { return };
    let ui = app.global::<PesoProjetoUi>();

    {
        let ctx = ctx.clone();
        ui.on_abrir_tela(move || {
            ctx.com_estado_e_janela(|app, e| {
                e.peso_projeto.aberta = true;
                e.peso_projeto.mensagem.clear();
                e.peso_projeto.ultima_chave = None;
                espelhar(app, e);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_fechar(move || {
            ctx.com_estado_e_janela(|app, e| {
                e.peso_projeto.aberta = false;
                e.peso_projeto.ultima_chave = None;
                espelhar(app, e);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_alternar_mostrar_todos(move || {
            ctx.com_estado_e_janela(|app, e| {
                e.peso_projeto.mostrar_todos = !e.peso_projeto.mostrar_todos;
                e.peso_projeto.ultima_chave = None;
                espelhar(app, e);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_selecionar_bloco(move |indice| {
            ctx.com_estado_e_janela(|app, e| {
                if let Some(recurso) = e.peso_projeto.recurso_no_indice(indice) {
                    let peso = peso_do_projeto(&e.projeto.sessao);
                    if let Some(bloco) = peso.blocos.iter().find(|b| b.recurso == recurso) {
                        let qtd = e.projeto.sessao.selecionar_blocos(&bloco.objetos);
                        e.peso_projeto.mensagem = if qtd == 1 {
                            format!("Selecionado no projeto: {}", bloco.nome)
                        } else {
                            format!("Selecionadas {qtd} cópias de {} no projeto.", bloco.nome)
                        };
                        e.peso_projeto.aberta = false;
                        e.peso_projeto.ultima_chave = None;
                        crate::redesenhar(app, e);
                    }
                }
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_excluir_bloco(move |indice| {
            ctx.com_estado_e_janela(|app, e| {
                if let Some(recurso) = e.peso_projeto.recurso_no_indice(indice) {
                    let peso = peso_do_projeto(&e.projeto.sessao);
                    if let Some(bloco) = peso.blocos.iter().find(|b| b.recurso == recurso) {
                        let nome = bloco.nome.clone();
                        let (levar, ficou_a_referencia) =
                            a_excluir(&e.projeto.sessao, &bloco.objetos);
                        match e.projeto.sessao.excluir_blocos(&levar) {
                            Ok(_) if ficou_a_referencia => {
                                e.peso_projeto.mensagem =
                                    "Excluído. O modelo do arquiteto ficou no projeto.".to_owned();
                            }
                            Ok(qtd) => {
                                e.peso_projeto.mensagem = if qtd == 1 {
                                    format!("Bloco «{nome}» excluído (Ctrl+Z desfaz).")
                                } else {
                                    format!("{qtd} cópias de «{nome}» excluídas (Ctrl+Z desfaz).")
                                };
                            }
                            Err(err) => {
                                e.peso_projeto.mensagem =
                                    format!("Não foi possível excluir «{nome}»: {err}");
                            }
                        }
                        e.peso_projeto.ultima_chave = None;
                        crate::redesenhar(app, e);
                    }
                }
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_simplificar_bloco(move |indice| {
            ctx.com_estado_e_janela(|app, e| {
                if let Some(recurso) = e.peso_projeto.recurso_no_indice(indice) {
                    // A pergunta vem antes de abrir a tela: com recusa, a tela não abre.
                    let malhas = malhas_do_bloco(&e.projeto.sessao, recurso);
                    if let Some(aviso) =
                        aviso_de_grupo(&e.projeto.sessao, &malhas, "Não foi possível simplificar: ")
                    {
                        e.peso_projeto.mensagem = aviso;
                        e.peso_projeto.ultima_chave = None;
                        crate::redesenhar(app, e);
                        return;
                    }
                    crate::simplificacao_ui::abrir_para_recurso(app, e, recurso);
                }
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_reduzir_texturas(move |indice| {
            ctx.com_estado_e_janela(|app, e| {
                if let Some(recurso) = e.peso_projeto.recurso_no_indice(indice) {
                    // A pergunta vem antes de começar o trabalho.
                    let malhas = malhas_do_bloco(&e.projeto.sessao, recurso);
                    if let Some(aviso) = aviso_de_grupo(
                        &e.projeto.sessao,
                        &malhas,
                        "Não foi possível reduzir texturas: ",
                    ) {
                        e.peso_projeto.mensagem = aviso;
                        e.peso_projeto.ultima_chave = None;
                        crate::redesenhar(app, e);
                        return;
                    }
                    // A redução roda em segundo plano (ver `trabalho_de_bloco`); uma por vez.
                    e.peso_projeto.mensagem =
                        match crate::trabalho_de_bloco::recusa_de_novo_trabalho(e) {
                            Some(recusa) => recusa.to_owned(),
                            None => match crate::trabalho_de_bloco::comecar_reducao(e, recurso) {
                                Ok(()) => {
                                    "Reduzindo texturas… (pode levar alguns segundos)".to_owned()
                                }
                                Err(erro) => format!("Não foi possível reduzir texturas: {erro}"),
                            },
                        };
                    e.peso_projeto.ultima_chave = None;
                    crate::redesenhar(app, e);
                }
            });
        });
    }
}

/// As cópias (malhas) do bloco que tem o recurso; vazio se o bloco não existe.
pub fn malhas_do_bloco(sessao: &editor::Sessao, recurso: Id<Recurso>) -> Vec<Id<ObjetoMalha>> {
    peso_do_projeto(sessao)
        .blocos
        .iter()
        .find(|b| b.recurso == recurso)
        .map(|b| b.objetos.clone())
        .unwrap_or_default()
}

/// O aviso da recusa do modelo do arquiteto para as malhas dadas, com o prefixo da tela; `None`
/// se nenhuma é o modelo do arquiteto. Função pura, para o teste chamar sem janela.
pub fn aviso_de_recusa(
    sessao: &editor::Sessao,
    malhas: &[Id<ObjetoMalha>],
    prefixo: &str,
) -> Option<String> {
    sessao
        .recusa_do_arquiteto(malhas)
        .map(|texto| format!("{prefixo}{texto}"))
}

/// O texto de simplificar ou reduzir texturas num bloco em que a referência e cópias comuns dividem o arquivo.
const TEXTO_DO_GRUPO_MISTO: &str =
    "este bloco usa o mesmo arquivo do modelo do arquiteto, que não pode mudar.";

/// O aviso de simplificar ou de reduzir texturas num bloco com o modelo do arquiteto. Grupo misto (referência e
/// cópias comuns): a recusa do grupo. Só referência: a recusa de hoje. Sem referência: nenhum aviso.
pub(crate) fn aviso_de_grupo(
    sessao: &editor::Sessao,
    malhas: &[Id<ObjetoMalha>],
    prefixo: &str,
) -> Option<String> {
    let comuns = sessao.sem_as_do_arquiteto(malhas);
    if comuns.is_empty() {
        return aviso_de_recusa(sessao, malhas, prefixo);
    }
    if comuns.len() < malhas.len() {
        return Some(format!("{prefixo}{TEXTO_DO_GRUPO_MISTO}"));
    }
    None
}

/// O que excluir leva de um bloco, e se a referência fica no projeto. Grupo misto: só as cópias comuns (o bool é
/// verdadeiro). Só comuns ou só referência: tudo o que o bloco tem, e o `excluir_blocos` recusa a referência como antes.
pub(crate) fn a_excluir(
    sessao: &editor::Sessao,
    malhas: &[Id<ObjetoMalha>],
) -> (Vec<Id<ObjetoMalha>>, bool) {
    let comuns = sessao.sem_as_do_arquiteto(malhas);
    if !comuns.is_empty() && comuns.len() < malhas.len() {
        (comuns, true)
    } else {
        (malhas.to_vec(), false)
    }
}

impl EstadoDoPesoProjeto {
    fn recurso_no_indice(&self, indice: i32) -> Option<Id<Recurso>> {
        let idx = usize::try_from(indice).ok()?;
        self.recursos_visiveis.get(idx).copied()
    }
}

/// Atualiza o aviso persistente da barra de status e, quando a tela está aberta, a lista de blocos.
pub fn espelhar(app: &Janela, e: &mut Estado) {
    let geracao = e.projeto.sessao.versao_do_projeto();
    let chave = (geracao, e.peso_projeto.aberta, e.peso_projeto.mostrar_todos);
    let ui = app.global::<PesoProjetoUi>();
    ui.set_aberta(e.peso_projeto.aberta);
    ui.set_mensagem(e.peso_projeto.mensagem.clone().into());
    ui.set_somente_leitura(e.projeto.sessao.somente_leitura());

    if e.peso_projeto.ultima_chave == Some(chave) {
        return;
    }

    let peso = peso_do_projeto(&e.projeto.sessao);
    espelhar_barra_status(&ui, &peso);

    if e.peso_projeto.aberta {
        espelhar_painel(&ui, &peso, &mut e.peso_projeto);
    }

    e.peso_projeto.ultima_chave = Some(chave);
}

fn espelhar_barra_status(ui: &PesoProjetoUi<'_>, peso: &PesoDoProjeto) {
    ui.set_aviso_status(peso.texto_aviso_status().unwrap_or_default().into());
    ui.set_resumo_status(
        format!(
            "Peso: cerca de {} MB",
            formatar_mb(peso.bytes_do_arquivo_estimado)
        )
        .into(),
    );
}

fn espelhar_painel(ui: &PesoProjetoUi<'_>, peso: &PesoDoProjeto, estado: &mut EstadoDoPesoProjeto) {
    ui.set_resumo_topo(peso.texto_resumo_topo().into());
    let fracao = (peso.percentual_do_teto / 100.0).clamp(0.0, 1.0) as f32;
    ui.set_fracao_barra(fracao);
    let faixa_cor = match peso.faixa {
        FaixaDePeso::Normal => 0,
        FaixaDePeso::Atencao => 1,
        FaixaDePeso::Excesso => 2,
    };
    ui.set_faixa_cor(faixa_cor);
    ui.set_percentual_texto(format!("{:.0}%", peso.percentual_do_teto).into());

    ui.set_moveis_rotulo(peso.moveis.rotulo.clone().into());
    ui.set_moveis_triangulos(triangulos_em_texto(peso.moveis.triangulos).into());
    ui.set_texto_originais(peso.texto_originais().unwrap_or_default().into());

    let total_blocos = peso.blocos.len();
    let limite = if estado.mostrar_todos {
        total_blocos
    } else {
        LIMITE_INICIAL_LISTA.min(total_blocos)
    };
    let tem_mais = total_blocos > LIMITE_INICIAL_LISTA && !estado.mostrar_todos;
    ui.set_total_blocos(total_blocos as i32);
    ui.set_mostrar_todos(estado.mostrar_todos);
    ui.set_tem_mais(tem_mais);
    ui.set_texto_mostrar_todos(
        if estado.mostrar_todos {
            format!("Mostrar só os {LIMITE_INICIAL_LISTA} mais pesados")
        } else {
            format!("Mostrar todos ({total_blocos})")
        }
        .into(),
    );

    estado.recursos_visiveis.clear();
    let mut linhas = Vec::with_capacity(limite);
    for bloco in peso.blocos.iter().take(limite) {
        estado.recursos_visiveis.push(bloco.recurso);
        linhas.push(LinhaPesoUi {
            nome: bloco.nome.clone().into(),
            triangulos: triangulos_em_texto(bloco.triangulos).into(),
            tamanho_mb: format!("{} MB", formatar_mb(bloco.bytes_malha)).into(),
            textura_mb: if bloco.bytes_textura > 0 {
                format!("Texturas: {} MB", formatar_mb(bloco.bytes_textura)).into()
            } else {
                "".into()
            },
            copias: if bloco.copias == 1 {
                "1 cópia".into()
            } else {
                format!("{} cópias", bloco.copias).into()
            },
            fora_do_desenho: bloco.aviso_do_desenho().is_some(),
            aviso_fora: bloco.aviso_do_desenho().unwrap_or_default().into(),
            em_quarentena: bloco.em_quarentena,
            pode_reduzir_texturas: bloco.tem_textura_reduzivel,
        });
    }
    ui.set_linhas(ModelRc::from(Rc::new(VecModel::from(linhas))));
}

/// O desfecho da redução de texturas em segundo plano: grava (a sessão recusa se um bloco mudou
/// enquanto ela era calculada) e põe a mensagem no painel.
pub fn concluir_reducao(
    app: &Janela,
    e: &mut Estado,
    resultado: Result<(PedidoDeReducaoTexturas, VersaoReduzida), ErroQuarentena>,
) {
    e.peso_projeto.mensagem = match resultado
        .and_then(|(pedido, versao)| e.projeto.sessao.aplicar_reducao_de_texturas(pedido, versao))
    {
        Ok(res) => {
            let antes = formatar_mb(res.bytes_textura_antes);
            let depois = formatar_mb(res.bytes_textura_depois);
            format!(
                "Texturas reduzidas ({} {}): de {antes} MB para {depois} MB (Ctrl+Z desfaz).",
                res.texturas_reduzidas,
                if res.texturas_reduzidas == 1 {
                    "imagem"
                } else {
                    "imagens"
                }
            )
        }
        Err(err) => format!("Não foi possível reduzir texturas: {err}"),
    };
    e.peso_projeto.ultima_chave = None;
    crate::redesenhar(app, e);
}

#[cfg(test)]
mod tests {
    use super::*;
    use editor::{DadosDaRemessa, Sessao};
    use importador::recursos::SemRecursos;

    const CUBO: &str = "o Cubo\n\
        v 0 0 0\nv 300 0 0\nv 300 300 0\nv 0 300 0\n\
        v 0 0 300\nv 300 0 300\nv 300 300 300\nv 0 300 300\n\
        f 1 2 3 4\nf 5 8 7 6\nf 1 5 6 2\nf 2 6 7 3\nf 3 7 8 4\nf 4 8 5 1\n";
    const CAIXA: &str = "o Caixa\n\
        v 0 0 0\nv 100 0 0\nv 100 100 0\nv 0 100 0\n\
        v 0 0 100\nv 100 0 100\nv 100 100 100\nv 0 100 100\n\
        f 1 2 3 4\nf 5 8 7 6\nf 1 5 6 2\nf 2 6 7 3\nf 3 7 8 4\nf 4 8 5 1\n";

    /// Uma sessão com a remessa do arquiteto (a referência) e uma decoração comum. Volta as malhas.
    fn sessao_com_referencia_e_comum() -> (Sessao, Id<ObjetoMalha>, Id<ObjetoMalha>) {
        let mut s = Sessao::nova();
        let imp = s
            .preparar_importacao(CUBO.as_bytes(), "arquiteto.obj", &SemRecursos)
            .expect("preparar");
        let feito = s
            .confirmar_importacao_do_arquiteto(
                &imp,
                &DadosDaRemessa {
                    data: "2026-12-31".into(),
                    de_quem: "Escritório Exemplo".into(),
                    observacao: String::new(),
                },
            )
            .expect("importar do arquiteto");
        let remessa = feito.remessa.expect("remessa criada");
        let referencia = s
            .projeto()
            .remessas()
            .obter(remessa)
            .expect("remessa")
            .malha
            .expect("malha");
        let comum = s
            .importar_decoracao(CAIXA.as_bytes(), "caixa.obj", &SemRecursos)
            .expect("decoração comum");
        (s, referencia, comum)
    }

    const TEXTO: &str = "este é o modelo do arquiteto, e a conferência depende dele como chegou. Peça ao arquiteto um arquivo novo e importe de novo.";

    #[test]
    fn simplificar_recusa_a_referencia_com_o_texto_inteiro() {
        let (s, referencia, _) = sessao_com_referencia_e_comum();
        assert_eq!(
            aviso_de_recusa(&s, &[referencia], "Não foi possível simplificar: "),
            Some(format!("Não foi possível simplificar: {TEXTO}"))
        );
    }

    #[test]
    fn reduzir_recusa_a_referencia_com_o_prefixo_da_tela() {
        let (s, referencia, _) = sessao_com_referencia_e_comum();
        assert_eq!(
            aviso_de_recusa(&s, &[referencia], "Não foi possível reduzir texturas: "),
            Some(format!("Não foi possível reduzir texturas: {TEXTO}"))
        );
    }

    #[test]
    fn decoracao_comum_passa_nas_duas_telas() {
        let (s, _, comum) = sessao_com_referencia_e_comum();
        assert_eq!(
            aviso_de_recusa(&s, &[comum], "Não foi possível simplificar: "),
            None
        );
        assert_eq!(
            aviso_de_recusa(&s, &[comum], "Não foi possível reduzir texturas: "),
            None
        );
    }

    #[test]
    fn lista_com_a_referencia_e_uma_comum_recusa() {
        let (s, referencia, comum) = sessao_com_referencia_e_comum();
        assert!(
            aviso_de_recusa(&s, &[comum, referencia], "Não foi possível simplificar: ").is_some()
        );
        assert_eq!(
            aviso_de_recusa(&s, &[comum], "Não foi possível simplificar: "),
            None
        );
    }

    #[test]
    fn simplificar_pergunta_antes_de_abrir_a_tela() {
        let fonte = include_str!("peso_projeto_ui.rs");
        let inicio = fonte.find("ui.on_simplificar_bloco(").expect("callback");
        let corpo = &fonte[inicio..];
        let corpo = &corpo[..corpo
            .find("ui.on_reduzir_texturas(")
            .expect("o próximo callback")];
        let pergunta = corpo.find("aviso_de_grupo(").expect("a pergunta");
        let abre = corpo.find("abrir_para_recurso(").expect("abre a tela");
        assert!(
            pergunta < abre,
            "a pergunta vem antes de abrir a simplificação"
        );
    }

    #[test]
    fn reduzir_pergunta_antes_de_comecar_o_trabalho() {
        let fonte = include_str!("peso_projeto_ui.rs");
        let inicio = fonte.find("ui.on_reduzir_texturas(").expect("callback");
        let corpo = &fonte[inicio..];
        let corpo = &corpo[..corpo
            .find("impl EstadoDoPesoProjeto")
            .expect("fim do callback")];
        let pergunta = corpo.find("aviso_de_grupo(").expect("a pergunta");
        let comeca = corpo.find("comecar_reducao(").expect("começa o trabalho");
        assert!(
            pergunta < comeca,
            "a pergunta vem antes de começar a redução"
        );
    }

    /// Das duas malhas do helper, a da referência e a comum (o helper não diz a ordem).
    fn ref_e_comum(
        s: &Sessao,
        a: Id<ObjetoMalha>,
        b: Id<ObjetoMalha>,
    ) -> (Id<ObjetoMalha>, Id<ObjetoMalha>) {
        if s.e_do_arquiteto(a) { (a, b) } else { (b, a) }
    }

    #[test]
    fn excluir_no_grupo_misto_leva_so_a_comum() {
        let (s, a, b) = sessao_com_referencia_e_comum();
        let (r, c) = ref_e_comum(&s, a, b);
        assert_eq!(a_excluir(&s, &[r, c]), (vec![c], true), "a referência fica");
    }

    #[test]
    fn excluir_so_referencia_segue_recusado_pelo_editor() {
        let (mut s, a, b) = sessao_com_referencia_e_comum();
        let (r, _c) = ref_e_comum(&s, a, b);
        let (levar, ficou) = a_excluir(&s, &[r]);
        assert_eq!((levar.clone(), ficou), (vec![r], false));
        assert!(
            s.excluir_blocos(&levar).is_err(),
            "a referência não se exclui"
        );
    }

    #[test]
    fn excluir_so_comum_leva_tudo_sem_aviso_de_referencia() {
        let (s, a, b) = sessao_com_referencia_e_comum();
        let (_r, c) = ref_e_comum(&s, a, b);
        assert_eq!(a_excluir(&s, &[c]), (vec![c], false));
    }

    #[test]
    fn simplificar_e_reduzir_no_grupo_misto_recusam_com_o_texto_do_grupo() {
        let (s, a, b) = sessao_com_referencia_e_comum();
        let (r, c) = ref_e_comum(&s, a, b);
        assert_eq!(
            aviso_de_grupo(&s, &[r, c], "Não foi possível simplificar: "),
            Some("Não foi possível simplificar: este bloco usa o mesmo arquivo do modelo do arquiteto, que não pode mudar.".to_owned())
        );
        assert_eq!(
            aviso_de_grupo(&s, &[r, c], "Não foi possível reduzir texturas: "),
            Some("Não foi possível reduzir texturas: este bloco usa o mesmo arquivo do modelo do arquiteto, que não pode mudar.".to_owned())
        );
    }

    #[test]
    fn simplificar_e_reduzir_so_com_referencia_mantem_o_texto_de_hoje() {
        let (s, a, b) = sessao_com_referencia_e_comum();
        let (r, _c) = ref_e_comum(&s, a, b);
        for prefixo in [
            "Não foi possível simplificar: ",
            "Não foi possível reduzir texturas: ",
        ] {
            assert_eq!(
                aviso_de_grupo(&s, &[r], prefixo),
                aviso_de_recusa(&s, &[r], prefixo)
            );
            assert!(aviso_de_grupo(&s, &[r], prefixo).is_some());
        }
    }

    #[test]
    fn simplificar_e_reduzir_so_com_comum_nao_recusam() {
        let (s, a, b) = sessao_com_referencia_e_comum();
        let (_r, c) = ref_e_comum(&s, a, b);
        assert_eq!(
            aviso_de_grupo(&s, &[c], "Não foi possível simplificar: "),
            None
        );
        assert_eq!(
            aviso_de_grupo(&s, &[c], "Não foi possível reduzir texturas: "),
            None
        );
    }
}
