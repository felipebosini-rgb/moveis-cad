//! O painel "Portas de correr" da bandeja direita (PR E): o que ele mostra e o que cada controle
//! faz.
//!
//! Toda a regra (larguras efetivas, recusas, desfazer) mora no pacote `editor`
//! ([`Sessao::painel_das_portas_de_correr`] e as ações de `sessao/correr.rs`); aqui se monta o
//! **texto** a partir do [`PainelDasPortasDeCorrer`] e se traduz cada clique numa chamada da
//! [`Sessao`]. Cada controle é uma ação (um passo de desfazer). O que não toca na janela fica
//! em funções puras, com teste; o espelho na interface está no fim do arquivo.
//!
//! # Como aparece
//!
//! O painel não tem estado de "aberto": aparece, **acima do painel da peça**, enquanto a seleção
//! são folhas de uma mesma frente de correr ([`Sessao::correr_da_selecao`]); sem folhas
//! selecionadas some. Também no duplo clique numa folha da elevação (que a seleciona).
//!
//! # Decisão
//!
//! A lista de roldanas e a de puxadores trazem "Sem roldanas"/"Sem puxador" na primeira posição;
//! a de trilho não (a porta de correr não sai sem trilho).

use catalogo::CatalogoDaEmpresa;
use editor::{CorrerRef, PainelDasPortasDeCorrer, ResultadoDoCorrer, Sessao};
use modelo::{Medida, MontagemCorrer, RegraFuracao, Tamanho};

use crate::gaveteiro_ui::{OpcaoDeFerragem, ferragem_da_opcao, opcoes_de_ferragem};

fn e_trilho(r: &RegraFuracao) -> bool {
    matches!(r, RegraFuracao::Trilho(_))
}
fn e_roldanas(r: &RegraFuracao) -> bool {
    matches!(r, RegraFuracao::SemUsinagem)
}
fn e_puxador(r: &RegraFuracao) -> bool {
    matches!(r, RegraFuracao::Puxador(_))
}

/// A medida em mm, sem agrupamento de milhar (o campo é lido de volta): `720`, `582,5`.
pub fn mm_do_campo(m: Medida) -> String {
    let decimos = (m.mm() * 10.0).round() as i64;
    if decimos % 10 == 0 {
        format!("{}", decimos / 10)
    } else {
        format!("{},{}", decimos / 10, (decimos % 10).abs())
    }
}

/// Uma folha como a tela a mostra.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FolhaDaTela {
    pub rotulo: String,
    /// O que o campo mostra: a largura fixa pedida ou, nas proporcionais, a que o motor gerou.
    pub valor: String,
    pub detalhe: String,
    pub fixa: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextosDoCorrer {
    pub titulo: String,
    pub quantidade: String,
    pub resumo: String,
    pub folhas: Vec<FolhaDaTela>,
    pub avisos: Vec<String>,
}

