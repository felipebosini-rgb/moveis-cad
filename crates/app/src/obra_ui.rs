//! Bindings do painel de obra do Modo Arquitetura (etapa B2) entre `editor` (`sessao/obra.rs`) e a
//! janela Slint (`obra.slint`): níveis, cômodos, piso e forro. Quem muda o projeto é a sessão; aqui
//! se lê o que a pessoa digitou, se repassa para lá e se devolve a mensagem da operação.

use editor::medida::{ler_medida, ler_posicao};
use editor::{DadosDeForro, DadosDeNivel, DadosDePiso, Sessao};
use modelo::{Comodo, Id, Nivel, Projeto};
use slint::{ComponentHandle, ModelRc, VecModel};

use crate::arquivo_ui::Ctx;
use crate::{ComodoObraUi, Estado, Janela, NivelObraUi, ObraUi};

/// Pé-direito sugerido para um nível novo, em mm.
const PE_DIREITO_PADRAO: f64 = 2700.0;
/// Espessura sugerida para piso e forro novos, em mm.
const ESPESSURA_PADRAO: f64 = 10.0;

/// O que a pessoa abriu no painel: o nível escolhido e o cômodo dentro dele. `geracao` sobe a
/// cada troca de seleção, para a tela trocar o texto dos campos pelo da seleção nova.
#[derive(Default)]
pub struct EstadoDaObra {
    nivel: Option<Id<Nivel>>,
    comodo: Option<Id<Comodo>>,
    geracao: i32,
}

/// Os níveis na ordem de exibição (a ordem, depois o nome).
fn niveis_em_ordem(projeto: &Projeto) -> Vec<(Id<Nivel>, &Nivel)> {
    let mut lista: Vec<_> = projeto.niveis().iter().collect();
    lista.sort_by(|a, b| {
        a.1.ordem
            .cmp(&b.1.ordem)
            .then_with(|| a.1.nome.cmp(&b.1.nome))
    });
    lista
}

/// Os cômodos do nível, por nome.
fn comodos_do_nivel(projeto: &Projeto, nivel: Id<Nivel>) -> Vec<(Id<Comodo>, &Comodo)> {
    let mut lista: Vec<_> = projeto
        .comodos()
        .iter()
        .filter(|(_, c)| c.nivel == nivel)
        .collect();
    lista.sort_by(|a, b| a.1.nome.cmp(&b.1.nome));
    lista
}

/// O nível escolhido, se ainda existe no projeto.
pub(crate) fn nivel_vigente(e: &Estado) -> Option<Id<Nivel>> {
    e.obra
        .nivel
        .filter(|n| e.projeto.sessao.projeto().niveis().contem(*n))
}

/// O cômodo escolhido, se ainda existe e é do nível escolhido.
pub(crate) fn comodo_vigente(e: &Estado) -> Option<Id<Comodo>> {
    let nivel = nivel_vigente(e)?;
    e.obra.comodo.filter(|c| {
        e.projeto
            .sessao
            .projeto()
            .comodos()
            .obter(*c)
            .is_some_and(|c| c.nivel == nivel)
    })
}

/// Milímetros como a tela os mostra: inteiros quando não há fração, senão uma casa com vírgula.
pub(crate) fn mm_em_texto(valor: f64) -> String {
    if valor.fract().abs() < 1e-9 {
        format!("{}", valor.round() as i64)
    } else {
        format!("{valor:.1}").replace('.', ",")
    }
}

/// Área em m², com duas casas e vírgula.
fn m2_em_texto(area_m2: f64) -> String {
    format!("{area_m2:.2} m²").replace('.', ",")
}

/// Lê os três campos do nível: a cota pode ser negativa (subsolo), o pé-direito não.
fn dados_do_nivel(nome: &str, elevacao: &str, pe_direito: &str) -> Result<DadosDeNivel, String> {
    Ok(DadosDeNivel {
        nome: nome.to_owned(),
        elevacao: ler_posicao(elevacao).map_err(|erro| format!("Cota do nível: {erro}"))?,
        pe_direito: ler_medida(pe_direito).map_err(|erro| format!("Pé-direito: {erro}"))?,
    })
}

