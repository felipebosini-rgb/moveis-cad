//! Bindings dos objetos de obra do painel de obra (etapa B3 da fase B): laje, pilar, viga e ponto
//! técnico do nível escolhido. Quem muda o projeto é a sessão (`sessao/obra_objetos.rs`); aqui
//! se lê o que a pessoa digitou, se repassa e se devolve a mensagem. Os objetos são listados por
//! nome e removidos pela posição na lista, que segue a mesma ordem nos dois lados.

use editor::medida::{ler_medida, ler_posicao};
use editor::{DadosDeLaje, DadosDePilar, DadosDePonto, DadosDeViga, Sessao};
use modelo::{
    ApoioDoPonto, Id, Laje, Nivel, PerfilPilar, Pilar, Ponto, PontoPlanta, Projeto, TipoDePonto,
    Viga,
};
use slint::{ComponentHandle, ModelRc, VecModel};

use crate::arquivo_ui::Ctx;
use crate::obra_ui::{comodo_vigente, mm_em_texto, nivel_vigente};
use crate::{Estado, ItemDeObraUi, Janela, ObraUi};

/// Os tipos de ponto que a tela aceita, pela sigla que aparece nos quadros.
const TIPOS_DE_PONTO: [TipoDePonto; 19] = [
    TipoDePonto::TomadaBaixa,
    TipoDePonto::TomadaMedia,
    TipoDePonto::TomadaAlta,
    TipoDePonto::TomadaDeUsoEspecifico,
    TipoDePonto::Interruptor,
    TipoDePonto::InterruptorParalelo,
    TipoDePonto::LuzDeTeto,
    TipoDePonto::LuzDeParede,
    TipoDePonto::Arandela,
    TipoDePonto::AguaFria,
    TipoDePonto::AguaQuente,
    TipoDePonto::Esgoto,
    TipoDePonto::Ralo,
    TipoDePonto::Gas,
    TipoDePonto::ArCondicionado,
    TipoDePonto::Dados,
    TipoDePonto::Tv,
    TipoDePonto::RegistroDeAgua,
    TipoDePonto::RegistroDeGas,
];

/// Lajes do nível, por nome (a ordem da lista e a da remoção são estas).
fn lajes_do_nivel(projeto: &Projeto, nivel: Id<Nivel>) -> Vec<(Id<Laje>, &Laje)> {
    let mut lista: Vec<_> = projeto
        .lajes()
        .iter()
        .filter(|(_, l)| l.nivel == nivel)
        .collect();
    lista.sort_by(|a, b| a.1.nome.cmp(&b.1.nome));
    lista
}

/// Pilares do nível, por nome.
fn pilares_do_nivel(projeto: &Projeto, nivel: Id<Nivel>) -> Vec<(Id<Pilar>, &Pilar)> {
    let mut lista: Vec<_> = projeto
        .pilares()
        .iter()
        .filter(|(_, p)| p.nivel == nivel)
        .collect();
    lista.sort_by(|a, b| a.1.nome.cmp(&b.1.nome));
    lista
}

/// Vigas do nível, por nome.
fn vigas_do_nivel(projeto: &Projeto, nivel: Id<Nivel>) -> Vec<(Id<Viga>, &Viga)> {
    let mut lista: Vec<_> = projeto
        .vigas()
        .iter()
        .filter(|(_, v)| v.nivel == nivel)
        .collect();
    lista.sort_by(|a, b| a.1.nome.cmp(&b.1.nome));
    lista
}

/// Pontos técnicos apoiados em cômodos do nível. Os de parede ficam fora desta lista por ora.
fn pontos_do_nivel(projeto: &Projeto, nivel: Id<Nivel>) -> Vec<(Id<Ponto>, &Ponto)> {
    projeto
        .pontos()
        .iter()
        .filter(|(_, p)| match p.apoio {
            ApoioDoPonto::Piso { comodo, .. } | ApoioDoPonto::Forro { comodo, .. } => projeto
                .comodos()
                .obter(comodo)
                .is_some_and(|c| c.nivel == nivel),
            ApoioDoPonto::Parede { .. } => false,
        })
        .collect()
}