/// Os textos do painel.
pub fn textos(painel: &PainelDasPortasDeCorrer) -> TextosDoCorrer {
    let folhas = painel
        .folhas
        .iter()
        .map(|f| {
            let valor = match f.tamanho {
                Tamanho::Fixo(m) => mm_do_campo(m),
                Tamanho::Proporcao(_) => f.largura_efetiva.map(mm_do_campo).unwrap_or_default(),
            };
            let como = match f.tamanho {
                Tamanho::Fixo(_) => "largura fixa".to_owned(),
                Tamanho::Proporcao(1) => "proporcional".to_owned(),
                Tamanho::Proporcao(p) => format!("proporção {p}"),
            };
            let mut detalhe = format!("plano {} · {como}", f.plano + 1);
            if let (Tamanho::Fixo(m), Some(g)) = (f.tamanho, f.largura_efetiva)
                && m != g
            {
                detalhe.push_str(&format!(" · saiu {} mm", mm_do_campo(g)));
            }
            FolhaDaTela {
                rotulo: format!("Folha {}", f.indice + 1),
                valor,
                detalhe,
                fixa: f.fixa(),
            }
        })
        .collect();
    // Por dentro o trilho tira espaço do interior; por fora o tampo e a base avançam.
    let (ocupa, ocuparia) = match painel.montagem {
        MontagemCorrer::Interna => (
            "ocupa {} mm da frente da caixa",
            "ocuparia {} mm da frente da caixa",
        ),
        MontagemCorrer::Externa => (
            "o tampo e a base avançam {} mm para a frente",
            "o tampo e a base avançariam {} mm para a frente",
        ),
    };
    let resumo = match (painel.comprimento_trilho, painel.espaco_do_trilho) {
        (Some(c), Some(e)) => format!(
            "Trilho de {} mm; {}.",
            mm_do_campo(c),
            ocupa.replace("{}", &mm_do_campo(e))
        ),
        (None, Some(e)) => format!(
            "Trilho não gerado; {}.",
            ocuparia.replace("{}", &mm_do_campo(e))
        ),
        _ => "Sem trilho: escolha um para as folhas correrem.".to_owned(),
    };
    TextosDoCorrer {
        titulo: painel.titulo.clone(),
        quantidade: painel.folhas.len().to_string(),
        resumo,
        folhas,
        avisos: painel.avisos.clone(),
    }
}

/// Uma opção de montagem do painel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpcaoDeMontagem {
    pub montagem: MontagemCorrer,
    pub texto: String,
    pub detalhe: String,
    pub ativo: bool,
}

/// As duas montagens, com a de agora marcada.
pub fn montagens(painel: &PainelDasPortasDeCorrer) -> Vec<OpcaoDeMontagem> {
    [
        (
            MontagemCorrer::Interna,
            "Por dentro",
            "entre as laterais; o interior recua para o trilho",
        ),
        (
            MontagemCorrer::Externa,
            "Por fora",
            "na frente da caixa; o tampo e a base avançam para o trilho",
        ),
    ]
    .into_iter()
    .map(|(montagem, texto, detalhe)| OpcaoDeMontagem {
        montagem,
        texto: texto.into(),
        detalhe: detalhe.into(),
        ativo: painel.montagem == montagem,
    })
    .collect()
}

/// As opções das três listas do painel.
#[derive(Clone, Debug, Default)]
pub struct OpcoesDoCorrer {
    pub trilhos: Vec<OpcaoDeFerragem>,
    pub roldanas: Vec<OpcaoDeFerragem>,
    pub puxadores: Vec<OpcaoDeFerragem>,
}

pub fn opcoes(
    sessao: &Sessao,
    catalogo: &CatalogoDaEmpresa,
    painel: &PainelDasPortasDeCorrer,
) -> OpcoesDoCorrer {
    let projeto = sessao.projeto();
    let mut roldanas = opcoes_de_ferragem(projeto, catalogo, e_roldanas, painel.roldanas, true);
    if let Some(primeira) = roldanas.first_mut() {
        primeira.texto = "Sem roldanas".into();
    }
    OpcoesDoCorrer {
        trilhos: opcoes_de_ferragem(projeto, catalogo, e_trilho, painel.trilho, false),
        roldanas,
        puxadores: opcoes_de_ferragem(projeto, catalogo, e_puxador, painel.puxador, true),
    }
}

// ------------------------------------------------------------------------------------------
// As ações do painel (cada uma, um passo de desfazer).
// ------------------------------------------------------------------------------------------

fn pendencias(r: ResultadoDoCorrer) -> Vec<String> {
    r.resultado
        .pendencias()
        .iter()
        .map(ToString::to_string)
        .collect()
}

/// Enter no campo "Quantidade": de 2 a 6.
pub fn mudar_quantidade(
    sessao: &mut Sessao,
    c: CorrerRef,
    texto: &str,
) -> Result<Vec<String>, String> {
    let n = texto
        .trim()
        .parse::<usize>()
        .ok()
        .filter(|n| (2..=6).contains(n))
        .ok_or("Informe um número inteiro de 2 a 6.")?;
    sessao
        .quantidade_de_folhas(c, n)
        .map(pendencias)
        .map_err(|e| e.to_string())
}

