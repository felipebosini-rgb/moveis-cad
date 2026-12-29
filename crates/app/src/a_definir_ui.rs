//! O painel "A DEFINIR" (PR 9b, item 6): as pendências do caderno, uma por linha, abertas pelo
//! botão "Pendências (A DEFINIR)" da tela do caderno. A conta (o que é pendência, o nível e a
//! seleção) mora no `editor` (`Sessao::linhas_a_definir` e `selecionar_objeto_a_definir`); aqui
//! se traduz para a tela e se devolvem os cliques. A tela fica em `ui/a_definir.slint`. A marca
//! "Reconhecido do DWG" é só de origem e não aparece aqui (decisão do Felipe, 16/12).
//!
//! Ver na planta seleciona o objeto e fecha o painel para a planta aparecer enquadrada. Propriedades
//! (altura e peitoril de parede ou abertura) seleciona e abre o painel de propriedades do objeto.
//! Confirmar (só altura e peitoril de abertura, com a marca "A DEFINIR") tira a marca sem mudar o
//! valor. A linha confirmada fica no mesmo lugar, com "Confirmado.", sem Propriedades nem Confirmar:
//! um segundo clique nela não faz nada e não atinge a linha de baixo.
//!
//! A parede ou a abertura marcada pela leitura do Revit tem "Abrir em A conferir": a marca sai por aquela lista
//! (`a_conferir_ui`), que abre no lugar deste painel, na linha do objeto.

use editor::{InstalacoesNaPlanta, LinhaADefinir, Sessao, medida::formatar_mm};
use modelo::{IdQualquer, Objeto, Ponto};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

use crate::arquivo_ui::Ctx;
use crate::{
    ADefinirUi, Estado, Janela, LinhaADefinirUi, PropriedadesObjetoUi, propriedades_objeto_ui,
    redesenhar, sincronizar,
};

/// O que o painel guarda: se está aberto, as linhas, quais já foram confirmadas nesta abertura, quantas
/// pendências faltam (a conta do resumo do topo) e a mensagem da última ação.
#[derive(Default)]
pub struct EstadoADefinir {
    pub aberto: bool,
    pub linhas: Vec<LinhaADefinir>,
    /// Uma por linha: `true` se a linha foi confirmada nesta abertura. Ela fica no lugar.
    pub confirmadas: Vec<bool>,
    /// Quantas pendências faltam no caderno.
    pub pendentes: usize,
    pub mensagem: String,
}

impl EstadoADefinir {
    /// Refaz a lista com as pendências de agora: nenhuma linha confirmada, e o resumo conta as que faltam.
    pub fn refazer(&mut self, linhas: Vec<LinhaADefinir>) {
        self.confirmadas = vec![false; linhas.len()];
        self.pendentes = linhas.len();
        self.linhas = linhas;
    }

    /// Se a linha `i` pode ser confirmada agora: existe, tem `confirmar` e ainda não foi confirmada.
    pub fn pode_confirmar(&self, i: usize) -> bool {
        let confirmada = self.confirmadas.get(i).copied().unwrap_or(true);
        !confirmada && self.linhas.get(i).is_some_and(|l| l.confirmar.is_some())
    }

    /// Aplica o resultado de "Confirmar" na linha `i`. Certo: a linha fica no lugar, marcada como
    /// confirmada, e a mensagem é a da sessão. Errado: a linha perde o botão sem ser marcada, e a
    /// mensagem é o motivo. Nos dois casos `pendentes` é a conta nova. Linha que não pode ser
    /// confirmada não muda nada.
    pub fn aplicar_confirmacao(
        &mut self,
        i: usize,
        resultado: &Result<String, String>,
        pendentes: usize,
    ) {
        if !self.pode_confirmar(i) {
            return;
        }
        match resultado {
            Ok(mensagem) => {
                self.confirmadas[i] = true;
                self.mensagem = mensagem.clone();
            }
            Err(erro) => self.mensagem = erro.clone(),
        }
        self.linhas[i].confirmar = None;
        self.pendentes = pendentes;
    }
}

/// A decisão de "Confirmar" sem janela: confirma a linha `i` na sessão e aplica o resultado no painel.
fn confirmar_na_sessao(painel: &mut EstadoADefinir, sessao: &mut Sessao, i: usize) {
    if !painel.pode_confirmar(i) {
        return;
    }
    let linha = painel.linhas[i].clone();
    let resultado = sessao
        .confirmar_linha_a_definir(&linha)
        .map(|()| sessao.mensagem().to_owned());
    let pendentes = sessao.linhas_a_definir().len();
    painel.aplicar_confirmacao(i, &resultado, pendentes);
}

