//! O diálogo "Completar com o catálogo": o móvel desenhado no iPad chega ao Windows com chapas
//! provisórias e sem ferragem de montagem. O painel do móvel mostra o que falta e o botão; o
//! diálogo põe nove campos do catálogo (os mesmos do "Inserir móvel"), a pessoa confere e confirma.
//!
//! Aqui se guarda só a **escolha** da pessoa e se monta o [`PedidoDeCompletar`]; quem confere o
//! pedido contra o catálogo e aplica a conta é `Sessao::completar_com_o_catalogo`, num passo só de
//! desfazer. A janela é a de `inserir_ui`: o estado não toca no Slint, e a ligação fica embaixo.

use std::collections::BTreeMap;
use std::time::Duration;

use catalogo::CatalogoDaEmpresa;
use editor::{CampoDeCompletar, PedidoDeCompletar, Sessao, SituacaoDoCampo};
use modelo::{Id, Movel};
use slint::{ComponentHandle, ModelRc, VecModel};

use crate::arquivo_ui::Ctx;
use crate::inserir_ui::{Campo, campos_do_catalogo, texto_do};
use crate::{CompletarUi, Estado, Janela, LinhaCompletarUi};

/// O diálogo aberto: o que a janela mostra e a escolha da pessoa.
#[derive(Default)]
pub struct EstadoDeCompletar {
    pub aberta: bool,
    movel: Option<Id<Movel>>,
    nome: String,
    /// Os nove campos, na ordem de `CampoDeCompletar::TODOS`.
    linhas: Vec<Linha>,
    /// Quantos outros móveis também faltam algo (a caixa de marcar aparece com um ou mais).
    outros: usize,
    marcado: bool,
    erro: String,
}

struct Linha {
    campo: CampoDeCompletar,
    /// O campo do catálogo: as opções e a escolha atual (sem escolha, é "(nenhum)").
    escolha: Campo,
    /// `Some(texto)`: o móvel já tem material ou ferragem neste campo; não troca.
    travado: Option<String>,
}

/// O que a janela mostra de um campo.
#[derive(Debug, PartialEq, Eq)]
pub struct LinhaTela {
    pub rotulo: String,
    pub valor: String,
    pub pode_trocar: bool,
    pub travado: bool,
}

impl EstadoDeCompletar {
    /// Abre o diálogo para o `movel`. `false` (e não abre) se o móvel não existe, é livre ou não
    /// tem campo nenhum para completar. Os campos vazios começam na escolha do catálogo (a mesma do
    /// "Inserir móvel"), salvo a fita de uma chapa que não é provisória: começa em "(nenhum)". Um
    /// campo que falta e tem opção abre na primeira opção, mesmo que o "Inserir móvel" o deixasse
    /// vazio (o parafuso, numa junção de parafuso). Os campos que o móvel já tem ficam travados com
    /// o código e o nome que ele usa.
    pub fn abrir(
        &mut self,
        sessao: &Sessao,
        catalogo: &CatalogoDaEmpresa,
        movel: Id<Movel>,
    ) -> bool {
        let situacoes = sessao.campos_de_completar(movel);
        if situacoes.is_empty() {
            return false;
        }
        let campos = campos_do_catalogo(catalogo);
        let faltam = sessao.falta_no_movel(movel);
        let mut linhas = Vec::with_capacity(situacoes.len());
        for (i, (campo, situacao)) in situacoes.into_iter().enumerate() {
            let mut escolha = campos[i].clone();
            let travado = match situacao {
                SituacaoDoCampo::Tem { codigo, nome } => Some(texto_do(&codigo, &nome)),
                SituacaoDoCampo::Vazio { chapa_provisoria } => {
                    let fita = matches!(
                        campo,
                        CampoDeCompletar::FitaCaixa | CampoDeCompletar::FitaFrente
                    );
                    if fita && !chapa_provisoria {
                        escolha.atual = None;
                    }
                    // O minifix que a junção do móvel não usa começa em "(nenhum)", como o de fora.
                    if campo == CampoDeCompletar::Minifix && !faltam.contains(&campo) {
                        escolha.atual = None;
                    }
                    // O que falta e tem opção abre na primeira (o parafuso vazio do "Inserir" também).
                    if faltam.contains(&campo)
                        && escolha.atual.is_none()
                        && !escolha.opcoes.is_empty()
                    {
                        escolha.atual = Some(0);
                    }
                    None
                }
            };
            linhas.push(Linha {
                campo,
                escolha,
                travado,
            });
        }
        self.movel = Some(movel);
        self.nome = sessao.nome_com_numero(movel);
        self.linhas = linhas;
        self.outros = sessao.outros_moveis_a_completar(movel).len();
        self.marcado = false;
        self.erro.clear();
        self.aberta = true;
        true
    }