/// Enter na largura da folha `indice`: fixa a folha nessa largura.
pub fn mudar_largura(
    sessao: &mut Sessao,
    c: CorrerRef,
    indice: usize,
    texto: &str,
) -> Result<Vec<String>, String> {
    sessao
        .largura_da_folha(c, indice, texto)
        .map(pendencias)
        .map_err(|e| e.to_string())
}

/// O botão "solta": a folha volta a ser proporcional.
pub fn soltar_largura(
    sessao: &mut Sessao,
    c: CorrerRef,
    indice: usize,
) -> Result<Vec<String>, String> {
    sessao
        .soltar_largura(c, indice)
        .map(pendencias)
        .map_err(|e| e.to_string())
}

/// Escolhe a montagem (por dentro ou por fora da caixa).
pub fn escolher_montagem(
    sessao: &mut Sessao,
    c: CorrerRef,
    montagem: MontagemCorrer,
) -> Result<Vec<String>, String> {
    sessao
        .trocar_montagem(c, montagem)
        .map(pendencias)
        .map_err(|e| e.to_string())
}

/// Escolhe o trilho da lista (a cópia do catálogo só fica no projeto se a edição passar).
pub fn escolher_trilho(
    sessao: &mut Sessao,
    catalogo: &CatalogoDaEmpresa,
    c: CorrerRef,
    opcao: &OpcaoDeFerragem,
) -> Result<Vec<String>, String> {
    sessao.desfazendo_copias_se_falhar(|s| {
        let id = ferragem_da_opcao(s, catalogo, &opcao.origem)?
            .ok_or("A porta de correr precisa de trilho.".to_owned())?;
        s.trocar_trilho(c, id)
            .map(pendencias)
            .map_err(|e| e.to_string())
    })
}

/// Escolhe as roldanas ("Sem roldanas" tira).
pub fn escolher_roldanas(
    sessao: &mut Sessao,
    catalogo: &CatalogoDaEmpresa,
    c: CorrerRef,
    opcao: &OpcaoDeFerragem,
) -> Result<Vec<String>, String> {
    sessao.desfazendo_copias_se_falhar(|s| {
        let id = ferragem_da_opcao(s, catalogo, &opcao.origem)?;
        s.trocar_roldanas(c, id)
            .map(pendencias)
            .map_err(|e| e.to_string())
    })
}

/// Escolhe o puxador das folhas ("Sem puxador" tira).
pub fn escolher_puxador(
    sessao: &mut Sessao,
    catalogo: &CatalogoDaEmpresa,
    c: CorrerRef,
    opcao: &OpcaoDeFerragem,
) -> Result<Vec<String>, String> {
    sessao.desfazendo_copias_se_falhar(|s| {
        let id = ferragem_da_opcao(s, catalogo, &opcao.origem)?;
        s.trocar_puxador_das_folhas(c, id)
            .map(pendencias)
            .map_err(|e| e.to_string())
    })
}

// ------------------------------------------------------------------------------------------
// A ligação com a janela (Slint).
// ------------------------------------------------------------------------------------------

use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

use crate::arquivo_ui::Ctx;
use crate::{CorrerUi, Estado, FolhaCorrerUi, Janela, OpcaoCorrerUi};

/// O que a bandeja guarda do painel entre um quadro e outro.
#[derive(Default)]
pub struct EstadoDoCorrer {
    pub(crate) mostrado: Option<CorrerRef>,
    painel: Option<PainelDasPortasDeCorrer>,
    opcoes: OpcoesDoCorrer,
    /// Para que versão do projeto, frente e geração o painel foi montado.
    chave: Option<(u64, CorrerRef, u64)>,
    /// Sobe a cada clique ou recusa: força montar o painel de novo.
    geracao: u64,
    erro: String,
    pendencias: Vec<String>,
}