/// Os botões que a linha mostra.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AcoesDaLinha {
    pub ver: bool,
    pub propriedades: bool,
}

/// Quais botões a linha tem: "Ver na planta" se a planta seleciona o objeto; "Propriedades" se é
/// altura ou peitoril de parede ou abertura.
pub fn acoes_da_linha(linha: &LinhaADefinir) -> AcoesDaLinha {
    AcoesDaLinha {
        ver: linha.selecionavel,
        propriedades: linha.abre_propriedades,
    }
}

/// A frase do topo do painel: quantas pendências, e se o PDF final libera.
pub fn resumo(quantas: usize) -> String {
    match quantas {
        0 => "Nenhuma pendência em aberto: o PDF final está liberado.".to_owned(),
        1 => "1 pendência em aberto: o PDF final fica recusado até resolvê-la.".to_owned(),
        n => format!("{n} pendências em aberto: o PDF final fica recusado até resolvê-las."),
    }
}

/// O campo como a tela mostra. A chave interna (`Pendencia::campo`) não muda: o editor compara
/// "altura" e "peitoril" por ela. Aqui a chave vira um nome que a pessoa lê. A água é contada a
/// partir de 1, como na descrição ("água 4"). Chave que a lista não conhece sai como veio.
pub fn rotulo_do_campo(campo: &str) -> String {
    if let Some((indice, parte)) = campo
        .strip_prefix("aguas[")
        .and_then(|resto| resto.split_once("]."))
        .and_then(|(indice, parte)| Some((indice.parse::<usize>().ok()?, parte)))
    {
        return match parte {
            "caimento" => format!("caimento da água {}", indice + 1),
            _ => campo.to_owned(),
        };
    }
    let rotulo = match campo {
        "abertura" => "abertura",
        "acabamento" => "acabamento",
        "altura" => "altura",
        "cobertura" => "cobertura",
        "contorno" => "contorno",
        "cota" => "cota",
        "escala" => "escala",
        "forro" => "forro",
        "nivel" => "nível",
        "parede" => "parede",
        "patamar" => "patamar",
        "pe_direito" => "pé-direito",
        "peitoril" => "peitoril",
        "piso" => "piso",
        "ponto" => "ponto",
        outro => outro,
    };
    rotulo.to_owned()
}

/// A linha como a tela a desenha. Confirmada: "Confirmado." no lugar do campo, sem Propriedades nem
/// Confirmar ("Ver na planta" fica).
fn linha_da_tela(linha: &LinhaADefinir, confirmada: bool) -> LinhaADefinirUi {
    let acoes = acoes_da_linha(linha);
    let (detalhe, pode_propriedades, confirmar) = if confirmada {
        ("Confirmado.".to_owned(), false, String::new())
    } else {
        let detalhe = format!(
            "Campo: {} · Motivo: {} · Prancha: {}",
            rotulo_do_campo(&linha.pendencia.campo),
            linha.pendencia.motivo,
            linha.pendencia.prancha
        );
        let confirmar = linha
            .confirmar
            .map(|valor| format!("Confirmar {}", formatar_mm(valor)))
            .unwrap_or_default();
        (detalhe, acoes.propriedades, confirmar)
    };
    // A abertura que a linha confirma diz qual ela é; as outras linhas seguem a descrição do caderno.
    let descricao = linha.qual.as_deref().unwrap_or(&linha.pendencia.descricao);
    LinhaADefinirUi {
        descricao: SharedString::from(descricao),
        detalhe: SharedString::from(detalhe),
        pode_ver: acoes.ver,
        pode_propriedades,
        pode_conferir: linha.a_conferir,
        confirmar: SharedString::from(confirmar),
    }
}

/// Refaz a lista a partir do projeto, sem as confirmadas. Só `abrir` chama.
fn atualizar(e: &mut Estado) {
    e.a_definir.refazer(e.projeto.sessao.linhas_a_definir());
}