/// Lê o piso: a espessura pode ser zero (uma camada sem volume), mas não negativa.
fn dados_do_piso(acabamento: &str, espessura: &str) -> Result<DadosDePiso, String> {
    Ok(DadosDePiso {
        acabamento: acabamento.to_owned(),
        espessura: ler_posicao(espessura).map_err(|erro| format!("Espessura do piso: {erro}"))?,
    })
}

/// Lê o forro: a altura do piso à face de baixo é positiva; a espessura pode ser zero.
fn dados_do_forro(acabamento: &str, altura: &str, espessura: &str) -> Result<DadosDeForro, String> {
    Ok(DadosDeForro {
        acabamento: acabamento.to_owned(),
        altura: ler_medida(altura).map_err(|erro| format!("Altura do forro: {erro}"))?,
        espessura: ler_posicao(espessura).map_err(|erro| format!("Espessura do forro: {erro}"))?,
    })
}

/// Repassa o estado do painel para a janela: listas, campos e mensagem.
pub fn espelhar(app: &Janela, e: &Estado) {
    let ui = app.global::<ObraUi>();
    let s: &Sessao = &e.projeto.sessao;
    let projeto = s.projeto();
    let nivel = nivel_vigente(e);
    let comodo = comodo_vigente(e);

    ui.set_somente_leitura(s.somente_leitura());
    ui.set_mensagem(s.mensagem().into());
    ui.set_geracao(e.obra.geracao);

    let niveis = niveis_em_ordem(projeto);
    let linhas_niveis: Vec<NivelObraUi> = niveis
        .iter()
        .map(|(id, n)| NivelObraUi {
            nome: n.nome.as_str().into(),
            info: format!(
                "cota {} mm · pé-direito {} mm",
                mm_em_texto(n.elevacao),
                mm_em_texto(n.pe_direito)
            )
            .into(),
            selecionado: Some(*id) == nivel,
        })
        .collect();
    ui.set_niveis(ModelRc::new(VecModel::from(linhas_niveis)));
    ui.set_nivel_selecionado(
        niveis
            .iter()
            .position(|(id, _)| Some(*id) == nivel)
            .map_or(-1, |i| i as i32),
    );
    ui.set_nivel_a_definir(nivel.is_some_and(|n| s.nivel_tem_valor_a_definir(n)));
    match nivel.and_then(|n| projeto.niveis().obter(n)) {
        Some(n) => {
            ui.set_nivel_nome(n.nome.as_str().into());
            ui.set_nivel_elevacao(mm_em_texto(n.elevacao).into());
            ui.set_nivel_pe_direito(mm_em_texto(n.pe_direito).into());
        }
        None => {
            ui.set_nivel_nome("".into());
            ui.set_nivel_elevacao("".into());
            ui.set_nivel_pe_direito("".into());
        }
    }

    let comodos = nivel
        .map(|n| comodos_do_nivel(projeto, n))
        .unwrap_or_default();
    let linhas_comodos: Vec<ComodoObraUi> = comodos
        .iter()
        .map(|(id, c)| {
            let piso = s
                .piso_do_comodo(*id)
                .map_or("sem piso".to_owned(), |(_, p)| {
                    format!("piso {}", p.acabamento)
                });
            let forro = s
                .forro_do_comodo(*id)
                .map_or("sem forro".to_owned(), |(_, f)| {
                    format!("forro {}", f.acabamento)
                });
            ComodoObraUi {
                nome: c.nome.as_str().into(),
                info: format!("{} · {piso} · {forro}", m2_em_texto(c.area_m2())).into(),
                selecionado: Some(*id) == comodo,
            }
        })
        .collect();
    ui.set_comodos(ModelRc::new(VecModel::from(linhas_comodos)));
    ui.set_comodo_selecionado(
        comodos
            .iter()
            .position(|(id, _)| Some(*id) == comodo)
            .map_or(-1, |i| i as i32),
    );

    match comodo.and_then(|c| projeto.comodos().obter(c).map(|v| (c, v))) {
        Some((id, c)) => {
            let pe = s.pe_direito_do_comodo(id).unwrap_or(PE_DIREITO_PADRAO);
            ui.set_comodo_nome(c.nome.as_str().into());
            ui.set_comodo_info(
                format!(
                    "{} · perímetro {} m · pé-direito {} mm",
                    m2_em_texto(c.area_m2()),
                    format!("{:.2}", c.perimetro() / 1000.0).replace('.', ","),
                    mm_em_texto(pe)
                )
                .into(),
            );
            match s.piso_do_comodo(id) {
                Some((_, p)) => {
                    ui.set_piso_acabamento(p.acabamento.as_str().into());
                    ui.set_piso_espessura(mm_em_texto(p.espessura).into());
                    ui.set_piso_existe(true);
                }
                None => {
                    ui.set_piso_acabamento("".into());
                    ui.set_piso_espessura(mm_em_texto(ESPESSURA_PADRAO).into());
                    ui.set_piso_existe(false);
                }
            }
            match s.forro_do_comodo(id) {
                Some((_, f)) => {
                    ui.set_forro_acabamento(f.acabamento.as_str().into());
                    ui.set_forro_altura(mm_em_texto(f.altura).into());
                    ui.set_forro_espessura(mm_em_texto(f.espessura).into());
                    ui.set_forro_existe(true);
                }
                None => {
                    // Sugestão: a face de baixo 110 mm abaixo do teto, com 10 mm de forro.
                    ui.set_forro_acabamento("".into());
                    ui.set_forro_altura(mm_em_texto(pe - 110.0).into());
                    ui.set_forro_espessura(mm_em_texto(ESPESSURA_PADRAO).into());
                    ui.set_forro_existe(false);
                }
            }
        }
        None => {
            ui.set_comodo_nome("".into());
            ui.set_comodo_info("".into());
            ui.set_piso_acabamento("".into());
            ui.set_piso_espessura("".into());
            ui.set_piso_existe(false);
            ui.set_forro_acabamento("".into());
            ui.set_forro_altura("".into());
            ui.set_forro_espessura("".into());
            ui.set_forro_existe(false);
        }
    }
    crate::obra_objetos_ui::espelhar(app, e);
}

