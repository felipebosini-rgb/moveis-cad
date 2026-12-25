//! A lista "A conferir": o que entrou do Revit com dúvida, uma linha por objeto e motivo. A conta (o que está
//! marcado, o nível, tirar a marca, selecionar e enquadrar) mora no `editor` (`Sessao::linhas_a_conferir`,
//! `conferir` e `ver_objeto_a_conferir`); aqui se traduz para a tela e se devolvem os cliques. A tela fica em
//! `ui/a_conferir.slint`. Abre pelo menu Projeto e pela barra de status, e só há o que clicar quando há marca.
//!
//! "Ver" seleciona o objeto, enquadra e fecha a lista; ao abri-la de novo, ela começa na linha vista.
//! "Conferido" tira a marca daquele motivo, e a linha fica no lugar: um segundo clique não atinge a de baixo.
//! A lista mostra uma página por vez, porque um projeto grande tem centenas de marcas.

use editor::{LinhaAConferir, Sessao};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

use crate::arquivo_ui::Ctx;
use crate::{AConferirUi, Estado, Janela, LinhaAConferirUi, redesenhar, sincronizar};

/// Linhas por página. Cada linha tem textos e botões: milhares de uma vez travariam a janela.
const POR_PAGINA: usize = 100;

/// O que a lista guarda enquanto está aberta. As linhas são as da abertura: a conferida fica no lugar.
#[derive(Default)]
pub struct EstadoAConferir {
    aberto: bool,
    linhas: Vec<LinhaAConferir>,
    /// Uma por linha: `true` se foi conferida nesta abertura.
    conferidas: Vec<bool>,
    /// A primeira linha da página.
    inicio: usize,
    /// A última linha que a pessoa mandou ver: a lista volta nela.
    vista: Option<LinhaAConferir>,
    mensagem: String,
}

impl EstadoAConferir {
    /// Refaz a lista com as marcas de agora. Começa na última linha vista, se ela ainda está na lista.
    fn refazer(&mut self, linhas: Vec<LinhaAConferir>) {
        self.inicio = self
            .vista
            .take()
            .and_then(|v| {
                linhas
                    .iter()
                    .position(|l| l.objeto == v.objeto && l.marca == v.marca)
            })
            .unwrap_or(0);
        self.conferidas = vec![false; linhas.len()];
        self.linhas = linhas;
        self.mensagem.clear();
    }

    /// O fim da página (a primeira linha de fora).
    fn fim(&self) -> usize {
        (self.inicio + POR_PAGINA).min(self.linhas.len())
    }

    fn proxima(&mut self) {
        if self.fim() < self.linhas.len() {
            self.inicio = self.fim();
        }
    }

    fn anterior(&mut self) {
        self.inicio = self.inicio.saturating_sub(POR_PAGINA);
    }

    /// O índice na lista da linha `i` da página.
    fn indice(&self, i: i32) -> Option<usize> {
        let indice = self.inicio.checked_add(usize::try_from(i).ok()?)?;
        (indice < self.fim()).then_some(indice)
    }

    /// "Conferido" na linha `i` da página, sem janela. A linha já conferida não faz nada.
    fn conferir(&mut self, sessao: &mut Sessao, i: i32) {
        let Some(indice) = self.indice(i).filter(|i| !self.conferidas[*i]) else {
            return;
        };
        let linha = &self.linhas[indice];
        self.mensagem = match sessao.conferir(linha.objeto, &linha.marca) {
            Ok(()) => {
                self.conferidas[indice] = true;
                sessao.mensagem().to_owned()
            }
            Err(erro) => erro,
        };
    }

    /// "Ver" na linha `i` da página, sem janela: fecha a lista se o objeto apareceu; senão, diz por quê.
    fn ver(&mut self, sessao: &mut Sessao, i: i32) {
        let Some(linha) = self.indice(i).map(|i| self.linhas[i].clone()) else {
            return;
        };
        match sessao.ver_objeto_a_conferir(linha.objeto) {
            Ok(()) => {
                self.mensagem.clear();
                self.aberto = false;
            }
            Err(erro) => self.mensagem = erro,
        }
        self.vista = Some(linha);
    }