/// "Confirmar N mm": tira a marca "A DEFINIR" da linha sem mudar o valor. A linha fica no lugar, como
/// "Confirmado."; o painel continua aberto. Errado: a linha perde o botão e a mensagem é o motivo.
fn confirmar(app: &Janela, e: &mut Estado, i: i32) {
    let Some(i) = usize::try_from(i).ok() else {
        return;
    };
    confirmar_na_sessao(&mut e.a_definir, &mut e.projeto.sessao, i);
    sincronizar(app, e);
    espelhar(app, e);
    redesenhar(app, e);
}

/// Abre o painel com as pendências de agora.
pub fn abrir(app: &Janela, e: &mut Estado) {
    atualizar(e);
    e.a_definir.mensagem.clear();
    e.a_definir.aberto = true;
    espelhar(app, e);
    redesenhar(app, e);
}

/// Fecha o painel.
fn fechar(app: &Janela, e: &mut Estado) {
    e.a_definir.aberto = false;
    espelhar(app, e);
}

/// Manda o estado do painel para a tela.
fn espelhar(app: &Janela, e: &Estado) {
    let ui = app.global::<ADefinirUi>();
    ui.set_aberto(e.a_definir.aberto);
    let linhas: Vec<LinhaADefinirUi> = e
        .a_definir
        .linhas
        .iter()
        .zip(&e.a_definir.confirmadas)
        .map(|(linha, confirmada)| linha_da_tela(linha, *confirmada))
        .collect();
    ui.set_linhas(ModelRc::new(VecModel::from(linhas)));
    ui.set_resumo(SharedString::from(resumo(e.a_definir.pendentes)));
    ui.set_mensagem(SharedString::from(e.a_definir.mensagem.as_str()));
}

/// A linha de índice `i`, se existe.
fn linha(e: &Estado, i: i32) -> Option<LinhaADefinir> {
    usize::try_from(i)
        .ok()
        .and_then(|i| e.a_definir.linhas.get(i).cloned())
}

/// A mensagem de "Ver na planta" quando a planta não mostra o objeto. Num ponto, com as instalações
/// fora de "Só símbolos", diz como voltar o seletor; nos outros casos, a de sempre.
pub(crate) fn mensagem_de_fora_da_planta(sessao: &Sessao, objeto: IdQualquer) -> String {
    if objeto.tabela == <Ponto as Objeto>::TABELA {
        let projeto = sessao.projeto();
        let em_vigor = sessao.planta().instalacoes(projeto);
        if em_vigor != InstalacoesNaPlanta::SoSimbolos {
            return format!(
                "O ponto não aparece em {}: volte o seletor Instalações para \"Só símbolos\" e clique de novo.",
                em_vigor.rotulo()
            );
        }
    }
    "O objeto não aparece na vista atual da planta: troque o nível ou o seletor da planta e clique de novo.".to_owned()
}

/// "Ver na planta": seleciona o objeto e o enquadra. Se a planta não mostra o objeto agora, o
/// painel fica aberto com o motivo. Se mostra, o painel fecha para a planta aparecer.
fn ver(app: &Janela, e: &mut Estado, i: i32) {
    let Some(linha) = linha(e, i) else { return };
    let Some(objeto) = linha.pendencia.objeto else {
        return;
    };
    match e.projeto.sessao.selecionar_objeto_a_definir(objeto) {
        Err(erro) => e.a_definir.mensagem = erro,
        Ok(()) => {
            if e.projeto.sessao.enquadrar_selecao_na_planta() {
                e.a_definir.mensagem.clear();
                e.a_definir.aberto = false;
            } else {
                e.a_definir.mensagem = mensagem_de_fora_da_planta(&e.projeto.sessao, objeto);
            }
        }
    }
    sincronizar(app, e);
    espelhar(app, e);
    redesenhar(app, e);
}

/// "Propriedades": seleciona a parede ou a abertura e abre o painel de propriedades do objeto.
fn propriedades(app: &Janela, e: &mut Estado, i: i32) {
    let Some(linha) = linha(e, i) else { return };
    let Some(objeto) = linha.pendencia.objeto else {
        return;
    };
    if !acoes_da_linha(&linha).propriedades {
        return;
    }
    match e.projeto.sessao.selecionar_objeto_a_definir(objeto) {
        Err(erro) => e.a_definir.mensagem = erro,
        Ok(()) => {
            e.a_definir.aberto = false;
            let ui = app.global::<PropriedadesObjetoUi>();
            ui.set_aviso("".into());
            propriedades_objeto_ui::espelhar(app, &e.projeto.sessao);
            ui.set_aberto(true);
        }
    }
    sincronizar(app, e);
    espelhar(app, e);
    redesenhar(app, e);
}

