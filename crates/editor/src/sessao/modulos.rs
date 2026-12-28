//! Inserir um móvel mais largo que a chapa como módulos lado a lado (contrato W1). Sem tela: a
//! oferta diz de quantos a quantos módulos o pedido cabe, e a inserção grava os módulos, encostados,
//! num passo só de desfazer.
//!
//! Os limites são os de [`chapas::limites`]: a chapa da caixa e a do fundo (quando há fundo). A
//! largura de cada módulo é a de [`chapas::limites::dividir_largura`], em micrômetros inteiros.

use catalogo::CatalogoDaEmpresa;
use chapas::{ErroAplicacao, IdsAleatorios, ResumoGeracao, recalcular_movel};
use modelo::{Conteudo, Fundo, Id, Medida, Movel, Projeto, Registro, TipoFrente, Vao};

use super::Sessao;
use super::movel::receita_de_prova;
use crate::limites::{Dimensao, LimitesDaCaixa, dividir_largura, largura_sem_aviso};
use crate::movel::{
    ErroEdicao, PedidoDeInsercao, PontoDePartida, ResultadoDaEdicao, altura_dos_pes,
};
use crate::selecao::Item;

/// O recálculo de um módulo novo (em produção, `chapas::recalcular_movel`; no teste, um que falha).
type Recalculo<'a> =
    dyn FnMut(&mut Projeto, Id<Movel>) -> Result<(ResumoGeracao, Registro), ErroAplicacao> + 'a;

/// De quantos a quantos módulos um pedido mais largo que a chapa pode virar. Não grava nada.
#[derive(Clone, Debug, PartialEq)]
pub struct OfertaDeInsercao {
    /// A largura pedida.
    pub total: Medida,
    /// "da chapa (2750 × 1850 mm)" ou "da chapa do fundo (...)".
    pub limite: String,
    /// A maior largura de módulo que cabe, quando a chapa citada em `limite` não explica o mínimo
    /// de módulos (o refilo ou a chapa do fundo apertam mais).
    pub cada_ate: Option<Medida>,
    pub minimo: u32,
    pub maximo: u32,
    /// Com quantos módulos o que o móvel tem (porta, prateleira) fica no limite do padrão. Só quando é mais que `minimo`.
    pub sem_aviso: Option<u32>,
    pub com_porta: bool,
    pub com_prateleira: bool,
}

impl OfertaDeInsercao {
    /// As larguras dos `modulos`, da esquerda para a direita (a soma é `total`).
    pub fn larguras(&self, modulos: u32) -> Vec<Medida> {
        dividir_largura(self.total, modulos)
    }
}

/// Os módulos inseridos, da esquerda para a direita, com o resultado de cada um.
#[derive(Clone, Debug)]
pub struct ModulosInseridos {
    pub modulos: Vec<(Id<Movel>, ResultadoDaEdicao)>,
}

/// Os pontos de partida que se dividem em módulos.
fn ponto_divisivel(partida: PontoDePartida) -> bool {
    matches!(
        partida,
        PontoDePartida::Balcao
            | PontoDePartida::BalcaoDePia
            | PontoDePartida::Aereo
            | PontoDePartida::Nicho
            | PontoDePartida::Torre
    )
}

/// Se o interior tem prateleira regulável com quantidade maior que zero (em qualquer vão).
fn tem_prateleira(vao: &Vao) -> bool {
    match &vao.conteudo {
        Conteudo::Livre(itens) => itens.iter().any(|item| {
            matches!(
                item,
                modelo::Item::PrateleirasRegulaveis { quantidade, .. } if *quantidade > 0
            )
        }),
        Conteudo::Dividido { partes, .. } => partes.iter().any(|p| tem_prateleira(&p.vao)),
    }
}

/// Quantas folhas de porta a frente tem: 2 no par, 1 na porta de abrir, 0 sem porta.
fn folhas_da_frente(tipo: &TipoFrente) -> u32 {
    match tipo {
        TipoFrente::ParDePortas => 2,
        TipoFrente::Porta { .. } => 1,
        _ => 0,
    }
}

/// A frase de uma inserção que deu certo: o nome, quantos módulos, as pendências de todos eles e
/// os avisos do acervo (no fim, uma vez só).
fn mensagem_dos_modulos(nome: &str, n: usize, pendencias: usize, avisos: &[String]) -> String {
    let mut mensagem =
        format!("Inserido: {nome} em {n} módulos. A ferragem de união não entra na lista.");
    if pendencias > 0 {
        mensagem.push_str(&format!(
            " {pendencias} {} do motor, veja no painel de cada módulo.",
            if pendencias == 1 {
                "pendência"
            } else {
                "pendências"
            }
        ));
    }
    if !avisos.is_empty() {
        mensagem = format!("{mensagem} {}", avisos.join(" "));
    }
    mensagem
}