impl EstadoDoCorrer {
    /// Pede para montar o painel de novo (a janela volta ao valor real). Não apaga erro nem
    /// pendências.
    pub fn refazer(&mut self) {
        self.geracao += 1;
    }

    /// A geração atual, para o teste de `arquivo_ui` conferir que `refazer` sobe.
    #[cfg(test)]
    pub(crate) fn geracao(&self) -> u64 {
        self.geracao
    }

    fn registrar(&mut self, resultado: Result<Vec<String>, String>) {
        self.geracao += 1;
        match resultado {
            Ok(p) => {
                self.erro.clear();
                self.pendencias = p;
            }
            Err(e) => {
                self.erro = e;
                self.pendencias.clear();
            }
        }
    }

    fn limpar(&mut self) {
        self.mostrado = None;
        self.painel = None;
        self.chave = None;
        self.erro.clear();
        self.pendencias.clear();
    }
}

fn lista<T: Clone + 'static>(v: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(v))
}

fn lista_de_textos(v: &[String]) -> ModelRc<SharedString> {
    lista(v.iter().map(|t| SharedString::from(t.as_str())).collect())
}

fn opcoes_da_tela(v: &[OpcaoDeFerragem]) -> ModelRc<OpcaoCorrerUi> {
    lista(
        v.iter()
            .map(|o| OpcaoCorrerUi {
                texto: o.texto.as_str().into(),
                detalhe: o.detalhe.as_str().into(),
                ativo: o.ativo,
            })
            .collect(),
    )
}

/// Copia o painel das portas de correr para a janela (só refaz o que mudou).
pub fn espelhar(app: &Janela, e: &mut Estado) {
    let ui = app.global::<CorrerUi>();
    let Some(c) = e.projeto.sessao.correr_da_selecao() else {
        e.correr.limpar();
        ui.set_ativo(false);
        return;
    };
    if e.correr.mostrado != Some(c) {
        // Outra frente: a mensagem da anterior some.
        e.correr.limpar();
        e.correr.mostrado = Some(c);
    }
    let chave = (e.projeto.sessao.versao_do_projeto(), c, e.correr.geracao);
    if e.correr.chave == Some(chave) {
        return;
    }
    e.correr.chave = Some(chave);
    let Some(painel) = e.projeto.sessao.painel_das_portas_de_correr(c) else {
        e.correr.limpar();
        ui.set_ativo(false);
        return;
    };
    let opcoes = opcoes(&e.projeto.sessao, e.catalogo.catalogo(), &painel);
    let t = textos(&painel);
    ui.set_ativo(true);
    ui.set_versao(e.correr.geracao as i32);
    ui.set_titulo(t.titulo.as_str().into());
    ui.set_quantidade(t.quantidade.as_str().into());
    ui.set_resumo(t.resumo.as_str().into());
    ui.set_folhas(lista(
        t.folhas
            .iter()
            .map(|f| FolhaCorrerUi {
                rotulo: f.rotulo.as_str().into(),
                valor: f.valor.as_str().into(),
                detalhe: f.detalhe.as_str().into(),
                fixa: f.fixa,
            })
            .collect(),
    ));
    ui.set_montagens(lista(
        montagens(&painel)
            .iter()
            .map(|o| OpcaoCorrerUi {
                texto: o.texto.as_str().into(),
                detalhe: o.detalhe.as_str().into(),
                ativo: o.ativo,
            })
            .collect(),
    ));
    ui.set_trilhos(opcoes_da_tela(&opcoes.trilhos));
    ui.set_roldanas(opcoes_da_tela(&opcoes.roldanas));
    ui.set_puxadores(opcoes_da_tela(&opcoes.puxadores));
    ui.set_avisos(lista_de_textos(&t.avisos));
    ui.set_erro(e.correr.erro.as_str().into());
    ui.set_pendencias(lista_de_textos(&e.correr.pendencias));
    e.correr.opcoes = opcoes;
    e.correr.painel = Some(painel);
}

