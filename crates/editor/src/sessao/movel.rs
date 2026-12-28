//! Editar e inserir móveis paramétricos na sessão. As mudanças em dados estão em
//! [`crate::movel`].

use std::collections::BTreeMap;

use catalogo::CatalogoDaEmpresa;
use chapas::geometria::caixa_envolvente;
use chapas::pontos_de_partida::{
    FerragensPartida, MateriaisPartida, aereo, aereo_basculante, balcao, balcao_de_pia,
    balcao_misto, gaveteiro, nicho, roupeiro_de_correr, torre,
};
use chapas::{
    CatalogoMapa, CodigoPendencia, Entrada, Geracao, IdsAleatorios, IdsSequenciais, Pendencia,
    gerar, recalcular_movel,
};
use modelo::{
    ANGULO_MAXIMO_DA_FRENTE_DIAGONAL, ANGULO_MINIMO_DA_FRENTE_DIAGONAL, Alvo, Ambiente, Canto,
    Chapa, Chave, Conteudo, FOLHAS_MAXIMAS, FOLHAS_MINIMAS, FolhasDeCorrer, Frente, Fundo, Id,
    ItemFerragem, LARGURA_MINIMA_DO_DIAGONAL_QUE_PARA, Lado, LadoDoArremate, LadoPorta, Material,
    Medida, Movel, Mudanca, Papel, Parte, Passa, Projeto, Receita, RecusaDoDiagonal, Registro,
    RegraFerragemDeCanto, RegraFuracao, Sentido, Sobreposicao, T_MINIMO_DO_DIAGONAL, Tamanho,
    Tampo, TipoDeCanto, TipoFerragemDeCanto, TipoFrente, Transformacao, Trecho, Vao,
    recusa_do_diagonal,
};

use super::Sessao;
use super::conferencia::copia_no_projeto;
use crate::edicao_movel::insercao::{
    FerramentaDaElevacao, ItensDoVao, VaoNaElevacao, conferir_posicao,
};
use crate::limites::{LimitesDaCaixa, MEDIDA_MINIMA};
use crate::materiais_do_acervo::{
    self, ImagensLidas, ImagensPendentes, aplicar_imagens, copia_existente, ler_imagens,
    materializar,
};
use crate::movel::{
    EdicaoDoMovel, ErroEdicao, ParametrosDoMovel, PedidoDeInsercao, PontoDePartida,
    ResultadoDaEdicao, altura_dos_pes, aplicar, aplicar_nos_ajustes, aviso_da_troca_de_canto,
    frentes_do_gaveteiro, itens_do_vao, parametros, parametros_do_trecho, trecho_do_vao,
};
use crate::peca::{chapa_no_sistema_do_trecho, nome_da_peca};
use crate::selecao::Item;
use acervo::Acervos;

/// Folga entre a obra existente e o móvel inserido, em mm.
pub(super) const FOLGA_DA_INSERCAO: f64 = 100.0;

/// O que a inserção sabe e os pontos de partida em L e U precisam (os retos não leem nada disto):
/// a régua do padrão da empresa, as espessuras da frente e da caixa (a parte cega do trecho que
/// passa tem `d_S + e_fr` livres, e a divisória dela fica do lado de quem tem frente) e as
/// medidas que a pessoa digitou (`None` = as de fábrica).
#[derive(Clone, Debug)]
struct DadosDoPonto {
    regua: Medida,
    espessura_frente: Medida,
    espessura_caixa: Medida,
    /// A largura de cada trecho (A, B e C), `None` = a de fábrica do ponto.
    larguras: [Option<Medida>; 3],
    /// A altura da caixa e a profundidade (valem para todos os trechos).
    altura: Option<Medida>,
    profundidade: Option<Medida>,
    /// Os nós das frentes que levam par de portas: a porta única que o motor geraria passa do
    /// limite da porta do padrão (ver `frentes_com_porta_larga`).
    pares: Vec<u32>,
    /// O tubo e o suporte do cabideiro do closet (o do projeto ou o primeiro do catálogo). `None`
    /// sem tubo no projeto: o vão do cabide sai vazio, como antes.
    cabideiro: Option<(Id<ItemFerragem>, Option<Id<ItemFerragem>>)>,
}

impl DadosDoPonto {
    /// Para a receita de prova (só a base e o fundo, que não dependem destes valores) e os testes.
    fn de_fabrica() -> Self {
        DadosDoPonto {
            regua: modelo::PadraoConstrutivo::default().regua_de_canto,
            espessura_frente: mm(18.0),
            espessura_caixa: mm(18.0),
            larguras: [None; 3],
            altura: None,
            profundidade: None,
            pares: Vec::new(),
            cabideiro: None,
        }
    }
}

/// A frase da recusa se o recálculo de uma edição de receita deixou um ajuste manual da peça
/// (o painel da peça grava a medida "somar -280" e o recuo) sem caber na medida nova do móvel.
/// Dois casos, os dois só quando já não eram assim antes da edição:
///
/// - o motor **passou a ignorar** a medida de uma chapa que também tem deslocamento (a
///   medida ficaria negativa; o deslocamento vale e a peça iria parar fora da caixa);
/// - uma chapa com medida e deslocamento em Y ficou com a medida em Y abaixo de
///   [`MEDIDA_MINIMA`] (o painel recusaria esse valor se digitado).
///
/// `atual` é o móvel antes da edição (os ajustes são os mesmos depois), `pendencias` as do
/// recálculo e `antes` o que o motor gerava antes da troca (ver [`simular_no`]). `antes` tem de
/// ser calculado **antes** de trocar a receita ou a ferragem: depois, sairia com a regra nova, igual
/// ao "depois", e a recusa nunca aconteceria. `projeto` já está recalculado. `None` se não há o que
/// recusar.
pub(super) fn ajuste_manual_que_nao_cabe_mais(
    projeto: &Projeto,
    movel: Id<Movel>,
    atual: &Movel,
    pendencias: &[Pendencia],
    antes: Option<&Geracao>,
) -> Option<String> {
    let trechos = atual.receita.as_ref().map_or(1, |r| r.trechos.len());
    let chave = medida_ignorada_com_deslocamento(atual, pendencias, antes)
        .or_else(|| medida_em_y_abaixo_do_minimo(projeto, movel, atual, antes))?;
    Some(format!(
        "{} tem ajuste manual de profundidade/recuo que não cabe na medida nova do móvel; \
         mude ou desfaça o ajuste no painel da peça antes",
        nome_da_peca(&chave, trechos)
    ))
}

/// A chave da chapa cuja medida o motor passou a ignorar, tendo ela também um deslocamento.
pub(super) fn medida_ignorada_com_deslocamento(
    atual: &Movel,
    pendencias: &[Pendencia],
    antes: Option<&Geracao>,
) -> Option<Chave> {
    // As posições (em `Movel::ajustes`) de medidas que o motor ignorou, "ajuste N ignorado".
    let ignoradas = |pendencias: &[Pendencia]| -> Vec<usize> {
        pendencias
            .iter()
            .filter(|p| p.codigo == CodigoPendencia::AjusteIgnorado)
            .filter_map(|p| {
                let i: usize = p
                    .mensagem
                    .strip_prefix("ajuste ")?
                    .split_whitespace()
                    .next()?
                    .parse()
                    .ok()?;
                matches!(atual.ajustes.get(i)?.mudanca, Mudanca::Medida { .. }).then_some(i)
            })
            .collect()
    };
    let agora = ignoradas(pendencias);
    if agora.is_empty() {
        return None;
    }
    let antes = antes.map(|g| ignoradas(&g.pendencias)).unwrap_or_default();
    agora
        .into_iter()
        .filter(|i| !antes.contains(i))
        .find_map(|i| {
            let alvo = &atual.ajustes[i].alvo;
            let Alvo::Chapa(chave) = alvo else {
                return None;
            };
            atual
                .ajustes
                .iter()
                .any(|a| &a.alvo == alvo && matches!(a.mudanca, Mudanca::Deslocar { .. }))
                .then(|| chave.clone())
        })
}

/// A chave da chapa com ajuste de medida e de deslocamento em Y que, depois do recálculo, tem
/// menos de [`MEDIDA_MINIMA`] em Y e antes da edição não tinha. `projeto` é o já recalculado.
pub(super) fn medida_em_y_abaixo_do_minimo(
    projeto: &Projeto,
    movel: Id<Movel>,
    atual: &Movel,
    antes: Option<&Geracao>,
) -> Option<Chave> {
    let antes = antes?;
    // A profundidade em Y é a do sistema reto do trecho (o trecho girado no móvel não é).
    // `antes` foi simulado com o móvel de antes (a receita de `atual`); `agora`, com a receita
    // nova do projeto. Cada uma mede no próprio sistema reto.
    let receita_agora = projeto.obter(movel).and_then(|m| m.receita.as_ref());
    let receita_antes = atual.receita.as_ref();
    let em_y = |c: &Chapa, receita: Option<&Receita>| {
        let do_trecho = receita.map_or_else(Transformacao::identidade, |r| {
            r.transformacao_do_trecho(usize::from(c.chave().map_or(0, |k| k.trecho)))
        });
        caixa_envolvente(&chapa_no_sistema_do_trecho(c, &do_trecho))
            .ok()
            .map(|caixa| caixa.max[1] - caixa.min[1])
    };
    let mut vistas: Vec<&Chave> = Vec::new();
    for aj in &atual.ajustes {
        let Alvo::Chapa(chave) = &aj.alvo else {
            continue;
        };
        if vistas.contains(&chave) {
            continue;
        }
        vistas.push(chave);
        let da_chapa = || atual.ajustes.iter().filter(|a| a.alvo == aj.alvo);
        let gerenciada = da_chapa().any(|a| matches!(a.mudanca, Mudanca::Medida { .. }))
            && da_chapa()
                .any(|a| matches!(a.mudanca, Mudanca::Deslocar { dy, .. } if dy != Medida::ZERO));
        if !gerenciada {
            continue;
        }
        let Some(agora) = projeto
            .chapas_do_movel(movel)
            .find(|(_, c)| c.chave() == Some(chave))
            .and_then(|(_, c)| em_y(c, receita_agora))
        else {
            continue;
        };
        let antes = antes
            .chapas
            .iter()
            .find(|g| g.chapa.chave() == Some(chave))
            .and_then(|g| em_y(&g.chapa, receita_antes));
        if agora < MEDIDA_MINIMA && antes.is_some_and(|a| a >= MEDIDA_MINIMA) {
            return Some(chave.clone());
        }
    }
    None
}

/// O que o motor geraria para o móvel `m`, com `projeto` como catálogo, sem tocar no projeto (`None`
/// se nem gerar dá). Chamado com o projeto de antes da troca, dá o "antes" de uma atualização.
pub(super) fn simular_no(projeto: &Projeto, movel: Id<Movel>, m: &Movel) -> Option<Geracao> {
    let receita = m.receita.as_ref()?;
    gerar(
        &Entrada {
            movel,
            receita,
            ajustes: &m.ajustes,
            catalogo: projeto,
            chapas_existentes: &BTreeMap::new(),
            ferragens_existentes: &BTreeMap::new(),
        },
        &mut IdsSequenciais::novo(1),
    )
    .ok()
}

/// Medida de milímetros (sem o erro de `Medida::de_mm`, que só recusa o que não se representa).
fn mm(v: f64) -> Medida {
    Medida::de_mm(v).unwrap_or(Medida::ZERO)
}

/// Canto cego de um ponto de partida em L ou U (o balcão em L).
fn canto(virada: Lado, passa: Passa, regua: Medida) -> Canto {
    Canto {
        virada,
        passa,
        tipo: TipoDeCanto::Cego,
        regua,
    }
}

/// Canto aberto de um ponto de partida (os roupeiros em L e em U, F2c-1 seção 6): o trecho que
/// para ganha a parte de canto, vazia e com a própria porta, na ponta do canto.
fn canto_aberto(virada: Lado, passa: Passa, regua: Medida) -> Canto {
    Canto {
        tipo: TipoDeCanto::Aberto,
        ..canto(virada, passa, regua)
    }
}

/// Medidas de um ponto em L ou U: uma largura por trecho, na ordem, e a altura e a profundidade
/// de todos.
struct Dimensoes {
    larguras: Vec<Medida>,
    altura: Medida,
    profundidade: Medida,
}

/// Monta os trechos de um ponto em L ou U, um de cada vez. Os nós saem em sequência (únicos no
/// móvel, como o `proximo_no` da receita pede). Tampo, base, materiais e padrão vêm do `molde`
/// (o balcão ou a torre de fábrica), e o interior segue o do ponto reto de mesmo tipo: o trecho
/// que passa tem uma parte cega em cada lado de canto que encosta, e as demais partes têm as
/// prateleiras reguláveis e as frentes.
struct Montagem<'a> {
    molde: &'a Receita,
    f: &'a FerragensPartida,
    d: &'a DadosDoPonto,
    prateleiras: u8,
    /// Se o vão livre do meio do trecho se divide em mais de uma porta (só nos roupeiros, 1.2).
    dividir_meio: bool,
    altura: Medida,
    profundidade: Medida,
    proximo: u32,
}

impl Montagem<'_> {
    fn no(&mut self) -> u32 {
        let n = self.proximo;
        self.proximo += 1;
        n
    }

    /// Um item de prateleiras reguláveis com `quantidade` prateleiras.
    fn prateleiras_de(&mut self, quantidade: u8) -> modelo::Item {
        let no = self.no();
        modelo::Item::PrateleirasRegulaveis {
            no,
            quantidade,
            recuo: self.molde.padrao.recuo_prateleira,
        }
    }

    /// A frente de um vão: porta única (dobradiças à esquerda), salvo as que estão em `pares`.
    /// Quem põe o par é a largura da porta que o motor gera, não o vão livre (F2b-2, M3): ver
    /// `frentes_com_porta_larga`.
    fn frente(&mut self, cobre: Vec<u32>) -> Frente {
        self.frente_com(cobre, LadoPorta::Esquerda)
    }

    /// A regra nova das dobradiças do canto aberto (espec. da coluna, 4.1): só vale com a régua de
    /// canto que cabe a porta (régua ≥ espessura da frente + 5 mm, para a porta do canto abrir
    /// sem bater na de P) e com reforço de canto no padrão (a peça que recebe a dobradiça).
    fn dobradica_do_canto(&self) -> bool {
        self.d.regua >= self.d.espessura_frente + mm(5.0)
            && self.molde.padrao.reforco_de_canto > Medida::ZERO
    }

    /// Como `frente`, com a porta única de dobradiças do `lado` dado.
    fn frente_com(&mut self, cobre: Vec<u32>, lado: LadoPorta) -> Frente {
        let no = self.no();
        let tipo = if self.d.pares.contains(&no) {
            TipoFrente::ParDePortas
        } else {
            TipoFrente::Porta { lado }
        };
        Frente {
            no,
            cobre,
            tipo,
            sobreposicao: Sobreposicao::Total,
            dobradica: self.f.dobradica,
            puxador: self.f.puxador,
            pistao: None,
            ligacao: None,
            correr: None,
        }
    }

    /// Uma parte cega (sem frente) de `largura` mm livres, com `prateleiras` prateleiras.
    fn parte_cega(&mut self, largura: Medida, prateleiras: u8) -> Parte {
        let no = self.no();
        let item = self.prateleiras_de(prateleiras);
        Parte::nova(
            Tamanho::Fixo(largura),
            Vao {
                no,
                conteudo: Conteudo::Livre(vec![item]),
            },
        )
    }

    /// Um trecho de `largura`. `cega_esq` e `cega_dir` são a largura livre e as prateleiras da
    /// parte cega de cada lado (`None` = sem parte cega ali; é o trecho que passa). `canto_de_s` é
    /// a virada do canto aberto em que o trecho para (`None` = não para em canto aberto): a parte
    /// de canto (vão de `divisao_do_canto`, vazio, com a porta própria) fica na ponta do canto.
    /// As dobradiças dessas portas seguem `lado_da_porta_no_canto` se vale a regra nova
    /// (`dobradica_do_canto`); senão, a porta do canto fica do lado oposto ao canto, como antes.
    /// O vão livre do meio vira uma ou mais portas (`portas_do_meio`); no trecho de canto, o
    /// resto se divide em `divisao_do_canto` portas.
    /// Sem nada disso, o trecho é o de um ponto reto: um vão com prateleiras e a frente sobre ele.
    fn trecho(
        &mut self,
        largura: Medida,
        cega_esq: Option<(Medida, u8)>,
        cega_dir: Option<(Medida, u8)>,
        canto_de_s: Option<Lado>,
    ) -> Trecho {
        let mut caixa = self.molde.trechos[0].caixa.clone();
        caixa.largura = largura;
        caixa.altura = self.altura;
        caixa.profundidade = self.profundidade;
        let raiz = self.no();
        if cega_esq.is_none() && cega_dir.is_none() && canto_de_s.is_none() {
            let item = self.prateleiras_de(self.prateleiras);
            let frente = self.frente(vec![raiz]);
            return Trecho {
                acabamentos: Default::default(),
                caixa,
                interior: Vao {
                    no: raiz,
                    conteudo: Conteudo::Livre(vec![item]),
                },
                frentes: vec![frente],
            };
        }
        let e = self.d.espessura_caixa;
        // O vão de canto (se o trecho para num canto aberto) e quantas portas vão no resto dele.
        let canto = canto_de_s.map(|_| divisao_do_canto(largura, e, self.dividir_meio));
        // O que sobra para o meio: sem as laterais, as divisórias das partes cegas e a de canto.
        let mut livre = largura - e - e;
        for (w, _) in [cega_esq, cega_dir].into_iter().flatten() {
            livre -= w + e;
        }
        if let Some((vao_canto, _)) = canto {
            livre -= vao_canto + e;
        }
        let mut partes = Vec::new();
        if let Some((w, q)) = cega_esq {
            partes.push(self.parte_cega(w, q));
        }
        let n = match canto {
            Some((_, portas)) => portas,
            None if self.dividir_meio => portas_do_meio(livre, e),
            None => 1,
        };
        // A virada do canto só vale para o lado das dobradiças com a regra nova.
        let virada_da_regra_nova = canto_de_s.filter(|_| self.dobradica_do_canto());
        let mut frentes = Vec::new();
        for i in 0..n {
            // Um vão com a porta única e as prateleiras; com mais de um, as dobradiças da
            // primeira metade ficam à esquerda e as da outra à direita (regra de hoje).
            let meio = self.no();
            let item = self.prateleiras_de(self.prateleiras);
            let lado = match virada_da_regra_nova {
                // A porta do meio de índice `i` (na ordem das partes) é a `j`-ésima a contar do
                // canto, com `j = 0` a do vão de canto.
                Some(virada) => {
                    let j = match virada {
                        Lado::Direita => i + 1,
                        Lado::Esquerda => n - i,
                    };
                    lado_da_porta_no_canto(virada, j, n + 1)
                }
                None if n == 1 || i < n / 2 => LadoPorta::Esquerda,
                None => LadoPorta::Direita,
            };
            frentes.push(self.frente_com(vec![meio], lado));
            partes.push(Parte::nova(
                Tamanho::Proporcao(1),
                Vao {
                    no: meio,
                    conteudo: Conteudo::Livre(vec![item]),
                },
            ));
        }
        if let Some((w, q)) = cega_dir {
            partes.push(self.parte_cega(w, q));
        }
        if let (Some(virada), Some((vao_canto, _))) = (canto_de_s, canto) {
            // O trecho que para não é o que passa: não tem parte cega, e a parte de canto entra
            // na ponta do canto (`Direita`: a primeira; `Esquerda`: a última), como o motor a acha.
            let no_canto = self.no();
            // A porta do vão de canto é a de `j = 0`: com a regra nova, do lado do canto; senão,
            // do lado oposto (regra de hoje).
            let lado = match virada_da_regra_nova {
                Some(virada) => lado_da_porta_no_canto(virada, 0, n + 1),
                None => match virada {
                    Lado::Direita => LadoPorta::Direita,
                    Lado::Esquerda => LadoPorta::Esquerda,
                },
            };
            frentes.push(self.frente_com(vec![no_canto], lado));
            let parte = Parte::nova(
                Tamanho::Fixo(vao_canto),
                Vao {
                    no: no_canto,
                    conteudo: Conteudo::Livre(Vec::new()),
                },
            );
            match virada {
                Lado::Direita => partes.insert(0, parte),
                Lado::Esquerda => partes.push(parte),
            }
        }
        Trecho {
            acabamentos: Default::default(),
            caixa,
            interior: Vao {
                no: raiz,
                conteudo: Conteudo::Dividido {
                    sentido: Sentido::Vertical,
                    partes,
                },
            },
            frentes,
        }
    }
}

