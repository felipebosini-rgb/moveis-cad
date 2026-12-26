//! A lista "A conferir": o que entrou do Revit com dúvida, uma linha por objeto e motivo, em grupos por motivo
//! e tipo de objeto. A conta (o que está marcado, o grupo, tirar a marca, selecionar e enquadrar) mora no
//! `editor` (`Sessao::linhas_a_conferir`, `conferir`, `conferir_grupo` e `ver_objeto_a_conferir`); aqui se
//! traduz para a tela e se devolvem os cliques. A tela fica em `ui/a_conferir.slint`. Abre pelo menu Projeto,
//! pela barra de status e pelo painel "A DEFINIR", e só há o que clicar quando há marca.
//!
//! "Ver" enquadra o objeto e fecha a lista; ao abri-la de novo, ela vem na página da linha vista, rolada até
//! ela. "Conferido" tira a marca daquele motivo, e a linha fica no lugar: um segundo clique não atinge a de
//! baixo. "Desfazer" aparece só no que acabou de ser conferido, enquanto esse for o último passo do projeto: com
//! a lista aberta, o teclado (e o Ctrl+Z) não chega ao desenho.
//!
//! A lista mostra uma página por vez, porque um projeto grande tem centenas de marcas; pelo mesmo motivo, os
//! grupos começam recolhidos quando ela passa de uma página.

use std::ops::Range;
use std::time::{Duration, Instant};

use editor::{LinhaAConferir, PassoConferido, Sessao};
use modelo::IdQualquer;
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

use crate::arquivo_ui::Ctx;
use crate::{AConferirUi, Estado, ItemAConferirUi, Janela, redesenhar};

/// Linhas por página. Cada linha tem textos e botões: milhares de uma vez travariam a janela.
const POR_PAGINA: usize = 100;

/// Até quanto depois de abrir ou recolher um grupo um clique em "Ver" ainda é o segundo de um duplo clique: a
/// lista pode ter rolado, e o "Ver" de uma linha ter ficado onde estava o "Mostrar".
const DUPLO_CLIQUE: Duration = Duration::from_millis(500);

/// As linhas seguidas de mesmo motivo e tipo de objeto.
struct Grupo {
    linhas: Range<usize>,
    aberto: bool,
}

/// Um item da tela: o cabeçalho de um grupo ou uma linha, pelo número na lista.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Item {
    Grupo(usize),
    Linha(usize),
}

/// O que acabou de ser conferido.
struct Ultimo {
    passo: PassoConferido,
    /// Onde fica o "Desfazer".
    item: Item,
    linhas: Vec<usize>,
}

/// O que a lista guarda enquanto está aberta. As linhas são as da abertura: a conferida fica no lugar.
#[derive(Default)]
pub struct EstadoAConferir {
    aberto: bool,
    linhas: Vec<LinhaAConferir>,
    /// Uma por linha: `true` se foi conferida nesta abertura.
    conferidas: Vec<bool>,
    grupos: Vec<Grupo>,
    /// A primeira linha da página, contada só entre as dos grupos abertos: sempre múltiplo de [`POR_PAGINA`].
    inicio: usize,
    /// A linha que a pessoa mandou ver por último: a lista volta nela. Sem marca, a primeira do objeto.
    vista: Option<(IdQualquer, Option<String>)>,
    /// A linha a que a lista voltou, em destaque.
    destaque: Option<usize>,
    /// O item até onde a tela rola na próxima vez que for desenhada.
    rolar_ate: Option<Item>,
    /// O grupo que acabou de abrir nesta página: a tela só rola se as linhas dele não couberem abaixo do
    /// cabeçalho.
    abriu: Option<usize>,
    /// Quando a pessoa abriu ou recolheu um grupo por último.
    alternou_em: Option<Instant>,
    ultimo: Option<Ultimo>,
    mensagem: String,
}

/// Os grupos das linhas, que já vêm em ordem de grupo.
fn agrupar(linhas: &[LinhaAConferir], aberto: bool) -> Vec<Grupo> {
    let mut grupos: Vec<Grupo> = Vec::new();
    for (i, linha) in linhas.iter().enumerate() {
        match grupos.last_mut() {
            Some(g)
                if linhas[g.linhas.start].tipo == linha.tipo
                    && linhas[g.linhas.start].marca == linha.marca =>
            {
                g.linhas.end = i + 1;
            }
            _ => grupos.push(Grupo {
                linhas: i..i + 1,
                aberto,
            }),
        }
    }
    grupos
}

impl EstadoAConferir {
    /// Refaz a lista com as marcas de agora. Se a última linha vista ainda está nela, abre o grupo e a página
    /// dessa linha.
    fn refazer(&mut self, linhas: Vec<LinhaAConferir>) {
        self.grupos = agrupar(&linhas, linhas.len() <= POR_PAGINA);
        self.conferidas = vec![false; linhas.len()];
        self.linhas = linhas;
        self.inicio = 0;
        self.ultimo = None;
        self.mensagem.clear();
        self.destaque = self.vista.take().and_then(|(objeto, marca)| {
            self.linhas
                .iter()
                .position(|l| l.objeto == objeto && marca.as_ref().is_none_or(|m| *m == l.marca))
        });
        self.rolar_ate = self.destaque.map(Item::Linha);
        self.abriu = None;
        self.alternou_em = None;
        if let Some(i) = self.destaque {
            if let Some(g) = self.grupos.iter_mut().find(|g| g.linhas.contains(&i)) {
                g.aberto = true;
            }
            let lugar = self.linhas_abertas().position(|l| l == i).unwrap_or(0);
            self.inicio = lugar / POR_PAGINA * POR_PAGINA;
        }
    }