/// "Abrir em A conferir": fecha o painel e abre a lista do Revit na linha do objeto.
fn conferir(app: &Janela, e: &mut Estado, i: i32) {
    let Some(objeto) = linha(e, i)
        .filter(|l| l.a_conferir)
        .and_then(|l| l.pendencia.objeto)
    else {
        return;
    };
    fechar(app, e);
    crate::a_conferir_ui::abrir_no_objeto(app, e, objeto);
}

/// Liga os callbacks da global `ADefinirUi` (a tela fica em `ui/a_definir.slint`).
pub fn ligar(ctx: &Ctx) {
    let Some(app) = ctx.app.upgrade() else {
        return;
    };
    let g = app.global::<ADefinirUi>();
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
        g.on_propriedades(move |i| ctx.com_estado_e_janela(|app, e| propriedades(app, e, i)));
    }
    {
        let ctx = ctx.clone();
        g.on_confirmar(move |i| ctx.com_estado_e_janela(|app, e| confirmar(app, e, i)));
    }
    {
        let ctx = ctx.clone();
        g.on_conferir(move |i| ctx.com_estado_e_janela(|app, e| conferir(app, e, i)));
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use modelo::{
        Abertura, Ambiente, ETIQUETA_A_DEFINIR_ALTURA, ETIQUETA_A_DEFINIR_PEITORIL, Etiqueta, Fase,
        Id, IdQualquer, LadoReferencia, Nivel, NomeTabela, Parede, PontoPlanta, Projeto,
        TipoAbertura,
    };

    fn linha_de_teste(
        tabela: NomeTabela,
        campo: &str,
        selecionavel: bool,
        propriedades: bool,
        nivel: Option<Id<Nivel>>,
    ) -> LinhaADefinir {
        LinhaADefinir {
            pendencia: cad2d::caderno::Pendencia {
                tipo: cad2d::caderno::TipoDePendencia::ValorDoPerfil,
                objeto: Some(IdQualquer {
                    tabela,
                    id: modelo::Uuid::nil(),
                }),
                campo: campo.into(),
                descricao: "descrição".into(),
                motivo: "motivo".into(),
                prancha: "Cortes".into(),
            },
            nivel,
            selecionavel,
            abre_propriedades: propriedades,
            a_conferir: false,
            confirmar: None,
            qual: None,
        }
    }

    #[test]
    fn linha_com_confirmar_traz_o_botao_com_o_valor_e_as_outras_nao() {
        let mut com = linha_de_teste(
            NomeTabela::Aberturas,
            "altura",
            true,
            true,
            Some(Id::novo()),
        );
        com.confirmar = Some(2100.0);
        assert_eq!(
            linha_da_tela(&com, false).confirmar.as_str(),
            "Confirmar 2100 mm"
        );
        let sem = linha_de_teste(NomeTabela::Paredes, "altura", true, true, Some(Id::novo()));
        assert_eq!(linha_da_tela(&sem, false).confirmar.as_str(), "");
    }

    #[test]
    fn so_a_linha_marcada_pelo_revit_abre_a_lista_a_conferir() {
        let mut linha = linha_de_teste(NomeTabela::Paredes, "parede", true, false, None);
        assert!(!linha_da_tela(&linha, false).pode_conferir);
        linha.a_conferir = true;
        assert!(linha_da_tela(&linha, false).pode_conferir);
    }

    #[test]
    fn botao_confirmar_formata_o_valor_com_a_virgula_do_formatar_mm() {
        let mut com = linha_de_teste(
            NomeTabela::Aberturas,
            "altura",
            true,
            true,
            Some(Id::novo()),
        );
        com.confirmar = Some(2100.5);
        assert_eq!(
            linha_da_tela(&com, false).confirmar.as_str(),
            "Confirmar 2100,5 mm"
        );
    }

    #[test]
    fn linha_da_abertura_confirmavel_mostra_qual_ela_e_e_a_de_parede_mostra_a_descricao() {
        let mut com = linha_de_teste(
            NomeTabela::Aberturas,
            "altura",
            true,
            true,
            Some(Id::novo()),
        );
        com.confirmar = Some(2100.0);
        com.qual = Some("Porta de 800 x 2100 mm, a 1500 mm do início da parede (Térreo)".into());
        assert_eq!(
            linha_da_tela(&com, false).descricao.as_str(),
            "Porta de 800 x 2100 mm, a 1500 mm do início da parede (Térreo)"
        );
        let parede = linha_de_teste(NomeTabela::Paredes, "altura", true, true, Some(Id::novo()));
        assert_eq!(
            linha_da_tela(&parede, false).descricao.as_str(),
            "descrição"
        );
    }

    /// Um projeto com uma parede e uma janela (1000 x 1100, peitoril 900) que leva as duas marcas
    /// "A DEFINIR". Devolve a sessão e a janela.
    fn sessao_com_janela_marcada() -> (Sessao, Id<Abertura>) {
        let mut projeto = Projeto::novo("Teste da lista A DEFINIR");
        let (janela, _) = projeto
            .transacao("montar", |tx| {
                let altura = tx.inserir(Etiqueta {
                    nome: ETIQUETA_A_DEFINIR_ALTURA.into(),
                    cor: [0, 0, 0],
                    visivel: false,
                });
                let peitoril = tx.inserir(Etiqueta {
                    nome: ETIQUETA_A_DEFINIR_PEITORIL.into(),
                    cor: [0, 0, 0],
                    visivel: false,
                });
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
                let parede = tx.inserir(Parede {
                    ambiente,
                    nivel: None,
                    inicio: PontoPlanta::novo(0.0, 0.0),
                    fim: PontoPlanta::novo(4000.0, 0.0),
                    espessura: 150.0,
                    altura: 2700.0,
                    lado_referencia: LadoReferencia::Centro,
                    material_face_esquerda: None,
                    material_face_direita: None,
                    fase: Fase::Existente,
                    etiquetas: vec![],
                });
                Ok(tx.inserir(Abertura {
                    parede,
                    tipo: TipoAbertura::Janela,
                    posicao: 500.0,
                    largura: 1000.0,
                    altura: 1100.0,
                    peitoril: 900.0,
                    sentido: None,
                    detalhe: None,
                    fase: Fase::Existente,
                    etiquetas: vec![altura, peitoril],
                }))
            })
            .unwrap();
        (Sessao::com_projeto(projeto), janela)
    }

    #[test]
    fn confirmar_deixa_a_linha_no_lugar_e_o_segundo_clique_nela_nao_mexe_na_de_baixo() {
        let (mut sessao, _) = sessao_com_janela_marcada();
        let mut painel = EstadoADefinir::default();
        painel.refazer(sessao.linhas_a_definir());
        assert_eq!(painel.linhas.len(), 2);
        assert_eq!(painel.pendentes, 2);
        let descricao_0 = painel.linhas[0].qual.clone();
        let segunda_antes = painel.linhas[1].clone();

        confirmar_na_sessao(&mut painel, &mut sessao, 0);
        assert!(painel.confirmadas[0]);
        assert!(!painel.confirmadas[1]);
        assert!(painel.linhas[0].confirmar.is_none());
        assert!(painel.mensagem.contains("confirmad"), "{}", painel.mensagem);
        assert_eq!(
            painel.linhas[0].qual, descricao_0,
            "a linha continua no índice 0"
        );
        assert_eq!(painel.pendentes, 1, "o resumo conta só o que falta");

        // O segundo clique, na mesma linha: nada muda, nem na linha 1.
        confirmar_na_sessao(&mut painel, &mut sessao, 0);
        assert_eq!(painel.linhas[1], segunda_antes);
        assert!(!painel.confirmadas[1]);
        assert_eq!(painel.pendentes, 1);
        assert_eq!(sessao.linhas_a_definir().len(), 1);

        let tela = linha_da_tela(&painel.linhas[0], true);
        assert_eq!(tela.detalhe.as_str(), "Confirmado.");
        assert!(!tela.pode_propriedades);
        assert!(tela.pode_ver, "Ver na planta fica");
        assert_eq!(tela.confirmar.as_str(), "");
        assert!(resumo(painel.pendentes).contains("1 pendência"));
    }

    #[test]
    fn com_erro_a_linha_perde_o_botao_sem_ser_marcada_e_a_contagem_nao_cai() {
        let (mut sessao, _) = sessao_com_janela_marcada();
        let mut painel = EstadoADefinir::default();
        painel.refazer(sessao.linhas_a_definir());
        // A lista mostrou um valor que já não é o gravado: a sessão recusa.
        painel.linhas[0].confirmar = Some(1234.0);

        confirmar_na_sessao(&mut painel, &mut sessao, 0);
        assert!(!painel.confirmadas[0]);
        assert!(painel.linhas[0].confirmar.is_none());
        assert_eq!(painel.mensagem, "A medida mudou: abra a lista de novo.");
        assert_eq!(painel.pendentes, 2);
        assert_eq!(sessao.linhas_a_definir().len(), 2, "a marca continua");
        assert_eq!(
            linha_da_tela(&painel.linhas[0], false).confirmar.as_str(),
            ""
        );
    }

    #[test]
    fn abrir_depois_refaz_a_lista_sem_a_linha_confirmada() {
        let (mut sessao, _) = sessao_com_janela_marcada();
        let mut painel = EstadoADefinir::default();
        painel.refazer(sessao.linhas_a_definir());
        confirmar_na_sessao(&mut painel, &mut sessao, 0);

        painel.refazer(sessao.linhas_a_definir());
        assert_eq!(painel.linhas.len(), 1);
        assert_eq!(painel.confirmadas, vec![false]);
        assert_eq!(painel.pendentes, 1);
        assert!(painel.linhas[0].confirmar.is_some());
    }

    #[test]
    fn linha_sem_confirmar_ou_ja_confirmada_nao_pode_ser_confirmada_de_novo() {
        let (sessao, _) = sessao_com_janela_marcada();
        let mut painel = EstadoADefinir::default();
        painel.refazer(sessao.linhas_a_definir());
        assert!(painel.pode_confirmar(0));
        assert!(!painel.pode_confirmar(2), "índice que não existe");
        painel.linhas[1].confirmar = None;
        assert!(!painel.pode_confirmar(1));
        painel.aplicar_confirmacao(1, &Ok("não devia gravar".into()), 0);
        assert!(!painel.confirmadas[1]);
        assert_eq!(painel.mensagem, "");
    }

    #[test]
    fn parede_com_altura_a_definir_tem_ver_e_propriedades() {
        let l = linha_de_teste(NomeTabela::Paredes, "altura", true, true, Some(Id::novo()));
        assert_eq!(
            acoes_da_linha(&l),
            AcoesDaLinha {
                ver: true,
                propriedades: true,
            }
        );
    }

    #[test]
    fn comodo_sem_selecao_nao_tem_ver_nem_propriedades() {
        let l = linha_de_teste(NomeTabela::Comodos, "comodo", false, false, None);
        assert_eq!(
            acoes_da_linha(&l),
            AcoesDaLinha {
                ver: false,
                propriedades: false,
            }
        );
    }

    #[test]
    fn campo_vira_rotulo_legivel_e_a_agua_conta_a_partir_de_1() {
        assert_eq!(rotulo_do_campo("aguas[3].caimento"), "caimento da água 4");
        assert_eq!(rotulo_do_campo("aguas[0].caimento"), "caimento da água 1");
        assert_eq!(rotulo_do_campo("pe_direito"), "pé-direito");
        assert_eq!(rotulo_do_campo("nivel"), "nível");
        assert_eq!(rotulo_do_campo("altura"), "altura");
        assert_eq!(rotulo_do_campo("peitoril"), "peitoril");
        // Chave que a lista não conhece sai como veio.
        assert_eq!(rotulo_do_campo("campo_novo"), "campo_novo");
    }

    #[test]
    fn nenhum_campo_conhecido_aparece_com_chave_interna() {
        for campo in [
            "abertura",
            "acabamento",
            "altura",
            "cobertura",
            "contorno",
            "cota",
            "escala",
            "forro",
            "nivel",
            "parede",
            "patamar",
            "pe_direito",
            "peitoril",
            "piso",
            "ponto",
            "aguas[2].caimento",
        ] {
            let rotulo = rotulo_do_campo(campo);
            assert!(
                !rotulo.contains('_') && !rotulo.contains('[') && !rotulo.contains('.'),
                "{campo} saiu como {rotulo}"
            );
        }
    }

    #[test]
    fn resumo_diz_se_o_pdf_final_libera() {
        assert!(resumo(0).contains("liberado"));
        assert!(resumo(1).contains("1 pendência"));
        assert!(resumo(3).contains("3 pendências") && resumo(3).contains("recusado"));
    }
}