/// O lado da dobradiça da porta `j` de um trecho que para num canto aberto (espec. da coluna, 4.1), com
/// `j` contado a partir do canto (0 = a do vão de canto) e `k` portas no trecho. As de `j` par
/// ficam do lado do canto e as de `j` ímpar do lado oposto; se `k` é ímpar, a última (`j = k − 1`)
/// fica do lado oposto (a dobradiça na lateral da ponta). `Direita` tem o canto à esquerda da
/// parte, então o lado do canto é `Esquerda`; `Esquerda` é o espelho.
fn lado_da_porta_no_canto(virada: Lado, j: usize, k: usize) -> LadoPorta {
    let do_canto = match virada {
        Lado::Direita => LadoPorta::Esquerda,
        Lado::Esquerda => LadoPorta::Direita,
    };
    let oposto = match virada {
        Lado::Direita => LadoPorta::Direita,
        Lado::Esquerda => LadoPorta::Esquerda,
    };
    let ultima_de_k_impar = k % 2 == 1 && j == k - 1;
    if j.is_multiple_of(2) && !ultima_de_k_impar {
        do_canto
    } else {
        oposto
    }
}

/// A virada do canto aberto em que o trecho `indice` para (o S dele), se houver. O trecho que para
/// num canto aberto recebe a parte de canto (F2c-1, seção 6).
fn canto_aberto_do_que_para(cantos: &[Canto], indice: usize) -> Option<Lado> {
    cantos.iter().enumerate().find_map(|(k, c)| {
        if c.tipo != TipoDeCanto::Aberto {
            return None;
        }
        let passa = match c.passa {
            Passa::Primeiro => k,
            Passa::Segundo => k + 1,
        };
        let para = if passa == k { k + 1 } else { k };
        (para == indice).then_some(c.virada)
    })
}

/// As larguras livres das partes cegas de cada lado do trecho `indice`: quando um canto que o
/// trecho passa encosta de um lado, a parte cega desse lado cobre a profundidade do trecho que
/// para mais a espessura da frente dele (`d_S + e_fr_S`, medida até a face da divisória que a
/// fecha). A divisória tira a espessura da caixa desse total, e fica rente à linha das portas
/// do trecho que para (F2b-1 §2.1, M1): sem o vão de 18 mm entre a régua e a porta. A conta é a
/// mesma com régua 0: a porta do trecho que para também ocupa a faixa `e_fr` diante do trecho
/// que passa, então a parte cega é a mesma (não há móvel gravado com estes pontos de partida).
fn cegas_do_trecho(
    cantos: &[Canto],
    indice: usize,
    profundidade: Medida,
    espessura_frente: Medida,
    espessura_caixa: Medida,
) -> (Option<Medida>, Option<Medida>) {
    let (mut esq, mut dir) = (None, None);
    for (i, c) in cantos.iter().enumerate() {
        let passa = match c.passa {
            Passa::Primeiro => i,
            Passa::Segundo => i + 1,
        };
        if passa != indice {
            continue;
        }
        let livre = profundidade + espessura_frente - espessura_caixa;
        match c.virada {
            Lado::Esquerda => esq = Some(livre),
            Lado::Direita => dir = Some(livre),
        }
    }
    (esq, dir)
}

/// As prateleiras de cada parte cega do trecho `indice` (1.3), nos mesmos lados de
/// `cegas_do_trecho`: no lado de um canto aberto, no máximo `PRATELEIRAS_DO_CANTO_ABERTO`; no
/// canto cego, `prateleiras`. Um lado sem parte cega devolve `prateleiras` e não se usa.
fn prateleiras_das_cegas(cantos: &[Canto], indice: usize, prateleiras: u8) -> (u8, u8) {
    let (mut esq, mut dir) = (prateleiras, prateleiras);
    for (i, c) in cantos.iter().enumerate() {
        let passa = match c.passa {
            Passa::Primeiro => i,
            Passa::Segundo => i + 1,
        };
        if passa != indice {
            continue;
        }
        let quantidade = match c.tipo {
            // O diagonal que o motor recusa cai no aberto, e as prateleiras das partes cegas
            // seguem essa regra.
            TipoDeCanto::Aberto | TipoDeCanto::Diagonal => {
                prateleiras.min(PRATELEIRAS_DO_CANTO_ABERTO)
            }
            TipoDeCanto::Cego => prateleiras,
        };
        match c.virada {
            Lado::Esquerda => esq = quantidade,
            Lado::Direita => dir = quantidade,
        }
    }
    (esq, dir)
}

/// A receita de um ponto em L ou U: os trechos montados por `Montagem` e os cantos dados. O
/// padrão é o do `molde` com a régua de canto do padrão da empresa. `dividir_meio` diz se o vão
/// livre do meio pode virar mais de uma porta (`Montagem::dividir_meio`).
fn receita_de_canto(
    molde: &Receita,
    dims: &Dimensoes,
    prateleiras: u8,
    cantos: Vec<Canto>,
    f: &FerragensPartida,
    d: &DadosDoPonto,
    dividir_meio: bool,
) -> Receita {
    let mut padrao = molde.padrao.clone();
    padrao.regua_de_canto = d.regua;
    let mut montagem = Montagem {
        molde,
        f,
        d,
        prateleiras,
        dividir_meio,
        altura: dims.altura,
        profundidade: dims.profundidade,
        proximo: 0,
    };
    let mut trechos = Vec::new();
    for (i, largura) in dims.larguras.iter().enumerate() {
        let (esq, dir) = cegas_do_trecho(
            &cantos,
            i,
            dims.profundidade,
            d.espessura_frente,
            d.espessura_caixa,
        );
        let (q_esq, q_dir) = prateleiras_das_cegas(&cantos, i, prateleiras);
        let canto_de_s = canto_aberto_do_que_para(&cantos, i);
        trechos.push(montagem.trecho(
            *largura,
            esq.map(|w| (w, q_esq)),
            dir.map(|w| (w, q_dir)),
            canto_de_s,
        ));
    }
    Receita {
        motor: chapas::VERSAO_MOTOR,
        trechos,
        cantos,
        padrao,
        proximo_no: montagem.proximo,
    }
}

/// Balcão em L (F2b): A 1500 passa, B 1000 para do lado direito de A, com a régua do padrão.
/// Cada trecho tem o interior do balcão reto (1 prateleira e par de portas). O meio não se
/// divide: é a regra só dos roupeiros (`Montagem::dividir_meio`).
fn balcao_em_l(m: &MateriaisPartida, f: &FerragensPartida, d: &DadosDoPonto) -> Receita {
    let [largura_a, largura_b, _] = d.larguras;
    receita_de_canto(
        &balcao(m, f),
        &Dimensoes {
            larguras: vec![
                largura_a.unwrap_or(mm(1500.0)),
                largura_b.unwrap_or(mm(1000.0)),
            ],
            altura: d.altura.unwrap_or(mm(720.0)),
            profundidade: d.profundidade.unwrap_or(mm(560.0)),
        },
        1,
        vec![canto(Lado::Direita, Passa::Primeiro, d.regua)],
        f,
        d,
        false,
    )
}

/// Roupeiro em L (F2b, proposta; canto aberto desde o F2c-1): A 1600 passa, B 1000 para do lado
/// direito de A. A tem 4 prateleiras e a parte cega do canto (2 prateleiras, ver
/// `prateleiras_das_cegas`); o vão livre do meio de A vira portas únicas (duas de 464 mm, sem
/// par). B tem a parte de canto vazia (o vão de canto, que é 473 mm e nunca menos que 400, com
/// porta própria) e o vão do resto, de 473 mm, com 4 prateleiras e a frente. Tampo inteiro e pés,
/// como a torre.
fn roupeiro_em_l(m: &MateriaisPartida, f: &FerragensPartida, d: &DadosDoPonto) -> Receita {
    let [largura_a, largura_b, _] = d.larguras;
    receita_de_canto(
        &torre(m, f),
        &Dimensoes {
            // A é 1600 e não 1800 do spec: com 1800 o vão livre da prateleira do meio (1126 mm)
            // passa do máximo de 1000 mm para chapa de 18 mm (aviso PrateleiraComVaoGrande). B é
            // 1000 e não 1200: a prateleira do B (girado) tem o vão de 1200 - 38 mm (1162 mm),
            // acima do máximo, e a verificação (CH011) mede esse vão no eixo do trecho.
            larguras: vec![
                largura_a.unwrap_or(mm(1600.0)),
                largura_b.unwrap_or(mm(1000.0)),
            ],
            altura: d.altura.unwrap_or(mm(2200.0)),
            profundidade: d.profundidade.unwrap_or(mm(600.0)),
        },
        4,
        vec![canto_aberto(Lado::Direita, Passa::Primeiro, d.regua)],
        f,
        d,
        true,
    )
}

/// Roupeiro em U (F2b, proposta; canto aberto desde o F2c-1): A 1000 para na ponta esquerda de B,
/// C 1000 na direita; B 1800 passa nos dois cantos, com uma parte cega em cada ponta (2
/// prateleiras, canto aberto) e o meio com as portas. A e C têm a parte de canto vazia na ponta
/// do canto (ver `trecho`), com vão de canto de 473 mm, igual ao vão do resto. Com as larguras de
/// fábrica, o vão livre do meio de cada trecho fica numa porta só.
fn roupeiro_em_u(m: &MateriaisPartida, f: &FerragensPartida, d: &DadosDoPonto) -> Receita {
    let [largura_a, largura_b, largura_c] = d.larguras;
    receita_de_canto(
        &torre(m, f),
        &Dimensoes {
            // B é 1800 e não 2000 do spec: o fundo do B (1778 mm) cabe na chapa de 1850 mm; com
            // 2000 o fundo (1978 mm) não cabe e o motor acusa pendência (F2b-1 §4 pede sem pendência).
            // A e C são 1000 e não 1200: a prateleira deles (1200 - 38 mm) passa do máximo de
            // 1000 mm para chapa de 18 mm (CH011, no eixo de cada trecho).
            larguras: vec![
                largura_a.unwrap_or(mm(1000.0)),
                largura_b.unwrap_or(mm(1800.0)),
                largura_c.unwrap_or(mm(1000.0)),
            ],
            altura: d.altura.unwrap_or(mm(2200.0)),
            profundidade: d.profundidade.unwrap_or(mm(600.0)),
        },
        4,
        vec![
            canto_aberto(Lado::Esquerda, Passa::Segundo, d.regua),
            canto_aberto(Lado::Direita, Passa::Primeiro, d.regua),
        ],
        f,
        d,
        true,
    )
}

/// A altura de fábrica da caixa de um ponto de partida: a total (com os pés do molde) menos
/// os pés dele (ver [`altura_dos_pes`]). Os pontos novos pedem a altura total, como a inserção.
fn altura_de_fabrica(total_mm: f64, molde: &Receita) -> Medida {
    mm(total_mm) - altura_dos_pes(&molde.trechos[0].caixa.base)
}

/// O próximo número de nó livre (o contador `proximo` anda junto).
fn no_novo(proximo: &mut u32) -> u32 {
    let n = *proximo;
    *proximo += 1;
    n
}

/// O vão do meio de um trecho: a única parte com `Tamanho::Proporcao` da raiz do interior; num
/// trecho sem partes, a própria raiz. É o vão que a frente de abrir do trecho cobre.
fn vao_do_meio(vao: &mut Vao) -> &mut Vao {
    let indice = match &vao.conteudo {
        Conteudo::Dividido { partes, .. } => partes
            .iter()
            .position(|p| matches!(p.tamanho, Tamanho::Proporcao(_))),
        Conteudo::Livre(_) => None,
    };
    match indice {
        Some(i) => match &mut vao.conteudo {
            Conteudo::Dividido { partes, .. } => &mut partes[i].vao,
            Conteudo::Livre(_) => unreachable!("o índice veio de uma divisão"),
        },
        None => vao,
    }
}

/// Tira as prateleiras de todos os vãos livres (as chapas e os nós continuam os mesmos).
fn tirar_prateleiras(vao: &mut Vao) {
    match &mut vao.conteudo {
        Conteudo::Livre(itens) => itens.retain(|i| {
            !matches!(
                i,
                modelo::Item::PrateleirasRegulaveis { .. } | modelo::Item::PrateleiraFixa { .. }
            )
        }),
        Conteudo::Dividido { partes, .. } => {
            for parte in partes {
                tirar_prateleiras(&mut parte.vao);
            }
        }
    }
}

/// Tira todas as frentes da receita: o móvel sem portas, sem gavetas de frente e sem porta de
/// correr (o closet e a estante).
fn sem_frentes(r: &mut Receita) {
    for t in &mut r.trechos {
        t.frentes.clear();
    }
}

/// O móvel sem fundo. O fundo é do móvel inteiro no modelo, então a bancada fica sem fundo nos
/// dois trechos (fazer só num pediria motor novo).
fn sem_fundo(r: &mut Receita) {
    r.padrao.fundo = Fundo::SemFundo;
}

/// Divide o vão do meio do trecho `trecho` em duas colunas iguais (1.2 da onda 1), cada uma com
/// `prateleiras` prateleiras reguláveis. A frente que cobre o meio continua cobrindo o vão pai.
fn dividir_meio_em_duas(r: &mut Receita, trecho: usize, prateleiras: u8) {
    let recuo = r.padrao.recuo_prateleira;
    let mut proximo = r.proximo_no;
    let meio = vao_do_meio(&mut r.trechos[trecho].interior);
    let coluna = |proximo: &mut u32| -> Parte {
        let no = no_novo(proximo);
        let item = modelo::Item::PrateleirasRegulaveis {
            no: no_novo(proximo),
            quantidade: prateleiras,
            recuo,
        };
        Parte::nova(
            Tamanho::Proporcao(1),
            Vao {
                no,
                conteudo: Conteudo::Livre(vec![item]),
            },
        )
    };
    let partes = vec![coluna(&mut proximo), coluna(&mut proximo)];
    meio.conteudo = Conteudo::Dividido {
        sentido: Sentido::Vertical,
        partes,
    };
    r.proximo_no = proximo;
}

/// Troca a frente de abrir do trecho `trecho` que cobre o vão `no` (o meio, antes de dividi-lo)
/// por uma porta de correr (1.4): as folhas do padrão, com o trilho e as roldanas de `f`, sem
/// dobradiça.
fn frente_de_correr_no_meio(r: &mut Receita, trecho: usize, no: u32, f: &FerragensPartida) {
    let folhas = usize::from(r.padrao.correr.folhas_padrao).clamp(FOLHAS_MINIMAS, FOLHAS_MAXIMAS);
    let montagem = r.padrao.correr.montagem_padrao;
    if let Some(frente) = r.trechos[trecho]
        .frentes
        .iter_mut()
        .find(|fr| fr.cobre == [no])
    {
        frente.tipo = TipoFrente::Correr;
        frente.dobradica = None;
        frente.correr = Some(FolhasDeCorrer {
            montagem,
            larguras: vec![Tamanho::Proporcao(1); folhas],
            trilho: f.trilho,
            roldanas: f.roldanas,
        });
    }
}

/// Um vão sem nada e sem divisão, para a parte de cabideiro (sem prateleira; o cabide é o PR G).
fn vazio(no: u32) -> Vao {
    Vao {
        no,
        conteudo: Conteudo::Livre(Vec::new()),
    }
}

/// A coluna de cabideiro do closet: maleiro em cima (400, vazio) e o resto, o espaço do cabide.
/// Com `cabide` (tubo e suporte do projeto), o resto leva o `Item::Cabideiro` com a distância
/// do topo da regra; sem ele, o resto sai vazio.
fn cabideiro(
    proximo: &mut u32,
    cabide: Option<(Id<ItemFerragem>, Option<Id<ItemFerragem>>)>,
) -> Vao {
    let no = no_novo(proximo);
    let maleiro = Parte::nova(Tamanho::Fixo(mm(400.0)), vazio(no_novo(proximo)));
    let no_resto = no_novo(proximo);
    let resto_vazio = match cabide {
        Some((tubo, suporte)) => Vao {
            no: no_resto,
            conteudo: Conteudo::Livre(vec![modelo::Item::Cabideiro {
                no: no_novo(proximo),
                tubo,
                suporte,
                distancia_topo: None,
            }]),
        },
        None => vazio(no_resto),
    };
    let resto = Parte::nova(Tamanho::Proporcao(1), resto_vazio);
    Vao {
        no,
        conteudo: Conteudo::Dividido {
            sentido: Sentido::Horizontal,
            partes: vec![maleiro, resto],
        },
    }
}

/// Põe `quantidade` prateleiras reguláveis na parte cega do canto de um trecho (a parte `Fixo` da
/// raiz do interior, a que fica no canto aberto). O nó da prateleira sai de `proximo`.
fn prateleiras_na_parte_de_canto(vao: &mut Vao, proximo: &mut u32, quantidade: u8, recuo: Medida) {
    let Conteudo::Dividido { partes, .. } = &mut vao.conteudo else {
        return;
    };
    if let Some(parte) = partes
        .iter_mut()
        .find(|p| matches!(p.tamanho, Tamanho::Fixo(_)))
    {
        parte.vao.conteudo = Conteudo::Livre(vec![modelo::Item::PrateleirasRegulaveis {
            no: no_novo(proximo),
            quantidade,
            recuo,
        }]);
    }
}