impl Sessao {
    /// A oferta de dividir o pedido em módulos. `Ok(None)` quer dizer que a inserção de hoje
    /// responde (a largura cabe, a medida é inválida, o ponto ou o material não entram). Não grava
    /// nada. Nesta ordem: as recusas que deixam a inserção de hoje falar; as medidas digitadas
    /// (altura e profundidade) conferidas com `Err`; a faixa de módulos (`Err` com "Insira o móvel
    /// em partes." se não há faixa); e quantos módulos ficam sem o aviso de porta ou prateleira.
    pub fn oferta_de_insercao(
        &self,
        pedido: &PedidoDeInsercao,
        catalogo: &CatalogoDaEmpresa,
        medidas: [Option<Medida>; 2],
    ) -> Result<Option<OfertaDeInsercao>, ErroEdicao> {
        if self.somente_leitura || !ponto_divisivel(pedido.partida) {
            return Ok(None);
        }
        let [altura_total, profundidade] = medidas;
        let Some(total) = pedido.larguras[0] else {
            return Ok(None);
        };
        if [Some(total), altura_total, profundidade]
            .into_iter()
            .flatten()
            .any(|m| m <= Medida::ZERO)
        {
            return Ok(None);
        }
        // A base (os pés) e o fundo que o ponto de partida define antes de existir no projeto.
        let prova = receita_de_prova(pedido.partida);
        let pes = altura_dos_pes(&prova.trechos[0].caixa.base);
        if altura_total.is_some_and(|altura| altura - pes <= Medida::ZERO) {
            return Ok(None);
        }
        let chapa = |codigo: &str| catalogo.material(codigo).filter(|m| m.e_chapa());
        let (Some(caixa), Some(fundo)) =
            (chapa(&pedido.material_caixa), chapa(&pedido.material_fundo))
        else {
            return Ok(None);
        };
        let com_fundo = prova.padrao.fundo != Fundo::SemFundo;
        let Some(limites) = LimitesDaCaixa::novo(caixa, com_fundo.then_some(fundo)) else {
            return Ok(None);
        };
        let Some(limite) = limites.chapa_que_limita(total) else {
            return Ok(None);
        };
        limites
            .conferir_medidas(None, altura_total, profundidade, pes)
            .map_err(ErroEdicao::ForaDosLimites)?;
        let Some(faixa) = limites.faixa_de_modulos(total) else {
            return match limites.conferir(Dimensao::Largura, total) {
                Err(frase) => Err(ErroEdicao::ForaDosLimites(format!(
                    "{frase} Insira o móvel em partes."
                ))),
                Ok(()) => Ok(None),
            };
        };
        // As folhas de porta e a prateleira do padrão, para o aviso (a folga fica de fora).
        let folhas_total: u32 = prova.trechos[0]
            .frentes
            .iter()
            .map(|f| folhas_da_frente(&f.tipo))
            .sum();
        let folhas = (folhas_total > 0).then_some(folhas_total);
        let com_prateleira = tem_prateleira(&prova.trechos[0].interior);
        let espessura = caixa.espessura().unwrap_or(Medida::ZERO);
        let sem_aviso = largura_sem_aviso(&prova.padrao.limites, espessura, folhas, com_prateleira)
            .and_then(|sem| faixa.sem_aviso(total, sem))
            .filter(|&n| n > faixa.minimo);
        Ok(Some(OfertaDeInsercao {
            total,
            limite,
            cada_ate: limites.limite_a_explicar(total),
            minimo: faixa.minimo,
            maximo: faixa.maximo,
            sem_aviso,
            com_porta: folhas.is_some(),
            com_prateleira,
        }))
    }

    /// Insere o pedido como `modulos` módulos lado a lado, num passo só de desfazer ("Inserir
    /// {nome} em {n} módulos"). O primeiro nasce onde o móvel único nasceria; os outros são cópias
    /// dele, encostadas à direita. A seleção fica só no primeiro. Em `Err` o projeto, a seleção, o
    /// histórico e a fila para o arquivo ficam como estavam. Dentro de outro [`Sessao::passo_unico`],
    /// quem chama precisa devolver o erro: é o passo de fora que desfaz.
    pub fn inserir_em_modulos(
        &mut self,
        pedido: &PedidoDeInsercao,
        catalogo: &CatalogoDaEmpresa,
        medidas: [Option<Medida>; 2],
        modulos: u32,
    ) -> Result<ModulosInseridos, ErroEdicao> {
        self.inserir_em_modulos_com(pedido, catalogo, medidas, modulos, &mut |p, id| {
            recalcular_movel(p, id, &mut IdsAleatorios)
        })
    }