    /// As linhas dos grupos abertos, na ordem.
    fn linhas_abertas(&self) -> impl Iterator<Item = usize> + '_ {
        self.grupos
            .iter()
            .filter(|g| g.aberto)
            .flat_map(|g| g.linhas.clone())
    }

    /// Quantas linhas os grupos abertos têm: é o que se divide em páginas.
    fn total_aberto(&self) -> usize {
        self.linhas_abertas().count()
    }

    /// O fim da página (a primeira linha de fora).
    fn fim(&self) -> usize {
        (self.inicio + POR_PAGINA).min(self.total_aberto())
    }

    fn proxima(&mut self) {
        if self.fim() < self.total_aberto() {
            self.inicio += POR_PAGINA;
        }
    }

    fn anterior(&mut self) {
        self.inicio = self.inicio.saturating_sub(POR_PAGINA);
    }

    /// O que a página mostra. O cabeçalho se repete em toda página que tem linha do grupo; o do grupo recolhido
    /// fica onde as linhas dele começariam.
    fn itens(&self) -> Vec<Item> {
        let total = self.total_aberto();
        let mut itens = Vec::new();
        let mut antes = 0;
        for (g, grupo) in self.grupos.iter().enumerate() {
            if !grupo.aberto {
                if self.pagina_do_cabecalho(antes, total) == self.inicio {
                    itens.push(Item::Grupo(g));
                }
                continue;
            }
            let quantas = grupo.linhas.len();
            let de = self.inicio.clamp(antes, antes + quantas) - antes;
            let ate = self.fim().clamp(antes, antes + quantas) - antes;
            if de < ate {
                itens.push(Item::Grupo(g));
                itens.extend((de..ate).map(|k| Item::Linha(grupo.linhas.start + k)));
            }
            antes += quantas;
        }
        itens
    }

    /// O começo da página do cabeçalho que tem `antes` linhas abertas acima dele, de `total`.
    fn pagina_do_cabecalho(&self, antes: usize, total: usize) -> usize {
        antes.min(total.saturating_sub(1)) / POR_PAGINA * POR_PAGINA
    }

    /// Abre ou recolhe o grupo. A página passa a ser a do cabeçalho dele, e aí a tela rola até ele. Na mesma
    /// página, só rola ao abrir, e se as linhas não couberem.
    fn alternar(&mut self, g: i32) {
        let Some(g) = self.grupo(g) else {
            return;
        };
        self.grupos[g].aberto = !self.grupos[g].aberto;
        let antes = self.grupos[..g]
            .iter()
            .filter(|g| g.aberto)
            .map(|g| g.linhas.len())
            .sum();
        let pagina = self.pagina_do_cabecalho(antes, self.total_aberto());
        if pagina != self.inicio {
            self.inicio = pagina;
            self.rolar_ate = Some(Item::Grupo(g));
        } else if self.grupos[g].aberto {
            self.abriu = Some(g);
        }
        self.alternou_em = Some(Instant::now());
    }

    /// O clique de `agora` é o segundo de um duplo clique em "Mostrar" ou "Recolher".
    fn e_duplo_clique(&self, agora: Instant) -> bool {
        self.alternou_em
            .is_some_and(|antes| agora.duration_since(antes) < DUPLO_CLIQUE)
    }

    /// O clique em "Ver" na linha `i`. O segundo de um duplo clique em "Mostrar" não faz nada: a lista rolou, e
    /// o "Ver" ficou sob o ponteiro sem a pessoa querer.
    fn ver_clicado(&mut self, sessao: &mut Sessao, i: i32, agora: Instant) {
        if !self.e_duplo_clique(agora) {
            self.ver(sessao, i);
        }
    }

    fn grupo(&self, g: i32) -> Option<usize> {
        usize::try_from(g).ok().filter(|g| *g < self.grupos.len())
    }

    fn linha(&self, i: i32) -> Option<usize> {
        usize::try_from(i).ok().filter(|i| *i < self.linhas.len())
    }

    /// As linhas do grupo que faltam conferir.
    fn faltam_no_grupo(&self, g: usize) -> Vec<usize> {
        self.grupos[g]
            .linhas
            .clone()
            .filter(|i| !self.conferidas[*i])
            .collect()
    }

    /// "Conferido" na linha `i`, sem janela. A linha já conferida não faz nada.
    fn conferir(&mut self, sessao: &mut Sessao, i: i32) {
        let Some(i) = self.linha(i).filter(|i| !self.conferidas[*i]) else {
            return;
        };
        let linha = &self.linhas[i];
        let resultado = sessao.conferir(linha.objeto, &linha.marca);
        self.anotar_conferido(sessao, resultado, Item::Linha(i), vec![i]);
    }

    /// "Conferir os N" no grupo `g`, sem janela: as linhas que faltam, num passo só.
    fn conferir_grupo(&mut self, sessao: &mut Sessao, g: i32) {
        let Some(g) = self.grupo(g) else {
            return;
        };
        let faltam = self.faltam_no_grupo(g);
        if faltam.is_empty() {
            return;
        }
        let linhas: Vec<&LinhaAConferir> = faltam.iter().map(|i| &self.linhas[*i]).collect();
        let resultado = sessao.conferir_grupo(&linhas);
        self.anotar_conferido(sessao, resultado, Item::Grupo(g), faltam);
    }

    fn anotar_conferido(
        &mut self,
        sessao: &Sessao,
        resultado: Result<PassoConferido, String>,
        item: Item,
        linhas: Vec<usize>,
    ) {
        self.mensagem = match resultado {
            Ok(passo) => {
                for i in &linhas {
                    self.conferidas[*i] = true;
                }
                self.ultimo = Some(Ultimo {
                    passo,
                    item,
                    linhas,
                });
                sessao.mensagem().to_owned()
            }
            Err(erro) => erro,
        };
    }

    /// "Desfazer" do que acabou de ser conferido, sem janela.
    fn desfazer(&mut self, sessao: &mut Sessao) {
        let Some(ultimo) = self.ultimo.take() else {
            return;
        };
        self.mensagem = match sessao.desfazer_conferido(ultimo.passo) {
            Ok(()) => {
                for i in &ultimo.linhas {
                    self.conferidas[*i] = false;
                }
                match ultimo.linhas.len() {
                    1 => "Desfeito: a marca voltou.".to_owned(),
                    n => format!("Desfeito: as {n} marcas voltaram."),
                }
            }
            Err(erro) => erro,
        };
    }

    /// "Ver" na linha `i`, sem janela: fecha a lista se o objeto apareceu; senão, diz por quê.
    fn ver(&mut self, sessao: &mut Sessao, i: i32) {
        let Some(linha) = self.linha(i).map(|i| self.linhas[i].clone()) else {
            return;
        };
        match sessao.ver_objeto_a_conferir(linha.objeto) {
            Ok(()) => {
                self.mensagem.clear();
                self.aberto = false;
            }
            Err(erro) => self.mensagem = erro,
        }
        self.vista = Some((linha.objeto, Some(linha.marca)));
    }

    /// A frase do topo: quantas faltam. Os grupos dizem de quê.
    fn resumo(&self) -> String {
        let faltam = self.conferidas.iter().filter(|c| !**c).count();
        let grupos = (0..self.grupos.len())
            .filter(|g| !self.faltam_no_grupo(*g).is_empty())
            .count();
        match (faltam, grupos) {
            (0, _) => "Nada a conferir.".to_owned(),
            (1, _) => "Falta 1.".to_owned(),
            (n, 1) => format!("Faltam {n}, em 1 grupo."),
            (n, g) => format!("Faltam {n}, em {g} grupos."),
        }
    }

    /// "Mostrando 1 a 100 de 189. Mais 89 nas próximas páginas." Vazio quando tudo cabe numa página.
    fn texto_da_pagina(&self) -> String {
        let total = self.total_aberto();
        if total <= POR_PAGINA {
            return String::new();
        }
        let adiante = match total - self.fim() {
            0 => String::new(),
            n if n <= POR_PAGINA => format!(" Mais {n} na próxima página."),
            n => format!(" Mais {n} nas próximas páginas."),
        };
        format!(
            "Mostrando {} a {} de {total}.{adiante}",
            self.inicio + 1,
            self.fim(),
        )
    }

    /// Os itens da página, como a tela os desenha.
    fn pagina(&self, sessao: &Sessao) -> Vec<ItemAConferirUi> {
        let desfazivel = self
            .ultimo
            .as_ref()
            .filter(|u| sessao.pode_desfazer_conferido(u.passo))
            .map(|u| u.item);
        let itens = self.itens();
        // A última linha, nesta página, do grupo que acabou de abrir.
        let fim_do_aberto = self.abriu.and_then(|g| {
            itens
                .iter()
                .copied()
                .rfind(|item| matches!(item, Item::Linha(i) if self.grupos[g].linhas.contains(i)))
        });
        itens
            .into_iter()
            .map(|item| {
                let mut ui = match item {
                    Item::Grupo(g) => self.cabecalho(g, sessao.somente_leitura()),
                    Item::Linha(i) => self.linha_da_tela(i, sessao.somente_leitura()),
                };
                ui.pode_desfazer = desfazivel == Some(item);
                ui.rolar_ate = self.rolar_ate == Some(item);
                ui.abriu = self.abriu.map(Item::Grupo) == Some(item);
                ui.fim_do_aberto = fim_do_aberto == Some(item);
                ui
            })
            .collect()
    }

    /// "Forma em caixa: cômodos (162)", com a explicação do motivo e o "Conferir os 162".
    fn cabecalho(&self, g: usize, somente_leitura: bool) -> ItemAConferirUi {
        let grupo = &self.grupos[g];
        let linha = &self.linhas[grupo.linhas.start];
        let faltam = self.faltam_no_grupo(g).len();
        // Com uma linha só, o "Conferido" dela basta.
        let em_grupo = !linha.tipo.so_um_a_um() && !somente_leitura && faltam > 1;
        ItemAConferirUi {
            cabecalho: true,
            indice: indice_da_tela(g),
            titulo: format!(
                "{}: {} ({faltam})",
                maiuscula(&linha.motivo),
                linha.tipo.plural()
            )
            .into(),
            detalhe: maiuscula(&linha.explicacao).into(),
            aberto: grupo.aberto,
            conferida: faltam == 0,
            conferir: if em_grupo {
                format!("Conferir {} {faltam}", linha.tipo.artigo()).into()
            } else {
                SharedString::new()
            },
            ..ItemAConferirUi::default()
        }
    }

    fn linha_da_tela(&self, i: usize, somente_leitura: bool) -> ItemAConferirUi {
        let (linha, conferida) = (&self.linhas[i], self.conferidas[i]);
        let titulo = if linha.nivel.is_empty() {
            linha.descricao.clone()
        } else {
            format!("{} · {}", linha.nivel, linha.descricao)
        };
        ItemAConferirUi {
            indice: indice_da_tela(i),
            titulo: titulo.into(),
            conferida,
            destaque: self.destaque == Some(i),
            pode_ver: linha.pode_ver,
            conferir: if conferida || somente_leitura {
                SharedString::new()
            } else {
                "Conferido".into()
            },
            ..ItemAConferirUi::default()
        }
    }
}