/// A coluna de gavetas do closet (só no trecho A): maleiro em cima (400, vazio), prateleiras
/// reguláveis no meio (2) e um gaveteiro de 3 gavetas iguais embaixo (600). As frentes de gaveta
/// são as do próprio item; o vão não leva porta.
fn coluna_de_gavetas(
    proximo: &mut u32,
    recuo: Medida,
    corredica: Id<ItemFerragem>,
    puxador: Option<Id<ItemFerragem>>,
) -> Vao {
    let no = no_novo(proximo);
    let maleiro = Parte::nova(Tamanho::Fixo(mm(400.0)), vazio(no_novo(proximo)));
    let no_prateleiras = no_novo(proximo);
    let prateleiras = Parte::nova(
        Tamanho::Proporcao(1),
        Vao {
            no: no_prateleiras,
            conteudo: Conteudo::Livre(vec![modelo::Item::PrateleirasRegulaveis {
                no: no_novo(proximo),
                quantidade: 2,
                recuo,
            }]),
        },
    );
    let no_gavetas = no_novo(proximo);
    let gavetas = Parte::nova(
        Tamanho::Fixo(mm(600.0)),
        Vao {
            no: no_gavetas,
            conteudo: Conteudo::Livre(vec![modelo::Item::Gaveteiro {
                no: no_novo(proximo),
                frentes: vec![
                    Tamanho::Proporcao(1),
                    Tamanho::Proporcao(1),
                    Tamanho::Proporcao(1),
                ],
                corredica,
                puxador,
                construcao: Default::default(),
            }]),
        },
    );
    Vao {
        no,
        conteudo: Conteudo::Dividido {
            sentido: Sentido::Horizontal,
            partes: vec![maleiro, prateleiras, gavetas],
        },
    }
}

/// Aéreo em L (onda 1): A 1200 passa, B 800 para do lado direito de A, suspensos com a base a
/// 1500 mm como o aéreo. 700 de altura e 350 de profundidade; canto cego, 2 prateleiras por vão e
/// portas.
fn aereo_em_l(m: &MateriaisPartida, f: &FerragensPartida, d: &DadosDoPonto) -> Receita {
    let [largura_a, largura_b, _] = d.larguras;
    receita_de_canto(
        &aereo(m, f),
        &Dimensoes {
            larguras: vec![
                largura_a.unwrap_or(mm(1200.0)),
                largura_b.unwrap_or(mm(800.0)),
            ],
            altura: d.altura.unwrap_or(mm(700.0)),
            profundidade: d.profundidade.unwrap_or(mm(350.0)),
        },
        2,
        vec![canto(Lado::Direita, Passa::Primeiro, d.regua)],
        f,
        d,
        false,
    )
}

/// Balcão em L com canto aberto (onda 1): o do Balcão em L (A 1500, B 1000, caixa de 720), com o
/// canto aberto, 1 prateleira e portas.
///
/// Decisão aceita (achado 2 da revisão da onda 1): o trecho B leva `Tampo::Inteiro`, e não as
/// travessas do balcão reto. Com travessas, o motor dá `ReceitaAdaptada` (a travessa de trás
/// ficaria solta no canto) e fecha o canto sozinho. Com o tampo inteiro o canto fica do jeito
/// que a receita diz: o reforço de canto (`Papel::ReforcoDeCanto`) entra no B e a lateral do B
/// do lado do canto não entra. O custo é uma chapa a mais, de 964 × 560 mm, e a construção fica
/// mista no mesmo L (tampo inteiro no B, travessas no A).
fn balcao_em_l_aberto(m: &MateriaisPartida, f: &FerragensPartida, d: &DadosDoPonto) -> Receita {
    let [largura_a, largura_b, _] = d.larguras;
    let mut r = receita_de_canto(
        &balcao(m, f),
        &Dimensoes {
            larguras: vec![
                largura_a.unwrap_or(mm(1500.0)),
                largura_b.unwrap_or(mm(1000.0)),
            ],
            altura: d.altura.unwrap_or(mm(720.0)),
            profundidade: d.profundidade.unwrap_or(mm(560.0)),
        },
        1,
        vec![canto_aberto(Lado::Direita, Passa::Primeiro, d.regua)],
        f,
        d,
        false,
    );
    // O trecho que para no canto aberto (B) não pode ter travessas no lugar do tampo: a travessa
    // de trás ficaria solta no canto, e o motor fecha o canto (ReceitaAdaptada). Vai o tampo
    // inteiro, como o da torre e do aéreo.
    r.trechos[1].caixa.tampo = Tampo::Inteiro;
    r
}

/// A porta de canto (`PortaDeCanto`) que cobre o vão `cobre` do trecho que passa: a dobradiça e o
/// puxador de `f`, e a dobradiça de ligação (`ligacao`), que só o canto aberto leva.
fn porta_de_canto(
    no: u32,
    cobre: u32,
    f: &FerragensPartida,
    ligacao: Option<Id<ItemFerragem>>,
) -> Frente {
    Frente {
        no,
        cobre: vec![cobre],
        tipo: TipoFrente::PortaDeCanto,
        sobreposicao: Sobreposicao::Total,
        dobradica: f.dobradica,
        puxador: f.puxador,
        pistao: None,
        ligacao,
        correr: None,
    }
}

/// Um módulo de canto aberto com porta em L (onda 2): A passa e tem o interior de `prateleiras`
/// prateleiras reguláveis, ou a ferragem de canto `ferragem` no lugar delas, coberto pela porta de
/// canto; B para, é uma raiz livre, vazia e sem frente (a folha de B é da porta de canto de A). O
/// canto aberto tem régua 0, e os dois trechos têm tampo inteiro (a base e o tampo do vão da
/// ferragem de canto recebem os furos). Os nós saem de 0, como em `Montagem`.
fn modulo_de_porta_em_l(
    molde: &Receita,
    f: &FerragensPartida,
    d: &DadosDoPonto,
    dims: Dimensoes,
    prateleiras: u8,
    ferragem: Option<Id<ItemFerragem>>,
) -> Receita {
    let mut padrao = molde.padrao.clone();
    padrao.regua_de_canto = d.regua;
    let mut proximo = 0;
    let mut trechos = Vec::new();
    for (i, largura) in dims.larguras.iter().enumerate() {
        let mut caixa = molde.trechos[0].caixa.clone();
        caixa.largura = *largura;
        caixa.altura = dims.altura;
        caixa.profundidade = dims.profundidade;
        caixa.tampo = Tampo::Inteiro;
        let raiz = no_novo(&mut proximo);
        let (itens, frentes) = if i == 0 {
            let mut itens = Vec::new();
            if let Some(item) = ferragem {
                itens.push(modelo::Item::FerragemDeCanto {
                    no: no_novo(&mut proximo),
                    item,
                });
            } else if prateleiras > 0 {
                itens.push(modelo::Item::PrateleirasRegulaveis {
                    no: no_novo(&mut proximo),
                    quantidade: prateleiras,
                    recuo: molde.padrao.recuo_prateleira,
                });
            }
            let frente = porta_de_canto(no_novo(&mut proximo), raiz, f, f.ligacao);
            (itens, vec![frente])
        } else {
            (Vec::new(), Vec::new())
        };
        trechos.push(Trecho {
            acabamentos: Default::default(),
            caixa,
            interior: Vao {
                no: raiz,
                conteudo: Conteudo::Livre(itens),
            },
            frentes,
        });
    }
    Receita {
        motor: chapas::VERSAO_MOTOR,
        trechos,
        cantos: vec![canto_aberto(Lado::Direita, Passa::Primeiro, Medida::ZERO)],
        padrao,
        proximo_no: proximo,
    }
}

/// Balcão de canto com porta em L (onda 2): A 900 passa e B 340 para, de balcão de 720 × 560. A
/// tem 1 prateleira regulável sob a porta de canto; B é vazio e sem frente. Ver
/// [`modulo_de_porta_em_l`].
fn balcao_de_canto_porta_em_l(
    m: &MateriaisPartida,
    f: &FerragensPartida,
    d: &DadosDoPonto,
) -> Receita {
    let [largura_a, largura_b, _] = d.larguras;
    modulo_de_porta_em_l(
        &balcao(m, f),
        f,
        d,
        Dimensoes {
            larguras: vec![
                largura_a.unwrap_or(mm(900.0)),
                largura_b.unwrap_or(mm(340.0)),
            ],
            altura: d.altura.unwrap_or(mm(720.0)),
            profundidade: d.profundidade.unwrap_or(mm(560.0)),
        },
        1,
        None,
    )
}

/// Aéreo de canto com porta em L (onda 2): A 600 passa e B 250 para, de aéreo de 700 × 350,
/// suspenso com a base a 1500 mm como o aéreo. A tem 2 prateleiras sob a porta de canto. Ver
/// [`modulo_de_porta_em_l`].
fn aereo_de_canto_porta_em_l(
    m: &MateriaisPartida,
    f: &FerragensPartida,
    d: &DadosDoPonto,
) -> Receita {
    let [largura_a, largura_b, _] = d.larguras;
    modulo_de_porta_em_l(
        &aereo(m, f),
        f,
        d,
        Dimensoes {
            larguras: vec![
                largura_a.unwrap_or(mm(600.0)),
                largura_b.unwrap_or(mm(250.0)),
            ],
            altura: d.altura.unwrap_or(mm(700.0)),
            profundidade: d.profundidade.unwrap_or(mm(350.0)),
        },
        2,
        None,
    )
}

/// Balcão de canto com carrossel (onda 2): o de porta em L, com o carrossel no vão de A no lugar
/// da prateleira. Ver [`modulo_de_porta_em_l`].
fn balcao_de_canto_com_carrossel(
    m: &MateriaisPartida,
    f: &FerragensPartida,
    d: &DadosDoPonto,
) -> Receita {
    let [largura_a, largura_b, _] = d.larguras;
    modulo_de_porta_em_l(
        &balcao(m, f),
        f,
        d,
        Dimensoes {
            larguras: vec![
                largura_a.unwrap_or(mm(900.0)),
                largura_b.unwrap_or(mm(340.0)),
            ],
            altura: d.altura.unwrap_or(mm(720.0)),
            profundidade: d.profundidade.unwrap_or(mm(560.0)),
        },
        0,
        f.ferragem_de_canto,
    )
}

/// Balcão cego com canto mágico (onda 2): A 1100 passa e B 1000 para, de balcão de 720 × 560 com
/// canto cego e a régua do padrão. B é o trecho do balcão em L (1 prateleira e portas). A é uma
/// raiz livre com o canto mágico, coberta pela porta de canto só com a folha de A (no cego não há
/// dobradiça de ligação): a parte cega e a frente que o `trecho` põe no A saem.
fn balcao_cego_com_canto_magico(
    m: &MateriaisPartida,
    f: &FerragensPartida,
    d: &DadosDoPonto,
) -> Receita {
    let [largura_a, largura_b, _] = d.larguras;
    let mut r = receita_de_canto(
        &balcao(m, f),
        &Dimensoes {
            larguras: vec![
                largura_a.unwrap_or(mm(1100.0)),
                largura_b.unwrap_or(mm(1000.0)),
            ],
            altura: d.altura.unwrap_or(mm(720.0)),
            profundidade: d.profundidade.unwrap_or(mm(560.0)),
        },
        1,
        vec![canto(Lado::Direita, Passa::Primeiro, d.regua)],
        f,
        d,
        false,
    );
    let raiz = r.trechos[0].interior.no;
    let no_item = no_novo(&mut r.proximo_no);
    let no_frente = no_novo(&mut r.proximo_no);
    let itens = f
        .ferragem_de_canto
        .map(|item| modelo::Item::FerragemDeCanto { no: no_item, item })
        .into_iter()
        .collect();
    r.trechos[0].interior = Vao {
        no: raiz,
        conteudo: Conteudo::Livre(itens),
    };
    r.trechos[0].frentes = vec![porta_de_canto(no_frente, raiz, f, None)];
    r
}

/// Um módulo de canto diagonal (onda 3): A passa e tem o interior de `prateleiras` prateleiras
/// reguláveis, coberto por uma porta de uma folha (`Porta { Esquerda }`, com a dobradiça e o
/// puxador de `f`, sem dobradiça de ligação); B para, é uma raiz livre, vazia e sem frente. O canto
/// é `Diagonal` com régua 0, e os dois trechos têm tampo inteiro (exigido pelo diagonal). Os nós
/// saem de 0, como em [`modulo_de_porta_em_l`].
fn modulo_diagonal(
    molde: &Receita,
    f: &FerragensPartida,
    d: &DadosDoPonto,
    dims: Dimensoes,
    prateleiras: u8,
) -> Receita {
    let mut padrao = molde.padrao.clone();
    padrao.regua_de_canto = d.regua;
    let mut proximo = 0;
    let mut trechos = Vec::new();
    for (i, largura) in dims.larguras.iter().enumerate() {
        let mut caixa = molde.trechos[0].caixa.clone();
        caixa.largura = *largura;
        caixa.altura = dims.altura;
        caixa.profundidade = dims.profundidade;
        caixa.tampo = Tampo::Inteiro;
        let raiz = no_novo(&mut proximo);
        let (itens, frentes) = if i == 0 {
            let mut itens = Vec::new();
            if prateleiras > 0 {
                itens.push(modelo::Item::PrateleirasRegulaveis {
                    no: no_novo(&mut proximo),
                    quantidade: prateleiras,
                    recuo: molde.padrao.recuo_prateleira,
                });
            }
            let frente = Frente {
                no: no_novo(&mut proximo),
                cobre: vec![raiz],
                tipo: TipoFrente::Porta {
                    lado: LadoPorta::Esquerda,
                },
                sobreposicao: Sobreposicao::Total,
                dobradica: f.dobradica,
                puxador: f.puxador,
                pistao: None,
                ligacao: None,
                correr: None,
            };
            (itens, vec![frente])
        } else {
            (Vec::new(), Vec::new())
        };
        trechos.push(Trecho {
            acabamentos: Default::default(),
            caixa,
            interior: Vao {
                no: raiz,
                conteudo: Conteudo::Livre(itens),
            },
            frentes,
        });
    }
    Receita {
        motor: chapas::VERSAO_MOTOR,
        trechos,
        cantos: vec![Canto {
            virada: Lado::Direita,
            passa: Passa::Primeiro,
            tipo: TipoDeCanto::Diagonal,
            regua: Medida::ZERO,
        }],
        padrao,
        proximo_no: proximo,
    }
}

/// Balcão de canto diagonal (onda 3): A 900 passa e B 340 para, de balcão de 720 × 560, a 45°
/// (B = A − profundidade). Ver [`modulo_diagonal`].
fn balcao_diagonal(m: &MateriaisPartida, f: &FerragensPartida, d: &DadosDoPonto) -> Receita {
    let [largura_a, largura_b, _] = d.larguras;
    modulo_diagonal(
        &balcao(m, f),
        f,
        d,
        Dimensoes {
            larguras: vec![
                largura_a.unwrap_or(mm(900.0)),
                largura_b.unwrap_or(mm(340.0)),
            ],
            altura: d.altura.unwrap_or(mm(720.0)),
            profundidade: d.profundidade.unwrap_or(mm(560.0)),
        },
        1,
    )
}

/// Aéreo de canto diagonal (onda 3): A 600 passa e B 250 para, de aéreo de 700 × 350 a 45°,
/// suspenso com a base a 1500 mm. A tem 2 prateleiras sob a porta. Ver [`modulo_diagonal`].
fn aereo_diagonal(m: &MateriaisPartida, f: &FerragensPartida, d: &DadosDoPonto) -> Receita {
    let [largura_a, largura_b, _] = d.larguras;
    modulo_diagonal(
        &aereo(m, f),
        f,
        d,
        Dimensoes {
            larguras: vec![
                largura_a.unwrap_or(mm(600.0)),
                largura_b.unwrap_or(mm(250.0)),
            ],
            altura: d.altura.unwrap_or(mm(700.0)),
            profundidade: d.profundidade.unwrap_or(mm(350.0)),
        },
        2,
    )
}

/// Roupeiro de canto diagonal (onda 3): A 1000 passa e B 400 para, de torre de 2200 × 600 a 45°.
/// A tem 4 prateleiras sob a porta. Ver [`modulo_diagonal`].
fn roupeiro_diagonal(m: &MateriaisPartida, f: &FerragensPartida, d: &DadosDoPonto) -> Receita {
    let [largura_a, largura_b, _] = d.larguras;
    modulo_diagonal(
        &torre(m, f),
        f,
        d,
        Dimensoes {
            larguras: vec![
                largura_a.unwrap_or(mm(1000.0)),
                largura_b.unwrap_or(mm(400.0)),
            ],
            altura: d.altura.unwrap_or(mm(2200.0)),
            profundidade: d.profundidade.unwrap_or(mm(600.0)),
        },
        4,
    )
}

/// Closet em L sem portas (onda 1): A 1600 passa, B 1200 para, de torre, com canto aberto. Sem
/// frentes. O meio do A vira duas colunas: a de cabideiro e a de gavetas (a de cabideiro com
/// maleiro, e a de gavetas com maleiro, 2 prateleiras e o gaveteiro de 3 gavetas embaixo, a
/// corrediça do pedido). O meio do B é uma coluna só de cabideiro (maleiro em cima e o resto
/// vazio; se o vão largo não couber na divisória do maleiro, volta a duas colunas). A parte de
/// canto do A (a cega do canto aberto) leva 5 prateleiras reguláveis, que o motor corta como
/// prateleiras de canto em L (achado 1 da revisão da onda 1).
///
/// Altura: a caixa de fábrica é 2300 (total de 2400 menos os pés). Abaixo de ~1200 mm o maleiro
/// de 400 e o gavetão de 600 não cabem, e o motor dá pendência; a lógica não muda por isso.
fn closet_em_l(
    m: &MateriaisPartida,
    f: &FerragensPartida,
    corredica: Id<ItemFerragem>,
    d: &DadosDoPonto,
) -> Receita {
    let molde = torre(m, f);
    let [largura_a, largura_b, _] = d.larguras;
    let mut r = receita_de_canto(
        &molde,
        &Dimensoes {
            larguras: vec![
                largura_a.unwrap_or(mm(1600.0)),
                largura_b.unwrap_or(mm(1200.0)),
            ],
            altura: d.altura.unwrap_or(altura_de_fabrica(2400.0, &molde)),
            profundidade: d.profundidade.unwrap_or(mm(550.0)),
        },
        0,
        vec![canto_aberto(Lado::Direita, Passa::Primeiro, d.regua)],
        f,
        d,
        false,
    );
    sem_frentes(&mut r);
    let recuo = r.padrao.recuo_prateleira;
    let mut proximo = r.proximo_no;
    for (i, t) in r.trechos.iter_mut().enumerate() {
        tirar_prateleiras(&mut t.interior);
        if i == 0 {
            let segunda = coluna_de_gavetas(&mut proximo, recuo, corredica, f.puxador);
            let primeira = cabideiro(&mut proximo, d.cabideiro);
            let meio = vao_do_meio(&mut t.interior);
            meio.conteudo = Conteudo::Dividido {
                sentido: Sentido::Vertical,
                partes: vec![
                    Parte::nova(Tamanho::Proporcao(1), primeira),
                    Parte::nova(Tamanho::Proporcao(1), segunda),
                ],
            };
            prateleiras_na_parte_de_canto(&mut t.interior, &mut proximo, 5, recuo);
        } else {
            // Uma coluna só de cabideiro no B (achado 6 da revisão): o meio vira o vão do cabideiro.
            let coluna = cabideiro(&mut proximo, d.cabideiro);
            vao_do_meio(&mut t.interior).conteudo = coluna.conteudo;
        }
    }
    r.proximo_no = proximo;
    r
}