    /// O corpo de [`Sessao::inserir_em_modulos`], com o recálculo dado (o teste provoca uma falha).
    fn inserir_em_modulos_com(
        &mut self,
        pedido: &PedidoDeInsercao,
        catalogo: &CatalogoDaEmpresa,
        medidas: [Option<Medida>; 2],
        modulos: u32,
        recalcular: &mut Recalculo<'_>,
    ) -> Result<ModulosInseridos, ErroEdicao> {
        self.sair_do_modo_antes_de_agir();
        let selecao_antes = self.selecao.clone();
        let resultado =
            self.inserir_em_modulos_sem_mensagem(pedido, catalogo, medidas, modulos, recalcular);
        match &resultado {
            Ok(inseridos) => {
                let (primeiro, _) = inseridos.modulos[0];
                let n = inseridos.modulos.len();
                let nome = self
                    .projeto
                    .obter(primeiro)
                    .map(|m| m.nome.clone())
                    .unwrap_or_default();
                let pendencias: usize = inseridos
                    .modulos
                    .iter()
                    .map(|(_, r)| r.pendencias().len())
                    .sum();
                self.mensagem = mensagem_dos_modulos(
                    &nome,
                    n,
                    pendencias,
                    &inseridos.modulos[0].1.avisos_do_acervo,
                );
                self.invalidar_cena();
                self.selecao.selecionar_so(Item::Movel(primeiro));
                self.sair_da_edicao_do_movel();
            }
            Err(e) => {
                self.selecao = selecao_antes;
                self.invalidar_cena();
                self.mensagem = format!("Não foi possível inserir o móvel: {e}");
            }
        }
        resultado
    }

    fn inserir_em_modulos_sem_mensagem(
        &mut self,
        pedido: &PedidoDeInsercao,
        catalogo: &CatalogoDaEmpresa,
        medidas: [Option<Medida>; 2],
        modulos: u32,
        recalcular: &mut Recalculo<'_>,
    ) -> Result<ModulosInseridos, ErroEdicao> {
        let oferta = self
            .oferta_de_insercao(pedido, catalogo, medidas)?
            .ok_or_else(|| {
                ErroEdicao::ForaDosLimites("Este pedido não se divide em módulos.".into())
            })?;
        if modulos < oferta.minimo || modulos > oferta.maximo {
            return Err(ErroEdicao::ForaDosLimites(format!(
                "Escolha de {} a {} módulos.",
                oferta.minimo, oferta.maximo
            )));
        }
        let larguras = oferta.larguras(modulos);
        self.passo_unico(|s| s.inserir_os_modulos(pedido, catalogo, medidas, &larguras, recalcular))
    }