    /// A frase do topo: quantas faltam, no total e por motivo.
    fn resumo(&self) -> String {
        let mut por_motivo: Vec<(&str, usize)> = Vec::new();
        for (linha, _) in self
            .linhas
            .iter()
            .zip(&self.conferidas)
            .filter(|(_, c)| !**c)
        {
            match por_motivo.iter_mut().find(|(m, _)| *m == linha.motivo) {
                Some((_, quantas)) => *quantas += 1,
                None => por_motivo.push((&linha.motivo, 1)),
            }
        }
        por_motivo.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
        let total: usize = por_motivo.iter().map(|(_, n)| n).sum();
        if total == 0 {
            return "Nada a conferir.".to_owned();
        }
        let motivos: Vec<String> = por_motivo
            .iter()
            .map(|(m, n)| format!("{m} ({n})"))
            .collect();
        let faltam = if total == 1 { "Falta" } else { "Faltam" };
        format!("{faltam} {total}: {}.", motivos.join(", "))
    }

    /// "Mostrando 1 a 100 de 412 linhas." Vazio quando tudo cabe numa página.
    fn texto_da_pagina(&self) -> String {
        if self.linhas.len() <= POR_PAGINA {
            return String::new();
        }
        let resto = self.linhas.len() - self.fim();
        let adiante = match resto {
            0 => String::new(),
            1 => " Falta 1 adiante.".to_owned(),
            n => format!(" Faltam {n} adiante."),
        };
        format!(
            "Mostrando {} a {} de {}.{adiante}",
            self.inicio + 1,
            self.fim(),
            self.linhas.len()
        )
    }

    /// As linhas da página, como a tela as desenha.
    fn pagina(&self, somente_leitura: bool) -> Vec<LinhaAConferirUi> {
        (self.inicio..self.fim())
            .map(|i| linha_da_tela(&self.linhas[i], self.conferidas[i], somente_leitura))
            .collect()
    }
}

fn linha_da_tela(
    linha: &LinhaAConferir,
    conferida: bool,
    somente_leitura: bool,
) -> LinhaAConferirUi {
    // Conferida, a linha guarda o mesmo texto: se encolhesse, a de baixo subiria para o ponteiro.
    let comeco = if conferida { "Conferido" } else { "Motivo" };
    let detalhe = if linha.explicacao.is_empty() {
        format!("{comeco}: {}", linha.motivo)
    } else {
        format!("{comeco}: {} ({})", linha.motivo, linha.explicacao)
    };
    let titulo = if linha.nivel.is_empty() {
        linha.descricao.clone()
    } else {
        format!("{} · {}", linha.nivel, linha.descricao)
    };
    LinhaAConferirUi {
        titulo: titulo.into(),
        detalhe: detalhe.into(),
        pode_ver: linha.selecionavel,
        pode_conferir: !conferida && !somente_leitura,
    }
}

/// O texto do botão da barra de status e do menu. Vazio sem marca: os dois somem.
fn texto_do_botao(total: usize) -> String {
    if total == 0 {
        String::new()
    } else {
        format!("A conferir ({total})")
    }
}

/// Atualiza o botão que abre a lista. Roda a cada mudança da sessão.
pub fn espelhar(app: &Janela, sessao: &Sessao) {
    app.global::<AConferirUi>()
        .set_texto_do_botao(texto_do_botao(sessao.total_a_conferir()).into());
}

/// Manda a lista para a tela.
fn espelhar_lista(app: &Janela, e: &Estado) {
    let ui = app.global::<AConferirUi>();
    let lista = &e.a_conferir;
    ui.set_aberto(lista.aberto);
    let linhas = if lista.aberto {
        lista.pagina(e.projeto.sessao.somente_leitura())
    } else {
        Vec::new()
    };
    ui.set_linhas(ModelRc::new(VecModel::from(linhas)));
    ui.set_resumo(lista.resumo().into());
    ui.set_pagina(lista.texto_da_pagina().into());
    ui.set_tem_anterior(lista.inicio > 0);
    ui.set_tem_proxima(lista.fim() < lista.linhas.len());
    ui.set_mensagem(SharedString::from(lista.mensagem.as_str()));
}

/// Abre a lista com as marcas de agora.
fn abrir(app: &Janela, e: &mut Estado) {
    e.a_conferir.refazer(e.projeto.sessao.linhas_a_conferir());
    e.a_conferir.aberto = true;
    espelhar_lista(app, e);
    redesenhar(app, e);
}

fn fechar(app: &Janela, e: &mut Estado) {
    e.a_conferir.aberto = false;
    espelhar_lista(app, e);
}

fn ver(app: &Janela, e: &mut Estado, i: i32) {
    e.a_conferir.ver(&mut e.projeto.sessao, i);
    sincronizar(app, e);
    espelhar_lista(app, e);
    redesenhar(app, e);
}

fn conferido(app: &Janela, e: &mut Estado, i: i32) {
    e.a_conferir.conferir(&mut e.projeto.sessao, i);
    sincronizar(app, e);
    espelhar_lista(app, e);
    redesenhar(app, e);
}