/// Estante em L (onda 1): A 1200 passa, B 1000 para, de torre, com canto aberto, 300 de
/// profundidade e 4 prateleiras por vão, sem frentes.
fn estante_em_l(m: &MateriaisPartida, f: &FerragensPartida, d: &DadosDoPonto) -> Receita {
    let molde = torre(m, f);
    let [largura_a, largura_b, _] = d.larguras;
    let mut r = receita_de_canto(
        &molde,
        &Dimensoes {
            larguras: vec![
                largura_a.unwrap_or(mm(1200.0)),
                largura_b.unwrap_or(mm(1000.0)),
            ],
            altura: d.altura.unwrap_or(altura_de_fabrica(1800.0, &molde)),
            profundidade: d.profundidade.unwrap_or(mm(300.0)),
        },
        4,
        vec![canto_aberto(Lado::Direita, Passa::Primeiro, d.regua)],
        f,
        d,
        false,
    );
    sem_frentes(&mut r);
    // Na estante tudo fica à vista: a parte cega do canto aberto (as prateleiras de canto em L)
    // leva as mesmas 4 prateleiras dos outros vãos, alinhadas, e não as 2 que a `Montagem` põe
    // no canto aberto dos roupeiros (lá elas só se alcançam pela porta do vão de canto).
    let recuo = r.padrao.recuo_prateleira;
    let mut proximo = r.proximo_no;
    prateleiras_na_parte_de_canto(&mut r.trechos[0].interior, &mut proximo, 4, recuo);
    r.proximo_no = proximo;
    r
}

/// Bancada de banheiro em L (onda 1): A 1200 passa, B 800 para, de balcão, com canto cego, 480 de
/// profundidade e **sem fundo** (ver [`sem_fundo`]). O A é o vão da pia, sem prateleira; o B tem
/// 1 prateleira. Os dois com portas.
fn bancada_banheiro_em_l(m: &MateriaisPartida, f: &FerragensPartida, d: &DadosDoPonto) -> Receita {
    let molde = balcao(m, f);
    let [largura_a, largura_b, _] = d.larguras;
    let mut r = receita_de_canto(
        &molde,
        &Dimensoes {
            larguras: vec![
                largura_a.unwrap_or(mm(1200.0)),
                largura_b.unwrap_or(mm(800.0)),
            ],
            altura: d.altura.unwrap_or(altura_de_fabrica(800.0, &molde)),
            profundidade: d.profundidade.unwrap_or(mm(480.0)),
        },
        1,
        vec![canto(Lado::Direita, Passa::Primeiro, d.regua)],
        f,
        d,
        false,
    );
    sem_fundo(&mut r);
    tirar_prateleiras(&mut r.trechos[0].interior);
    r
}

/// O vão livre do meio do trecho `trecho` (achado 5 da revisão da onda 1): a largura, menos as
/// duas laterais (`2·e`) e, para cada parte cega do trecho, a própria parte mais a divisória dela
/// (`cega + e`). `e` é a espessura da caixa. É o vão em que a prateleira do meio fica.
fn vao_livre_do_meio(r: &Receita, trecho: usize, largura: Medida, d: &DadosDoPonto) -> Medida {
    let e = d.espessura_caixa;
    let profundidade = r.trechos[trecho].caixa.profundidade;
    let (esq, dir) = cegas_do_trecho(
        &r.cantos,
        trecho,
        profundidade,
        d.espessura_frente,
        d.espessura_caixa,
    );
    [esq, dir]
        .into_iter()
        .flatten()
        .fold(largura - e - e, |livre, cega| livre - (cega + e))
}

/// Roupeiro em L de correr (onda 1): A 1800 passa, B 1200 para, de torre, com canto cego, 600 de
/// profundidade. Cada trecho tem a frente de correr no vão do meio (1.4); o meio é dividido em
/// duas colunas quando o vão livre do meio passa de 1000 mm (o vão de prateleira não pode passar
/// disso; ver [`vao_livre_do_meio`]). Com as medidas de fábrica os dois trechos são divididos
/// (A: 1146 mm livres; B: 1164). A parte cega do canto (dentro do A) não tem frente: é escondida
/// pelo B.
fn roupeiro_em_l_de_correr(
    m: &MateriaisPartida,
    f: &FerragensPartida,
    d: &DadosDoPonto,
) -> Receita {
    let molde = torre(m, f);
    let [largura_a, largura_b, _] = d.larguras;
    let larguras = [
        largura_a.unwrap_or(mm(1800.0)),
        largura_b.unwrap_or(mm(1200.0)),
    ];
    let mut r = receita_de_canto(
        &molde,
        &Dimensoes {
            larguras: larguras.to_vec(),
            altura: d.altura.unwrap_or(altura_de_fabrica(2400.0, &molde)),
            profundidade: d.profundidade.unwrap_or(mm(600.0)),
        },
        2,
        vec![canto(Lado::Direita, Passa::Primeiro, d.regua)],
        f,
        d,
        false,
    );
    for (i, largura) in larguras.iter().enumerate() {
        // O nó do meio é tomado antes de dividi-lo: no trecho B (sem partes) o meio é a raiz, e
        // depois da divisão o "meio" passaria a ser uma das colunas.
        let no = vao_do_meio(&mut r.trechos[i].interior).no;
        if vao_livre_do_meio(&r, i, *largura, d) > mm(1000.0) {
            dividir_meio_em_duas(&mut r, i, 2);
        }
        frente_de_correr_no_meio(&mut r, i, no, f);
    }
    r
}

/// A receita de fábrica do ponto de partida. `corredica` é obrigatória nos pontos de partida com
/// gavetas (`PontoDePartida::usa_corredica`). Os pontos em L e U leem `dados`; os retos não.
fn receita_do_ponto(
    partida: PontoDePartida,
    m: &MateriaisPartida,
    f: &FerragensPartida,
    corredica: Option<Id<ItemFerragem>>,
    dados: &DadosDoPonto,
) -> Receita {
    match (partida, corredica) {
        (PontoDePartida::BalcaoEmL, _) => balcao_em_l(m, f, dados),
        (PontoDePartida::RoupeiroEmL, _) => roupeiro_em_l(m, f, dados),
        (PontoDePartida::RoupeiroEmU, _) => roupeiro_em_u(m, f, dados),
        (PontoDePartida::AereoEmL, _) => aereo_em_l(m, f, dados),
        (PontoDePartida::BalcaoEmLAberto, _) => balcao_em_l_aberto(m, f, dados),
        (PontoDePartida::BalcaoDeCantoPortaEmL, _) => balcao_de_canto_porta_em_l(m, f, dados),
        (PontoDePartida::AereoDeCantoPortaEmL, _) => aereo_de_canto_porta_em_l(m, f, dados),
        (PontoDePartida::BalcaoDeCantoComCarrossel, _) => {
            balcao_de_canto_com_carrossel(m, f, dados)
        }
        (PontoDePartida::BalcaoCegoComCantoMagico, _) => balcao_cego_com_canto_magico(m, f, dados),
        (PontoDePartida::BalcaoDiagonal, _) => balcao_diagonal(m, f, dados),
        (PontoDePartida::AereoDiagonal, _) => aereo_diagonal(m, f, dados),
        (PontoDePartida::RoupeiroDiagonal, _) => roupeiro_diagonal(m, f, dados),
        (PontoDePartida::ClosetEmL, Some(i)) => closet_em_l(m, f, i, dados),
        (PontoDePartida::EstanteEmL, _) => estante_em_l(m, f, dados),
        (PontoDePartida::BancadaBanheiroEmL, _) => bancada_banheiro_em_l(m, f, dados),
        (PontoDePartida::RoupeiroEmLDeCorrer, _) => roupeiro_em_l_de_correr(m, f, dados),
        (PontoDePartida::Balcao, _) => balcao(m, f),
        (PontoDePartida::Aereo, _) => aereo(m, f),
        (PontoDePartida::Torre, _) => torre(m, f),
        (PontoDePartida::AereoBasculante, _) => aereo_basculante(m, f),
        (PontoDePartida::Nicho, _) => nicho(m, f),
        (PontoDePartida::BalcaoDePia, _) => balcao_de_pia(m, f),
        (PontoDePartida::RoupeiroDeCorrer, _) => roupeiro_de_correr(m, f),
        (PontoDePartida::Gaveteiro, Some(i)) => gaveteiro(m, f, i),
        (PontoDePartida::BalcaoMisto, Some(i)) => balcao_misto(m, f, i),
        (
            PontoDePartida::Gaveteiro | PontoDePartida::BalcaoMisto | PontoDePartida::ClosetEmL,
            None,
        ) => {
            unreachable!("a corrediça foi conferida antes da transação")
        }
    }
}

impl PontoDePartida {
    /// O ponto de partida tem pés ou rodapé na base de fábrica: a altura que se digita (a
    /// total) é maior que a da caixa. Aéreo, aéreo basculante, nicho e os que se apoiam no
    /// chão não têm.
    pub fn tem_pes(self) -> bool {
        altura_dos_pes(&receita_de_prova(self).trechos[0].caixa.base) > Medida::ZERO
    }
}

/// A receita de fábrica do ponto de partida com identificadores de mentira, só para ler o que
/// ela define antes de tocar no projeto (a base, o fundo). Nada dela entra no projeto.
pub(super) fn receita_de_prova(partida: PontoDePartida) -> Receita {
    let material = Id::<Material>::novo();
    let m = MateriaisPartida {
        caixa: material,
        fundo: material,
        frente: material,
        fita_caixa: None,
        fita_frente: None,
    };
    receita_do_ponto(
        partida,
        &m,
        &FerragensPartida::default(),
        partida.usa_corredica().then(Id::novo),
        &DadosDoPonto::de_fabrica(),
    )
}

/// A receita do ponto com as medidas dadas, sem tocar no projeto (ids de mentira, como em
/// `receita_de_prova`): é o que o motor vai montar, para conferir antes de inserir.
fn receita_com_dados(partida: PontoDePartida, dados: &DadosDoPonto) -> Receita {
    let material = Id::<Material>::novo();
    let m = MateriaisPartida {
        caixa: material,
        fundo: material,
        frente: material,
        fita_caixa: None,
        fita_frente: None,
    };
    receita_com_materiais(partida, &m, dados)
}

/// A receita do ponto com os materiais dados (ids que o chamador resolve) e as medidas dadas, sem
/// as ferragens do projeto. Ver [`receita_com_dados`].
fn receita_com_materiais(
    partida: PontoDePartida,
    m: &MateriaisPartida,
    dados: &DadosDoPonto,
) -> Receita {
    receita_do_ponto(
        partida,
        m,
        &FerragensPartida::default(),
        partida.usa_corredica().then(Id::novo),
        dados,
    )
}

/// O nome da ferragem de canto de cada tipo, como as mensagens o citam.
fn nome_da_ferragem_de_canto(tipo: TipoFerragemDeCanto) -> &'static str {
    match tipo {
        TipoFerragemDeCanto::Carrossel => "o carrossel",
        TipoFerragemDeCanto::MeiaLua => "a meia-lua",
        TipoFerragemDeCanto::CantoMagico => "o canto mágico",
    }
}

/// Uma medida em mm sem a unidade, com vírgula nos decimais. Arredonda para baixo (uma casa), para
/// que o número que sai de um vão recusado seja sempre menor que o mínimo.
fn numero_em_mm(m: Medida) -> String {
    let mm = (m.mm() * 10.0 + 1e-6).floor() / 10.0;
    format!("{mm}").replace('.', ",")
}

/// Confere o vão de A, onde a ferragem de canto entra, antes de tocar no projeto. A área livre é a
/// que a receita de tentativa gera (`chapas::geometria_dos_vaos`, a conta do próprio motor): largura
/// (X), profundidade (Y) e altura (Z) do vão têm de passar do mínimo da regra. Se não cabem, o
/// motor deixaria a ferragem de fora do móvel, só com uma pendência; a recusa diz as medidas que o
/// vão ficaria. `materiais` são a caixa, o fundo e a frente (a espessura deles entra no vão).
fn conferir_vao_da_ferragem_de_canto(
    partida: PontoDePartida,
    dados: &DadosDoPonto,
    materiais: [&Material; 3],
    regra: &RegraFerragemDeCanto,
) -> Result<(), ErroEdicao> {
    let mut mapa = CatalogoMapa::default();
    let mut ids = Vec::with_capacity(materiais.len());
    for material in materiais {
        let id = Id::<Material>::novo();
        mapa.materiais.insert(id, material.clone());
        ids.push(id);
    }
    let m = MateriaisPartida {
        caixa: ids[0],
        fundo: ids[1],
        frente: ids[2],
        fita_caixa: None,
        fita_frente: None,
    };
    let receita = receita_com_materiais(partida, &m, dados);
    let vaos = chapas::geometria_dos_vaos(&receita, &mapa)
        .map_err(|e| ErroEdicao::Canto(format!("o vão do A não pôde ser medido: {e}")))?;
    let raiz = receita.trechos[0].interior.no;
    let vao = vaos
        .iter()
        .find(|v| v.no == raiz)
        .ok_or_else(|| ErroEdicao::Canto("o vão do A não foi gerado".into()))?;
    let (lx, ly, lz) = (vao.x.1 - vao.x.0, vao.y.1 - vao.y.0, vao.z.1 - vao.z.0);
    if lx < regra.largura_minima || ly < regra.profundidade_minima || lz < regra.altura_minima {
        return Err(ErroEdicao::Canto(format!(
            "{} pede um vão de pelo menos {} × {} × {} mm; com estas medidas o vão fica com {} × {} × {}",
            nome_da_ferragem_de_canto(regra.tipo),
            numero_em_mm(regra.largura_minima),
            numero_em_mm(regra.profundidade_minima),
            numero_em_mm(regra.altura_minima),
            numero_em_mm(lx),
            numero_em_mm(ly),
            numero_em_mm(lz),
        )));
    }
    Ok(())
}

/// O vão mínimo da porta do trecho que passa, além das partes cegas e das divisórias: é onde
/// cabem a dobradiça e o puxador. Medido com a dobradiça de caneco e o puxador do padrão, o motor
/// gera sem pendência a partir de 28,5 mm de vão no A do L e de 37,5 mm no B do U; 40 mm dá folga.
const VAO_MINIMO_PORTA: Medida = Medida::de_decimos(400);

/// O vão mínimo do canto do trecho que para num canto aberto (F2c-1, seção 6): 400 mm livres,
/// vazio, com a própria porta. A prateleira de canto do trecho que passa entra nesse vão (seção
/// 3.3 do motor), que tem de estar vazio para ela caber. Quando o trecho é largo, o vão de canto
/// cresce até ficar igual ao vão do resto (`divisao_do_canto`).
const VAO_DO_CANTO_DO_QUE_PARA: Medida = Medida::de_decimos(4000);

/// A largura-alvo de uma porta do vão livre do meio (1.2): o meio é dividido em tantas portas
/// quanto cabem perto desta largura. Com 500 mm, um vão de 946 mm (A do roupeiro em L) vira duas
/// portas de 464 mm.
const ALVO_DA_PORTA: Medida = Medida::de_decimos(5000);

/// O maior vão de uma porta única (C2): a porta de 600 mm máx. do padrão menos as sobreposições
/// das bordas (uns 24 mm, que o motor soma ao vão). Acima disso a porta vira par, então o
/// número de portas do meio sobe até nenhuma passar daqui.
const VAO_MAXIMO_DA_PORTA: Medida = Medida::de_decimos(5600);

/// Prateleiras da parte cega do lado de um canto aberto (1.3). Nesse canto a parte cega vira as
/// prateleiras em L, que se alcançam só pela porta do vão de canto do outro trecho: duas bastam.
/// No canto cego a parte cega segue com as prateleiras do móvel.
const PRATELEIRAS_DO_CANTO_ABERTO: u8 = 2;

/// As partes do trecho que para num canto aberto, para a largura `largura` (1.1 e C2): o vão de
/// canto e quantas portas vão no resto. Com `dividir` (roupeiro), o trecho inteiro tem `k` partes
/// iguais: o vão de canto e `k − 1` portas, com `k = max(2, portas_do_meio(largura − 2·e))`. O
/// vão de canto é `⌊(largura − 2·e − (k − 1)·e) / k⌋` (truncado a 0,1 mm), nunca menos que
/// `VAO_DO_CANTO_DO_QUE_PARA`. Sem `dividir` (balcão), `k = 2`: a metade do que sobra depois das
/// laterais e da divisória, como antes (B de 1000 mm: 473 e 473).
fn divisao_do_canto(largura: Medida, e: Medida, dividir: bool) -> (Medida, usize) {
    let k = if dividir {
        portas_do_meio(largura - e - e, e).max(2)
    } else {
        2
    };
    let sobra = largura - e - e - e * (k - 1) as i32;
    // `um / k / 100`: a parte de cada uma em décimos de mm (um décimo são 100 µm), truncada.
    let parte = Medida::de_decimos(sobra.um() / k as i32 / 100);
    (VAO_DO_CANTO_DO_QUE_PARA.max(parte), k - 1)
}

/// Quantas portas o vão livre do meio pede (1.2 e C2): pelo menos uma, e tantas que cada porta
/// fique perto de `ALVO_DA_PORTA` e nenhuma passe de `VAO_MAXIMO_DA_PORTA` (a porta única que
/// passa disso vira par). Com `n` portas e `n - 1` divisórias, cada porta mais uma divisória
/// ocupa `(livre + e) / n`.
fn portas_do_meio(livre: Medida, e: Medida) -> usize {
    let com_divisoria = livre.mm() + e.mm();
    let perto_do_alvo = (com_divisoria / (ALVO_DA_PORTA.mm() + e.mm())).round();
    let ate_o_maximo = (com_divisoria / (VAO_MAXIMO_DA_PORTA.mm() + e.mm())).ceil();
    perto_do_alvo.max(ate_o_maximo).max(1.0) as usize
}

/// Se o trecho `indice` é o que para num canto (o outro lado de um canto que o trecho vizinho
/// passa).
fn trecho_que_para(cantos: &[Canto], indice: usize) -> bool {
    cantos.iter().enumerate().any(|(k, c)| {
        let passa = match c.passa {
            Passa::Primeiro => k,
            Passa::Segundo => k + 1,
        };
        let para = if passa == k { k + 1 } else { k };
        para == indice
    })
}