    /// Fecha o diálogo e esquece a escolha.
    pub fn fechar(&mut self) {
        self.aberta = false;
        self.movel = None;
        self.linhas.clear();
        self.erro.clear();
    }

    /// Os nove campos como a janela mostra.
    pub fn campos_tela(&self) -> Vec<LinhaTela> {
        self.linhas
            .iter()
            .map(|l| match &l.travado {
                Some(texto) => LinhaTela {
                    rotulo: l.escolha.rotulo.to_owned(),
                    valor: texto.clone(),
                    pode_trocar: false,
                    travado: true,
                },
                None => LinhaTela {
                    rotulo: l.escolha.rotulo.to_owned(),
                    valor: l.escolha.texto(),
                    pode_trocar: l.escolha.pode_trocar(),
                    travado: false,
                },
            })
            .collect()
    }

    /// Passa a opção do campo `indice` para a seguinte (`passo` = 1) ou a anterior (`-1`). Campo
    /// travado não muda.
    pub fn ciclar(&mut self, indice: usize, passo: i32) {
        let Some(linha) = self.linhas.get_mut(indice) else {
            return;
        };
        if linha.travado.is_some() {
            return;
        }
        linha.escolha.ciclar(passo);
    }

    /// Marca ou desmarca "Aplicar também aos outros móveis a completar". Sem outros, não marca.
    pub fn marcar_outros(&mut self, marcado: bool) {
        self.marcado = marcado && self.outros > 0;
    }

    /// A caixa dos outros móveis: "" sem outros; com um, "…ao outro móvel…"; com mais, "…aos
    /// outros N móveis…".
    pub fn texto_dos_outros(&self) -> String {
        match self.outros {
            0 => String::new(),
            1 => "Aplicar também ao outro móvel a completar".to_owned(),
            n => format!("Aplicar também aos outros {n} móveis a completar"),
        }
    }

    /// Há campo de chapa vazio e o catálogo não tem nenhuma chapa: não há com o que completar.
    pub fn sem_chapas(&self) -> bool {
        self.linhas.iter().any(|l| {
            l.travado.is_none()
                && matches!(
                    l.campo,
                    CampoDeCompletar::Caixa | CampoDeCompletar::Fundo | CampoDeCompletar::Frente
                )
                && l.escolha.opcoes.is_empty()
        })
    }