fn indice_da_tela(i: usize) -> i32 {
    i32::try_from(i).unwrap_or(i32::MAX)
}

fn maiuscula(texto: &str) -> String {
    let mut letras = texto.chars();
    letras
        .next()
        .map(|c| c.to_uppercase().chain(letras).collect())
        .unwrap_or_default()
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
fn espelhar_lista(app: &Janela, e: &mut Estado) {
    let ui = app.global::<AConferirUi>();
    let lista = &mut e.a_conferir;
    ui.set_aberto(lista.aberto);
    let itens = if lista.aberto {
        lista.pagina(&e.projeto.sessao)
    } else {
        Vec::new()
    };
    // Rola uma vez só: o próximo clique não tira a lista de onde a pessoa a deixou.
    lista.rolar_ate = None;
    lista.abriu = None;
    ui.set_itens(ModelRc::new(VecModel::from(itens)));
    ui.set_resumo(lista.resumo().into());
    ui.set_pagina(lista.texto_da_pagina().into());
    ui.set_tem_anterior(lista.inicio > 0);
    ui.set_tem_proxima(lista.fim() < lista.total_aberto());
    ui.set_mensagem(SharedString::from(lista.mensagem.as_str()));
}

/// Abre a lista com as marcas de agora.
fn abrir(app: &Janela, e: &mut Estado) {
    e.a_conferir.refazer(e.projeto.sessao.linhas_a_conferir());
    e.a_conferir.aberto = true;
    espelhar_lista(app, e);
    redesenhar(app, e);
}

/// Abre a lista na primeira linha de `objeto` (o painel "A DEFINIR" manda para cá a parede marcada).
pub fn abrir_no_objeto(app: &Janela, e: &mut Estado, objeto: IdQualquer) {
    e.a_conferir.vista = Some((objeto, None));
    abrir(app, e);
}

fn fechar(app: &Janela, e: &mut Estado) {
    e.a_conferir.aberto = false;
    espelhar_lista(app, e);
}

/// O projeto trocou: nada do que a lista guarda (as linhas, a última vista, o "Desfazer") é do novo.
pub fn abandonar(app: &Janela, e: &mut Estado) {
    e.a_conferir = EstadoAConferir::default();
    espelhar_lista(app, e);
}

/// Um clique que mexe na sessão: o projeto, a seleção ou a vista.
fn agir(app: &Janela, e: &mut Estado, f: impl FnOnce(&mut EstadoAConferir, &mut Sessao)) {
    f(&mut e.a_conferir, &mut e.projeto.sessao);
    espelhar_lista(app, e);
    redesenhar(app, e);
}

/// Um clique que só mexe na lista: abrir um grupo ou trocar de página.
fn folhear(app: &Janela, e: &mut Estado, f: impl FnOnce(&mut EstadoAConferir)) {
    f(&mut e.a_conferir);
    espelhar_lista(app, e);
}

/// Liga os callbacks da global `AConferirUi` (a tela fica em `ui/a_conferir.slint`).
pub fn ligar(ctx: &Ctx) {
    let Some(app) = ctx.app.upgrade() else {
        return;
    };
    let g = app.global::<AConferirUi>();
    macro_rules! ligar {
        ($evento:ident, |$app:ident, $e:ident $(, $i:ident)?| $corpo:expr) => {{
            let ctx = ctx.clone();
            g.$evento(move |$($i)?| ctx.com_estado_e_janela(|$app, $e| $corpo));
        }};
    }
    ligar!(on_abrir, |app, e| abrir(app, e));
    ligar!(on_fechar, |app, e| fechar(app, e));
    ligar!(on_alternar, |app, e, g| folhear(app, e, |l| l.alternar(g)));
    ligar!(on_anterior, |app, e| folhear(app, e, |l| l.anterior()));
    ligar!(on_proxima, |app, e| folhear(app, e, |l| l.proxima()));
    ligar!(on_ver, |app, e, i| agir(app, e, |l, s| l.ver_clicado(
        s,
        i,
        Instant::now()
    )));
    ligar!(on_conferido, |app, e, i| agir(app, e, |l, s| l
        .conferir(s, i)));
    ligar!(on_conferir_grupo, |app, e, g| agir(app, e, |l, s| l
        .conferir_grupo(s, g)));
    ligar!(on_desfazer, |app, e| agir(app, e, |l, s| l.desfazer(s)));
}

#[cfg(test)]
mod testes {
    use super::*;
    use modelo::{
        Ambiente, Comodo, ETIQUETA_VEIO_DO_REVIT, Fase, LadoReferencia, MotivoAConferir, Nivel,
        Parede, PontoPlanta, Projeto,
    };

    /// Uma sessão com `paredes` paredes "sem desenho salvo" (a primeira leva também "comprimento") e `comodos`
    /// cômodos "forma em caixa", tudo no térreo.
    fn sessao_com_comodos(paredes: usize, comodos: usize) -> Sessao {
        let mut projeto = Projeto::novo("Teste da lista A conferir");
        projeto
            .transacao("montar", |tx| {
                let origem = tx.etiqueta_de_nome(ETIQUETA_VEIO_DO_REVIT, [120; 3]);
                let [sem_desenho, comprimento, caixa] = [
                    MotivoAConferir::SemDesenhoSalvo,
                    MotivoAConferir::Comprimento,
                    MotivoAConferir::FormaEmCaixa,
                ]
                .map(|m| tx.etiqueta_de_nome(m.etiqueta(), [0; 3]));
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
                for i in 0..paredes {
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
                for i in 0..comodos {
                    let x = 10_000.0 + 3000.0 * i as f64;
                    let canto = |dx, dy| PontoPlanta::novo(x + dx, dy);
                    tx.inserir(Comodo {
                        nome: format!("Quarto {i:04}"),
                        nivel: terreo,
                        ambiente: Some(ambiente),
                        contorno: vec![
                            canto(0.0, 0.0),
                            canto(2900.0, 0.0),
                            canto(2900.0, 2900.0),
                            canto(0.0, 2900.0),
                        ],
                        pe_direito: None,
                        etiquetas: vec![origem, caixa],
                        medidas_travadas: vec![],
                    });
                }
                Ok(())
            })
            .unwrap();
        Sessao::com_projeto(projeto)
    }

    fn sessao_com(paredes: usize) -> Sessao {
        sessao_com_comodos(paredes, 0)
    }

    fn aberta(sessao: &Sessao) -> EstadoAConferir {
        let mut lista = EstadoAConferir::default();
        reabrir(&mut lista, sessao);
        lista
    }

    fn reabrir(lista: &mut EstadoAConferir, sessao: &Sessao) {
        lista.refazer(sessao.linhas_a_conferir());
        lista.aberto = true;
    }

    fn cabecalhos(lista: &EstadoAConferir, sessao: &Sessao) -> Vec<String> {
        lista
            .pagina(sessao)
            .iter()
            .filter(|i| i.cabecalho)
            .map(|i| i.titulo.to_string())
            .collect()
    }

    /// Os índices das linhas da página.
    fn linhas(lista: &EstadoAConferir, sessao: &Sessao) -> Vec<i32> {
        lista
            .pagina(sessao)
            .iter()
            .filter(|i| !i.cabecalho)
            .map(|i| i.indice)
            .collect()
    }

    /// Os itens com "Desfazer": (é cabeçalho, índice).
    fn com_desfazer(lista: &EstadoAConferir, sessao: &Sessao) -> Vec<(bool, i32)> {
        lista
            .pagina(sessao)
            .iter()
            .filter(|i| i.pode_desfazer)
            .map(|i| (i.cabecalho, i.indice))
            .collect()
    }

    #[test]
    fn o_botao_so_existe_quando_ha_marca() {
        assert_eq!(texto_do_botao(0), "");
        assert_eq!(texto_do_botao(1), "A conferir (1)");
        let sessao = Sessao::com_projeto(Projeto::novo("Vazio"));
        let vazia = aberta(&sessao);
        assert_eq!(vazia.resumo(), "Nada a conferir.");
        assert!(vazia.pagina(&sessao).is_empty());
        assert_eq!(vazia.texto_da_pagina(), "");
    }

    #[test]
    fn o_grupo_diz_o_motivo_o_tipo_e_a_explicacao_e_a_linha_o_nivel_e_o_objeto() {
        let mut sessao = sessao_com_comodos(1, 3);
        let lista = aberta(&sessao);
        assert_eq!(lista.resumo(), "Faltam 5, em 3 grupos.");
        assert_eq!(
            cabecalhos(&lista, &sessao),
            [
                "Comprimento: paredes (1)",
                "Sem desenho salvo: paredes (1)",
                "Forma em caixa: cômodos (3)",
            ]
        );
        let itens = lista.pagina(&sessao);
        assert_eq!(
            itens[0].detalhe.as_str(),
            "O comprimento calculado é diferente do último desenho salvo pelo Revit"
        );
        assert_eq!(
            itens[1].titulo.as_str(),
            "Térreo · Parede de 2000 mm, espessura 150 mm, altura 2700 mm"
        );
        assert_eq!(itens[1].detalhe.as_str(), "", "a explicação é do grupo");
        assert!(itens[1].pode_ver && itens[1].conferir == "Conferido");
        assert_eq!(itens[5].titulo.as_str(), "Térreo · Cômodo Quarto 0000");
        assert!(itens[5].pode_ver, "o cômodo se enquadra");
        assert_eq!(itens[4].conferir.as_str(), "Conferir os 3");
        assert!(itens.iter().all(|i| !i.conferida && !i.pode_desfazer));

        sessao.definir_somente_leitura(true);
        assert!(lista.pagina(&sessao).iter().all(|i| i.conferir.is_empty()));
    }

    #[test]
    fn so_o_grupo_que_nao_e_de_parede_se_confere_de_uma_vez() {
        let mut sessao = sessao_com_comodos(3, 1);
        let mut lista = aberta(&sessao);
        for item in lista.pagina(&sessao).iter().filter(|i| i.cabecalho) {
            assert_eq!(item.conferir.as_str(), "", "{}", item.titulo);
        }
        // Nem com um clique que a tela não oferece.
        lista.conferir_grupo(&mut sessao, 1);
        assert_eq!(lista.mensagem, "Parede e abertura se conferem uma a uma.");
        assert_eq!(sessao.total_a_conferir(), 5);
        assert!(lista.ultimo.is_none());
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
        assert_eq!(linhas(&lista, &sessao), [0, 1]);
        let itens = lista.pagina(&sessao);
        assert!(itens[0].conferida, "o grupo dela acabou");
        assert_eq!(itens[0].titulo.as_str(), "Comprimento: paredes (0)");
        assert!(itens[1].conferida && itens[1].conferir.is_empty() && itens[1].pode_ver);
        assert!(!itens[3].conferida && itens[3].conferir == "Conferido");
        assert_eq!(lista.resumo(), "Falta 1.");
    }

    #[test]
    fn desfazer_aparece_so_no_que_acabou_de_ser_conferido() {
        let mut sessao = sessao_com_comodos(2, 4);
        let mut lista = aberta(&sessao);
        assert!(com_desfazer(&lista, &sessao).is_empty());
        lista.desfazer(&mut sessao);
        assert_eq!(lista.mensagem, "", "sem nada conferido, não faz nada");

        lista.conferir(&mut sessao, 0);
        assert_eq!(com_desfazer(&lista, &sessao), [(false, 0)]);
        lista.conferir(&mut sessao, 1);
        assert_eq!(com_desfazer(&lista, &sessao), [(false, 1)]);
        lista.desfazer(&mut sessao);
        assert_eq!(lista.mensagem, "Desfeito: a marca voltou.");
        assert_eq!(
            lista.conferidas,
            [true, false, false, false, false, false, false]
        );
        assert_eq!(sessao.total_a_conferir(), 6);
        assert!(com_desfazer(&lista, &sessao).is_empty());

        // O grupo dos cômodos, com um já conferido antes: o desfazer devolve só os outros três.
        lista.conferir(&mut sessao, 4);
        lista.conferir_grupo(&mut sessao, 2);
        assert_eq!(lista.mensagem, "Conferido: 3 cômodos (forma em caixa).");
        assert_eq!(com_desfazer(&lista, &sessao), [(true, 2)]);
        assert_eq!(sessao.total_a_conferir(), 2);
        lista.conferir_grupo(&mut sessao, 2);
        assert_eq!(com_desfazer(&lista, &sessao), [(true, 2)], "nada a fazer");
        lista.desfazer(&mut sessao);
        assert_eq!(lista.mensagem, "Desfeito: as 3 marcas voltaram.");
        assert_eq!(sessao.total_a_conferir(), 5);
        assert!(lista.conferidas[4] && !lista.conferidas[3] && !lista.conferidas[6]);
    }

    /// Outra alteração no projeto depois do "Conferido": o botão some, e um clique atrasado não a desfaz.
    #[test]
    fn desfazer_some_quando_o_projeto_muda_depois() {
        let mut sessao = sessao_com(1);
        let mut lista = aberta(&sessao);
        lista.conferir(&mut sessao, 0);
        let nivel = sessao.projeto().niveis().iter().next().unwrap().0;
        sessao
            .aplicar_no_projeto(|p| {
                p.transacao("nome", |tx| tx.alterar(nivel, |n| n.nome = "Outro".into()))
            })
            .unwrap();
        assert!(com_desfazer(&lista, &sessao).is_empty());
        lista.desfazer(&mut sessao);
        assert!(lista.mensagem.contains("use Ctrl+Z"), "{}", lista.mensagem);
        assert_eq!(sessao.projeto().obter(nivel).unwrap().nome, "Outro");
        assert!(lista.conferidas[0]);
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
        assert!(com_desfazer(&lista, &sessao).is_empty());
    }

    #[test]
    fn a_lista_de_mais_de_uma_pagina_comeca_recolhida() {
        for (paredes, aberto) in [(99, true), (100, false)] {
            let sessao = sessao_com(paredes);
            let lista = aberta(&sessao);
            assert_eq!(lista.linhas.len(), paredes + 1);
            assert_eq!(cabecalhos(&lista, &sessao).len(), 2, "os grupos aparecem");
            assert_eq!(!linhas(&lista, &sessao).is_empty(), aberto);
            assert_eq!(lista.texto_da_pagina(), "");
        }
    }

    #[test]
    fn a_lista_grande_vem_por_paginas_e_diz_quantas_faltam() {
        // Grupos: 0, comprimento (1 linha); 1, sem desenho salvo (2.499); 2, cômodos (150).
        let mut sessao = sessao_com_comodos(2_499, 150);
        let mut lista = aberta(&sessao);
        lista.alternar(1);
        assert_eq!(linhas(&lista, &sessao).len(), POR_PAGINA);
        assert_eq!(
            lista.texto_da_pagina(),
            "Mostrando 1 a 100 de 2499. Mais 2399 nas próximas páginas."
        );
        assert_eq!(
            cabecalhos(&lista, &sessao).len(),
            2,
            "o dos cômodos vem no fim"
        );
        lista.anterior();
        assert_eq!(lista.inicio, 0);
        lista.proxima();
        assert_eq!(
            lista.texto_da_pagina(),
            "Mostrando 101 a 200 de 2499. Mais 2299 nas próximas páginas."
        );
        assert_eq!(
            cabecalhos(&lista, &sessao),
            ["Sem desenho salvo: paredes (2499)"],
            "o cabeçalho se repete na página seguinte do grupo"
        );
        assert_eq!(linhas(&lista, &sessao), (101..=200).collect::<Vec<_>>());
        lista.conferir(&mut sessao, 104);
        assert!(lista.conferidas[104]);
        for fora in [-1, 2_650, i32::MAX] {
            lista.conferir(&mut sessao, fora);
            lista.conferir_grupo(&mut sessao, fora);
            lista.alternar(fora);
            lista.ver(&mut sessao, fora);
        }
        assert_eq!(
            sessao.total_a_conferir(),
            2_649,
            "índice de fora não faz nada"
        );
        for _ in 0..22 {
            lista.proxima();
        }
        assert_eq!(
            lista.texto_da_pagina(),
            "Mostrando 2301 a 2400 de 2499. Mais 99 na próxima página."
        );
        for _ in 0..5 {
            lista.proxima();
        }
        assert_eq!(lista.texto_da_pagina(), "Mostrando 2401 a 2499 de 2499.");
        assert_eq!(cabecalhos(&lista, &sessao).len(), 2, "e o dos cômodos");

        // Recolher o grupo volta à página do cabeçalho dele, e a tela rola até lá.
        lista.rolar_ate = None;
        lista.alternar(1);
        assert_eq!((lista.inicio, lista.rolar_ate), (0, Some(Item::Grupo(1))));
        assert_eq!(cabecalhos(&lista, &sessao).len(), 3);
        // Na mesma página, abrir só marca onde o grupo começa e acaba, para a tela rolar se ele não couber;
        // recolher não mexe na rolagem.
        let marcados = |lista: &EstadoAConferir| -> Vec<(bool, i32, bool, bool)> {
            lista
                .pagina(&sessao)
                .iter()
                .filter(|i| i.abriu || i.fim_do_aberto)
                .map(|i| (i.cabecalho, i.indice, i.abriu, i.fim_do_aberto))
                .collect()
        };
        // Depois de desenhada, a tela esquece os dois.
        (lista.rolar_ate, lista.abriu) = (None, None);
        assert!(marcados(&lista).is_empty());
        lista.alternar(0);
        assert_eq!((lista.inicio, lista.rolar_ate), (0, None));
        assert_eq!(
            marcados(&lista),
            [(true, 0, true, false), (false, 0, false, true)]
        );
        lista.abriu = None;
        lista.alternar(0);
        assert_eq!(
            (lista.inicio, lista.rolar_ate, lista.abriu),
            (0, None, None)
        );
        // O grupo que passa da página acaba, para a rolagem, na última linha dela.
        lista.alternar(1);
        assert_eq!(
            marcados(&lista),
            [(true, 1, true, false), (false, 100, false, true)]
        );
    }

    #[test]
    fn o_segundo_clique_em_mostrar_nao_aciona_o_ver() {
        let mut sessao = sessao_com(150);
        let mut lista = aberta(&sessao);
        let agora = Instant::now();
        assert!(!lista.e_duplo_clique(agora), "nenhum grupo foi mexido");
        lista.alternar(1);
        let em = lista.alternou_em.expect("anotou o clique");
        let i = i32::try_from(lista.grupos[1].linhas.start).expect("cabe");
        let mensagem = sessao.mensagem().to_owned();
        lista.ver_clicado(&mut sessao, i, em + Duration::from_millis(300));
        assert!(
            lista.aberto && lista.vista.is_none(),
            "a lista continua aberta"
        );
        assert_eq!(sessao.mensagem(), mensagem);
        lista.ver_clicado(&mut sessao, i, em + DUPLO_CLIQUE);
        assert!(
            !lista.aberto && lista.vista.is_some(),
            "o Ver de verdade age"
        );
        lista.alternar(1);
        let em = lista.alternou_em.expect("anotou o clique");
        reabrir(&mut lista, &sessao);
        assert!(!lista.e_duplo_clique(em), "a lista nova começa sem clique");
    }

    /// Todo grupo aparece em alguma página e toda linha aberta aparece uma vez só, qualquer que seja a
    /// combinação de abertos.
    #[test]
    fn nenhum_grupo_e_nenhuma_linha_somem_entre_as_paginas() {
        let sessao = sessao_com_comodos(100, 200);
        for combinacao in 0..8u8 {
            let mut lista = aberta(&sessao);
            for g in 0..3 {
                if combinacao & (1 << g) != 0 {
                    lista.alternar(g);
                }
            }
            lista.inicio = 0;
            let (mut vistos, mut vistas) = ([false; 3], Vec::new());
            loop {
                assert_eq!(lista.inicio % POR_PAGINA, 0);
                for item in lista.itens() {
                    match item {
                        Item::Grupo(g) => vistos[g] = true,
                        Item::Linha(i) => vistas.push(i),
                    }
                }
                let antes = lista.inicio;
                lista.proxima();
                if lista.inicio == antes {
                    break;
                }
            }
            assert_eq!(vistos, [true; 3], "combinação {combinacao}");
            assert_eq!(vistas, lista.linhas_abertas().collect::<Vec<_>>());
        }
    }

    #[test]
    fn com_uma_pagina_so_a_lista_reaberta_mostra_todas_e_rola_ate_a_vista() {
        let mut sessao = sessao_com(36);
        sessao.abas_mut().selecionar(editor::Aba::Vista3d);
        let mut lista = aberta(&sessao);
        assert_eq!(lista.linhas.len(), 37);
        assert_eq!(lista.rolar_ate, None);
        lista.ver(&mut sessao, 20);
        assert!(!lista.aberto, "{}", lista.mensagem);
        reabrir(&mut lista, &sessao);
        assert_eq!(lista.inicio, 0);
        assert_eq!(linhas(&lista, &sessao).len(), 37);
        assert_eq!(lista.rolar_ate, Some(Item::Linha(20)));
        let itens = lista.pagina(&sessao);
        let marcados: Vec<i32> = itens
            .iter()
            .filter(|i| i.rolar_ate && i.destaque)
            .map(|i| i.indice)
            .collect();
        assert_eq!(marcados, [20]);
        assert_eq!(itens.iter().filter(|i| i.rolar_ate).count(), 1);
    }

    #[test]
    fn ver_fecha_a_lista_e_ela_volta_na_pagina_da_linha() {
        let mut sessao = sessao_com(250);
        sessao.abas_mut().selecionar(editor::Aba::Vista3d);
        let mut lista = aberta(&sessao);
        lista.alternar(1);
        lista.proxima();
        let i = linhas(&lista, &sessao)[7];
        assert_eq!(i, 108);
        lista.ver(&mut sessao, i);
        assert!(!lista.aberto, "{}", lista.mensagem);
        assert_eq!(sessao.selecao().itens().count(), 1);
        reabrir(&mut lista, &sessao);
        assert_eq!(lista.inicio, 100);
        assert_eq!(lista.rolar_ate, Some(Item::Linha(108)));
        assert!(linhas(&lista, &sessao).contains(&108), "o grupo dela abre");
        assert!(!lista.grupos[0].aberto, "e só o dela");
        // Sem linha vista, começa do começo, recolhida.
        reabrir(&mut lista, &sessao);
        assert_eq!((lista.inicio, lista.rolar_ate), (0, None));
        assert!(linhas(&lista, &sessao).is_empty());

        // Conferida a linha vista, ela não está mais na lista.
        lista.ver(&mut sessao, 0);
        let vista = lista.linhas[0].clone();
        sessao.conferir(vista.objeto, &vista.marca).unwrap();
        reabrir(&mut lista, &sessao);
        assert_eq!((lista.inicio, lista.rolar_ate), (0, None));

        // Na prancha o objeto não aparece: a lista fica aberta com o motivo.
        sessao.abas_mut().selecionar(editor::Aba::Prancha);
        lista.ver(&mut sessao, 0);
        assert!(lista.aberto);
        assert!(
            lista.mensagem.contains("não aparece na vista atual"),
            "{}",
            lista.mensagem
        );
    }

    /// O painel "A DEFINIR" abre a lista só com o objeto, sem o motivo: vale a primeira linha dele.
    #[test]
    fn aberta_pelo_objeto_a_lista_vem_na_primeira_linha_dele() {
        let sessao = sessao_com(150);
        let mut lista = aberta(&sessao);
        let objeto = lista.linhas[0].objeto;
        assert!(lista.linhas[1..].iter().any(|l| l.objeto == objeto));
        lista.vista = Some((objeto, None));
        reabrir(&mut lista, &sessao);
        assert_eq!(lista.rolar_ate, Some(Item::Linha(0)));
        assert_eq!(linhas(&lista, &sessao), [0]);
    }
}