/// As larguras de canto (M5). Um trecho que passa tem uma parte cega em cada lado de canto que
/// encosta: a largura dele precisa passar do que elas ocupam, com as divisórias e as laterais
/// (`2·e` + cada parte cega e cada divisória), mais o vão mínimo da porta (`VAO_MINIMO_PORTA`).
/// O trecho que para num canto aberto precisa caber a parte de canto (`VAO_DO_CANTO_DO_QUE_PARA`)
/// com a divisória, a porta do resto e as laterais. O trecho que para num canto cego, sem parte
/// cega, precisa de `LARGURA_MINIMA_DO_DIAGONAL_QUE_PARA` (120 mm: medido com as ferragens do padrão,
/// o motor gera sem pendência a partir de 119 mm, B do L, e de 77,5 mm, A do U; 120 mm dá folga).
/// O reto não tem canto e não entra. Recusa com a frase de qual trecho e de quanto.
///
/// Caso da porta em L (`partida.usa_ligacao()`, canto aberto com [`TipoFrente::PortaDeCanto`]): o
/// trecho que para não leva a parte de canto, porque a folha dele é da porta de canto, que cobre o
/// vão do canto. Por isso ele conta como o trecho que para num canto cego (só a largura mínima
/// dele, `LARGURA_MINIMA_DO_DIAGONAL_QUE_PARA`), e não como o canto aberto comum.
fn conferir_larguras_do_canto(
    receita: &Receita,
    d: &DadosDoPonto,
    partida: PontoDePartida,
) -> Result<(), ErroEdicao> {
    if partida.diagonal() {
        return conferir_larguras_do_diagonal(None, receita);
    }
    let e = d.espessura_caixa;
    for (i, trecho) in receita.trechos.iter().enumerate() {
        let (esq, dir) = cegas_do_trecho(
            &receita.cantos,
            i,
            trecho.caixa.profundidade,
            d.espessura_frente,
            d.espessura_caixa,
        );
        // Na porta em L o trecho que para não tem a parte de canto: a folha dele é da porta de
        // canto, que ocupa o vão (conta como o trecho que para num canto cego).
        let canto_com_parte =
            canto_aberto_do_que_para(&receita.cantos, i).is_some() && !partida.usa_ligacao();
        let (minimo, para_caber) = if canto_com_parte {
            // Laterais (2·e), a divisória (e) e a parte de canto, mais o vão mínimo da porta.
            let minimo = e + e + e + VAO_DO_CANTO_DO_QUE_PARA + VAO_MINIMO_PORTA;
            (minimo, "o canto aberto")
        } else if esq.is_none() && dir.is_none() {
            if !trecho_que_para(&receita.cantos, i) {
                continue;
            }
            (
                LARGURA_MINIMA_DO_DIAGONAL_QUE_PARA,
                "a porta e as ferragens",
            )
        } else {
            let mut minimo = e + e;
            for w in [esq, dir].into_iter().flatten() {
                minimo = minimo + w + e;
            }
            (minimo + VAO_MINIMO_PORTA, "o canto")
        };
        if trecho.caixa.largura <= minimo {
            return Err(ErroEdicao::Canto(format!(
                "a largura {} precisa passar de {} mm para caber {para_caber}",
                modelo::nome_do_trecho(i),
                minimo.mm().round() as i64
            )));
        }
    }
    Ok(())
}

/// As larguras dos cantos diagonais da receita (onda 3, I2 e M3). A regra é a de
/// `modelo::recusa_do_diagonal`, a mesma que o motor usa para recusar o canto (`diagonal_valido`):
/// a inserção e a troca pelo painel conferem com ela. Cada canto diagonal é conferido com o par de
/// trechos que ele liga. Recusa com a frase de qual trecho e de quanto.
fn conferir_larguras_do_diagonal(
    antes: Option<&Receita>,
    depois: &Receita,
) -> Result<(), ErroEdicao> {
    for (i, canto) in depois.cantos.iter().enumerate() {
        if canto.tipo != TipoDeCanto::Diagonal {
            continue;
        }
        let Some((recusa, frase)) = recusa_do_canto_diagonal(depois, i) else {
            continue;
        };
        // Só recusa o que a edição leva para fora da regra: um canto que passa a ser diagonal
        // fora dela, ou um que estava dentro e fica fora. Um diagonal que já estava fora (legado,
        // gerado pelo motor por decisão do gerente) aceita as edições que não o tornam
        // válido→inválido (mudar a altura, virar, melhorar o ângulo). Quem só estava fora pelo
        // ângulo ainda é gerado como diagonal, com a pendência; se a edição o leva a uma medida
        // fora (o motor o derruba para aberto), ela é recusada.
        let recusa_antes = antes
            .filter(|a| {
                a.cantos
                    .get(i)
                    .is_some_and(|c| c.tipo == TipoDeCanto::Diagonal)
            })
            .and_then(|a| recusa_do_canto_diagonal(a, i))
            .map(|(recusa_antes, _)| recusa_antes);
        let aceita = match recusa_antes {
            None => false,
            Some(RecusaDoDiagonal::Angulo { .. }) => {
                matches!(recusa, RecusaDoDiagonal::Angulo { .. })
            }
            Some(_) => true,
        };
        if !aceita {
            return Err(ErroEdicao::Canto(frase));
        }
    }
    Ok(())
}

/// A recusa do canto diagonal `i` pela regra de medidas (`recusa_do_diagonal`), com a frase dela,
/// ou `None` se as larguras dele valem (ou se ele não liga dois trechos).
fn recusa_do_canto_diagonal(receita: &Receita, i: usize) -> Option<(RecusaDoDiagonal, String)> {
    let canto = receita.cantos.get(i)?;
    let (passa, para) = match canto.passa {
        Passa::Primeiro => (i, i + 1),
        Passa::Segundo => (i + 1, i),
    };
    let (p, s) = (receita.trechos.get(passa)?, receita.trechos.get(para)?);
    let recusa = recusa_do_diagonal(p.caixa.largura, s.caixa.profundidade, s.caixa.largura)?;
    let (a, b) = (modelo::nome_do_trecho(passa), modelo::nome_do_trecho(para));
    let minimo_t = T_MINIMO_DO_DIAGONAL.mm().round() as i64;
    let minimo_b = LARGURA_MINIMA_DO_DIAGONAL_QUE_PARA.mm().round() as i64;
    let frase = match recusa {
        RecusaDoDiagonal::NaoPassa { profundidade_s } => format!(
            "a largura {a} precisa passar da profundidade ({}) para o canto diagonal",
            crate::medida::formatar_mm(profundidade_s.mm())
        ),
        RecusaDoDiagonal::LarguraDeSPequena => {
            format!("a largura {b} precisa ter pelo menos {minimo_b} mm para o canto diagonal")
        }
        RecusaDoDiagonal::TPequeno { t, profundidade_s } => format!(
            "a largura {a} passa da profundidade ({}) em só {}; para o canto diagonal precisa \
             passar em pelo menos {minimo_t} mm",
            crate::medida::formatar_mm(profundidade_s.mm()),
            crate::medida::formatar_mm(t.mm()),
        ),
        RecusaDoDiagonal::Angulo { graus } => format!(
            "a frente do canto diagonal ficaria a {}°; use larguras que deem entre {}° e {}° \
             (45° com B = A − profundidade)",
            format!("{graus:.1}").replace('.', ","),
            ANGULO_MINIMO_DA_FRENTE_DIAGONAL.round() as i64,
            ANGULO_MAXIMO_DA_FRENTE_DIAGONAL.round() as i64,
        ),
    };
    Some((recusa, frase))
}

/// Os nós das frentes cuja porta única o motor geraria mais larga que o limite do padrão: esses
/// levam par de portas. Confere-se a porta que sai na geração do projeto de tentativa, com a regra
/// da verificação (`PortaLarga`), e não o vão livre (F2b-2, M3).
fn frentes_com_porta_larga(projeto: &mut Projeto, movel: Id<Movel>) -> Vec<u32> {
    if recalcular_movel(projeto, movel, &mut IdsAleatorios).is_err() {
        return Vec::new();
    }
    let Some(limite) = projeto
        .obter(movel)
        .and_then(|m| m.receita.as_ref())
        .map(|r| r.padrao.limites.largura_maxima_porta.mm())
    else {
        return Vec::new();
    };
    let mut nos: Vec<u32> = projeto
        .chapas_do_movel(movel)
        .filter(|(_, c)| c.papel == Papel::Porta)
        .filter_map(|(_, c)| {
            let no = c.chave()?.no;
            let caixa = caixa_envolvente(c).ok()?;
            let largura =
                (caixa.max[0].mm() - caixa.min[0].mm()).max(caixa.max[1].mm() - caixa.min[1].mm());
            (largura > limite + 1e-6).then_some(no)
        })
        .collect();
    nos.sort_unstable();
    nos.dedup();
    nos
}

impl Sessao {
    /// O que o painel mostra do móvel (`None` se não existe ou é livre). A caixa mostrada é a
    /// do trecho escolhido na elevação, se ela está aberta neste móvel; senão, a do trecho A.
    pub fn parametros_do_movel(&self, movel: Id<Movel>) -> Option<ParametrosDoMovel> {
        let trecho = self
            .edicao_movel
            .as_ref()
            .filter(|e| e.movel() == movel)
            .map_or(0, |e| e.trecho());
        parametros_do_trecho(&self.projeto, movel, trecho)
            .or_else(|| parametros(&self.projeto, movel))
    }

    /// Aplica uma edição ao móvel: muda a receita, **recalcula as chapas e as ferragens** e
    /// grava tudo como **um passo só** de desfazer, com o nome da edição. Os ajustes manuais
    /// do móvel são preservados pelo recálculo. Se qualquer parte falhar, o projeto fica
    /// como estava.
    pub fn editar_movel(
        &mut self,
        movel: Id<Movel>,
        edicao: EdicaoDoMovel,
    ) -> Result<ResultadoDaEdicao, ErroEdicao> {
        // O aviso da troca de canto é calculado com a receita de antes, a da edição.
        let aviso = match &edicao {
            EdicaoDoMovel::Cantos(novos) => self
                .projeto
                .obter(movel)
                .and_then(|m| m.receita.as_ref())
                .and_then(|antes| aviso_da_troca_de_canto(antes, novos)),
            _ => None,
        };
        let resultado = self.editar_movel_sem_mensagem(movel, &edicao);
        match &resultado {
            Ok(r) => {
                let nome = self
                    .projeto
                    .obter(movel)
                    .map(|m| m.nome.clone())
                    .unwrap_or_default();
                let n = r.pendencias().len();
                let mensagem = if n == 0 {
                    edicao.nome_do_passo(&nome)
                } else {
                    format!(
                        "{}: {n} {} do motor, veja no painel",
                        edicao.nome_do_passo(&nome),
                        if n == 1 { "pendência" } else { "pendências" }
                    )
                };
                self.mensagem = match aviso {
                    Some(a) => format!("{mensagem}. {a}"),
                    None => mensagem,
                };
            }
            Err(e) => self.mensagem = format!("Não foi possível mudar o móvel: {e}"),
        }
        resultado
    }

    fn editar_movel_sem_mensagem(
        &mut self,
        movel: Id<Movel>,
        edicao: &EdicaoDoMovel,
    ) -> Result<ResultadoDaEdicao, ErroEdicao> {
        if self.somente_leitura {
            return Err(ErroEdicao::SomenteLeitura);
        }
        let atual = self
            .projeto
            .obter(movel)
            .ok_or(ErroEdicao::MovelInexistente)?
            .clone();
        let mut novo = atual.clone();
        if let EdicaoDoMovel::Nome(nome) = edicao {
            if nome.trim().is_empty() {
                return Err(ErroEdicao::MedidaInvalida(
                    "o nome do móvel não pode ficar vazio",
                ));
            }
            novo.nome = nome.trim().to_owned();
        } else if edicao.e_de_ajuste() {
            // Os ajustes moram no móvel; a receita não muda (o recálculo logo abaixo reaplica).
            if novo.receita.is_none() {
                return Err(ErroEdicao::MovelLivre);
            }
            self.aplicar_nos_ajustes_do_movel(movel, &atual, &mut novo.ajustes, edicao)?;
        } else if matches!(edicao, EdicaoDoMovel::DividirVaosLargos) {
            novo.receita = Some(self.receita_com_os_vaos_largos_divididos(movel, &atual)?);
        } else {
            let receita = novo.receita.as_mut().ok_or(ErroEdicao::MovelLivre)?;
            // Dentro dela, a posição das divisórias e das prateleiras da elevação é conferida
            // contra os vãos que o motor calcula **antes de cada edição** (a de um lote vê o que
            // as anteriores fizeram).
            self.aplicar_na_receita(receita, edicao)?;
            // As medidas digitadas respeitam o mínimo e a chapa (F8); só o que a edição muda.
            let digitadas = match edicao {
                EdicaoDoMovel::Dimensoes {
                    trecho,
                    largura,
                    altura,
                    profundidade,
                } => Some((*trecho, *largura, *altura, *profundidade, Medida::ZERO)),
                EdicaoDoMovel::AlturaTotal { trecho, altura } => receita.trecho(*trecho).map(|t| {
                    (
                        *trecho,
                        None,
                        Some(*altura),
                        None,
                        altura_dos_pes(&t.caixa.base),
                    )
                }),
                _ => None,
            };
            if let Some((trecho, largura, altura, profundidade, pes)) = digitadas
                && let Some(limites) = self.limites_da_caixa(receita, trecho)
            {
                limites
                    .conferir_medidas(largura, altura, profundidade, pes)
                    .map_err(ErroEdicao::ForaDosLimites)?;
            }
            // A troca pelo painel (o canto virado para Diagonal, ou as medidas de um canto que já
            // é diagonal) confere as larguras com a mesma regra da inserção (I2), e só recusa o
            // que a edição leva para fora dela (I3).
            if matches!(
                edicao,
                EdicaoDoMovel::Cantos(_)
                    | EdicaoDoMovel::Dimensoes { .. }
                    | EdicaoDoMovel::AlturaTotal { .. }
            ) {
                conferir_larguras_do_diagonal(atual.receita.as_ref(), receita)?;
            }
        }
        manter_o_topo_do_aereo_basculante(&atual, &mut novo);
        let tem_receita = novo.receita.is_some();
        self.conferir_gaveteiro(movel, &atual, &novo, edicao)?;
        self.conferir_cabideiro(movel, &atual, &novo, edicao)?;
        // Qualquer edição da receita: a frente de correr não pode ganhar pendência nova (as
        // folhas, o trilho, a montagem, mas também uma porta de abrir ou um gaveteiro que bata
        // no tampo e na base avançados).
        if !matches!(edicao, EdicaoDoMovel::Nome(_)) && !edicao.e_de_ajuste() {
            self.conferir_pendencia_nova_do_correr(movel, &atual, &novo)?;
        }
        let nome_do_passo = edicao.nome_do_passo(&atual.nome);

        let (_, mut registro) = self
            .projeto
            .transacao(&nome_do_passo, |tx| {
                tx.substituir(movel, novo)?;
                Ok(())
            })
            .map_err(ErroEdicao::Projeto)?;
        let mut resumo = chapas::ResumoGeracao::default();
        if tem_receita {
            match recalcular_movel(&mut self.projeto, movel, &mut IdsAleatorios) {
                Ok((r, registro_chapas)) => {
                    resumo = r;
                    if let Err(e) = registro.fundir(registro_chapas) {
                        self.desfazer_registro(&registro);
                        return Err(ErroEdicao::Projeto(e));
                    }
                    // A caixa que encolhe depois de um ajuste manual da peça: o motor ignoraria
                    // a medida (ficaria negativa) e a peça sairia da caixa, ou a medida em Y
                    // ficaria abaixo do mínimo. Recusa, sem mudar nada.
                    if !edicao.e_de_ajuste() {
                        let antes = self.simular(movel, &atual);
                        if let Some(frase) = ajuste_manual_que_nao_cabe_mais(
                            &self.projeto,
                            movel,
                            &atual,
                            &resumo.pendencias,
                            antes.as_ref(),
                        ) {
                            self.desfazer_registro(&registro);
                            return Err(ErroEdicao::DaPeca(frase));
                        }
                    }
                }
                Err(e) => {
                    // O recálculo não mexeu em nada ao falhar; desfaz a troca da receita.
                    self.desfazer_registro(&registro);
                    return Err(ErroEdicao::Recalculo(e));
                }
            }
        }
        self.registrar_passo(registro);
        self.depois_de_mudar_moveis();
        Ok(ResultadoDaEdicao {
            resumo,
            avisos_do_acervo: Vec::new(),
        })
    }

    /// O que muda depois de qualquer mudança nos móveis: a cena é refeita, a seleção sai dos itens
    /// que deixaram de existir e a edição da elevação é lida de novo. Usado pela edição de um móvel e
    /// pela atualização das ferragens pelo catálogo (`sessao::atualizar_ferragens`).
    pub(super) fn depois_de_mudar_moveis(&mut self) {
        self.invalidar_cena();
        self.selecao.manter_so(|i| match i {
            Item::Movel(m) => self.projeto.moveis().contem(m),
            Item::Chapa(c) => self.projeto.chapas().contem(c),
            Item::Decoracao(d) => self.projeto.malhas().contem(d),
            Item::ModeloLivre(m) => self.projeto.modelos_livres().contem(m),
            Item::Luminaria(l) => self.luminarias.iter().any(|x| x.id == l),
            Item::Pilar(p) => self.projeto.pilares().contem(p),
            Item::Viga(v) => self.projeto.vigas().contem(v),
            Item::Laje(l) => self.projeto.lajes().contem(l),
            Item::Parede(p) => self.projeto.paredes().contem(p),
            Item::Abertura(a) => self.projeto.aberturas().contem(a),
            Item::Escada(e) => self.projeto.escadas().contem(e),
            Item::Ponto(q) => self.projeto.pontos().contem(q),
            Item::Cobertura(c) => self.projeto.coberturas().contem(c),
        });
        // O que a inserção pela elevação guardava (vãos escolhidos, alvo) era do projeto de antes.
        self.sincronizar_edicao_do_movel();
    }

    /// Aplica uma edição de ajuste (ver [`EdicaoDoMovel::e_de_ajuste`]) à lista de ajustes do
    /// móvel. O que depende do projeto é conferido aqui: o material precisa ser uma chapa, e os
    /// órfãos são os que o motor não gera para o móvel de agora.
    fn aplicar_nos_ajustes_do_movel(
        &self,
        movel: Id<Movel>,
        atual: &Movel,
        ajustes: &mut Vec<modelo::Ajuste>,
        edicao: &EdicaoDoMovel,
    ) -> Result<(), ErroEdicao> {
        let orfaos = if matches!(edicao, EdicaoDoMovel::RemoverAjustesOrfaos) {
            self.simular(movel, atual)
                .ok_or_else(|| {
                    ErroEdicao::DaPeca(
                        "o motor não consegue gerar o móvel agora; não dá para saber quais \
                         ajustes são órfãos"
                            .into(),
                    )
                })?
                .ajustes_orfaos
        } else {
            Vec::new()
        };
        let e_chapa = |id: Id<Material>| self.projeto.obter(id).is_some_and(Material::e_chapa);
        aplicar_nos_ajustes(ajustes, edicao, &orfaos, &e_chapa)
    }

    /// Aplica a edição à receita. O lote (só de edições de vão, [`EdicaoDoMovel::e_de_vao`]) vai
    /// edição por edição numa cópia, cada uma com a espessura da chapa da caixa do **trecho do
    /// vão dela** (a que a prateleira fixa e a divisória usam), e o erro de qualquer uma joga a
    /// cópia fora: a receita fica como estava.
    fn aplicar_na_receita(
        &self,
        receita: &mut Receita,
        edicao: &EdicaoDoMovel,
    ) -> Result<(), ErroEdicao> {
        if let EdicaoDoMovel::Lote(edicoes) = edicao {
            if edicoes.is_empty() {
                return Err(ErroEdicao::MedidaInvalida("o lote não tem nenhuma edição"));
            }
            // Antes de tocar em qualquer coisa: as conferências de cada tipo de edição olham
            // só a edição de cima, então o lote não pode ser um caminho para pulá-las.
            if let Some(erro) = edicao.recusa_do_lote() {
                return Err(erro);
            }
            let mut copia = receita.clone();
            for e in edicoes {
                self.aplicar_uma_edicao(&mut copia, e, true)?;
            }
            *receita = copia;
            return Ok(());
        }
        self.aplicar_uma_edicao(receita, edicao, false)
    }