/// A sigla digitada (TB, TM, S, LT...) convertida no tipo de ponto.
fn tipo_pela_sigla(texto: &str) -> Result<TipoDePonto, String> {
    let sigla = texto.trim().to_uppercase();
    TIPOS_DE_PONTO
        .iter()
        .copied()
        .find(|t| t.sigla() == sigla)
        .ok_or_else(|| {
            format!(
                "Tipo \"{}\" não conhecido. Use uma sigla: TB, TM, TA, TUE, S, S3, LT, LP, AR, AF, AQ, ESG, RL, GAS, AC, DD, TV, RA ou RG.",
                texto.trim()
            )
        })
}

fn ponto_planta(x: &str, y: &str) -> Result<PontoPlanta, String> {
    let x = ler_posicao(x).map_err(|erro| format!("Coordenada X: {erro}"))?;
    let y = ler_posicao(y).map_err(|erro| format!("Coordenada Y: {erro}"))?;
    Ok(PontoPlanta::novo(x, y))
}

/// Repassa as listas de objetos do nível escolhido para a janela.
pub fn espelhar(app: &Janela, e: &Estado) {
    let ui = app.global::<ObraUi>();
    let s: &Sessao = &e.projeto.sessao;
    let projeto = s.projeto();
    let Some(nivel) = nivel_vigente(e) else {
        ui.set_lajes(ModelRc::new(VecModel::from(Vec::<ItemDeObraUi>::new())));
        ui.set_pilares(ModelRc::new(VecModel::from(Vec::<ItemDeObraUi>::new())));
        ui.set_vigas(ModelRc::new(VecModel::from(Vec::<ItemDeObraUi>::new())));
        ui.set_pontos(ModelRc::new(VecModel::from(Vec::<ItemDeObraUi>::new())));
        return;
    };

    let linhas_lajes: Vec<ItemDeObraUi> = lajes_do_nivel(projeto, nivel)
        .iter()
        .map(|(_, l)| ItemDeObraUi {
            texto: format!(
                "{} · {} m² · cota {} mm · espessura {} mm",
                l.nome,
                format!("{:.2}", l.area_m2()).replace('.', ","),
                mm_em_texto(l.elevacao_topo),
                mm_em_texto(l.espessura)
            )
            .into(),
        })
        .collect();
    ui.set_lajes(ModelRc::new(VecModel::from(linhas_lajes)));

    let linhas_pilares: Vec<ItemDeObraUi> = pilares_do_nivel(projeto, nivel)
        .iter()
        .map(|(_, p)| {
            let (medidas, centro) = match p.perfil {
                PerfilPilar::Retangular {
                    centro,
                    largura,
                    profundidade,
                    ..
                } => (
                    format!(
                        "{} × {} mm",
                        mm_em_texto(largura),
                        mm_em_texto(profundidade)
                    ),
                    centro,
                ),
                PerfilPilar::Circular { centro, raio } => {
                    (format!("raio {} mm", mm_em_texto(raio)), centro)
                }
            };
            ItemDeObraUi {
                texto: format!(
                    "{} · {medidas} · x {} y {} · altura {} mm",
                    p.nome,
                    mm_em_texto(centro.x),
                    mm_em_texto(centro.y),
                    mm_em_texto(p.altura)
                )
                .into(),
            }
        })
        .collect();
    ui.set_pilares(ModelRc::new(VecModel::from(linhas_pilares)));

    let linhas_vigas: Vec<ItemDeObraUi> = vigas_do_nivel(projeto, nivel)
        .iter()
        .map(|(_, v)| ItemDeObraUi {
            texto: format!(
                "{} · {} mm × {} mm · comprimento {} m · cota {} mm",
                v.nome,
                mm_em_texto(v.largura),
                mm_em_texto(v.altura),
                format!("{:.2}", v.comprimento() / 1000.0).replace('.', ","),
                mm_em_texto(v.elevacao_base)
            )
            .into(),
        })
        .collect();
    ui.set_vigas(ModelRc::new(VecModel::from(linhas_vigas)));

    let linhas_pontos: Vec<ItemDeObraUi> = pontos_do_nivel(projeto, nivel)
        .iter()
        .map(|(_, p)| {
            let altura = p
                .altura
                .map_or("A DEFINIR".to_owned(), |h| format!("{} mm", mm_em_texto(h)));
            let onde = match p.apoio {
                ApoioDoPonto::Piso { comodo, .. } => projeto
                    .comodos()
                    .obter(comodo)
                    .map_or("cômodo apagado".to_owned(), |c| {
                        format!("no piso de {}", c.nome)
                    }),
                ApoioDoPonto::Forro { comodo, .. } => projeto
                    .comodos()
                    .obter(comodo)
                    .map_or("cômodo apagado".to_owned(), |c| {
                        format!("no forro de {}", c.nome)
                    }),
                ApoioDoPonto::Parede { .. } => "na parede".to_owned(),
            };
            ItemDeObraUi {
                texto: format!(
                    "{} ({}) · {onde} · altura {altura}",
                    p.tipo.nome(),
                    p.tipo.sigla()
                )
                .into(),
            }
        })
        .collect();
    ui.set_pontos(ModelRc::new(VecModel::from(linhas_pontos)));
}