    /// O corpo de [`Sessao::inserir_em_modulos`], dentro do passo único: o primeiro módulo pela
    /// inserção de hoje; os outros numa transação só; o recálculo de cada um, da esquerda para a
    /// direita, fundido no registro dessa transação. Uma falha desfaz o que este passo fez.
    fn inserir_os_modulos(
        &mut self,
        pedido: &PedidoDeInsercao,
        catalogo: &CatalogoDaEmpresa,
        medidas: [Option<Medida>; 2],
        larguras: &[Medida],
        recalcular: &mut Recalculo<'_>,
    ) -> Result<ModulosInseridos, ErroEdicao> {
        let mut pedido_do_primeiro = pedido.clone();
        pedido_do_primeiro.larguras[0] = larguras.first().copied();
        let (primeiro, resultado_do_primeiro) =
            self.inserir_sem_mensagem(&pedido_do_primeiro, catalogo, medidas)?;
        let original = self
            .projeto
            .obter(primeiro)
            .cloned()
            .ok_or(ErroEdicao::MovelInexistente)?;
        if original.receita.is_none() {
            return Err(ErroEdicao::MovelLivre);
        }
        let x_do_primeiro = original.posicao.translacao[0];
        let titulo = format!("Inserir {} em {} módulos", original.nome, larguras.len());
        // As cópias do primeiro: a largura de cada uma, e o X somado das larguras anteriores
        // (em `Medida`, convertido para mm só no fim).
        let (copias, mut registro) = self
            .projeto
            .transacao(&titulo, |tx| {
                let mut ids = Vec::with_capacity(larguras.len().saturating_sub(1));
                // A lateral à vista de fábrica é `[false, false]`: não há junção a tratar.
                let mut andado = larguras[0];
                for largura in larguras.iter().skip(1) {
                    let mut copia = original.clone();
                    copia.numero = 0;
                    copia.proximo_numero_peca = 1;
                    copia.posicao.translacao[0] = x_do_primeiro + andado.mm();
                    if let Some(trecho) = copia.receita.as_mut().and_then(|r| r.trechos.first_mut())
                    {
                        trecho.caixa.largura = *largura;
                    }
                    ids.push(tx.inserir_movel(copia));
                    andado += *largura;
                }
                Ok(ids)
            })
            .map_err(ErroEdicao::Projeto)?;

        let mut inseridos = vec![(primeiro, resultado_do_primeiro)];
        for id in copias {
            match recalcular(&mut self.projeto, id) {
                Ok((resumo, registro_chapas)) => {
                    if let Err(e) = registro.fundir(registro_chapas) {
                        self.desfazer_registro(&registro);
                        return Err(ErroEdicao::Projeto(e));
                    }
                    inseridos.push((
                        id,
                        ResultadoDaEdicao {
                            resumo,
                            avisos_do_acervo: Vec::new(),
                        },
                    ));
                }
                Err(e) => {
                    self.desfazer_registro(&registro);
                    return Err(ErroEdicao::Recalculo(e));
                }
            }
        }
        self.registrar_passo(registro);
        Ok(ModulosInseridos { modulos: inseridos })
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use modelo::{Material, TipoMaterial};

    fn chapa(codigo: &str, espessura_mm: i32) -> Material {
        Material {
            nome: codigo.into(),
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

    /// O mínimo para o balcão de 3000 mm: só as chapas, sem ferragem.
    fn catalogo() -> CatalogoDaEmpresa {
        CatalogoDaEmpresa {
            materiais: vec![
                chapa("MDF-B18", 18),
                chapa("MDF-B06", 6),
                chapa("MDF-M18", 18),
            ],
            ..CatalogoDaEmpresa::default()
        }
    }

    fn pedido_minimo() -> PedidoDeInsercao {
        PedidoDeInsercao {
            partida: PontoDePartida::Balcao,
            nome: None,
            ambiente: None,
            material_caixa: "MDF-B18".into(),
            material_fundo: "MDF-B06".into(),
            material_frente: "MDF-M18".into(),
            fita_caixa: None,
            fita_frente: None,
            minifix: None,
            cavilha: None,
            parafuso: None,
            suporte_prateleira: None,
            dobradica: None,
            puxador: None,
            pistao: None,
            corredica: None,
            trilho: None,
            ligacao: None,
            ferragem_de_canto: None,
            roldanas: None,
            larguras: [Some(Medida::de_decimos(30000)), None, None],
        }
    }

    /// Uma falha no recálculo do terceiro módulo (não o primeiro): o projeto, a seleção, o
    /// histórico e a fila para o arquivo voltam como estavam.
    #[test]
    fn falha_no_recalculo_do_terceiro_modulo_volta_tudo() {
        let c = catalogo();
        let mut s = Sessao::nova();
        let antes = s.projeto().clone();
        let selecao_antes = s.selecao().clone();
        let passos = s.historico().passos_desfazer();
        let mut chamadas = 0;
        let mut falha_no_segundo_recalculo =
            |p: &mut Projeto,
             id: Id<Movel>|
             -> Result<(chapas::ResumoGeracao, Registro), chapas::ErroAplicacao> {
                chamadas += 1;
                if chamadas == 2 {
                    return Err(chapas::ErroAplicacao::MovelInexistente(id));
                }
                chapas::recalcular_movel(p, id, &mut chapas::IdsAleatorios)
            };
        let e = s.inserir_em_modulos_com(
            &pedido_minimo(),
            &c,
            [None; 2],
            3,
            &mut falha_no_segundo_recalculo,
        );
        assert!(e.is_err());
        assert_eq!(chamadas, 2, "a falha foi no terceiro módulo");
        assert_eq!(*s.projeto(), antes);
        assert_eq!(*s.selecao(), selecao_antes);
        assert_eq!(s.historico().passos_desfazer(), passos);
        assert!(s.tomar_registros().is_empty(), "nada na fila do arquivo");
        assert!(
            s.mensagem()
                .starts_with("Não foi possível inserir o móvel:"),
            "{}",
            s.mensagem()
        );
    }

    /// Um móvel de 1500 mm inserido e selecionado, com a edição dele aberta.
    fn movel_com_edicao_aberta(c: &CatalogoDaEmpresa) -> (Sessao, Id<Movel>) {
        let mut s = Sessao::nova();
        let mut p = pedido_minimo();
        p.larguras[0] = Some(Medida::de_decimos(15000));
        let a = s.inserir_movel_de_partida(&p, c).unwrap();
        let chapa = s.projeto().chapas_do_movel(a).next().unwrap().0;
        s.selecionar_chapa(a, chapa);
        assert!(s.entrar_na_edicao_do_movel());
        (s, a)
    }

    /// Uma falha no recálculo com o móvel selecionado e a edição aberta: a seleção (com o contexto)
    /// e a edição continuam, e a cena não mostra módulo novo.
    #[test]
    fn falha_no_recalculo_com_edicao_aberta_mantem_selecao_e_edicao() {
        let c = catalogo();
        let (mut s, a) = movel_com_edicao_aberta(&c);
        let projeto_antes = s.projeto().clone();
        let selecao_antes = s.selecao().clone();
        let contexto_antes = s.selecao().contexto();
        let mut falha =
            |_: &mut Projeto,
             id: Id<Movel>|
             -> Result<(chapas::ResumoGeracao, Registro), chapas::ErroAplicacao> {
                Err(chapas::ErroAplicacao::MovelInexistente(id))
            };
        let e = s.inserir_em_modulos_com(&pedido_minimo(), &c, [None; 2], 2, &mut falha);
        assert!(e.is_err());
        assert_eq!(*s.projeto(), projeto_antes);
        assert_eq!(*s.selecao(), selecao_antes);
        assert_eq!(s.selecao().contexto(), contexto_antes);
        assert_eq!(s.edicao_do_movel().map(|e| e.movel()), Some(a));
        // A cena da obra (e não a isolada do móvel em edição): tem as chapas de `a` e nenhuma de
        // outro móvel, então a conferência pode falhar.
        let cena = s.cena_da_obra();
        assert!(
            cena.objetos.iter().any(|o| matches!(
                o.referencia,
                vista3d::ReferenciaObjeto::Chapa { movel, .. } if movel == a
            )),
            "a cena da obra tem as chapas do móvel em edição"
        );
        assert!(
            cena.objetos.iter().all(|o| !matches!(
                o.referencia,
                vista3d::ReferenciaObjeto::Chapa { movel, .. } if movel != a
            )),
            "a cena não pode mostrar módulo novo"
        );
    }

    /// Dentro de outro `passo_unico`, o erro devolvido pela inserção desfaz tudo o que ela fez.
    #[test]
    fn dentro_de_outro_passo_unico_o_erro_desfaz_tudo() {
        let c = catalogo();
        let mut s = Sessao::nova();
        let antes = s.projeto().clone();
        let passos = s.historico().passos_desfazer();
        let mut falha =
            |_: &mut Projeto,
             id: Id<Movel>|
             -> Result<(chapas::ResumoGeracao, Registro), chapas::ErroAplicacao> {
                Err(chapas::ErroAplicacao::MovelInexistente(id))
            };
        let r = s.passo_unico(|s| {
            s.inserir_em_modulos_com(&pedido_minimo(), &c, [None; 2], 2, &mut falha)
        });
        assert!(r.is_err());
        assert_eq!(*s.projeto(), antes);
        assert_eq!(s.historico().passos_desfazer(), passos);
        assert!(s.tomar_registros().is_empty(), "nada na fila do arquivo");
    }

    /// A frase: singular e plural das pendências, e os avisos do acervo no fim.
    #[test]
    fn mensagem_dos_modulos_singular_plural_e_avisos() {
        assert_eq!(
            mensagem_dos_modulos("Balcão", 2, 1, &[]),
            "Inserido: Balcão em 2 módulos. A ferragem de união não entra na lista. 1 pendência do motor, veja no painel de cada módulo."
        );
        assert_eq!(
            mensagem_dos_modulos("Balcão", 2, 6, &[]),
            "Inserido: Balcão em 2 módulos. A ferragem de união não entra na lista. 6 pendências do motor, veja no painel de cada módulo."
        );
        assert_eq!(
            mensagem_dos_modulos("Balcão", 2, 0, &[]),
            "Inserido: Balcão em 2 módulos. A ferragem de união não entra na lista."
        );
        let avisos = vec!["Aviso de teste.".to_string()];
        assert_eq!(
            mensagem_dos_modulos("Balcão", 2, 0, &avisos),
            "Inserido: Balcão em 2 módulos. A ferragem de união não entra na lista. Aviso de teste."
        );
    }
}