    /// Uma edição que não é lote. `em_lote`: ela vem de dentro de um lote (a prateleira fixa
    /// avulsa mantém o que sempre fez, o painel do móvel confia na pendência do motor; a da
    /// elevação é conferida antes de pedir a edição e, em lote, aqui).
    fn aplicar_uma_edicao(
        &self,
        receita: &mut Receita,
        edicao: &EdicaoDoMovel,
        em_lote: bool,
    ) -> Result<(), ErroEdicao> {
        // A espessura que a prateleira fixa e a divisória usam: a da chapa da caixa do trecho
        // do vão.
        let trecho_do_vao_da_edicao = match edicao {
            EdicaoDoMovel::PrateleiraFixa { no, .. } | EdicaoDoMovel::DividirVaoEm { no, .. } => {
                trecho_do_vao(receita, *no)
            }
            _ => None,
        };
        let espessura = receita
            .trecho(trecho_do_vao_da_edicao.unwrap_or(0))
            .and_then(|t| self.projeto.obter(t.caixa.material_caixa))
            .and_then(Material::espessura)
            .unwrap_or(Medida::ZERO);
        // A posição é conferida contra os vãos de **antes** da edição.
        let posicao = posicao_da_edicao(edicao, em_lote);
        let antes = posicao.is_some().then(|| receita.clone());
        // A frente de correr que nasce (troca de tipo ou frente nova) leva o trilho e as roldanas
        // do projeto; a edição das folhas confere os itens que a pessoa escolheu.
        let era_correr = |r: &Receita, no: u32| {
            r.trechos
                .iter()
                .flat_map(|t| t.frentes.iter())
                .any(|f| f.no == no && f.tipo == modelo::TipoFrente::Correr)
        };
        let ja_era = match edicao {
            EdicaoDoMovel::Frente { no, .. } => era_correr(receita, *no),
            _ => false,
        };
        let proximo_no = receita.proximo_no;
        if let EdicaoDoMovel::FolhasDeCorrer { folhas, .. } = edicao {
            self.conferir_itens_das_folhas(folhas)?;
        }
        aplicar(receita, edicao, espessura)?;
        let nasceu = match edicao {
            EdicaoDoMovel::Frente {
                no,
                alteracao: crate::movel::AlteracaoDeFrente::Tipo(modelo::TipoFrente::Correr),
            } if !ja_era => Some(*no),
            EdicaoDoMovel::AdicionarFrente {
                tipo: modelo::TipoFrente::Correr,
                ..
            } => Some(proximo_no),
            _ => None,
        };
        if let Some(no) = nasceu {
            self.completar_folhas_novas(receita, no);
        }
        if let (Some(antes), Some((no, ferramenta, primeira))) = (antes, posicao) {
            self.conferir_a_posicao(&antes, no, ferramenta, primeira)?;
        }
        Ok(())
    }

    /// A posição da divisória ou da prateleira respeita os limites do vão `no` onde cai? O vão
    /// é o que o motor calcula para a receita de `antes` (a edição ainda não aplicada); o que o
    /// motor não posiciona (ou só nasce no meio do lote) fica sem conferir aqui: a existência
    /// dele já foi conferida ao aplicar, e o resto o motor relata como pendência.
    fn conferir_a_posicao(
        &self,
        antes: &Receita,
        no: u32,
        ferramenta: FerramentaDaElevacao,
        primeira: Medida,
    ) -> Result<(), ErroEdicao> {
        let Ok(geometrias) = chapas::geometria_dos_vaos(antes, &self.projeto) else {
            return Ok(());
        };
        let Some(g) = geometrias.iter().find(|g| g.no == no && g.livre) else {
            return Ok(());
        };
        let itens = ItensDoVao::dos_itens(itens_do_vao(antes, no), g.espessura);
        let Some(vao) = VaoNaElevacao::da_geometria(g, (0.0, 0.0), itens) else {
            return Err(ErroEdicao::ForaDosLimites(format!(
                "o vão {no} não tem espaço livre para uma chapa"
            )));
        };
        conferir_posicao(ferramenta, &vao, primeira).map_err(ErroEdicao::from)
    }

    /// A corrediça telescópica que o projeto já tem (a que o botão "Gaveteiro" do painel usa):
    /// o diálogo de inserir a deixa marcada. `None` se o projeto ainda não copiou nenhuma.
    pub fn corredica_do_projeto(&self) -> Option<&ItemFerragem> {
        self.projeto
            .itens_ferragem()
            .iter()
            .map(|(_, i)| i)
            .find(|i| matches!(&i.regra, RegraFuracao::CorredicaTelescopica(_)))
    }

    /// Os limites das medidas da caixa do trecho da receita (as chapas dele, no projeto): `None`
    /// se o trecho não existe ou o material da caixa não está no projeto ou não é chapa.
    pub(super) fn limites_da_caixa(
        &self,
        receita: &Receita,
        trecho: usize,
    ) -> Option<LimitesDaCaixa> {
        let t = receita.trecho(trecho)?;
        let caixa = self.projeto.obter(t.caixa.material_caixa)?;
        let fundo = (receita.padrao.fundo != Fundo::SemFundo)
            .then(|| self.projeto.obter(t.caixa.material_fundo))
            .flatten();
        LimitesDaCaixa::novo(caixa, fundo)
    }

    /// O que o motor geraria para o móvel, sem tocar no projeto (`None` se nem gerar dá).
    pub(super) fn simular(&self, movel: Id<Movel>, m: &Movel) -> Option<Geracao> {
        simular_no(&self.projeto, movel, m)
    }

    /// Recusa a edição de gaveteiro que deixaria as gavetas sem sair: frentes que não cabem no
    /// vão, gavetas baixas demais para a caixa (a altura mínima do padrão do móvel) ou uma
    /// altura fixa que o motor não respeitaria (sem parte proporcional, a última recebe a
    /// diferença). O resto que o motor não gera segue o caminho de sempre: pendência no painel.
    /// `antes` e `depois` são o móvel antes e depois da edição; o projeto não muda.
    fn conferir_gaveteiro(
        &self,
        movel: Id<Movel>,
        antes: &Movel,
        depois: &Movel,
        edicao: &EdicaoDoMovel,
    ) -> Result<(), ErroEdicao> {
        // As medidas de construção têm a conferência própria (qualquer pendência nova do
        // gaveteiro, não só a de medida).
        match edicao {
            EdicaoDoMovel::ConstrucaoDoGaveteiro { item, construcao } => {
                return self
                    .conferir_construcao_do_gaveteiro(movel, antes, depois, *item, construcao);
            }
            // A corrediça e o puxador: qualquer pendência nova do gaveteiro recusa (item que
            // não existe, que não é da regra certa, corrediça que não cabe).
            EdicaoDoMovel::CorredicaDoGaveteiro { item, .. }
            | EdicaoDoMovel::PuxadorDoGaveteiro { item, .. } => {
                return self
                    .conferir_pendencia_nova_do_gaveteiro(movel, antes, depois, *item, None);
            }
            // A quantidade: primeiro a conta de "quantas cabem" das frentes, depois o resto.
            EdicaoDoMovel::QuantidadeDeGavetas { item, gavetas } => {
                self.conferir_frentes_do_gaveteiro(movel, antes, depois, *item, Some(*gavetas))?;
                return self.conferir_pendencia_nova_do_gaveteiro(
                    movel,
                    antes,
                    depois,
                    *item,
                    Some(*gavetas),
                );
            }
            _ => {}
        }
        let (item, quantas) = match (edicao, &antes.receita) {
            (EdicaoDoMovel::AdicionarGaveteiro { gavetas, .. }, Some(a)) => {
                (a.proximo_no, Some(*gavetas))
            }
            (EdicaoDoMovel::AlturaFrenteGaveta { item, .. }, _) => (*item, None),
            _ => return Ok(()),
        };
        self.conferir_frentes_do_gaveteiro(movel, antes, depois, item, quantas)
    }

    /// A conta de [`Self::conferir_gaveteiro`] para o gaveteiro `item`: `quantas` é a
    /// quantidade pedida de gavetas (para a frase de "cabem no máximo"), ou `None` quando a
    /// edição é a altura de uma frente.
    fn conferir_frentes_do_gaveteiro(
        &self,
        movel: Id<Movel>,
        antes: &Movel,
        depois: &Movel,
        item: u32,
        quantas: Option<u8>,
    ) -> Result<(), ErroEdicao> {
        let Some(receita) = &depois.receita else {
            return Ok(());
        };
        // As pendências de medida das peças deste gaveteiro: (gaveta, frase do motor). A gaveta
        // (de 0) vem do alvo da pendência, quando ele aponta para a frente de uma gaveta.
        let sem_caber = |g: &Geracao| -> Vec<(Option<u16>, String)> {
            g.pendencias
                .iter()
                .filter(|p| p.codigo == CodigoPendencia::MedidaImpossivel)
                .filter_map(|p| match &p.alvo {
                    Some(Alvo::Chapa(k)) if k.no == item => Some((
                        (k.papel == Papel::FrenteGaveta).then_some(k.indice),
                        p.mensagem.clone(),
                    )),
                    _ => None,
                })
                .collect()
        };
        let Some(gerado) = self.simular(movel, depois) else {
            return Ok(());
        };
        let problemas = sem_caber(&gerado);
        let ja_tinha = self
            .simular(movel, antes)
            .map(|g| sem_caber(&g))
            .unwrap_or_default();
        if problemas.len() > ja_tinha.len() {
            // A gaveta citada é a que passou a falhar com a edição (pendência nova), não uma
            // que já estava sem caber antes; sem nenhuma nova identificável, a primeira.
            let (gaveta, motivo) = problemas
                .iter()
                .find(|(g, _)| !ja_tinha.iter().any(|(a, _)| a == g))
                .or_else(|| problemas.first())
                .map_or((None, ""), |(g, m)| (*g, m.as_str()));
            let Some(pedidas) = quantas else {
                // Diz qual gaveta ficou sem espaço: nem sempre é a que a pessoa acabou de editar.
                return Err(ErroEdicao::GaveteiroNaoCabe(match gaveta {
                    Some(g) => format!("a gaveta {} não cabe no vão: {motivo}", g + 1),
                    None => format!("essa altura de gaveta não cabe no vão: {motivo}"),
                }));
            };
            // Quantas gavetas iguais cabem neste vão (a conta é do motor, não daqui).
            let cabem = (1..pedidas)
                .rev()
                .find(|n| {
                    let mut teste = depois.clone();
                    if let Some(r) = &mut teste.receita
                        && let Some(frentes) = frentes_do_gaveteiro(r, item)
                    {
                        frentes.truncate(usize::from(*n));
                    }
                    self.simular(movel, &teste)
                        .is_some_and(|g| sem_caber(&g).is_empty())
                })
                .unwrap_or(0);
            // A altura mínima que vale para este gaveteiro (a sobrescrita dele, se houver).
            let minima = super::gaveteiro::localizar(receita, item)
                .and_then(|a| {
                    let caixa = &receita.trecho(a.trecho)?.caixa;
                    Some(a.construcao.efetiva(&receita.padrao, caixa).altura_minima)
                })
                .unwrap_or(receita.padrao.gaveta.altura_minima);
            return Err(ErroEdicao::GaveteiroNaoCabe(if cabem == 0 {
                format!("este vão não comporta gavetas: {motivo}")
            } else {
                format!(
                    "{pedidas} gavetas não cabem neste vão: cabem no máximo {cabem} \
                     (cada caixa de gaveta precisa de pelo menos {minima} de altura, fora as \
                     folgas)"
                )
            }));
        }
        // Altura fixa pedida × altura gerada: o campo não pode mostrar uma medida e a peça ter
        // outra. Só acontece quando todas as frentes são fixas e não somam o espaço (com uma
        // proporcional, ela absorve a diferença). Compara com o que o motor gera sem os
        // ajustes manuais: um ajuste que mexe na frente é decisão da pessoa, não desvio do
        // motor.
        let mut receita = receita.clone();
        let Some(frentes) = frentes_do_gaveteiro(&mut receita, item).map(|f| f.clone()) else {
            return Ok(());
        };
        if !frentes.iter().all(|f| matches!(f, Tamanho::Fixo(_))) {
            return Ok(());
        }
        let mut sem_ajustes = depois.clone();
        sem_ajustes.ajustes.clear();
        let Some(gerado) = self.simular(movel, &sem_ajustes) else {
            return Ok(());
        };
        for (i, altura) in frentes.iter().enumerate() {
            let Tamanho::Fixo(pedida) = altura else {
                continue;
            };
            let Some(chapa) = gerado.chapas.iter().find(|c| {
                c.chapa.chave().is_some_and(|k| {
                    k.no == item && k.papel == Papel::FrenteGaveta && usize::from(k.indice) == i
                })
            }) else {
                continue;
            };
            let Ok(caixa) = caixa_envolvente(&chapa.chapa) else {
                continue;
            };
            let saiu = caixa.max[2] - caixa.min[2];
            if (i64::from(saiu.um()) - i64::from(pedida.um())).abs() > 50 {
                return Err(ErroEdicao::GaveteiroNaoCabe(format!(
                    "a gaveta {} sairia com {saiu} em vez de {pedida}: com todas as alturas \
                     fixas a última recebe a diferença; deixe uma gaveta proporcional (ex. 1x) \
                     ou faça as medidas somarem o espaço",
                    i + 1
                )));
            }
        }
        Ok(())
    }

    /// Traz um material do catálogo da empresa para o projeto (a cópia com a revisão) e
    /// devolve o id da cópia; se o projeto já tem uma cópia igual, devolve a dele.
    ///
    /// Se o projeto já tem a cópia (a mesma, ignorando a aparência: ver `copia_existente`), ela é
    /// reaproveitada e nada é lido do acervo; a aparência que o projeto trocou nela fica. Senão, a
    /// cópia nova é materializada: se ela tem origem no acervo (`aparencia.acervo`), as imagens do
    /// item são lidas do `acervo` e postas no projeto como recursos (ver `materiais_do_acervo`).
    /// Sem acervo (`None`), ou com o item ausente ou de outra revisão, a cópia nova vai sem
    /// imagens e a função devolve o aviso no segundo item do retorno; a inserção nunca falha por isso.
    ///
    /// A cópia entra no histórico como um passo **"Trazer <nome> do catálogo"**, como qualquer edição:
    /// desfazer tira a cópia (e os recursos de imagem que só ela usava), refazer a traz de volta. Quando
    /// a ação é "trazer e editar" (o painel do móvel), o passo é juntado ao da edição (ver
    /// [`Sessao::passo_unico`]). Uma cópia que o projeto já tem não gera passo.
    pub fn trazer_material_do_catalogo(
        &mut self,
        catalogo: &CatalogoDaEmpresa,
        codigo: &str,
        acervo: Option<&Acervos>,
    ) -> Result<(Id<Material>, Vec<String>), ErroEdicao> {
        if self.somente_leitura {
            return Err(ErroEdicao::SomenteLeitura);
        }
        let m = catalogo.material(codigo).ok_or_else(|| {
            ErroEdicao::Catalogo(format!("o código {codigo:?} não está no catálogo"))
        })?;
        // A cópia que o projeto já tem, igual a menos das imagens, é reaproveitada sem ler o acervo:
        // só a cópia nova é materializada, e só ela ganha recursos (nada fica órfão no projeto).
        if let Some(existente) = copia_existente(self.projeto.materiais(), m) {
            return Ok((existente, Vec::new()));
        }
        let mut pendentes = ImagensPendentes::new();
        let mut lidas = ImagensLidas::new();
        let mut avisos = Vec::new();
        let (id, registro) = self
            .projeto
            .transacao(&format!("Trazer {} do catálogo", m.nome), |tx| {
                let copia = materializar(
                    tx,
                    m.clone(),
                    acervo,
                    &mut lidas,
                    &mut pendentes,
                    &mut avisos,
                );
                Ok(tx.inserir(copia))
            })
            .map_err(ErroEdicao::Projeto)?;
        self.registrar_passo(registro);
        self.aplicar_imagens_pendentes(pendentes);
        Ok((id, avisos))
    }

    /// Cria (ou reaproveita) no projeto um material `Outro` direto do acervo, sem passar pelo
    /// catálogo: nome e revisão do item, código `acervo:<id>`, tamanho e valores do manifesto, e as
    /// imagens (cor, relevo e rugosidade) como recursos do projeto. Um item que não está no `acervo`,
    /// ou cujas imagens não conferem com o manifesto, é recusado: aqui o pedido é explícito.
    ///
    /// Como o trazer do catálogo, a cópia entra no histórico como um passo **"Trazer <nome> do
    /// acervo"**, e desfazer a tira.
    pub fn material_do_acervo(
        &mut self,
        acervo: &Acervos,
        id: &str,
    ) -> Result<Id<Material>, ErroEdicao> {
        if self.somente_leitura {
            return Err(ErroEdicao::SomenteLeitura);
        }
        let item = acervo.item(id).ok_or_else(|| {
            ErroEdicao::Acervo(format!("não há o item {id:?} no acervo instalado"))
        })?;
        let copia = materiais_do_acervo::copia_do_item(id, item);
        // A cópia que o projeto já tem (igual a menos da aparência) é reaproveitada sem ler os arquivos.
        if let Some(existente) = copia_existente(self.projeto.materiais(), &copia) {
            return Ok(existente);
        }
        let imagens = ler_imagens(acervo, id)?;
        let mut pendentes = ImagensPendentes::new();
        let (achado, registro) = self
            .projeto
            .transacao(&format!("Trazer {} do acervo", item.nome), |tx| {
                let materializado = aplicar_imagens(tx, copia, &imagens, id, &mut pendentes);
                Ok(tx.inserir(materializado))
            })
            .map_err(ErroEdicao::Projeto)?;
        self.registrar_passo(registro);
        self.aplicar_imagens_pendentes(pendentes);
        Ok(achado)
    }

    /// O mesmo para um item de ferragem do catálogo. Diferente do material, a cópia de ferragem **não
    /// entra no histórico**: ela fica na fila e sai com [`Sessao::desfazendo_copias_se_falhar`] se a
    /// ação que a trouxe for recusada.
    pub fn trazer_item_do_catalogo(
        &mut self,
        catalogo: &CatalogoDaEmpresa,
        codigo: &str,
    ) -> Result<Id<ItemFerragem>, ErroEdicao> {
        if self.somente_leitura {
            return Err(ErroEdicao::SomenteLeitura);
        }
        let i = catalogo.item(codigo).ok_or_else(|| {
            ErroEdicao::Catalogo(format!("o código {codigo:?} não está no catálogo"))
        })?;
        // A cópia que o projeto já tem vale mesmo com outra conferência: a marca de uma não
        // faz uma segunda cópia do mesmo código (e não é alterada aqui).
        if let Some(id) = copia_no_projeto(self.projeto.itens_ferragem(), i) {
            return Ok(id);
        }
        let (id, registro) = self
            .projeto
            .transacao(&format!("Trazer {} do catálogo", i.nome), |tx| {
                Ok(tx.inserir(i.clone()))
            })
            .map_err(ErroEdicao::Projeto)?;
        self.registrar_aplicado(&registro);
        Ok(id)
    }

    /// Desfaz um registro que acabou de ser aplicado e que não vai para o histórico.
    pub(super) fn desfazer_registro(&mut self, registro: &Registro) {
        // O registro acabou de ser aplicado a este projeto: o inverso sempre confere.
        let _ = self.projeto.aplicar(&registro.inverso());
    }