/// Liga os botões de criar e remover objetos de obra ao estado da janela.
pub fn ligar(ctx: &Ctx) {
    let Some(app) = ctx.app.upgrade() else { return };
    let ui = app.global::<ObraUi>();

    {
        let ctx = ctx.clone();
        ui.on_criar_laje(move |nome, cota, espessura| {
            ctx.com_estado_e_janela(|app, e| {
                // A laje de piso usa o contorno do cômodo escolhido, no mesmo nível dele.
                let resultado = match comodo_vigente(e).and_then(|c| {
                    e.projeto
                        .sessao
                        .projeto()
                        .comodos()
                        .obter(c)
                        .map(|v| (c, v.clone()))
                }) {
                    None => Err("Escolha um cômodo: a laje usa o contorno dele.".to_owned()),
                    Some((_, comodo)) => ler_posicao(&cota)
                        .map_err(|erro| format!("Cota da laje: {erro}"))
                        .and_then(|elevacao_topo| {
                            ler_medida(&espessura)
                                .map_err(|erro| format!("Espessura da laje: {erro}"))
                                .map(|espessura| DadosDeLaje {
                                    nome: nome.to_string(),
                                    nivel: comodo.nivel,
                                    contorno: comodo.contorno.clone(),
                                    elevacao_topo,
                                    espessura,
                                })
                        })
                        .and_then(|dados| e.projeto.sessao.criar_laje(dados).map(|_| ())),
                };
                if let Err(erro) = resultado {
                    e.projeto.sessao.definir_mensagem(erro);
                }
                crate::sincronizar(app, e);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_criar_pilar(move |nome, x, y, largura, profundidade, altura, cota| {
            ctx.com_estado_e_janela(|app, e| {
                let resultado = (|| -> Result<(), String> {
                    let nivel = nivel_vigente(e).ok_or("Escolha um nível antes.")?;
                    let centro = ponto_planta(&x, &y)?;
                    let dados = DadosDePilar {
                        nome: nome.to_string(),
                        nivel,
                        perfil: PerfilPilar::Retangular {
                            centro,
                            largura: ler_medida(&largura)
                                .map_err(|erro| format!("Largura do pilar: {erro}"))?,
                            profundidade: ler_medida(&profundidade)
                                .map_err(|erro| format!("Profundidade do pilar: {erro}"))?,
                            angulo_graus: 0.0,
                        },
                        elevacao_base: ler_posicao(&cota)
                            .map_err(|erro| format!("Cota da base do pilar: {erro}"))?,
                        altura: ler_medida(&altura)
                            .map_err(|erro| format!("Altura do pilar: {erro}"))?,
                    };
                    e.projeto.sessao.criar_pilar(dados).map(|_| ())
                })();
                if let Err(erro) = resultado {
                    e.projeto.sessao.definir_mensagem(erro);
                }
                crate::sincronizar(app, e);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_criar_viga(move |nome, x1, y1, x2, y2, largura, altura, cota| {
            ctx.com_estado_e_janela(|app, e| {
                let resultado = (|| -> Result<(), String> {
                    let nivel = nivel_vigente(e).ok_or("Escolha um nível antes.")?;
                    let dados = DadosDeViga {
                        nome: nome.to_string(),
                        nivel,
                        inicio: ponto_planta(&x1, &y1)?,
                        fim: ponto_planta(&x2, &y2)?,
                        largura: ler_medida(&largura)
                            .map_err(|erro| format!("Largura da viga: {erro}"))?,
                        altura: ler_medida(&altura)
                            .map_err(|erro| format!("Altura da viga: {erro}"))?,
                        elevacao_base: ler_posicao(&cota)
                            .map_err(|erro| format!("Cota da face de baixo da viga: {erro}"))?,
                    };
                    e.projeto.sessao.criar_viga(dados).map(|_| ())
                })();
                if let Err(erro) = resultado {
                    e.projeto.sessao.definir_mensagem(erro);
                }
                crate::sincronizar(app, e);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_criar_ponto(move |sigla, x, y, altura, circuito| {
            ctx.com_estado_e_janela(|app, e| {
                let resultado = (|| -> Result<(), String> {
                    let comodo =
                        comodo_vigente(e).ok_or("Escolha um cômodo: o ponto fica no piso dele.")?;
                    let dados = DadosDePonto {
                        tipo: tipo_pela_sigla(&sigla)?,
                        apoio: ApoioDoPonto::Piso {
                            comodo,
                            ponto: ponto_planta(&x, &y)?,
                        },
                        altura: match altura.trim() {
                            "" => None,
                            texto => Some(
                                ler_posicao(texto)
                                    .map_err(|erro| format!("Altura do ponto: {erro}"))?,
                            ),
                        },
                        circuito: match circuito.trim() {
                            "" => None,
                            texto => Some(texto.to_owned()),
                        },
                        observacao: String::new(),
                    };
                    e.projeto.sessao.criar_ponto(dados).map(|_| ())
                })();
                if let Err(erro) = resultado {
                    e.projeto.sessao.definir_mensagem(erro);
                }
                crate::sincronizar(app, e);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_remover_laje(move |indice| {
            ctx.com_estado_e_janela(|app, e| {
                let alvo = nivel_vigente(e).and_then(|n| {
                    lajes_do_nivel(e.projeto.sessao.projeto(), n)
                        .get(indice.max(0) as usize)
                        .map(|(id, _)| *id)
                });
                if let Some(id) = alvo
                    && let Err(erro) = e.projeto.sessao.remover_laje(id)
                {
                    e.projeto.sessao.definir_mensagem(erro);
                }
                crate::sincronizar(app, e);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_remover_pilar(move |indice| {
            ctx.com_estado_e_janela(|app, e| {
                let alvo = nivel_vigente(e).and_then(|n| {
                    pilares_do_nivel(e.projeto.sessao.projeto(), n)
                        .get(indice.max(0) as usize)
                        .map(|(id, _)| *id)
                });
                if let Some(id) = alvo
                    && let Err(erro) = e.projeto.sessao.remover_pilar(id)
                {
                    e.projeto.sessao.definir_mensagem(erro);
                }
                crate::sincronizar(app, e);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_remover_viga(move |indice| {
            ctx.com_estado_e_janela(|app, e| {
                let alvo = nivel_vigente(e).and_then(|n| {
                    vigas_do_nivel(e.projeto.sessao.projeto(), n)
                        .get(indice.max(0) as usize)
                        .map(|(id, _)| *id)
                });
                if let Some(id) = alvo
                    && let Err(erro) = e.projeto.sessao.remover_viga(id)
                {
                    e.projeto.sessao.definir_mensagem(erro);
                }
                crate::sincronizar(app, e);
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_remover_ponto(move |indice| {
            ctx.com_estado_e_janela(|app, e| {
                let alvo = nivel_vigente(e).and_then(|n| {
                    pontos_do_nivel(e.projeto.sessao.projeto(), n)
                        .get(indice.max(0) as usize)
                        .map(|(id, _)| *id)
                });
                if let Some(id) = alvo
                    && let Err(erro) = e.projeto.sessao.remover_ponto(id)
                {
                    e.projeto.sessao.definir_mensagem(erro);
                }
                crate::sincronizar(app, e);
            });
        });
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn sigla_de_registro_e_aceita_em_qualquer_caixa_e_com_espacos() {
        assert_eq!(tipo_pela_sigla("ra"), Ok(TipoDePonto::RegistroDeAgua));
        assert_eq!(tipo_pela_sigla(" RG "), Ok(TipoDePonto::RegistroDeGas));
    }

    #[test]
    fn sigla_desconhecida_lista_os_registros() {
        let erro = tipo_pela_sigla("XX").unwrap_err();
        assert!(erro.ends_with("AC, DD, TV, RA ou RG."), "mensagem: {erro}");
    }
}