/// Liga os callbacks da global `AConferirUi` (a tela fica em `ui/a_conferir.slint`).
pub fn ligar(ctx: &Ctx) {
    let Some(app) = ctx.app.upgrade() else {
        return;
    };
    let g = app.global::<AConferirUi>();
    {
        let ctx = ctx.clone();
        g.on_abrir(move || ctx.com_estado_e_janela(abrir));
    }
    {
        let ctx = ctx.clone();
        g.on_fechar(move || ctx.com_estado_e_janela(fechar));
    }
    {
        let ctx = ctx.clone();
        g.on_ver(move |i| ctx.com_estado_e_janela(|app, e| ver(app, e, i)));
    }
    {
        let ctx = ctx.clone();
        g.on_conferido(move |i| ctx.com_estado_e_janela(|app, e| conferido(app, e, i)));
    }
    {
        let ctx = ctx.clone();
        g.on_anterior(move || {
            ctx.com_estado_e_janela(|app, e| {
                e.a_conferir.anterior();
                espelhar_lista(app, e);
            });
        });
    }
    {
        let ctx = ctx.clone();
        g.on_proxima(move || {
            ctx.com_estado_e_janela(|app, e| {
                e.a_conferir.proxima();
                espelhar_lista(app, e);
            });
        });
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use modelo::{
        Ambiente, ETIQUETA_VEIO_DO_REVIT, Fase, LadoReferencia, MotivoAConferir, Nivel, Parede,
        PontoPlanta, Projeto,
    };

    /// Uma sessão com `quantas` paredes, cada uma com a marca de origem e a "sem desenho salvo"; a primeira
    /// leva também a de comprimento.
    fn sessao_com(quantas: usize) -> Sessao {
        let mut projeto = Projeto::novo("Teste da lista A conferir");
        projeto
            .transacao("montar", |tx| {
                let origem = tx.etiqueta_de_nome(ETIQUETA_VEIO_DO_REVIT, [120; 3]);
                let sem_desenho =
                    tx.etiqueta_de_nome(MotivoAConferir::SemDesenhoSalvo.etiqueta(), [0; 3]);
                let comprimento =
                    tx.etiqueta_de_nome(MotivoAConferir::Comprimento.etiqueta(), [0; 3]);
                let terreo = tx.inserir(Nivel {
                    nome: "Térreo".into(),
                    elevacao: 0.0,
                    pe_direito: 2700.0,
                    ordem: 0,
                    etiquetas: vec![],
                });
                let ambiente = tx.inserir(Ambiente {
                    nome: "Sala".into(),
                    pe_direito: 2700.0,
                    ordem: 0,
                    nivel: Some(terreo),
                    etiquetas: vec![],
                    codigo: 0,
                });
                for i in 0..quantas {
                    let y = 1000.0 * i as f64;
                    let mut etiquetas = vec![origem, sem_desenho];
                    if i == 0 {
                        etiquetas.push(comprimento);
                    }
                    tx.inserir(Parede {
                        ambiente,
                        nivel: None,
                        inicio: PontoPlanta::novo(0.0, y),
                        fim: PontoPlanta::novo(2000.0 + i as f64, y),
                        espessura: 150.0,
                        altura: 2700.0,
                        lado_referencia: LadoReferencia::Centro,
                        material_face_esquerda: None,
                        material_face_direita: None,
                        fase: Fase::Existente,
                        etiquetas,
                    });
                }
                Ok(())
            })
            .unwrap();
        Sessao::com_projeto(projeto)
    }

    fn aberta(sessao: &Sessao) -> EstadoAConferir {
        let mut lista = EstadoAConferir {
            aberto: true,
            ..EstadoAConferir::default()
        };
        lista.refazer(sessao.linhas_a_conferir());
        lista
    }

    #[test]
    fn o_botao_so_existe_quando_ha_marca() {
        assert_eq!(texto_do_botao(0), "");
        assert_eq!(texto_do_botao(1), "A conferir (1)");
        let vazio = aberta(&Sessao::com_projeto(Projeto::novo("Vazio")));
        assert_eq!(vazio.resumo(), "Nada a conferir.");
        assert!(vazio.pagina(false).is_empty());
        assert_eq!(vazio.texto_da_pagina(), "");
    }

    #[test]
    fn a_linha_diz_o_nivel_o_objeto_e_o_motivo_por_extenso() {
        let sessao = sessao_com(1);
        let lista = aberta(&sessao);
        assert_eq!(
            lista.resumo(),
            "Faltam 2: comprimento (1), sem desenho salvo (1)."
        );
        let linhas = lista.pagina(false);
        assert_eq!(
            linhas[0].titulo.as_str(),
            "Térreo · Parede de 2000 mm, espessura 150 mm, altura 2700 mm"
        );
        assert_eq!(
            linhas[0].detalhe.as_str(),
            "Motivo: comprimento (o comprimento calculado é diferente do último desenho salvo pelo Revit)"
        );
        assert!(linhas[0].pode_ver && linhas[0].pode_conferir);
        assert!(!lista.pagina(true)[0].pode_conferir, "somente leitura");
    }

    #[test]
    fn conferido_fica_no_lugar_e_o_segundo_clique_nao_atinge_a_de_baixo() {
        let mut sessao = sessao_com(1);
        let mut lista = aberta(&sessao);
        lista.conferir(&mut sessao, 0);
        assert!(
            lista.mensagem.starts_with("Conferido: Parede"),
            "{}",
            lista.mensagem
        );
        assert_eq!(sessao.total_a_conferir(), 1);
        lista.conferir(&mut sessao, 0);
        assert_eq!(
            sessao.total_a_conferir(),
            1,
            "o segundo clique não faz nada"
        );
        let linhas = lista.pagina(false);
        assert_eq!(linhas.len(), 2);
        assert!(linhas[0].detalhe.starts_with("Conferido: comprimento ("));
        assert!(!linhas[0].pode_conferir && linhas[0].pode_ver);
        assert!(linhas[1].pode_conferir);
        assert_eq!(lista.resumo(), "Falta 1: sem desenho salvo (1).");

        // Desfazer devolve a marca, e a lista aberta de novo a mostra.
        sessao.desfazer();
        lista.refazer(sessao.linhas_a_conferir());
        assert_eq!(lista.pagina(false).len(), 2);
        assert!(lista.pagina(false)[0].pode_conferir);
    }

    #[test]
    fn a_marca_que_ja_saiu_vira_mensagem_e_nao_conta_como_conferida() {
        let mut sessao = sessao_com(1);
        let mut lista = aberta(&sessao);
        let linha = lista.linhas[0].clone();
        sessao.conferir(linha.objeto, &linha.marca).unwrap();
        lista.conferir(&mut sessao, 0);
        assert_eq!(lista.mensagem, "Esse motivo já foi conferido.");
        assert!(!lista.conferidas[0]);
    }

    #[test]
    fn a_lista_grande_vem_por_paginas_e_diz_quantas_faltam() {
        let mut sessao = sessao_com(2_499);
        let mut lista = aberta(&sessao);
        assert_eq!(lista.linhas.len(), 2_500);
        assert_eq!(lista.pagina(false).len(), POR_PAGINA);
        assert_eq!(
            lista.texto_da_pagina(),
            "Mostrando 1 a 100 de 2500. Faltam 2400 adiante."
        );
        lista.anterior();
        assert_eq!(lista.inicio, 0);
        lista.proxima();
        assert_eq!(
            lista.texto_da_pagina(),
            "Mostrando 101 a 200 de 2500. Faltam 2300 adiante."
        );
        // O clique vale para a linha da página, não para a de mesmo número na primeira.
        lista.conferir(&mut sessao, 3);
        assert!(lista.conferidas[103] && !lista.conferidas[3]);
        lista.conferir(&mut sessao, 100);
        lista.conferir(&mut sessao, -1);
        assert_eq!(
            sessao.total_a_conferir(),
            2_499,
            "índice de fora não faz nada"
        );
        for _ in 0..40 {
            lista.proxima();
        }
        assert_eq!(lista.texto_da_pagina(), "Mostrando 2401 a 2500 de 2500.");
    }

    #[test]
    fn ver_fecha_a_lista_e_ela_volta_na_mesma_linha() {
        let mut sessao = sessao_com(250);
        sessao.abas_mut().selecionar(editor::Aba::Vista3d);
        let mut lista = aberta(&sessao);
        lista.proxima();
        lista.ver(&mut sessao, 7);
        assert!(!lista.aberto, "{}", lista.mensagem);
        assert_eq!(sessao.selecao().itens().count(), 1);
        lista.refazer(sessao.linhas_a_conferir());
        assert_eq!(lista.inicio, 107);
        // Sem linha vista, começa do começo.
        lista.refazer(sessao.linhas_a_conferir());
        assert_eq!(lista.inicio, 0);

        // Na prancha o objeto não aparece: a lista fica aberta com o motivo.
        lista.aberto = true;
        sessao.abas_mut().selecionar(editor::Aba::Prancha);
        lista.ver(&mut sessao, 0);
        assert!(lista.aberto);
        assert!(
            lista.mensagem.contains("não aparece na vista atual"),
            "{}",
            lista.mensagem
        );
    }
}