    /// Insere um móvel de um ponto de partida da biblioteca, com os materiais e ferragens
    /// escolhidos do catálogo da empresa (copiados para o projeto), e gera as chapas. Um passo
    /// só de desfazer, "Inserir <nome>". O móvel novo fica selecionado e **ao lado da obra**.
    pub fn inserir_movel_de_partida(
        &mut self,
        pedido: &PedidoDeInsercao,
        catalogo: &CatalogoDaEmpresa,
    ) -> Result<Id<Movel>, ErroEdicao> {
        self.inserir_movel_com_medidas(pedido, catalogo, [None; 2])
            .map(|(id, _)| id)
    }

    /// Usa as medidas informadas (**altura total** e profundidade; `None` fica a de fábrica) já
    /// na inserção e na primeira geração de peças. A largura de cada trecho vem só do pedido
    /// (`PedidoDeInsercao::larguras`), por um caminho único. A altura é a do piso ao topo, com
    /// os pés ou o rodapé da base do ponto de partida (decisão F7): o balcão de 870 com pés de
    /// 100 tem a caixa de 770 e o topo a 870. O que não tem pés (aéreo, nicho, aéreo
    /// basculante) fica com a altura inteira na caixa, e a altura de instalação segue a da
    /// caixa (`PontoDePartida::altura_de_instalacao`). Devolve também o resultado da
    /// geração: as pendências do motor, que a barra de status também menciona, como na edição.
    pub fn inserir_movel_com_medidas(
        &mut self,
        pedido: &PedidoDeInsercao,
        catalogo: &CatalogoDaEmpresa,
        medidas: [Option<Medida>; 2],
    ) -> Result<(Id<Movel>, ResultadoDaEdicao), ErroEdicao> {
        self.sair_do_modo_antes_de_agir();
        let resultado = self.inserir_sem_mensagem(pedido, catalogo, medidas);
        match &resultado {
            Ok((id, r)) => {
                let nome = self
                    .projeto
                    .obter(*id)
                    .map(|m| m.nome.clone())
                    .unwrap_or_default();
                let n = r.pendencias().len();
                self.mensagem = if n == 0 {
                    format!("Inserido: {nome}")
                } else {
                    format!(
                        "Inserido: {nome}: {n} {} do motor, veja no painel",
                        if n == 1 { "pendência" } else { "pendências" }
                    )
                };
                if !r.avisos_do_acervo.is_empty() {
                    self.mensagem = format!("{} {}", self.mensagem, r.avisos_do_acervo.join(" "));
                }
                // O móvel novo fica ao lado da obra, fora do móvel isolado da edição: sai da
                // edição para a pessoa ver o que inseriu.
                self.sair_da_edicao_do_movel();
            }
            Err(e) => self.mensagem = format!("Não foi possível inserir o móvel: {e}"),
        }
        resultado
    }

    pub(super) fn inserir_sem_mensagem(
        &mut self,
        pedido: &PedidoDeInsercao,
        catalogo: &CatalogoDaEmpresa,
        medidas: [Option<Medida>; 2],
    ) -> Result<(Id<Movel>, ResultadoDaEdicao), ErroEdicao> {
        if self.somente_leitura {
            return Err(ErroEdicao::SomenteLeitura);
        }
        // A largura de cada trecho vem só de `pedido.larguras`. Os trechos que o ponto não tem não
        // recebem medida.
        let [altura_total, profundidade] = medidas;
        let mut larguras = pedido.larguras;
        for (i, largura) in larguras.iter_mut().enumerate() {
            if i >= pedido.partida.trechos() {
                *largura = None;
            }
        }
        if larguras
            .iter()
            .chain(&[altura_total, profundidade])
            .flatten()
            .any(|m| *m <= Medida::ZERO)
        {
            return Err(ErroEdicao::MedidaInvalida("dimensões da caixa"));
        }
        // O que o ponto de partida define antes de existir no projeto: a base (os pés) e o fundo.
        let prova = receita_de_prova(pedido.partida);
        // A altura digitada é a **total**, com os pés ou o rodapé da base do ponto de partida
        // (decisão F7); a caixa fica com o que sobra. O suspenso e o do chão não têm pés.
        let pes = altura_dos_pes(&prova.trechos[0].caixa.base);
        let altura_da_caixa = altura_total.map(|total| total - pes);
        if altura_da_caixa.is_some_and(|caixa| caixa <= Medida::ZERO) {
            return Err(ErroEdicao::MedidaInvalida(
                "a altura total precisa passar da altura dos pés",
            ));
        }
        // Confere o pedido contra o catálogo antes de tocar no projeto.
        let chapa = |codigo: &str, para: &'static str| -> Result<Material, ErroEdicao> {
            let m = catalogo.material(codigo).ok_or_else(|| {
                ErroEdicao::Catalogo(format!("{para}: o código {codigo:?} não está no catálogo"))
            })?;
            if !m.e_chapa() {
                return Err(ErroEdicao::Catalogo(format!(
                    "{para}: {codigo:?} não é uma chapa"
                )));
            }
            Ok(m.clone())
        };
        let fita = |codigo: &Option<String>,
                    para: &'static str|
         -> Result<Option<Material>, ErroEdicao> {
            let Some(codigo) = codigo else {
                return Ok(None);
            };
            let m = catalogo.material(codigo).ok_or_else(|| {
                ErroEdicao::Catalogo(format!("{para}: o código {codigo:?} não está no catálogo"))
            })?;
            if !m.e_fita() {
                return Err(ErroEdicao::Catalogo(format!(
                    "{para}: {codigo:?} não é uma fita"
                )));
            }
            Ok(Some(m.clone()))
        };
        let ferragem = |codigo: &Option<String>,
                        para: &'static str,
                        serve: fn(&RegraFuracao) -> bool|
         -> Result<Option<ItemFerragem>, ErroEdicao> {
            let Some(codigo) = codigo else {
                return Ok(None);
            };
            let i = catalogo.item(codigo).ok_or_else(|| {
                ErroEdicao::Catalogo(format!("{para}: o código {codigo:?} não está no catálogo"))
            })?;
            if !serve(&i.regra) {
                return Err(ErroEdicao::Catalogo(format!(
                    "{para}: {codigo:?} tem regra de furação de outro modelo"
                )));
            }
            Ok(Some(i.clone()))
        };
        let caixa = chapa(&pedido.material_caixa, "material da caixa")?;
        let fundo = chapa(&pedido.material_fundo, "material do fundo")?;
        let frente = chapa(&pedido.material_frente, "material da frente")?;
        // O mínimo e o tamanho da chapa (F8), só para o que a pessoa digitou.
        let com_fundo = prova.padrao.fundo != Fundo::SemFundo;
        if let Some(limites) = LimitesDaCaixa::novo(&caixa, com_fundo.then_some(&fundo)) {
            for largura in larguras {
                limites
                    .conferir_medidas(largura, altura_total, profundidade, pes)
                    .map_err(ErroEdicao::ForaDosLimites)?;
            }
        }
        let fita_caixa = fita(&pedido.fita_caixa, "fita da caixa")?;
        let fita_frente = fita(&pedido.fita_frente, "fita da frente")?;
        let minifix = ferragem(&pedido.minifix, "minifix", |r| {
            matches!(r, RegraFuracao::Minifix(_))
        })?;
        let cavilha = ferragem(&pedido.cavilha, "cavilha", |r| {
            matches!(r, RegraFuracao::Cavilha(_))
        })?;
        let parafuso = ferragem(&pedido.parafuso, "parafuso de montagem", |r| {
            matches!(r, RegraFuracao::ParafusoMontagem(_))
        })?;
        let suporte = ferragem(&pedido.suporte_prateleira, "suporte de prateleira", |r| {
            matches!(r, RegraFuracao::SuportePrateleira(_))
        })?;
        let dobradica = ferragem(&pedido.dobradica, "dobradiça", |r| {
            matches!(r, RegraFuracao::DobradicaCaneco(_))
        })?;
        let puxador = ferragem(&pedido.puxador, "puxador", |r| {
            matches!(r, RegraFuracao::Puxador(_))
        })?;
        // A dobradiça de ligação só entra com a porta em L (o canto aberto com porta), e é
        // obrigatória nele; a ferragem de canto, do tipo que o ponto leva (carrossel ou canto
        // mágico), também é obrigatória nos pontos que a levam.
        if pedido.partida.usa_ligacao() && pedido.ligacao.is_none() {
            return Err(ErroEdicao::Catalogo(
                "escolha a dobradiça de ligação para inserir este módulo; cadastre uma no \
                 catálogo se não há"
                    .into(),
            ));
        }
        let ligacao = ferragem(&pedido.ligacao, "dobradiça de ligação", |r| {
            matches!(r, RegraFuracao::DobradicaDeLigacao(_))
        })?
        .filter(|_| pedido.partida.usa_ligacao());
        let ferragem_de_canto = match pedido.partida.ferragem_de_canto() {
            None => None,
            Some(tipo) => {
                let codigo = pedido.ferragem_de_canto.as_deref().ok_or_else(|| {
                    ErroEdicao::Catalogo(format!(
                        "escolha {} para inserir este módulo; cadastre um no catálogo se não há",
                        nome_da_ferragem_de_canto(tipo)
                    ))
                })?;
                let i = catalogo.item(codigo).ok_or_else(|| {
                    ErroEdicao::Catalogo(format!(
                        "ferragem de canto: o código {codigo:?} não está no catálogo"
                    ))
                })?;
                match &i.regra {
                    RegraFuracao::FerragemDeCanto(r) if r.tipo == tipo => Some(i.clone()),
                    RegraFuracao::FerragemDeCanto(_) => {
                        return Err(ErroEdicao::Catalogo(format!(
                            "ferragem de canto: {codigo:?} é de outro tipo de ferragem de canto"
                        )));
                    }
                    _ => {
                        return Err(ErroEdicao::Catalogo(format!(
                            "ferragem de canto: {codigo:?} tem regra de furação de outro modelo"
                        )));
                    }
                }
            }
        };
        // O pistão só entra no projeto com o móvel que o usa (a frente basculante); nos outros
        // pontos de partida a cópia ficaria sem uso. Quem põe a frente basculante depois usa o
        // botão "Pôr pistão", que copia do catálogo.
        let pistao = ferragem(&pedido.pistao, "pistão", |r| {
            matches!(r, RegraFuracao::Pistao(_))
        })?
        .filter(|_| pedido.partida == PontoDePartida::AereoBasculante);
        // O trilho e as roldanas, do mesmo jeito: só entram com o roupeiro de correr.
        let trilho = ferragem(&pedido.trilho, "trilho", |r| {
            matches!(r, RegraFuracao::Trilho(_))
        })?
        .filter(|_| pedido.partida.usa_correr());
        let roldanas = ferragem(&pedido.roldanas, "roldanas", |r| {
            matches!(r, RegraFuracao::SemUsinagem)
        })?
        .filter(|_| pedido.partida.usa_correr());

        // A corrediça das gavetas é escolhida no diálogo (decisão F1) e é obrigatória nos
        // módulos com gaveteiro; nos outros o campo é ignorado (não copia item sem uso). Se o
        // projeto já tem uma corrediça telescópica com o mesmo código, é essa que o móvel usa,
        // mesmo que o catálogo tenha outra revisão dela (ou nem a tenha mais): não se faz uma
        // segunda cópia do mesmo código. Só sem ela no projeto o item vem do catálogo.
        // O tubo e o suporte do cabideiro do closet: o que o projeto já tem, senão o primeiro do
        // catálogo com a regra certa (sem tubo nenhum, o vão do cabide sai vazio).
        let (tubo_do_projeto, suporte_do_projeto) = (
            self.projeto
                .itens_ferragem()
                .iter()
                .find(|(_, i)| matches!(i.regra, RegraFuracao::TuboCabideiro(_)))
                .map(|(id, _)| id),
            self.projeto
                .itens_ferragem()
                .iter()
                .find(|(_, i)| matches!(i.regra, RegraFuracao::SuporteCabideiro(_)))
                .map(|(id, _)| id),
        );
        let tubo_do_catalogo = catalogo
            .itens
            .iter()
            .find(|i| matches!(i.regra, RegraFuracao::TuboCabideiro(_)));
        let suporte_do_catalogo = catalogo
            .itens
            .iter()
            .find(|i| matches!(i.regra, RegraFuracao::SuporteCabideiro(_)));
        let (corredica_do_projeto, corredica) = if pedido.partida.usa_corredica() {
            let existente = pedido.corredica.as_deref().and_then(|codigo| {
                self.projeto
                    .itens_ferragem()
                    .iter()
                    .find(|(_, i)| {
                        i.codigo == codigo
                            && matches!(i.regra, RegraFuracao::CorredicaTelescopica(_))
                    })
                    .map(|(id, _)| id)
            });
            if existente.is_some() {
                (existente, None)
            } else {
                let do_catalogo = ferragem(&pedido.corredica, "corrediça", |r| {
                    matches!(r, RegraFuracao::CorredicaTelescopica(_))
                })?
                .ok_or_else(|| {
                    ErroEdicao::Catalogo(
                        "escolha uma corrediça telescópica para inserir este módulo; cadastre \
                         uma no catálogo se não há"
                            .into(),
                    )
                })?;
                (None, Some(do_catalogo))
            }
        } else {
            (None, None)
        };

        // A posição: ao lado dos móveis/decorações existentes (paredes são envoltória do ambiente
        // e não devem empurrar o primeiro móvel para fora do cômodo); a altura vem da caixa.
        // MEN-3: a obra inteira, com o que será demolido: o lugar não depende do item do menu.
        let obra = self.cena_para_posicionar().objetos.iter().fold(
            vista3d::matematica::Caixa3::VAZIA,
            |c, o| {
                // Parede e abertura (porta e janela) são envoltória do cômodo: não puxam a posição (I1 da revisão do PR 8).
                if matches!(
                    o.referencia,
                    vista3d::ReferenciaObjeto::Parede { .. }
                        | vista3d::ReferenciaObjeto::Abertura { .. }
                ) {
                    c
                } else {
                    c.uniao(o.caixa)
                }
            },
        );
        let x = if obra.e_vazia() {
            0.0
        } else {
            obra.max[0] + FOLGA_DA_INSERCAO
        };
        let nome = pedido
            .nome
            .as_deref()
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .unwrap_or(pedido.partida.nome())
            .to_owned();
        let ambiente_existente = pedido.ambiente.or_else(|| {
            self.projeto
                .ambientes()
                .iter()
                .min_by_key(|(_, a)| a.ordem)
                .map(|(id, _)| id)
        });
        if let Some(a) = pedido.ambiente
            && !self.projeto.ambientes().contem(a)
        {
            return Err(ErroEdicao::Catalogo(
                "o ambiente escolhido não existe".into(),
            ));
        }
        let partida = pedido.partida;
        let nome_do_passo = format!("Inserir {nome}");

        // A régua de canto do padrão da empresa (a receita de um L ou U a põe em cada canto).
        let regua_da_empresa = self.padrao_da_empresa().regua_de_canto;
        // As medidas dos trechos, sem os nós das frentes em par (esses entram abaixo).
        let dados = DadosDoPonto {
            regua: regua_da_empresa,
            espessura_frente: frente.espessura().unwrap_or(Medida::ZERO),
            espessura_caixa: caixa.espessura().unwrap_or(Medida::ZERO),
            larguras,
            altura: altura_da_caixa,
            profundidade,
            pares: Vec::new(),
            cabideiro: None,
        };
        // Antes de tocar no projeto: cada largura de canto tem de caber as partes cegas (M5).
        conferir_larguras_do_canto(&receita_com_dados(partida, &dados), &dados, partida)?;
        // O vão de A da ferragem de canto (carrossel, canto mágico) tem de caber a área livre dela.
        if let Some(RegraFuracao::FerragemDeCanto(regra)) =
            ferragem_de_canto.as_ref().map(|i| &i.regra)
        {
            conferir_vao_da_ferragem_de_canto(partida, &dados, [&caixa, &fundo, &frente], regra)?;
        }
        // O que vai no projeto: os materiais e as ferragens copiados do catálogo, e o móvel com a
        // receita. `pares` são os nós das frentes que levam par de portas. Os materiais com origem
        // no acervo levam as imagens junto (ver `materiais_do_acervo`); os bytes e os avisos saem
        // daqui só da chamada que vai para o projeto de verdade.
        let acervo = self.acervo.clone();
        let mut pendentes = ImagensPendentes::new();
        // Os itens lidos do acervo valem para a tentativa e para a de verdade (é o mesmo acervo).
        let mut lidas = ImagensLidas::new();
        let mut avisos: Vec<String> = Vec::new();
        let mut inserir_no = |projeto: &mut Projeto, pares: &[u32]| {
            // Cada chamada começa sem bytes nem avisos: a tentativa não deixa nada para a de verdade.
            pendentes.clear();
            avisos.clear();
            projeto.transacao(&nome_do_passo, |tx| {
                let mut materiais: BTreeMap<String, Id<Material>> = BTreeMap::new();
                let mut copiar_material = |tx: &mut modelo::Tx<'_>, m: &Material| -> Id<Material> {
                    if let Some(&id) = materiais.get(&m.codigo) {
                        return id;
                    }
                    // A cópia que o projeto já tem do mesmo item e revisão é reaproveitada, mesmo
                    // sem as imagens (acervo ausente ou de outra revisão). Só a cópia nova é
                    // materializada, e só ela entra com recursos.
                    let existente = copia_existente(tx.projeto().materiais(), m);
                    let id = match existente {
                        Some(id) => id,
                        None => {
                            let copia = materializar(
                                tx,
                                m.clone(),
                                acervo.as_deref(),
                                &mut lidas,
                                &mut pendentes,
                                &mut avisos,
                            );
                            tx.inserir(copia)
                        }
                    };
                    materiais.insert(m.codigo.clone(), id);
                    id
                };
                let mut itens: BTreeMap<String, Id<ItemFerragem>> = BTreeMap::new();
                let mut copiar_item =
                    |tx: &mut modelo::Tx<'_>, i: &ItemFerragem| -> Id<ItemFerragem> {
                        if let Some(&id) = itens.get(&i.codigo) {
                            return id;
                        }
                        let existente = copia_no_projeto(tx.projeto().itens_ferragem(), i);
                        let id = existente.unwrap_or_else(|| tx.inserir(i.clone()));
                        itens.insert(i.codigo.clone(), id);
                        id
                    };
                let m = MateriaisPartida {
                    caixa: copiar_material(tx, &caixa),
                    fundo: copiar_material(tx, &fundo),
                    frente: copiar_material(tx, &frente),
                    fita_caixa: fita_caixa.as_ref().map(|f| copiar_material(tx, f)),
                    fita_frente: fita_frente.as_ref().map(|f| copiar_material(tx, f)),
                };
                let f = FerragensPartida {
                    minifix: minifix.as_ref().map(|i| copiar_item(tx, i)),
                    cavilha: cavilha.as_ref().map(|i| copiar_item(tx, i)),
                    parafuso: parafuso.as_ref().map(|i| copiar_item(tx, i)),
                    suporte_prateleira: suporte.as_ref().map(|i| copiar_item(tx, i)),
                    dobradica: dobradica.as_ref().map(|i| copiar_item(tx, i)),
                    puxador: puxador.as_ref().map(|i| copiar_item(tx, i)),
                    pistao: pistao.as_ref().map(|i| copiar_item(tx, i)),
                    trilho: trilho.as_ref().map(|i| copiar_item(tx, i)),
                    roldanas: roldanas.as_ref().map(|i| copiar_item(tx, i)),
                    ligacao: ligacao.as_ref().map(|i| copiar_item(tx, i)),
                    ferragem_de_canto: ferragem_de_canto.as_ref().map(|i| copiar_item(tx, i)),
                };
                // O item que o projeto já copiou é reaproveitado, não duplicado.
                let corredica =
                    corredica_do_projeto.or_else(|| corredica.as_ref().map(|i| copiar_item(tx, i)));
                let cabideiro = (pedido.partida == PontoDePartida::ClosetEmL)
                    .then(|| {
                        let tubo = tubo_do_projeto
                            .or_else(|| tubo_do_catalogo.map(|i| copiar_item(tx, i)))?;
                        let suporte = suporte_do_projeto
                            .or_else(|| suporte_do_catalogo.map(|i| copiar_item(tx, i)));
                        Some((tubo, suporte))
                    })
                    .flatten();
                let dados = DadosDoPonto {
                    pares: pares.to_vec(),
                    cabideiro,
                    ..dados.clone()
                };
                let mut receita = receita_do_ponto(partida, &m, &f, corredica, &dados);
                if let Some(largura) = larguras[0] {
                    receita.trechos[0].caixa.largura = largura;
                }
                if let Some(altura) = altura_da_caixa {
                    receita.trechos[0].caixa.altura = altura;
                }
                if let Some(profundidade) = profundidade {
                    receita.trechos[0].caixa.profundidade = profundidade;
                }
                let ambiente = match ambiente_existente {
                    Some(id) => id,
                    None => tx.inserir(Ambiente {
                        codigo: 0,
                        nome: "Ambiente 1".into(),
                        pe_direito: 2700.0,
                        ordem: 0,
                        nivel: None,
                        etiquetas: vec![],
                    }),
                };
                let z = partida.altura_de_instalacao(receita.trechos[0].caixa.altura.mm());
                Ok(tx.inserir_movel(Movel {
                    proximo_numero_peca: 1,
                    ambiente,
                    nome: nome.clone(),
                    posicao: Transformacao::translacao(x, 0.0, z),
                    receita: Some(receita),
                    ajustes: vec![],
                    encostado_em: None,
                    etiquetas: vec![],
                    numero: 0,
                    bancada: None,
                }))
            })
        };
        // Porta única ou par: a que o motor gera mais larga que o limite vira par. A conta roda num
        // projeto de tentativa, com a porta única em todas as frentes; o real recebe só os pares.
        // Só L e U têm trechos com canto; o reto não usa `pares`, então não gasta a tentativa. O
        // diagonal (onda 3) tem uma porta só por desenho: não passa pelo par.
        let pares = if partida.trechos() > 1 && !partida.diagonal() {
            let mut tentativa = self.projeto.clone();
            match inserir_no(&mut tentativa, &[]) {
                Ok((movel_t, _)) => frentes_com_porta_larga(&mut tentativa, movel_t),
                Err(_) => Vec::new(),
            }
        } else {
            Vec::new()
        };
        let (movel, mut registro) =
            inserir_no(&mut self.projeto, &pares).map_err(ErroEdicao::Projeto)?;
        self.aplicar_imagens_pendentes(pendentes);
        let resumo = match recalcular_movel(&mut self.projeto, movel, &mut IdsAleatorios) {
            Ok((resumo, registro_chapas)) => {
                if let Err(e) = registro.fundir(registro_chapas) {
                    self.desfazer_registro(&registro);
                    return Err(ErroEdicao::Projeto(e));
                }
                resumo
            }
            Err(e) => {
                self.desfazer_registro(&registro);
                return Err(ErroEdicao::Recalculo(e));
            }
        };
        self.registrar_passo(registro);
        self.invalidar_cena();
        self.selecao.selecionar_so(Item::Movel(movel));
        Ok((
            movel,
            ResultadoDaEdicao {
                resumo,
                avisos_do_acervo: avisos,
            },
        ))
    }
}