/// Liga os callbacks do painel de obra ao estado da janela.
pub fn ligar(ctx: &Ctx) {
    crate::obra_objetos_ui::ligar(ctx);
    let Some(app) = ctx.app.upgrade() else { return };
    let ui = app.global::<ObraUi>();

    {
        let ctx = ctx.clone();
        ui.on_selecionar_nivel(move |indice| {
            ctx.com_estado_e_janela(|app, e| {
                let escolhido = niveis_em_ordem(e.projeto.sessao.projeto())
                    .get(indice.max(0) as usize)
                    .map(|(id, _)| *id);
                e.obra.nivel = escolhido;
                e.obra.comodo = None;
                e.obra.geracao += 1;
                crate::sincronizar(app, e);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_novo_nivel(move || {
            ctx.com_estado_e_janela(|app, e| {
                // Um nível novo começa logo acima do último: cota e pé-direito do anterior.
                let (nome, elevacao) = {
                    let projeto = e.projeto.sessao.projeto();
                    let proximo = niveis_em_ordem(projeto)
                        .last()
                        .map(|(_, n)| n.elevacao + n.pe_direito);
                    (
                        format!("Nível {}", projeto.niveis().len() + 1),
                        proximo.unwrap_or(0.0),
                    )
                };
                let dados = DadosDeNivel {
                    nome,
                    elevacao,
                    pe_direito: PE_DIREITO_PADRAO,
                };
                match e.projeto.sessao.criar_nivel(dados) {
                    Ok(id) => {
                        e.obra.nivel = Some(id);
                        e.obra.comodo = None;
                        e.obra.geracao += 1;
                    }
                    Err(erro) => e.projeto.sessao.definir_mensagem(erro),
                }
                crate::sincronizar(app, e);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_salvar_nivel(move |nome, elevacao, pe_direito| {
            ctx.com_estado_e_janela(|app, e| {
                if let Some(nivel) = nivel_vigente(e) {
                    let resultado = dados_do_nivel(&nome, &elevacao, &pe_direito)
                        .and_then(|dados| e.projeto.sessao.editar_nivel(nivel, dados));
                    if let Err(erro) = resultado {
                        e.projeto.sessao.definir_mensagem(erro);
                    }
                }
                crate::sincronizar(app, e);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_confirmar_valores_nivel(move || {
            ctx.com_estado_e_janela(|app, e| {
                if let Some(nivel) = nivel_vigente(e)
                    && let Err(erro) = e.projeto.sessao.confirmar_valores_do_nivel(nivel)
                {
                    e.projeto.sessao.definir_mensagem(erro);
                }
                crate::sincronizar(app, e);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_detectar_comodos(move || {
            ctx.com_estado_e_janela(|app, e| {
                if let Some(nivel) = nivel_vigente(e)
                    && let Err(erro) = e.projeto.sessao.detectar_comodos_do_nivel(nivel)
                {
                    e.projeto.sessao.definir_mensagem(erro);
                }
                crate::sincronizar(app, e);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_selecionar_comodo(move |indice| {
            ctx.com_estado_e_janela(|app, e| {
                let escolhido = nivel_vigente(e).and_then(|nivel| {
                    comodos_do_nivel(e.projeto.sessao.projeto(), nivel)
                        .get(indice.max(0) as usize)
                        .map(|(id, _)| *id)
                });
                e.obra.comodo = escolhido;
                e.obra.geracao += 1;
                crate::sincronizar(app, e);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_salvar_nome_comodo(move |nome| {
            ctx.com_estado_e_janela(|app, e| {
                if let Some(comodo) = comodo_vigente(e)
                    && let Err(erro) = e.projeto.sessao.renomear_comodo(comodo, &nome)
                {
                    e.projeto.sessao.definir_mensagem(erro);
                }
                crate::sincronizar(app, e);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_aplicar_piso(move |acabamento, espessura| {
            ctx.com_estado_e_janela(|app, e| {
                if let Some(comodo) = comodo_vigente(e) {
                    let resultado = dados_do_piso(&acabamento, &espessura)
                        .and_then(|dados| e.projeto.sessao.definir_piso(comodo, dados));
                    if let Err(erro) = resultado {
                        e.projeto.sessao.definir_mensagem(erro);
                    }
                }
                crate::sincronizar(app, e);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_tirar_piso(move || {
            ctx.com_estado_e_janela(|app, e| {
                if let Some(comodo) = comodo_vigente(e)
                    && let Err(erro) = e.projeto.sessao.remover_piso(comodo)
                {
                    e.projeto.sessao.definir_mensagem(erro);
                }
                crate::sincronizar(app, e);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_aplicar_forro(move |acabamento, altura, espessura| {
            ctx.com_estado_e_janela(|app, e| {
                if let Some(comodo) = comodo_vigente(e) {
                    let resultado = dados_do_forro(&acabamento, &altura, &espessura)
                        .and_then(|dados| e.projeto.sessao.definir_forro(comodo, dados));
                    if let Err(erro) = resultado {
                        e.projeto.sessao.definir_mensagem(erro);
                    }
                }
                crate::sincronizar(app, e);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_tirar_forro(move || {
            ctx.com_estado_e_janela(|app, e| {
                if let Some(comodo) = comodo_vigente(e)
                    && let Err(erro) = e.projeto.sessao.remover_forro(comodo)
                {
                    e.projeto.sessao.definir_mensagem(erro);
                }
                crate::sincronizar(app, e);
            });
        });
    }
}