    /// O aviso que a janela mostra quando não há chapas; `""` se há.
    pub fn aviso_sem_chapas(&self) -> &'static str {
        if self.sem_chapas() {
            "O catálogo da empresa está sem chapas, e é delas que o móvel sai. Cancele e traga a sua planilha em Móveis > Catálogo da empresa."
        } else {
            ""
        }
    }

    /// O pedido para a sessão: só os campos vazios com escolha entram. `None` se o diálogo não
    /// está aberto.
    pub fn pedido(&self) -> Option<PedidoDeCompletar> {
        if !self.aberta {
            return None;
        }
        let movel = self.movel?;
        let escolhas: BTreeMap<CampoDeCompletar, String> = self
            .linhas
            .iter()
            .filter(|l| l.travado.is_none())
            .filter_map(|l| {
                l.escolha
                    .atual
                    .map(|a| (l.campo, l.escolha.opcoes[a].0.clone()))
            })
            .collect();
        Some(PedidoDeCompletar {
            movel,
            escolhas,
            outros: self.marcado,
        })
    }

    /// Confirma: completa o móvel (e os outros, se marcados). Certo, fecha e devolve o móvel, os
    /// avisos e as pendências para o painel (cada lista à parte). Erro, continua aberto com o texto
    /// do erro e devolve `None`.
    pub fn confirmar(
        &mut self,
        sessao: &mut Sessao,
        catalogo: &CatalogoDaEmpresa,
    ) -> Option<(Id<Movel>, Vec<String>, Vec<String>)> {
        let pedido = self.pedido()?;
        match sessao.completar_com_o_catalogo(&pedido, catalogo) {
            Ok(resultado) => {
                self.fechar();
                Some((pedido.movel, resultado.avisos, resultado.pendencias))
            }
            Err(erro) => {
                self.erro = erro.to_string();
                None
            }
        }
    }
}

/// Copia o estado do diálogo para a janela.
pub fn espelhar(app: &Janela, e: &EstadoDeCompletar) {
    let ui = app.global::<CompletarUi>();
    ui.set_aberta(e.aberta);
    if !e.aberta {
        return;
    }
    ui.set_nome(e.nome.as_str().into());
    ui.set_linhas(ModelRc::new(VecModel::from(
        e.campos_tela()
            .into_iter()
            .map(|l| LinhaCompletarUi {
                rotulo: l.rotulo.into(),
                valor: l.valor.into(),
                pode_trocar: l.pode_trocar,
                travado: l.travado,
            })
            .collect::<Vec<_>>(),
    )));
    ui.set_outros_texto(e.texto_dos_outros().into());
    ui.set_outros_marcado(e.marcado);
    ui.set_erro(e.erro.as_str().into());
    ui.set_aviso_sem_chapas(e.aviso_sem_chapas().into());
    ui.set_sem_chapas(e.sem_chapas());
}