/// A posição que a edição pede e os limites conferem: `(vão, ferramenta, medida livre abaixo ou
/// à esquerda)`, **arredondada a 0,1 mm** (o que o motor gera, e a que se confere). Só a divisória
/// em posição dada e a prateleira fixa **dentro de um lote** entram.
fn posicao_da_edicao(
    edicao: &EdicaoDoMovel,
    em_lote: bool,
) -> Option<(u32, FerramentaDaElevacao, Medida)> {
    match edicao {
        EdicaoDoMovel::DividirVaoEm {
            no,
            sentido,
            parte_fixa,
        } => Some((
            *no,
            match sentido {
                Sentido::Vertical => FerramentaDaElevacao::Vertical,
                Sentido::Horizontal => FerramentaDaElevacao::Horizontal,
            },
            parte_fixa.arredondar_decimo(),
        )),
        EdicaoDoMovel::PrateleiraFixa { no, altura } if em_lote => Some((
            *no,
            FerramentaDaElevacao::Prateleira,
            altura.arredondar_decimo(),
        )),
        _ => None,
    }
}

/// O aéreo basculante (suspenso, com frente basculante) fica preso na parede pelo topo: ao
/// mudar a altura da caixa, o topo fica onde estava e a base desce ou sobe (350 → 400 a
/// topo de 2200: a base vai de 1850 para 1800). A base nunca passa do piso: uma caixa mais alta
/// que o topo fica apoiada nele (como na inserção, `PontoDePartida::altura_de_instalacao`).
/// Vale na mesma troca da receita, então o desfazer é um passo só. Móvel que não é assim, ou
/// que está inclinado, não muda de lugar.
fn manter_o_topo_do_aereo_basculante(atual: &Movel, novo: &mut Movel) {
    let (Some(antes), Some(depois)) = (&atual.receita, &novo.receita) else {
        return;
    };
    // Só o móvel de um trecho (o aéreo basculante de fábrica); com vários trechos não há "o"
    // topo a manter, e o móvel fica onde está.
    let ([antes], [depois]) = (&antes.trechos[..], &depois.trechos[..]) else {
        return;
    };
    let basculante = antes
        .frentes
        .iter()
        .any(|f| f.tipo == modelo::TipoFrente::Basculante);
    if !basculante
        || antes.caixa.base != modelo::Base::Suspenso
        || antes.caixa.altura == depois.caixa.altura
    {
        return;
    }
    let p = &novo.posicao;
    let de_pe = (p.aplicar([0.0, 0.0, 1.0])[2] - p.aplicar([0.0, 0.0, 0.0])[2] - 1.0).abs() < 1e-9;
    if !de_pe {
        return;
    }
    let (a, d) = (antes.caixa.altura.mm(), depois.caixa.altura.mm());
    novo.posicao.translacao[2] = (novo.posicao.translacao[2] + a - d).max(0.0);
}

// ------------------------------------------------------------------ encaixe no canto (F2b-2, §3)

/// A faixa das chapas de cada trecho, por número do trecho: `((x0, x1), (y0, y1))`.
type FaixasDosTrechos = BTreeMap<u8, ((f64, f64), (f64, f64))>;

impl Sessao {
    /// A caixa do móvel para o encaixe no canto (F2b-2, §3): a união das chapas em X, Y e Z, e a
    /// faixa em X e em Y de cada trecho. As prateleiras ficam fora da faixa de cada trecho (F2c-1,
    /// seção 5). `None` se o móvel não existe ou não tem chapa com corpo.
    pub fn caixa_do_encaixe(&self, movel: Id<Movel>) -> Option<crate::encaixe::CaixaDoMovel> {
        let movel_do_encaixe = self.projeto.obter(movel)?;
        // A caixa das chapas no sistema do móvel, e a faixa em X e em Y de cada trecho.
        type Faixa = (f64, f64);
        let mut x = (f64::INFINITY, f64::NEG_INFINITY);
        let mut y = (f64::INFINITY, f64::NEG_INFINITY);
        let mut z = (f64::INFINITY, f64::NEG_INFINITY);
        let mut por_trecho: BTreeMap<u8, (Faixa, Faixa)> = BTreeMap::new();
        for (_, chapa) in self.projeto.chapas_do_movel(movel) {
            // O arremate não entra na caixa do encaixe (a sobra mudaria a medida do móvel).
            if !chapa.conta_na_caixa_do_movel() {
                continue;
            }
            let Ok(c) = caixa_envolvente(chapa) else {
                continue;
            };
            let (x0, x1) = (c.min[0].mm(), c.max[0].mm());
            let (y0, y1) = (c.min[1].mm(), c.max[1].mm());
            x = (x.0.min(x0), x.1.max(x1));
            y = (y.0.min(y0), y.1.max(y1));
            z = (z.0.min(c.min[2].mm()), z.1.max(c.max[2].mm()));
            // As prateleiras (a de canto, com a aba, fica dentro do vão do trecho que para) não
            // dão a faixa de trecho; a união do móvel, acima, conta todas.
            if chapa.e_prateleira() {
                continue;
            }
            let trecho = chapa.chave().map_or(0, |k| k.trecho);
            por_trecho
                .entry(trecho)
                .and_modify(|((ax, bx), (ay, by))| {
                    *ax = ax.min(x0);
                    *bx = bx.max(x1);
                    *ay = ay.min(y0);
                    *by = by.max(y1);
                })
                .or_insert(((x0, x1), (y0, y1)));
        }
        if por_trecho.is_empty() {
            return None;
        }
        // Os trechos que param no canto são os que não passam: de cada canto da receita, o outro
        // lado (o que passa é o `Passa`).
        let parados: Vec<u8> = movel_do_encaixe
            .receita
            .as_ref()
            .map(|r| {
                r.cantos
                    .iter()
                    .enumerate()
                    .filter_map(|(i, c)| {
                        let parado = match c.passa {
                            Passa::Primeiro => i + 1,
                            Passa::Segundo => i,
                        };
                        u8::try_from(parado).ok()
                    })
                    .collect()
            })
            .unwrap_or_default();
        let trechos = por_trecho
            .iter()
            .map(|(t, ((x0, x1), (y0, y1)))| crate::encaixe::TrechoDoMovel {
                letra: modelo::nome_do_trecho(usize::from(*t)),
                x: (*x0, *x1),
                y: (*y0, *y1),
                para_no_canto: parados.contains(t),
            })
            .collect();
        // No L, a virada do canto diz de que lado o móvel encosta (F2b-2, §3.2).
        let virada_do_l = movel_do_encaixe
            .receita
            .as_ref()
            .filter(|r| r.trechos.len() == 2)
            .and_then(|r| r.cantos.first())
            .map(|c| c.virada);
        let folga_lateral = self.folga_lateral_do_encaixe(movel, x, &por_trecho);
        Some(crate::encaixe::CaixaDoMovel {
            x,
            y,
            trechos,
            virada_do_l,
            z,
            folga_lateral,
        })
    }

    /// A folga que o arremate lateral deixa em cada lado da caixa, `(esquerda, direita)`, para o
    /// encaixe (ver [`crate::encaixe::CaixaDoMovel::folga_lateral`]). Conta só o arremate marcado
    /// e não recusado cuja face sai em X e termina na face de fora da caixa (`x`): o lado de canto
    /// de L e de U é recusado, então não entra. Vem da receita, sem vínculo vivo com o móvel.
    fn folga_lateral_do_encaixe(
        &self,
        movel: Id<Movel>,
        x: (f64, f64),
        faixas: &FaixasDosTrechos,
    ) -> (f64, f64) {
        /// Folga, em mm, para tomar uma face como a de fora da caixa.
        const TOLERANCIA_MM: f64 = 0.5;
        let Some(r) = self.projeto.obter(movel).and_then(|m| m.receita.as_ref()) else {
            return (0.0, 0.0);
        };
        let mut folga = (0.0_f64, 0.0_f64);
        for (trecho, ((x0, x1), _)) in faixas {
            let indice = usize::from(*trecho);
            let Some(estados) = self.arremates_do_trecho(movel, indice) else {
                continue;
            };
            let transformacao = r.transformacao_do_trecho(indice);
            for estado in &estados {
                // Esquerdo olha para -X do trecho, direito para +X; o superior não entra.
                let sinal = match estado.lado {
                    LadoDoArremate::Esquerdo => -1.0,
                    LadoDoArremate::Direito => 1.0,
                    LadoDoArremate::Superior => continue,
                };
                // Sem régua (o material do arremate não é chapa), o lado não afasta o móvel.
                let Some(folga_do_lado) = estado
                    .folga
                    .filter(|_| self.arremate_gera_regua(movel, indice, estado.lado))
                else {
                    continue;
                };
                let normal = transformacao.aplicar_vetor([sinal, 0.0, 0.0]);
                if normal[0].abs() < 0.5 {
                    continue;
                }
                let mm = folga_do_lado.mm();
                if normal[0] < 0.0 {
                    if (x0 - x.0).abs() <= TOLERANCIA_MM {
                        folga.0 = folga.0.max(mm);
                    }
                } else if (x1 - x.1).abs() <= TOLERANCIA_MM {
                    folga.1 = folga.1.max(mm);
                }
            }
        }
        folga
    }

    /// Os encaixes do móvel nos cantos de parede (F2b-2, §3.3): primeiro o em que o móvel já está,
    /// depois em ordem de distância do centro atual do móvel ao ponto do canto. As paredes são as do
    /// ambiente do móvel; se ele não tem
    /// nenhuma, todas do projeto. Vazio se não há canto, se o móvel não existe ou não tem chapas.
    /// Vale também para móvel livre (usa a caixa das chapas).
    pub fn encaixes_no_canto(&self, movel: Id<Movel>) -> Vec<crate::encaixe::Encaixe> {
        let Some(m) = self.projeto.obter(movel) else {
            return Vec::new();
        };
        let Some(caixa) = self.caixa_do_encaixe(movel) else {
            return Vec::new();
        };
        let (paredes, aberturas) = self.paredes_e_aberturas_do_encaixe(m.ambiente);
        crate::encaixe::encaixes_no_canto_com_aberturas(&paredes, &aberturas, &caixa, &m.posicao)
    }

    /// As paredes em que o encaixe pensa (as do ambiente, ou todas se o ambiente não tem nenhuma)
    /// e as portas e janelas que ficam (a demolida some da obra e não conta). Quem encaixa no canto
    /// e quem encosta ao lado usam as mesmas.
    pub(super) fn paredes_e_aberturas_do_encaixe(
        &self,
        ambiente: Id<Ambiente>,
    ) -> (
        Vec<(Id<modelo::Parede>, &modelo::Parede)>,
        Vec<&modelo::Abertura>,
    ) {
        let todas: Vec<(Id<modelo::Parede>, &modelo::Parede)> =
            self.projeto.paredes().iter().collect();
        let do_ambiente: Vec<_> = todas
            .iter()
            .filter(|(_, p)| p.ambiente == ambiente)
            .copied()
            .collect();
        let paredes = if do_ambiente.is_empty() {
            todas
        } else {
            do_ambiente
        };
        let aberturas: Vec<&modelo::Abertura> = self
            .projeto
            .aberturas()
            .iter()
            .map(|(_, a)| a)
            .filter(|a| !matches!(a.fase, modelo::Fase::Demolir))
            .collect();
        (paredes, aberturas)
    }

    /// O único móvel selecionado (ou o aberto em contexto); `None` se não há ou se há mais de um.
    /// É o que a janela de inserir usa para pôr o ambiente inicial.
    pub fn movel_unico_selecionado(&self) -> Option<Id<Movel>> {
        self.movel_selecionado_para_bancada()
    }

    /// Põe o móvel em outro ambiente (I1). A `posicao` não muda: a altura é relativa ao piso do
    /// ambiente, então o móvel sobe ou desce com o pavimento do novo. Um passo de desfazer,
    /// "Mudar ambiente de <móvel>". Recusa ambiente que não existe; se o ambiente já é o dele, não
    /// grava nada e devolve `false`. O vínculo com a parede (`encostado_em`) é solto se a parede
    /// não é do novo ambiente. Devolve se o móvel mudou.
    pub fn mudar_ambiente_do_movel(
        &mut self,
        movel: Id<Movel>,
        ambiente: Id<Ambiente>,
    ) -> Result<bool, ErroEdicao> {
        if self.somente_leitura {
            return Err(ErroEdicao::SomenteLeitura);
        }
        let atual = self
            .projeto
            .obter(movel)
            .cloned()
            .ok_or(ErroEdicao::MovelInexistente)?;
        if !self.projeto.ambientes().contem(ambiente) {
            return Err(ErroEdicao::AmbienteInexistente);
        }
        if atual.ambiente == ambiente {
            return Ok(false);
        }
        let nome_do_passo = format!("Mudar ambiente de {}", atual.nome);
        let mut novo = atual;
        novo.ambiente = ambiente;
        if let Some(parede) = novo.encostado_em
            && self
                .projeto
                .obter(parede)
                .is_none_or(|p| p.ambiente != ambiente)
        {
            novo.encostado_em = None;
        }
        let (_, registro) = self
            .projeto
            .transacao(&nome_do_passo, |tx| {
                tx.substituir(movel, novo)?;
                Ok(())
            })
            .map_err(ErroEdicao::Projeto)?;
        self.registrar_passo(registro);
        self.invalidar_cena();
        self.mensagem = nome_do_passo;
        Ok(true)
    }

    /// Encaixa o móvel no canto de paredes dado por `fundo` (a parede que ele encosta pela traseira)
    /// e `lado` (a que encosta pela ponta), que são a identidade do encaixe na lista de
    /// [`Sessao::encaixes_no_canto`]. Troca `Movel::posicao` e grava `Movel::encostado_em` (a
    /// parede do fundo, se é do ambiente do móvel; `None` se o encaixe usou outro ambiente), num
    /// passo só de desfazer, "Encaixar <móvel> no canto". Devolve o encaixe feito, com os avisos
    /// (que não impedem o encaixe).
    pub fn encaixar_no_canto(
        &mut self,
        movel: Id<Movel>,
        fundo: Id<modelo::Parede>,
        lado: Id<modelo::Parede>,
    ) -> Result<crate::encaixe::Encaixe, ErroEdicao> {
        if self.somente_leitura {
            return Err(ErroEdicao::SomenteLeitura);
        }
        let atual = self
            .projeto
            .obter(movel)
            .cloned()
            .ok_or(ErroEdicao::MovelInexistente)?;
        let lista = self.encaixes_no_canto(movel);
        if lista.is_empty() {
            return Err(ErroEdicao::Encaixe(
                "o ambiente não tem cantos de parede".into(),
            ));
        }
        let encaixe = lista
            .into_iter()
            .find(|e| e.parede_do_fundo == fundo && e.parede_do_lado == lado)
            .ok_or_else(|| {
                ErroEdicao::Encaixe("não há esse canto para o móvel (as paredes mudaram)".into())
            })?;
        let nome_do_passo = format!("Encaixar {} no canto", atual.nome);
        let encostado = self
            .projeto
            .paredes()
            .iter()
            .any(|(id, p)| id == fundo && p.ambiente == atual.ambiente)
            .then_some(fundo);
        let mut novo = atual;
        novo.posicao = encaixe.posicao;
        novo.encostado_em = encostado;
        let (_, registro) = self
            .projeto
            .transacao(&nome_do_passo, |tx| {
                tx.substituir(movel, novo)?;
                Ok(())
            })
            .map_err(ErroEdicao::Projeto)?;
        self.registrar_passo(registro);
        self.invalidar_cena();
        self.mensagem = nome_do_passo;
        Ok(encaixe)
    }
}