pub fn ligar(ctx: &Ctx) {
    let Some(app) = ctx.app.upgrade() else { return };
    let ui = app.global::<CorrerUi>();

    /// Roda `f` sobre a frente mostrada e guarda o resultado para a próxima montagem.
    fn rodar(ctx: &Ctx, f: impl FnOnce(&mut Estado, CorrerRef) -> Result<Vec<String>, String>) {
        ctx.com_estado_e_janela(|app, e| {
            let Some(c) = e.correr.mostrado else { return };
            let resultado = f(e, c);
            e.correr.registrar(resultado);
            crate::redesenhar(app, e);
        });
    }
    fn indice(i: i32, o_que: &str) -> Result<usize, String> {
        usize::try_from(i).map_err(|_| format!("{o_que} desconhecida."))
    }

    {
        let ctx = ctx.clone();
        ui.on_quantidade_aceita(move |texto| {
            rodar(&ctx, |e, c| {
                mudar_quantidade(&mut e.projeto.sessao, c, texto.as_str())
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_largura_aceita(move |i, texto| {
            rodar(&ctx, |e, c| {
                mudar_largura(
                    &mut e.projeto.sessao,
                    c,
                    indice(i, "Folha")?,
                    texto.as_str(),
                )
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_largura_solta(move |i| {
            rodar(&ctx, |e, c| {
                soltar_largura(&mut e.projeto.sessao, c, indice(i, "Folha")?)
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_montagem_escolhida(move |i| {
            rodar(&ctx, |e, c| {
                let opcao = e
                    .correr
                    .painel
                    .as_ref()
                    .and_then(|p| montagens(p).into_iter().nth(indice(i, "Opção").ok()?))
                    .ok_or("Essa montagem não vale mais; tente de novo.")?;
                escolher_montagem(&mut e.projeto.sessao, c, opcao.montagem)
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_trilho_escolhido(move |i| {
            rodar(&ctx, |e, c| {
                let opcao = e
                    .correr
                    .opcoes
                    .trilhos
                    .get(indice(i, "Opção")?)
                    .cloned()
                    .ok_or("Esse trilho não vale mais; tente de novo.")?;
                escolher_trilho(&mut e.projeto.sessao, e.catalogo.catalogo(), c, &opcao)
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_roldanas_escolhidas(move |i| {
            rodar(&ctx, |e, c| {
                let opcao = e
                    .correr
                    .opcoes
                    .roldanas
                    .get(indice(i, "Opção")?)
                    .cloned()
                    .ok_or("Essas roldanas não valem mais; tente de novo.")?;
                escolher_roldanas(&mut e.projeto.sessao, e.catalogo.catalogo(), c, &opcao)
            });
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_puxador_escolhido(move |i| {
            rodar(&ctx, |e, c| {
                let opcao = e
                    .correr
                    .opcoes
                    .puxadores
                    .get(indice(i, "Opção")?)
                    .cloned()
                    .ok_or("Esse puxador não vale mais; tente de novo.")?;
                escolher_puxador(&mut e.projeto.sessao, e.catalogo.catalogo(), c, &opcao)
            });
        });
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::gaveteiro_ui::fixtura::catalogo;
    use editor::{PedidoDeInsercao, PontoDePartida};

    fn pedido() -> PedidoDeInsercao {
        PedidoDeInsercao {
            partida: PontoDePartida::RoupeiroDeCorrer,
            nome: None,
            ambiente: None,
            material_caixa: "MDF-B18".into(),
            material_fundo: "MDF-B06".into(),
            material_frente: "MDF-B18".into(),
            fita_caixa: Some("FITA-B".into()),
            fita_frente: Some("FITA-B".into()),
            minifix: Some("MINIFIX".into()),
            cavilha: Some("CAVILHA".into()),
            parafuso: None,
            suporte_prateleira: Some("SUPORTE".into()),
            dobradica: Some("DOB-35".into()),
            puxador: Some("PUX-128".into()),
            pistao: None,
            trilho: Some("TRILHO".into()),
            ligacao: None,
            ferragem_de_canto: None,
            roldanas: Some("ROLDANA".into()),
            corredica: None,
            larguras: [None; 3],
        }
    }

    fn catalogo_com_correr() -> CatalogoDaEmpresa {
        catalogo()
    }

    fn sessao() -> (Sessao, CorrerRef, CatalogoDaEmpresa) {
        let c = catalogo_com_correr();
        let mut s = Sessao::nova();
        let m = s.inserir_movel_de_partida(&pedido(), &c).unwrap();
        (
            s,
            CorrerRef {
                movel: m,
                frente: 2,
            },
            c,
        )
    }

    #[test]
    fn mm_do_campo_nao_agrupa_milhar() {
        assert_eq!(mm_do_campo(Medida::de_mm(720.0).unwrap()), "720");
        assert_eq!(mm_do_campo(Medida::de_mm(1780.0).unwrap()), "1780");
        assert_eq!(mm_do_campo(Medida::de_mm(582.5).unwrap()), "582,5");
    }

    #[test]
    fn refazer_sobe_a_geracao_sem_apagar_erro_nem_pendencias() {
        let mut e = EstadoDoCorrer::default();
        e.registrar(Ok(vec!["pendencia".to_string()]));
        e.erro = "recusa".to_string();
        let g = e.geracao;
        e.refazer();
        assert_eq!(e.geracao, g + 1);
        assert_eq!(e.erro, "recusa");
        assert_eq!(e.pendencias, vec!["pendencia".to_string()]);
    }

    #[test]
    fn textos_do_painel_do_roupeiro() {
        let (mut s, c, _) = sessao();
        let p = s.painel_das_portas_de_correr(c).unwrap();
        let t = textos(&p);
        assert!(t.titulo.contains("2 folhas"), "{}", t.titulo);
        assert_eq!(t.quantidade, "2");
        assert_eq!(t.folhas.len(), 2);
        assert_eq!(t.folhas[0].rotulo, "Folha 1");
        assert!(t.folhas[0].detalhe.starts_with("plano 1"), "{:?}", t.folhas);
        assert!(t.folhas[1].detalhe.starts_with("plano 2"), "{:?}", t.folhas);
        assert!(!t.folhas[0].fixa && !t.folhas[0].valor.is_empty());
        assert!(t.resumo.starts_with("Trilho de "), "{}", t.resumo);
        assert!(t.avisos.is_empty());
    }

    #[test]
    fn quantidade_e_largura_pelo_painel_e_recusas_com_frase() {
        let (mut s, c, _) = sessao();
        assert!(mudar_quantidade(&mut s, c, "3").is_ok());
        assert_eq!(s.painel_das_portas_de_correr(c).unwrap().folhas.len(), 3);
        for texto in ["1", "7", "abc", ""] {
            assert_eq!(
                mudar_quantidade(&mut s, c, texto).unwrap_err(),
                "Informe um número inteiro de 2 a 6."
            );
        }
        mudar_largura(&mut s, c, 0, "72cm").unwrap();
        let t = textos(&s.painel_das_portas_de_correr(c).unwrap());
        assert_eq!(t.folhas[0].valor, "720");
        assert!(t.folhas[0].fixa);
        assert!(t.folhas[0].detalhe.contains("largura fixa"));
        assert!(mudar_largura(&mut s, c, 0, "abc").is_err());
        soltar_largura(&mut s, c, 0).unwrap();
        let t = textos(&s.painel_das_portas_de_correr(c).unwrap());
        assert!(!t.folhas[0].fixa);
        // Desfazer volta uma ação por vez.
        s.desfazer();
        assert!(textos(&s.painel_das_portas_de_correr(c).unwrap()).folhas[0].fixa);
    }

    #[test]
    fn montagem_por_dentro_e_por_fora_pelo_painel() {
        let (mut s, c, _) = sessao();
        let p = s.painel_das_portas_de_correr(c).unwrap();
        let m = montagens(&p);
        assert_eq!(m.len(), 2);
        assert!(m[0].ativo && !m[1].ativo, "{m:?}");
        assert_eq!(m[1].texto, "Por fora");
        assert!(textos(&p).resumo.contains("ocupa 50 mm da frente da caixa"));
        // Por fora: o resumo fala do avanço do tampo e da base, e a lista marca "Por fora".
        escolher_montagem(&mut s, c, MontagemCorrer::Externa).unwrap();
        let p = s.painel_das_portas_de_correr(c).unwrap();
        let m = montagens(&p);
        assert!(!m[0].ativo && m[1].ativo, "{m:?}");
        let resumo = textos(&p).resumo;
        assert!(
            resumo.contains("o tampo e a base avançam 45 mm para a frente"),
            "{resumo}"
        );
        // Desfaz como uma ação.
        s.desfazer();
        assert!(montagens(&s.painel_das_portas_de_correr(c).unwrap())[0].ativo);
    }

    #[test]
    fn listas_de_ferragem_e_troca_pelo_catalogo() {
        let (mut s, c, cat) = sessao();
        let p = s.painel_das_portas_de_correr(c).unwrap();
        let o = opcoes(&s, &cat, &p);
        assert!(o.trilhos.iter().any(|x| x.ativo && x.detalhe == "TRILHO"));
        // O trilho do catálogo que o projeto não tem vem como opção e entra no projeto ao trocar.
        let outro = o
            .trilhos
            .iter()
            .find(|x| x.detalhe.starts_with("TRILHO-B"))
            .cloned()
            .expect("trilho do catálogo");
        escolher_trilho(&mut s, &cat, c, &outro).unwrap();
        let p = s.painel_das_portas_de_correr(c).unwrap();
        let o = opcoes(&s, &cat, &p);
        assert!(o.trilhos.iter().any(|x| x.ativo && x.detalhe == "TRILHO-B"));
        // "Sem roldanas" é a primeira opção da lista de roldanas.
        assert_eq!(o.roldanas[0].texto, "Sem roldanas");
        escolher_roldanas(&mut s, &cat, c, &o.roldanas[0]).unwrap();
        let p = s.painel_das_portas_de_correr(c).unwrap();
        assert_eq!(p.roldanas, None);
        // Puxador: o item do projeto serve; o da regra errada não está na lista.
        let o = opcoes(&s, &cat, &p);
        assert_eq!(o.puxadores[0].texto, "Sem puxador");
        assert!(o.puxadores.iter().all(|x| !x.detalhe.starts_with("TRILHO")));
    }

    #[test]
    fn a_fabricacao_nomeia_as_folhas_e_compra_trilho_e_roldanas() {
        let (mut s, c, _) = sessao();
        mudar_quantidade(&mut s, c, "3").unwrap();
        let perfil = fabricacao::perfis_de_fabrica().remove(0);
        // A lista não passa pela verificação (o DXF é que seria bloqueado: a regra do trilho de
        // proposta não está conferida com a ficha técnica).
        let pecas = fabricacao::pecas_do_projeto(s.projeto(), &perfil);
        let compras = fabricacao::ferragens_do_projeto(s.projeto(), &perfil);
        let lista = String::from_utf8(fabricacao::escrever_lista(
            s.projeto(),
            &perfil,
            &pecas,
            &compras,
        ))
        .unwrap();
        let folhas: Vec<_> = lista
            .lines()
            .filter(|l| l.contains("Porta de correr"))
            .collect();
        assert!(!folhas.is_empty(), "{lista}");
        let ferragens: Vec<_> = lista.lines().filter(|l| l.contains(";Ferragem;")).collect();
        let trilho = ferragens.iter().find(|l| l.contains(";Trilho "));
        let roldanas = ferragens.iter().find(|l| l.contains(";Roldanas;"));
        assert!(trilho.is_some(), "{ferragens:?}");
        // O trilho leva o comprimento no nome e as roldanas saem uma por folha.
        assert!(trilho.unwrap().contains(";Trilho 1764;2;"), "{trilho:?}");
        assert!(roldanas.unwrap().contains(";Roldanas;3;"), "{roldanas:?}");
    }
}