/// Liga os callbacks do diálogo e o botão "Completar com o catálogo" do painel do móvel.
pub fn ligar(ctx: &Ctx) {
    let Some(app) = ctx.app.upgrade() else { return };
    let ui = app.global::<CompletarUi>();

    fn mudar(ctx: &Ctx, f: impl FnOnce(&mut Estado)) {
        ctx.com_estado_e_janela(|app, e| {
            f(e);
            espelhar(app, &e.completar);
            crate::redesenhar(app, e);
        });
    }

    {
        let ctx = ctx.clone();
        ui.on_ciclar(move |indice, passo| {
            mudar(&ctx, |e| e.completar.ciclar(indice.max(0) as usize, passo));
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_marcar_outros(move |marcado| {
            mudar(&ctx, |e| e.completar.marcar_outros(marcado));
        });
    }
    {
        let ctx = ctx.clone();
        ui.on_cancelar(move || mudar(&ctx, |e| e.completar.fechar()));
    }
    {
        let ctx = ctx.clone();
        ui.on_confirmar(move || {
            ctx.com_estado_e_janela(|app, e| {
                if let Some((movel, avisos, pendencias)) = e
                    .completar
                    .confirmar(&mut e.projeto.sessao, e.catalogo.catalogo())
                {
                    // Os avisos e as pendências vão para o painel do móvel completado.
                    e.painel_movel.mostrar_depois_de_completar(
                        movel,
                        avisos,
                        pendencias,
                        e.projeto.sessao.versao_do_projeto(),
                    );
                }
                espelhar(app, &e.completar);
                crate::redesenhar(app, e);
            });
        });
    }

    // Só em compilações de teste (capturas de tela sob Xvfb, onde ninguém clica).
    // `AXIORDOS_TESTE_COMPLETAR=painel` seleciona o primeiro móvel que falta algo;
    // `=abrir` seleciona e abre a janela; `=confirmar` seleciona, abre, marca os outros e confirma;
    // `=sozinho` faz o mesmo que `=confirmar`, mas sem marcar os outros (só o móvel selecionado).
    // Espera o projeto da linha de comando abrir (a abertura roda em segundo plano).
    if cfg!(debug_assertions)
        && let Some(modo) = std::env::var("AXIORDOS_TESTE_COMPLETAR")
            .ok()
            .filter(|m| !m.is_empty())
    {
        agendar_gancho(ctx.clone(), modo, Duration::from_millis(1500), 40);
    }
}

/// Roda o gancho de teste quando não há abertura de projeto em curso; tenta de novo a cada 250 ms,
/// até `tentativas` vezes.
fn agendar_gancho(ctx: Ctx, modo: String, atraso: Duration, tentativas: u32) {
    slint::Timer::single_shot(atraso, move || {
        let mut feito = false;
        ctx.com_estado_e_janela(|app, e| {
            if e.abertura_em_curso.is_none() {
                gancho_de_teste(app, e, &modo);
                feito = true;
            }
        });
        if !feito && tentativas > 0 {
            agendar_gancho(ctx, modo, Duration::from_millis(250), tentativas - 1);
        }
    });
}

/// O gancho de `AXIORDOS_TESTE_COMPLETAR` (ver [`ligar`]): escolhe o primeiro móvel com falta.
fn gancho_de_teste(app: &Janela, e: &mut Estado, modo: &str) {
    let sessao = &e.projeto.sessao;
    let Some(movel) = sessao
        .projeto()
        .moveis()
        .iter()
        .map(|(id, _)| id)
        .find(|m| !sessao.falta_no_movel(*m).is_empty())
    else {
        return;
    };
    let primeira_chapa = e
        .projeto
        .sessao
        .projeto()
        .chapas_do_movel(movel)
        .map(|(id, _)| id)
        .next();
    if let Some(chapa) = primeira_chapa {
        e.projeto.sessao.selecionar_chapa(movel, chapa);
    }
    if modo != "painel"
        && e.completar
            .abrir(&e.projeto.sessao, e.catalogo.catalogo(), movel)
    {
        if modo == "confirmar" || modo == "sozinho" {
            e.completar.marcar_outros(modo == "confirmar");
            if let Some((m, avisos, pendencias)) = e
                .completar
                .confirmar(&mut e.projeto.sessao, e.catalogo.catalogo())
            {
                e.painel_movel.mostrar_depois_de_completar(
                    m,
                    avisos,
                    pendencias,
                    e.projeto.sessao.versao_do_projeto(),
                );
            }
        }
        espelhar(app, &e.completar);
    }
    crate::redesenhar(app, e);
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::inserir_ui::EstadoDeInsercao;
    use crate::movel_ui::testes::{catalogo as catalogo_windows, item, pedido as pedido_windows};
    use editor::{PedidoDeInsercao, PontoDePartida};
    use modelo::{
        CODIGO_A_DEFINIR, CODIGO_A_DEFINIR_FUNDO, JuncaoCaixa, Material, Medida, TipoMaterial,
    };

    fn chapa(codigo: &str, nome: &str, espessura_mm: i32) -> Material {
        Material {
            nome: nome.into(),
            codigo: codigo.into(),
            revisao: 1,
            codigos_externos: Default::default(),
            tipo: TipoMaterial::Chapa {
                espessura: Medida::de_decimos(espessura_mm * 10),
                comprimento: Medida::de_decimos(27500),
                largura: Medida::de_decimos(18500),
                tem_veio: false,
                refilo: Medida::ZERO,
            },
            cor: None,
            textura: None,
            aparencia: None,
        }
    }

    /// Uma chapa de 300 x 200 mm, pequena demais para as peças do balcão.
    fn chapa_pequena(codigo: &str) -> Material {
        Material {
            tipo: TipoMaterial::Chapa {
                espessura: Medida::de_decimos(180),
                comprimento: Medida::de_decimos(3000),
                largura: Medida::de_decimos(2000),
                tem_veio: false,
                refilo: Medida::ZERO,
            },
            ..chapa(codigo, "Chapa pequena", 18)
        }
    }

    /// As chapas provisórias do iPad (18 mm e 6 mm), sem fita nem ferragem.
    fn chapas_a_definir() -> Vec<Material> {
        vec![
            chapa(CODIGO_A_DEFINIR, "A definir 18 mm", 18),
            chapa(CODIGO_A_DEFINIR_FUNDO, "A definir 6 mm", 6),
        ]
    }

    /// O catálogo de teste sem as chapas do iPad: só o que o "Completar" vai usar.
    fn catalogo_completo() -> CatalogoDaEmpresa {
        catalogo_windows()
    }

    /// O pedido do balcão com as chapas provisórias e nenhuma ferragem nem fita.
    fn pedido_do_ipad() -> PedidoDeInsercao {
        PedidoDeInsercao {
            partida: PontoDePartida::Balcao,
            material_caixa: CODIGO_A_DEFINIR.into(),
            material_fundo: CODIGO_A_DEFINIR_FUNDO.into(),
            material_frente: CODIGO_A_DEFINIR.into(),
            fita_caixa: None,
            fita_frente: None,
            minifix: None,
            cavilha: None,
            parafuso: None,
            suporte_prateleira: None,
            dobradica: None,
            puxador: None,
            pistao: None,
            trilho: None,
            roldanas: None,
            ligacao: None,
            ferragem_de_canto: None,
            corredica: None,
            ..pedido_windows()
        }
    }

    /// Um móvel "do iPad": balcão com as chapas provisórias, inserido com o catálogo de teste sem
    /// ferragem (o catálogo tem só as duas chapas).
    fn movel_do_ipad() -> (Sessao, Id<Movel>) {
        let mut s = Sessao::nova();
        let c = CatalogoDaEmpresa {
            materiais: chapas_a_definir(),
            ..CatalogoDaEmpresa::default()
        };
        let m = s.inserir_movel_de_partida(&pedido_do_ipad(), &c).unwrap();
        (s, m)
    }

    /// Um balcão com a caixa no Windows (MDF-B18, já escolhida) e a frente e o fundo provisórios:
    /// a caixa vem travada e a fita da caixa começa em "(nenhum)".
    fn movel_misto() -> (Sessao, Id<Movel>) {
        let mut s = Sessao::nova();
        let mut c = catalogo_completo();
        c.materiais.extend(chapas_a_definir());
        let pedido = PedidoDeInsercao {
            material_fundo: CODIGO_A_DEFINIR_FUNDO.into(),
            material_frente: CODIGO_A_DEFINIR.into(),
            fita_caixa: None,
            ..pedido_windows()
        };
        let m = s.inserir_movel_de_partida(&pedido, &c).unwrap();
        (s, m)
    }

    fn abrir(s: &Sessao, c: &CatalogoDaEmpresa, m: Id<Movel>) -> EstadoDeCompletar {
        let mut e = EstadoDeCompletar::default();
        assert!(e.abrir(s, c, m), "o móvel do iPad tem o que completar");
        e
    }

    #[test]
    fn abre_com_os_nove_campos_na_ordem_e_as_escolhas_iniciais_sao_as_do_inserir() {
        let (s, m) = movel_do_ipad();
        let c = catalogo_completo();
        let e = abrir(&s, &c, m);
        let tela = e.campos_tela();
        assert_eq!(tela.len(), 9);
        let mut inserir = EstadoDeInsercao::default();
        inserir.abrir(&c);
        let do_inserir = inserir.campos();
        for (i, (linha, esperada)) in tela.iter().zip(&do_inserir).enumerate() {
            assert_eq!(linha.rotulo, esperada.rotulo, "campo {i}");
            assert_eq!(linha.valor, esperada.valor, "campo {i}");
            assert_eq!(linha.pode_trocar, esperada.pode_trocar, "campo {i}");
            assert!(!linha.travado, "campo {i} do iPad está vazio");
        }
        assert_eq!(tela[0].rotulo, "Chapa da caixa");
        assert_eq!(tela[8].rotulo, "Suporte de prateleira");
        // A chapa do fundo começa na mais fina, como no "Inserir móvel".
        assert_eq!(tela[1].valor, "MDF-B06 · MDF Branco 6");
    }

    #[test]
    fn campo_travado_mostra_codigo_e_nome_nao_cicla_e_nao_entra_no_pedido() {
        let (s, m) = movel_misto();
        let c = catalogo_completo();
        let mut e = abrir(&s, &c, m);
        let tela = e.campos_tela();
        // A caixa já é do Windows: travada, com "CÓDIGO · Nome", sem setas.
        assert!(tela[0].travado);
        assert_eq!(tela[0].valor, "MDF-B18 · MDF Branco 18");
        assert!(!tela[0].pode_trocar);
        e.ciclar(0, 1);
        assert_eq!(
            e.campos_tela()[0].valor,
            "MDF-B18 · MDF Branco 18",
            "não cicla"
        );
        let pedido = e.pedido().unwrap();
        assert!(
            !pedido.escolhas.contains_key(&CampoDeCompletar::Caixa),
            "o campo travado não entra no pedido"
        );
        // A fita da caixa: a chapa é de material escolhido, não provisória, então começa em "(nenhum)".
        let fita = &e.campos_tela()[3];
        assert!(!fita.travado);
        assert_eq!(fita.valor, "(nenhum)");
        assert!(fita.pode_trocar);
        e.ciclar(3, 1);
        assert_eq!(e.campos_tela()[3].valor, "FITA-B · Fita branca");
        assert_eq!(
            e.pedido()
                .unwrap()
                .escolhas
                .get(&CampoDeCompletar::FitaCaixa),
            Some(&"FITA-B".to_owned())
        );
    }

    #[test]
    fn confirmar_completa_fecha_devolve_as_frases_e_desfazer_volta() {
        let (mut s, m) = movel_do_ipad();
        let c = catalogo_completo();
        let mut e = abrir(&s, &c, m);
        let (movel, _avisos, _pendencias) = e.confirmar(&mut s, &c).expect("completa");
        assert_eq!(movel, m);
        assert!(!e.aberta, "fecha ao confirmar");
        assert!(e.erro.is_empty());
        assert!(s.falta_no_movel(m).is_empty());
        assert_eq!(crate::movel_ui::montar(&s, &c, m).unwrap().falta, "");
        // Um desfazer devolve o móvel ao que era: volta a faltar.
        assert!(s.desfazer().is_some());
        assert!(!s.falta_no_movel(m).is_empty());
    }

    /// Põe na chapa da caixa o código `codigo`, andando pelas opções (no máximo uma volta).
    fn escolher_chapa(e: &mut EstadoDeCompletar, codigo: &str) {
        let n = e.linhas[0].escolha.opcoes.len();
        for _ in 0..=n {
            let atual = e.linhas[0]
                .escolha
                .atual
                .map(|a| e.linhas[0].escolha.opcoes[a].0.clone());
            if atual.as_deref() == Some(codigo) {
                return;
            }
            e.ciclar(0, 1);
        }
        panic!("o catálogo não tem {codigo}");
    }

    #[test]
    fn recusa_continua_aberta_com_o_erro_e_o_projeto_nao_muda() {
        let (mut s, m) = movel_do_ipad();
        // Uma chapa pequena (300 x 200 mm) no catálogo: as peças do balcão não cabem nela.
        let mut c = catalogo_completo();
        c.materiais.push(chapa_pequena("MDF-PEQ"));
        let mut e = abrir(&s, &c, m);
        let antes = s.falta_no_movel(m);
        escolher_chapa(&mut e, "MDF-PEQ");
        assert!(e.confirmar(&mut s, &c).is_none());
        assert!(e.aberta, "continua aberta");
        assert!(!e.erro.is_empty(), "mostra o erro");
        assert_eq!(s.falta_no_movel(m), antes, "o projeto não mudou");
        // Troca para a de 18 mm do catálogo e confirma: dá certo e o erro some.
        escolher_chapa(&mut e, "MDF-B18");
        assert!(e.confirmar(&mut s, &c).is_some());
        assert!(e.erro.is_empty() && !e.aberta);
    }

    #[test]
    fn texto_dos_outros_e_a_marcacao_que_leva_os_dois() {
        // Um só: sem outros, a caixa não aparece.
        let (mut s, m) = movel_do_ipad();
        let c = catalogo_completo();
        let mut e = abrir(&s, &c, m);
        assert_eq!(e.texto_dos_outros(), "");
        e.marcar_outros(true);
        assert!(!e.pedido().unwrap().outros, "sem outros, não marca");

        // Mais um móvel do iPad: o texto fala no outro móvel.
        s.inserir_movel_de_partida(
            &pedido_do_ipad(),
            &CatalogoDaEmpresa {
                materiais: chapas_a_definir(),
                ..CatalogoDaEmpresa::default()
            },
        )
        .unwrap();
        let e = abrir(&s, &c, m);
        assert_eq!(
            e.texto_dos_outros(),
            "Aplicar também ao outro móvel a completar"
        );

        // Mais dois: fala nos outros dois.
        s.inserir_movel_de_partida(
            &pedido_do_ipad(),
            &CatalogoDaEmpresa {
                materiais: chapas_a_definir(),
                ..CatalogoDaEmpresa::default()
            },
        )
        .unwrap();
        let mut e = abrir(&s, &c, m);
        assert_eq!(
            e.texto_dos_outros(),
            "Aplicar também aos outros 2 móveis a completar"
        );
        // Marcado, a confirmação leva os três.
        e.marcar_outros(true);
        assert!(e.pedido().unwrap().outros);
        assert!(e.confirmar(&mut s, &c).is_some());
        assert!(s.outros_moveis_a_completar(m).is_empty());
        assert!(s.falta_no_movel(m).is_empty());
    }

    #[test]
    fn catalogo_vazio_mostra_sem_chapas_e_o_pedido_nao_estraga_nada() {
        let (mut s, m) = movel_do_ipad();
        let vazio = CatalogoDaEmpresa::default();
        let mut e = abrir(&s, &vazio, m);
        assert!(e.sem_chapas());
        assert!(e.aviso_sem_chapas().contains("sem chapas"));
        // O pedido sai, mas sem as chapas que faltam.
        assert!(e.pedido().is_some());
        assert!(e.confirmar(&mut s, &vazio).is_none());
        assert!(!e.erro.is_empty());
        assert!(e.aberta);
        assert!(!s.falta_no_movel(m).is_empty(), "o projeto não mudou");
    }

    #[test]
    fn movel_livre_ou_apagado_nao_abre() {
        let c = catalogo_completo();
        // Livre: a mesma peça sem receita.
        let (s, m) = movel_do_ipad();
        let mut projeto = s.projeto().clone();
        let chapas: Vec<_> = projeto.chapas_do_movel(m).map(|(id, _)| id).collect();
        let ferragens: Vec<_> = projeto.ferragens_do_movel(m).map(|(id, _)| id).collect();
        projeto
            .transacao("tirar a receita", |tx| {
                for c in chapas {
                    tx.remover_chapa_em_cascata(c)?;
                }
                for f in ferragens {
                    tx.remover_ferragem_em_cascata(f)?;
                }
                tx.alterar(m, |mv| {
                    mv.receita = None;
                })
            })
            .unwrap();
        let livre = Sessao::com_projeto(projeto);
        let mut e = EstadoDeCompletar::default();
        assert!(!e.abrir(&livre, &c, m));
        assert!(!e.aberta);

        // Apagado com a janela aberta: o confirmar mostra o erro e não entra em pânico.
        let (mut s, m) = movel_do_ipad();
        let mut e = abrir(&s, &c, m);
        assert!(s.desfazer().is_some(), "desfaz a inserção do móvel");
        assert!(e.confirmar(&mut s, &c).is_none());
        assert!(e.aberta);
        assert!(!e.erro.is_empty());
        // E com o móvel apagado, abrir de novo não abre.
        let mut outro = EstadoDeCompletar::default();
        assert!(!outro.abrir(&s, &c, m));
    }

    #[test]
    fn o_botao_so_leva_a_escolha_das_linhas_vazias() {
        // Quebra de propósito (a): se o campo travado entrasse no pedido, este teste falharia.
        let (s, m) = movel_misto();
        let c = catalogo_completo();
        let e = abrir(&s, &c, m);
        assert!(e.campos_tela()[0].travado);
        assert!(
            !e.pedido()
                .unwrap()
                .escolhas
                .contains_key(&CampoDeCompletar::Caixa)
        );
    }

    /// Um balcão do iPad com a junção de parafuso: o minifix não faz parte dessa junção.
    fn movel_de_parafuso() -> (Sessao, Id<Movel>) {
        let (s, m) = movel_do_ipad();
        let mut p = s.projeto().clone();
        p.transacao("junção de parafuso", |tx| {
            tx.alterar(m, |mv: &mut Movel| {
                if let Some(r) = mv.receita.as_mut() {
                    r.padrao.juncao = JuncaoCaixa::Parafuso;
                }
            })
        })
        .unwrap();
        (Sessao::com_projeto(p), m)
    }

    #[test]
    fn juncao_de_parafuso_sem_minifix_abre_o_minifix_em_nenhum() {
        let (s, m) = movel_de_parafuso();
        let c = catalogo_completo();
        let e = abrir(&s, &c, m);
        let tela = e.campos_tela();
        assert_eq!(tela[5].rotulo, "Minifix");
        assert_eq!(tela[5].valor, "(nenhum)");
        assert!(!tela[5].travado);
    }

    #[test]
    fn juncao_de_parafuso_com_parafuso_no_catalogo_abre_com_ele_escolhido() {
        let (s, m) = movel_de_parafuso();
        let mut c = catalogo_completo();
        c.itens
            .push(item("PARAFUSO", modelo::RegraFuracao::parafuso_montagem()));
        let e = abrir(&s, &c, m);
        let tela = e.campos_tela();
        assert_eq!(tela[7].rotulo, "Parafuso de montagem");
        assert!(!tela[7].travado);
        assert!(
            tela[7].valor.starts_with("PARAFUSO"),
            "o parafuso que falta abre na primeira opção: {}",
            tela[7].valor
        );
        assert_ne!(tela[7].valor, "(nenhum)");
    }

    #[test]
    fn parafuso_que_nao_falta_com_junção_de_minifix_continua_em_nenhum() {
        let (s, m) = movel_do_ipad();
        let mut c = catalogo_completo();
        c.itens
            .push(item("PARAFUSO", modelo::RegraFuracao::parafuso_montagem()));
        let e = abrir(&s, &c, m);
        let tela = e.campos_tela();
        assert_eq!(tela[7].rotulo, "Parafuso de montagem");
        assert_eq!(tela[7].valor, "(nenhum)");
    }

    #[test]
    fn o_nome_do_dialogo_leva_o_numero_do_movel() {
        let (s, m) = movel_de_parafuso();
        let c = catalogo_completo();
        let e = abrir(&s, &c, m);
        assert_eq!(e.nome, s.nome_com_numero(m));
        assert!(e.nome.starts_with("Balcão (A-"), "{}", e.nome);
    }
}
