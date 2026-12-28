//! O painel de um ponto de instalação na parede de frente (P3), sem tela: a grade de tipos, o que um
//! toque na parede abre (um ponto ou um ponto novo), o que falta medir na parede e o pedido de inserir
//! ou alterar ao `croqui`. A tela só desenha o que sai daqui e repassa os toques.
//!
//! Tudo em mm (`f64`), menos o que diz px. Na vista, `x` cresce para a direita a partir do canto
//! esquerdo da face e `y` para cima a partir do piso.

use croqui::elevacao::{
    AberturaDaFace, AlturaDoPonto, AlvoDaFace, Canto, Face, MudancaDoPonto, PontoDaFace,
};
use croqui_movel::{IdDaPeca, MovelDaFace};
use modelo::{Abertura, Id, Movel, TipoAbertura, TipoDePonto};

use crate::croqui_tela::{self as ct, Camera, CampoDeValor, TeclaDoValor, Tela};
use crate::elevacao_tela::{
    CotaDaFace, CotaNaVista, Estimados, PecaNaParede, PontoNaVista, altura_da_vista, peca_sob_toque,
};
use crate::gesto::Ponto;
use crate::medir_parede::{
    PARTIR_DA_ESQUERDA, SEM_COMODO, TOLERANCIA_DO_DIGITADO_MM, ToqueNaVista, campo_de,
    sobra_com_tolerancia, toque_na_vista,
};
use crate::movel_tocado::{CampoDoMovel, CotaDoMovel, cota_do_movel_sob_toque, movel_sob_toque};

/// Meia largura, em px, da guia de um ponto sem altura: o toque que cai até aqui dela pega o ponto.
const MEIA_LARGURA_DA_GUIA_PX: f64 = 22.0;

/// Os tipos da grade, em grupos, na ordem da tela.
pub const GRUPOS_DE_TIPOS: [(&str, &[TipoDePonto]); 3] = [
    (
        "Elétrica",
        &[
            TipoDePonto::TomadaBaixa,
            TipoDePonto::TomadaMedia,
            TipoDePonto::TomadaAlta,
            TipoDePonto::TomadaDeUsoEspecifico,
            TipoDePonto::Interruptor,
            TipoDePonto::InterruptorParalelo,
            TipoDePonto::LuzDeParede,
            TipoDePonto::Arandela,
        ],
    ),
    (
        "Água e gás",
        &[
            TipoDePonto::AguaFria,
            TipoDePonto::AguaQuente,
            TipoDePonto::Esgoto,
            TipoDePonto::Gas,
        ],
    ),
    (
        "Outros",
        &[
            TipoDePonto::ArCondicionado,
            TipoDePonto::Dados,
            TipoDePonto::Tv,
        ],
    ),
];

/// Frase que diz de onde a altura é medida, sob o campo da altura.
pub const ATE_O_CENTRO: &str = "Até o centro do ponto, a partir do piso pronto.";
/// Faixa que pede a confirmação da distância antes de gravar um ponto novo.
pub const CONFIRME_A_DISTANCIA: &str = "Digite a distância, ou toque nela para confirmar.";

/// Um campo do painel de um ponto.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CampoDoPonto {
    CantoEsquerdo,
    CantoDireito,
    Altura,
}

/// Uma linha do painel: o campo, o texto da tela e se foi digitada.
#[derive(Clone, Debug, PartialEq)]
pub struct LinhaDoPonto {
    pub campo: CampoDoPonto,
    pub valor: CampoDeValor,
    pub digitado: bool,
}

/// O painel de um ponto novo ou gravado.
#[derive(Clone, Debug, PartialEq)]
pub struct PainelDoPonto {
    /// `None`: ponto novo, ainda não gravado.
    pub id: Option<Id<modelo::Ponto>>,
    pub tipo: TipoDePonto,
    pub linhas: Vec<LinhaDoPonto>,
    /// A linha em edição; `None` até tocar num campo (ponto já medido).
    pub ativo: Option<usize>,
    pub partir_da_esquerda: Option<&'static str>,
    pub direito_bloqueado: bool,
    /// Ponto novo: a distância foi digitada ou tocada. Ponto gravado: sempre `true`.
    pub distancia_confirmada: bool,
    pub aviso: Option<String>,
    pub erro: Option<String>,
    /// Distância exata do canto esquerdo (a do gravado, ou a do ponto novo já arredondada).
    distancia: f64,
    /// Altura exata; `None` quando o ponto não tem altura.
    altura: Option<f64>,
    /// Largura da face, em mm.
    largura_da_face: f64,
}

/// O que "Confirmar" pede ao `croqui` para o ponto.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PedidoDoPonto {
    Nada,
    FaltaConfirmar,
    Inserir {
        distancia: f64,
        canto: Canto,
        altura: Option<f64>,
    },
    Alterar(MudancaDoPonto),
}

/// Onde um toque na parede caiu: um ponto, um ponto novo naquele `x`, ou o que a vista já sabe
/// (uma cota, o corpo de uma abertura, a largura).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AlvoDoToque {
    Ponto(Id<modelo::Ponto>),
    Novo {
        x: f64,
    },
    Vista(ToqueNaVista),
    /// Um móvel da parede: o corpo dele (`campo` None) ou uma das cotas dele (`campo` a cota tocada).
    Movel {
        movel: Id<Movel>,
        campo: Option<CampoDoMovel>,
    },
    /// Uma divisória ou prateleira de um móvel da parede (o toque na peça, não no corpo do móvel).
    Peca {
        movel: Id<Movel>,
        peca: IdDaPeca,
    },
    /// A cota da peça do painel de peça aberto.
    CotaDaPeca,
}

/// O que a vista desenha e o toque precisa, juntado para não passar argumentos demais. `moveis` são os
/// móveis da face; `cotas_do_movel` são as cotas do móvel do painel aberto (vazio sem painel de móvel);
/// `pecas` são as peças dos móveis que cabem; `cota_da_peca` é o centro do texto da cota do painel de
/// peça aberto (`None` sem ele).
pub struct NaVista<'a> {
    pub cotas: &'a [CotaDaFace],
    pub cotas_na_vista: &'a [CotaNaVista],
    pub pontos: &'a [PontoNaVista],
    pub moveis: &'a [MovelDaFace],
    pub cotas_do_movel: &'a [CotaDoMovel],
    pub pecas: &'a [PecaNaParede],
    pub cota_da_peca: Option<Ponto>,
    pub camera: Camera,
    pub tela: Tela,
}

/// Algo que falta medir na parede.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Falta {
    Abertura(Id<Abertura>),
    Ponto(Id<modelo::Ponto>),
    PeDireito,
}

impl PainelDoPonto {
    /// O nome de um campo, como a tela o mostra.
    pub fn nome(campo: CampoDoPonto) -> &'static str {
        match campo {
            CampoDoPonto::CantoEsquerdo => "Do canto esquerdo",
            CampoDoPonto::CantoDireito => "Do canto direito",
            CampoDoPonto::Altura => "Altura do piso",
        }
    }

    /// Um ponto novo tocado em `x` (mm do canto esquerdo da face). A distância é `x` arredondado ao
    /// múltiplo de 10 mais perto, preso entre 0 e o maior múltiplo de 10 que não passa da largura.
    /// Nasce sem altura e sem confirmação: tudo em cinza até tocar ou digitar uma distância.
    pub fn novo(tipo: TipoDePonto, x: f64, face: &Face, estimados: Estimados) -> Self {
        let maximo = (((face.largura + 1e-6) / 10.0).floor() * 10.0).max(0.0);
        // `+ 0.0` tira o sinal de um zero negativo (que sairia "-0" no texto).
        let distancia = ((x / 10.0).round() * 10.0).clamp(0.0, maximo) + 0.0;
        let mut painel = Self::montar(tipo, None, distancia, None, face, estimados);
        painel.distancia_confirmada = false;
        painel.ativo = Some(0);
        painel
    }

    /// O painel de um ponto gravado da face. `None` se o ponto não está nesta face. Os valores são
    /// os exatos da face (sem arredondar a 10). Sem altura, abre na linha da altura; com altura, sem
    /// campo em edição.
    pub fn existente(id: Id<modelo::Ponto>, face: &Face, estimados: Estimados) -> Option<Self> {
        let ponto = face.pontos.iter().find(|p| p.id == id)?;
        let altura = ponto.altura.filter(|a| a.is_finite());
        let mut painel = Self::montar(
            ponto.tipo,
            Some(id),
            ponto.distancia,
            altura,
            face,
            estimados,
        );
        painel.ativo = match altura {
            Some(_) => None,
            None => painel.indice(CampoDoPonto::Altura),
        };
        Some(painel)
    }

    fn montar(
        tipo: TipoDePonto,
        id: Option<Id<modelo::Ponto>>,
        distancia: f64,
        altura: Option<f64>,
        face: &Face,
        estimados: Estimados,
    ) -> Self {
        let solta = matches!(face.alvo, AlvoDaFace::Solta { .. });
        // Sem canto direito: parede solta, ou espaço que não é cômodo.
        let sem_direito = solta || face.comodo.is_none();
        let mut linhas = vec![LinhaDoPonto {
            campo: CampoDoPonto::CantoEsquerdo,
            valor: campo_de(Some(sobra_com_tolerancia(distancia))),
            digitado: false,
        }];
        if !sem_direito {
            linhas.push(LinhaDoPonto {
                campo: CampoDoPonto::CantoDireito,
                valor: campo_de(Some(sobra_com_tolerancia(face.largura - distancia))),
                digitado: false,
            });
        }
        linhas.push(LinhaDoPonto {
            campo: CampoDoPonto::Altura,
            valor: campo_de(altura),
            digitado: false,
        });
        Self {
            id,
            tipo,
            linhas,
            ativo: None,
            partir_da_esquerda: if solta {
                Some(PARTIR_DA_ESQUERDA)
            } else if face.comodo.is_none() {
                Some(SEM_COMODO)
            } else {
                None
            },
            direito_bloqueado: estimados.largura && !sem_direito,
            distancia_confirmada: true,
            aviso: None,
            erro: None,
            distancia,
            altura,
            largura_da_face: face.largura,
        }
    }

    fn indice(&self, campo: CampoDoPonto) -> Option<usize> {
        self.linhas.iter().position(|l| l.campo == campo)
    }

    fn linha(&self, campo: CampoDoPonto) -> Option<&LinhaDoPonto> {
        self.linhas.iter().find(|l| l.campo == campo)
    }

    /// Se o campo é o canto direito de uma parede com largura estimada.
    fn bloqueia(&self, campo: CampoDoPonto) -> bool {
        campo == CampoDoPonto::CantoDireito && self.direito_bloqueado
    }

    /// Dá o foco à linha `i` (fora da lista, não faz nada). Tocar uma distância a confirma, menos o
    /// canto direito bloqueado.
    pub fn escolher(&mut self, i: usize) {
        let Some(campo) = self.linhas.get(i).map(|l| l.campo) else {
            return;
        };
        self.erro = None;
        self.ativo = Some(i);
        if self.bloqueia(campo) {
            return;
        }
        if matches!(
            campo,
            CampoDoPonto::CantoEsquerdo | CampoDoPonto::CantoDireito
        ) {
            self.distancia_confirmada = true;
            self.aviso = None;
        }
    }

    /// Uma tecla no campo ativo. Sem campo ativo ou com o canto direito bloqueado, não faz nada.
    /// Digitar uma distância a confirma e recalcula a outra: a largura da face menos esta.
    pub fn tecla(&mut self, tecla: TeclaDoValor) {
        self.erro = None;
        if self.bloqueado() {
            return;
        }
        let Some(i) = self.ativo else {
            return;
        };
        let Some(linha) = self.linhas.get_mut(i) else {
            return;
        };
        linha.valor.tecla(tecla);
        linha.digitado = true;
        let campo = linha.campo;
        if matches!(
            campo,
            CampoDoPonto::CantoEsquerdo | CampoDoPonto::CantoDireito
        ) {
            self.distancia_confirmada = true;
            self.aviso = None;
            self.recalcular_outra(campo);
        }
    }

    /// Recalcula a outra distância a partir da digitada. Só ela fica digitada por vez.
    fn recalcular_outra(&mut self, digitado: CampoDoPonto) {
        let outro = match digitado {
            CampoDoPonto::CantoDireito => CampoDoPonto::CantoEsquerdo,
            _ => CampoDoPonto::CantoDireito,
        };
        let nova = self
            .linha(digitado)
            .and_then(|l| l.valor.valor())
            .map(|d| sobra_com_tolerancia(self.largura_da_face - d));
        if let Some(linha) = self.linhas.iter_mut().find(|l| l.campo == outro) {
            linha.valor = campo_de(nova);
            linha.digitado = false;
        }
    }

    /// Se a linha `i` sai em cinza: vazia ou canto direito bloqueado; ou uma distância ainda não
    /// confirmada. Linha inexistente: não.
    pub fn cinza(&self, i: usize) -> bool {
        let Some(linha) = self.linhas.get(i) else {
            return false;
        };
        if self.bloqueia(linha.campo) || linha.valor.texto().is_empty() {
            return true;
        }
        matches!(
            linha.campo,
            CampoDoPonto::CantoEsquerdo | CampoDoPonto::CantoDireito
        ) && !self.distancia_confirmada
    }

    /// Se o campo ativo é o canto direito de uma parede com largura estimada.
    pub fn bloqueado(&self) -> bool {
        self.ativo
            .and_then(|i| self.linhas.get(i))
            .is_some_and(|l| self.bloqueia(l.campo))
    }

    /// Se alguma linha tem valor digitado.
    pub fn tem_digitado(&self) -> bool {
        self.linhas.iter().any(|l| l.digitado)
    }

    /// O valor do canto esquerdo como a tela mostra (`None` se a linha está vazia). Digitar no direito
    /// recalcula este valor, e é ele que diz onde o ponto cai na parede.
    pub fn x_mostrado(&self) -> Option<f64> {
        self.linha(CampoDoPonto::CantoEsquerdo)?.valor.valor()
    }

    /// A distância digitada e o canto dela. `None` se nenhuma foi digitada.
    fn distancia_digitada(&self) -> Option<(f64, Canto)> {
        self.linhas.iter().find_map(|l| {
            let canto = canto_do_campo(l.campo)?;
            if !l.digitado {
                return None;
            }
            Some((l.valor.valor()?, canto))
        })
    }

    /// O valor exato da distância de um canto. O direito é a sobra entre o canto direito e o ponto.
    fn exato_do_canto(&self, canto: Canto) -> f64 {
        match canto {
            Canto::Esquerdo => self.distancia,
            Canto::Direito => sobra_com_tolerancia(self.largura_da_face - self.distancia),
        }
    }

    /// O que "Confirmar" pede ao `croqui`. `Err`: um campo digitado sem valor.
    pub fn pedido(&self) -> Result<PedidoDoPonto, String> {
        for linha in &self.linhas {
            if !linha.digitado || linha.valor.valor().is_some() {
                continue;
            }
            match linha.campo {
                CampoDoPonto::CantoEsquerdo | CampoDoPonto::CantoDireito => {
                    return Err("Digite a distância.".to_owned());
                }
                CampoDoPonto::Altura if !linha.valor.texto().is_empty() => {
                    return Err("Digite a altura.".to_owned());
                }
                CampoDoPonto::Altura => {}
            }
        }
        // Altura digitada: `Some(None)` é apagada (sem altura), `None` é não digitada.
        let altura_digitada = self
            .linha(CampoDoPonto::Altura)
            .filter(|l| l.digitado)
            .map(|l| l.valor.valor());

        if self.id.is_none() {
            if !self.distancia_confirmada {
                return Ok(PedidoDoPonto::FaltaConfirmar);
            }
            let (distancia, canto) = self
                .distancia_digitada()
                .unwrap_or((self.distancia, Canto::Esquerdo));
            return Ok(PedidoDoPonto::Inserir {
                distancia,
                canto,
                altura: altura_digitada.flatten(),
            });
        }

        let mut mudanca = MudancaDoPonto::default();
        if let Some((d, canto)) = self.distancia_digitada()
            && (d - self.exato_do_canto(canto)).abs() > TOLERANCIA_DO_DIGITADO_MM
        {
            mudanca.distancia = Some(d);
            mudanca.canto = canto;
        }
        mudanca.altura = match altura_digitada {
            Some(Some(v))
                if self
                    .altura
                    .is_none_or(|h| (v - h).abs() > TOLERANCIA_DO_DIGITADO_MM) =>
            {
                AlturaDoPonto::Definir(v)
            }
            Some(None) if self.altura.is_some() => AlturaDoPonto::ADefinir,
            _ => AlturaDoPonto::Manter,
        };
        Ok(if mudanca == MudancaDoPonto::default() {
            PedidoDoPonto::Nada
        } else {
            PedidoDoPonto::Alterar(mudanca)
        })
    }
}

/// O canto de um campo de distância; `None` para a altura.
fn canto_do_campo(campo: CampoDoPonto) -> Option<Canto> {
    match campo {
        CampoDoPonto::CantoEsquerdo => Some(Canto::Esquerdo),
        CampoDoPonto::CantoDireito => Some(Canto::Direito),
        CampoDoPonto::Altura => None,
    }
}

/// Onde o toque caiu entre os pontos da vista. Primeiro, o de centro mais perto entre os que têm o
/// toque no quadrado de `LADO_DO_TOQUE_PX` em volta do centro. Sem nenhum, o de guia mais perto.
pub fn ponto_sob_toque(na_vista: &[PontoNaVista], toque: Ponto) -> Option<Id<modelo::Ponto>> {
    let centros: Vec<Option<Ponto>> = na_vista.iter().map(|p| Some(p.centro)).collect();
    if let Some(i) = ct::cota_sob_toque(toque, &centros) {
        return na_vista.get(i).map(|p| p.id);
    }
    por_guia(na_vista, toque)
}

/// O ponto sem altura cuja guia está mais perto do toque (dentro da meia largura e entre as pontas).
fn por_guia(na_vista: &[PontoNaVista], toque: Ponto) -> Option<Id<modelo::Ponto>> {
    let mut melhor: Option<(f64, Id<modelo::Ponto>)> = None;
    for p in na_vista {
        let Some((piso, teto)) = p.guia else {
            continue;
        };
        let dx = (toque.x - piso.x).abs();
        let (baixo, alto) = (piso.y.min(teto.y), piso.y.max(teto.y));
        if dx > MEIA_LARGURA_DA_GUIA_PX || toque.y < baixo || toque.y > alto {
            continue;
        }
        if melhor.is_none_or(|(d, _)| dx < d) {
            melhor = Some((dx, p.id));
        }
    }
    melhor.map(|(_, id)| id)
}

/// Distância, em px, entre dois pontos da folha.
fn distancia_na_folha(a: Ponto, b: Ponto) -> f64 {
    (a.x - b.x).hypot(a.y - b.y)
}

/// Folga, em mm, para a borda do móvel e a da abertura coincidirem (a conta de mm não é exata).
const FOLGA_DO_VAO_MM: f64 = 0.5;

/// Se o retângulo do móvel cabe todo no de alguma abertura da face (`distancia..distancia+largura` e
/// `peitoril..peitoril+altura`, com `FOLGA_DO_VAO_MM`; a borda coincidente conta).
fn cabe_numa_abertura(m: &MovelDaFace, face: &Face) -> bool {
    face.aberturas.iter().any(|ab| {
        m.distancia >= ab.distancia - FOLGA_DO_VAO_MM
            && m.distancia + m.largura <= ab.distancia + ab.largura + FOLGA_DO_VAO_MM
            && m.base >= ab.peitoril - FOLGA_DO_VAO_MM
            && m.base + m.altura <= ab.peitoril + ab.altura + FOLGA_DO_VAO_MM
    })
}

/// O alvo de um toque na parede. Armado e dentro da parede: um ponto sob o toque, ou um ponto novo
/// naquele `x` (porta, janela e cota não contam). Fora, ou desarmado: o ponto de centro mais perto
/// ou a cota, o que estiver mais perto (empate, a cota); sem nenhum, a guia de um ponto; depois o móvel
/// que cabe todo numa abertura (ganha do corpo dela); depois o que `medir_parede` acha (cota, corpo de
/// abertura); por último, a peça do móvel sob o toque ou o corpo do móvel. A cota da peça aberta entra
/// com as cotas, pelo centro mais perto.
pub fn alvo_do_toque(
    face: &Face,
    na: &NaVista<'_>,
    toque: Ponto,
    armado: bool,
) -> Option<AlvoDoToque> {
    if armado {
        let p = na.camera.para_mundo(toque, na.tela);
        let dentro =
            (0.0..=face.largura).contains(&p.x) && (0.0..=altura_da_vista(face)).contains(&p.y);
        if dentro {
            return Some(match ponto_sob_toque(na.pontos, toque) {
                Some(id) => AlvoDoToque::Ponto(id),
                None => AlvoDoToque::Novo { x: p.x },
            });
        }
    }

    let centros_dos_pontos: Vec<Option<Ponto>> = na.pontos.iter().map(|p| Some(p.centro)).collect();
    let ponto_de_centro = ct::cota_sob_toque(toque, &centros_dos_pontos).map(|i| {
        (
            distancia_na_folha(toque, na.pontos[i].centro),
            na.pontos[i].id,
        )
    });
    let centros_das_cotas: Vec<Option<Ponto>> =
        na.cotas_na_vista.iter().map(|c| Some(c.texto)).collect();
    let cota_da_parede = ct::cota_sob_toque(toque, &centros_das_cotas)
        .map(|i| distancia_na_folha(toque, na.cotas_na_vista[i].texto));
    // A cota do móvel aberto: o móvel dela é o da cota (cada campo aparece uma vez por móvel).
    let cota_do_movel = cota_do_movel_sob_toque(na.cotas_do_movel, toque).and_then(|(campo, d)| {
        let movel = na.cotas_do_movel.iter().find(|c| c.campo == campo)?.movel;
        Some((
            d,
            AlvoDoToque::Movel {
                movel,
                campo: Some(campo),
            },
        ))
    });

    // A cota de centro mais perto entre a da parede e a do móvel; empate, a da parede. A da parede (`None`
    // no alvo) é lida por `toque_na_vista`, como antes.
    let cota: Option<(f64, Option<AlvoDoToque>)> = match (cota_da_parede, cota_do_movel) {
        (Some(dp), Some((dm, alvo))) if dm < dp => Some((dm, Some(alvo))),
        (Some(dp), _) => Some((dp, None)),
        (None, Some((dm, alvo))) => Some((dm, Some(alvo))),
        (None, None) => None,
    };
    // A cota da peça aberta disputa com as outras pelo centro mais perto; empate, a que já estava à frente.
    let cota_da_peca = na.cota_da_peca.and_then(|c| {
        ct::cota_sob_toque(toque, &[Some(c)])
            .map(|_| (distancia_na_folha(toque, c), AlvoDoToque::CotaDaPeca))
    });
    let cota = match (cota, cota_da_peca) {
        (Some((dc, _)), Some((dp, alvo))) if dp < dc => Some((dp, Some(alvo))),
        (None, Some((dp, alvo))) => Some((dp, Some(alvo))),
        (cota, _) => cota,
    };
    // O ponto de centro ganha só se está mais perto que a cota; empate, a cota.
    match (ponto_de_centro, cota) {
        (Some((dp, id)), Some((dc, _))) if dp < dc => return Some(AlvoDoToque::Ponto(id)),
        (Some((_, id)), None) => return Some(AlvoDoToque::Ponto(id)),
        (_, Some((_, Some(alvo)))) => return Some(alvo),
        (_, Some((_, None))) => {
            return toque_na_vista(face, na.cotas, na.cotas_na_vista, na.camera, na.tela, toque)
                .map(AlvoDoToque::Vista);
        }
        (None, None) => {}
    }
    if let Some(id) = por_guia(na.pontos, toque) {
        return Some(AlvoDoToque::Ponto(id));
    }
    // Um móvel que cabe todo numa abertura (um nicho dentro de um vão) ganha do corpo dela. O que sai da
    // abertura, ou o vão fora do móvel, continua sendo da abertura.
    let contidos: Vec<MovelDaFace> = na
        .moveis
        .iter()
        .filter(|m| cabe_numa_abertura(m, face))
        .cloned()
        .collect();
    if let Some(movel) = movel_sob_toque(&contidos, na.camera, na.tela, toque) {
        return Some(alvo_do_corpo(na, movel, toque));
    }
    // O corpo de uma abertura vem antes do corpo do móvel.
    if let Some(alvo) = toque_na_vista(face, na.cotas, na.cotas_na_vista, na.camera, na.tela, toque)
        .map(AlvoDoToque::Vista)
    {
        return Some(alvo);
    }
    movel_sob_toque(na.moveis, na.camera, na.tela, toque)
        .map(|movel| alvo_do_corpo(na, movel, toque))
}

/// O alvo do corpo de um móvel tocado: a peça dele que tem o toque (`peca_sob_toque`), ou o móvel.
fn alvo_do_corpo(na: &NaVista<'_>, movel: Id<Movel>, toque: Ponto) -> AlvoDoToque {
    match peca_sob_toque(na.pecas, movel, na.camera, na.tela, toque) {
        Some(peca) => AlvoDoToque::Peca { movel, peca },
        None => AlvoDoToque::Movel { movel, campo: None },
    }
}

/// O que falta medir na parede, na ordem: aberturas com altura ou peitoril "a definir" (da esquerda
/// para a direita), pontos sem altura (da esquerda para a direita) e o pé-direito, se estimado e a
/// face tem cômodo. Empate de distância: a ordem da face.
pub fn faltas(face: &Face, estimados: Estimados) -> Vec<Falta> {
    let mut aberturas: Vec<&AberturaDaFace> = face
        .aberturas
        .iter()
        .filter(|a| a.altura_a_definir || a.peitoril_a_definir)
        .collect();
    aberturas.sort_by(|a, b| a.distancia.total_cmp(&b.distancia));
    let mut pontos: Vec<&PontoDaFace> = face.pontos.iter().filter(|p| p.altura.is_none()).collect();
    pontos.sort_by(|a, b| a.distancia.total_cmp(&b.distancia));

    let mut faltas: Vec<Falta> = aberturas.iter().map(|a| Falta::Abertura(a.id)).collect();
    faltas.extend(pontos.iter().map(|p| Falta::Ponto(p.id)));
    if estimados.pe_direito && face.comodo.is_some() {
        faltas.push(Falta::PeDireito);
    }
    faltas
}

/// A faixa de contagem do que falta: `None` quando nada falta.
pub fn texto_das_faltas(n: usize) -> Option<String> {
    match n {
        0 => None,
        1 => Some("Falta 1 medida nesta parede".to_owned()),
        n => Some(format!("Faltam {n} medidas nesta parede")),
    }
}

/// A frase de um ponto com altura que cai dentro de uma abertura (centro estritamente dentro, na
/// largura e na altura). Sem altura, `None`. Mais de uma abertura: a primeira da face.
pub fn frase_do_vao(face: &Face, id: Id<modelo::Ponto>) -> Option<&'static str> {
    let ponto = face.pontos.iter().find(|p| p.id == id)?;
    let altura = ponto.altura?;
    let x = ponto.distancia;
    face.aberturas
        .iter()
        .find(|ab| {
            x > ab.distancia
                && x < ab.distancia + ab.largura
                && altura > ab.peitoril
                && altura < ab.peitoril + ab.altura
        })
        .map(|ab| match ab.tipo {
            TipoAbertura::Janela => "Este ponto fica dentro da janela.",
            TipoAbertura::Porta => "Este ponto fica dentro da porta.",
            TipoAbertura::Vao => "Este ponto fica dentro do vão.",
        })
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::elevacao_tela::{QualCota, pontos_na_vista};
    use crate::movel_tocado::cotas_do_movel;
    use modelo::{Fase, Parede, PontoPlanta};

    const FIRME: Estimados = Estimados {
        largura: false,
        pe_direito: false,
    };
    const ESTIMADA: Estimados = Estimados {
        largura: true,
        pe_direito: true,
    };

    fn camera() -> Camera {
        Camera {
            centro: PontoPlanta::novo(2000.0, 1350.0),
            px_por_mm: 1.0,
        }
    }

    fn tela() -> Tela {
        Tela {
            largura: 5000.0,
            altura: 3000.0,
        }
    }

    fn ab(
        distancia: f64,
        largura: f64,
        altura: f64,
        peitoril: f64,
        tipo: TipoAbertura,
    ) -> AberturaDaFace {
        AberturaDaFace {
            id: Id::novo(),
            parede: Id::novo(),
            tipo,
            fase: Fase::Existente,
            distancia,
            largura,
            altura,
            peitoril,
            altura_a_definir: false,
            peitoril_a_definir: false,
        }
    }

    fn pt(distancia: f64, altura: Option<f64>) -> PontoDaFace {
        PontoDaFace {
            id: Id::novo(),
            parede: Id::novo(),
            tipo: TipoDePonto::TomadaBaixa,
            fase: Fase::Existente,
            distancia,
            altura,
            cano: Vec::new(),
        }
    }

    fn aresta(largura: f64) -> AlvoDaFace {
        AlvoDaFace::Aresta {
            esquerdo: PontoPlanta::novo(0.0, 0.0),
            direito: PontoPlanta::novo(largura, 0.0),
        }
    }

    fn face_montada(
        alvo: AlvoDaFace,
        comodo: bool,
        largura: f64,
        pe_direito: f64,
        aberturas: Vec<AberturaDaFace>,
        pontos: Vec<PontoDaFace>,
    ) -> Face {
        Face {
            alvo,
            nivel: Id::novo(),
            comodo: comodo.then(Id::novo),
            largura,
            pe_direito,
            paredes: Vec::new(),
            aberturas,
            pontos,
        }
    }

    /// Vista de dentro de um cômodo, 4000 de largura.
    fn com_comodo(aberturas: Vec<AberturaDaFace>, pontos: Vec<PontoDaFace>) -> Face {
        face_montada(aresta(4000.0), true, 4000.0, 2700.0, aberturas, pontos)
    }

    /// Vista de um espaço fechado que não é cômodo.
    fn sem_comodo(aberturas: Vec<AberturaDaFace>, pontos: Vec<PontoDaFace>) -> Face {
        face_montada(aresta(4000.0), false, 4000.0, 2700.0, aberturas, pontos)
    }

    /// Parede solta, sem espaço fechado de nenhum lado.
    fn solta(pontos: Vec<PontoDaFace>) -> Face {
        let parede: Id<Parede> = Id::novo();
        face_montada(
            AlvoDaFace::Solta {
                parede,
                esquerdo: PontoPlanta::novo(0.0, 0.0),
                direito: PontoPlanta::novo(4000.0, 0.0),
            },
            false,
            4000.0,
            2700.0,
            Vec::new(),
            pontos,
        )
    }

    fn indice(p: &PainelDoPonto, campo: CampoDoPonto) -> usize {
        p.indice(campo).expect("linha do campo")
    }

    fn texto(p: &PainelDoPonto, campo: CampoDoPonto) -> String {
        p.linhas[indice(p, campo)].valor.texto().to_owned()
    }

    fn escolhe(p: &mut PainelDoPonto, campo: CampoDoPonto) {
        let i = indice(p, campo);
        p.escolher(i);
    }

    fn digita(p: &mut PainelDoPonto, s: &str) {
        for c in s.chars() {
            let tecla = match c {
                ',' => TeclaDoValor::Virgula,
                d => TeclaDoValor::Digito(d.to_digit(10).expect("dígito") as u8),
            };
            p.tecla(tecla);
        }
    }

    fn novo_em(x: f64, face: &Face, estimados: Estimados) -> PainelDoPonto {
        PainelDoPonto::novo(TipoDePonto::TomadaBaixa, x, face, estimados)
    }

    fn cota_largura() -> CotaDaFace {
        CotaDaFace {
            qual: QualCota::Largura,
            de: PontoPlanta::novo(0.0, 0.0),
            ate: PontoPlanta::novo(4000.0, 0.0),
            valor: 4000.0,
            estimada: false,
            faixa: 0,
            eixo: false,
        }
    }

    fn cota_na_vista(indice: usize, centro: Ponto) -> CotaNaVista {
        CotaNaVista {
            indice,
            linha: (centro, centro),
            tracos: [(centro, centro), (centro, centro)],
            texto: centro,
            angulo: 0.0,
            valor: String::new(),
            chamada: None,
        }
    }

    fn ponto_na_vista(id: Id<modelo::Ponto>, centro: Ponto) -> PontoNaVista {
        PontoNaVista {
            id,
            texto: "TB".to_owned(),
            centro,
            guia: None,
        }
    }

    fn pedido_de(p: &PainelDoPonto) -> PedidoDoPonto {
        p.pedido().expect("pedido sem erro")
    }

    // ----- grade e painel novo -------------------------------------------------------------

    #[test]
    fn novo_com_largura_de_resquicio_toque_em_3998_propoe_4000() {
        // A largura chega com resíduo de ponto flutuante (3999,9999999 mm): o máximo é 4000, não 3990.
        let largura = 3999.9999999;
        let face = face_montada(
            aresta(largura),
            true,
            largura,
            2700.0,
            Vec::new(),
            Vec::new(),
        );
        let p = PainelDoPonto::novo(TipoDePonto::TomadaBaixa, 3998.0, &face, FIRME);
        assert_eq!(p.x_mostrado(), Some(4000.0));
    }

    #[test]
    fn gravado_com_distancia_de_resquicio_negativo_abre_em_zero() {
        // x = -5e-7 mm (resíduo de obra) abre no campo do canto esquerdo em 0, e não vazio.
        let ponto = pt(-5e-7, Some(1000.0));
        let id = ponto.id;
        let face = com_comodo(Vec::new(), vec![ponto]);
        let p = PainelDoPonto::existente(id, &face, FIRME).expect("o ponto está na face");
        assert_eq!(p.x_mostrado(), Some(0.0));
        assert_eq!(p.linhas[0].campo, CampoDoPonto::CantoEsquerdo);
        assert_eq!(p.linhas[0].valor.valor(), Some(0.0));
    }

    #[test]
    fn grade_tem_os_15_tipos_em_3_grupos() {
        let nomes: Vec<&str> = GRUPOS_DE_TIPOS.iter().map(|(n, _)| *n).collect();
        assert_eq!(nomes, ["Elétrica", "Água e gás", "Outros"]);
        let total: usize = GRUPOS_DE_TIPOS.iter().map(|(_, t)| t.len()).sum();
        assert_eq!(total, 15);
    }

    #[test]
    fn novo_arredonda_a_distancia_e_prende_no_intervalo() {
        let face = com_comodo(Vec::new(), Vec::new());
        assert_eq!(
            texto(&novo_em(1234.0, &face, FIRME), CampoDoPonto::CantoEsquerdo),
            "1230"
        );
        assert_eq!(
            texto(&novo_em(1234.4, &face, FIRME), CampoDoPonto::CantoEsquerdo),
            "1230"
        );
        assert_eq!(
            texto(&novo_em(3999.0, &face, FIRME), CampoDoPonto::CantoEsquerdo),
            "4000"
        );
        assert_eq!(
            texto(&novo_em(-3.0, &face, FIRME), CampoDoPonto::CantoEsquerdo),
            "0"
        );
    }

    #[test]
    fn novo_em_1234_mostra_as_linhas_e_fica_todo_cinza() {
        let face = com_comodo(Vec::new(), Vec::new());
        let p = novo_em(1234.0, &face, FIRME);
        assert_eq!(texto(&p, CampoDoPonto::CantoEsquerdo), "1230");
        assert_eq!(texto(&p, CampoDoPonto::CantoDireito), "2770");
        assert_eq!(texto(&p, CampoDoPonto::Altura), "");
        assert_eq!(p.ativo, Some(0));
        assert!(!p.distancia_confirmada);
        assert!((0..p.linhas.len()).all(|i| p.cinza(i)));
        assert_eq!(pedido_de(&p), PedidoDoPonto::FaltaConfirmar);
    }

    #[test]
    fn novo_tocar_no_esquerdo_insere_em_1230() {
        let face = com_comodo(Vec::new(), Vec::new());
        let mut p = novo_em(1234.0, &face, FIRME);
        escolhe(&mut p, CampoDoPonto::CantoEsquerdo);
        assert!(p.distancia_confirmada);
        assert_eq!(
            pedido_de(&p),
            PedidoDoPonto::Inserir {
                distancia: 1230.0,
                canto: Canto::Esquerdo,
                altura: None
            }
        );
    }

    #[test]
    fn novo_tocar_so_no_direito_insere_pelo_esquerdo() {
        let face = com_comodo(Vec::new(), Vec::new());
        let mut p = novo_em(1234.0, &face, FIRME);
        escolhe(&mut p, CampoDoPonto::CantoDireito);
        assert_eq!(
            pedido_de(&p),
            PedidoDoPonto::Inserir {
                distancia: 1230.0,
                canto: Canto::Esquerdo,
                altura: None
            }
        );
    }

    #[test]
    fn novo_digitar_700_no_direito_recalcula_o_esquerdo() {
        let face = com_comodo(Vec::new(), Vec::new());
        let mut p = novo_em(1234.0, &face, FIRME);
        escolhe(&mut p, CampoDoPonto::CantoDireito);
        digita(&mut p, "700");
        assert_eq!(texto(&p, CampoDoPonto::CantoEsquerdo), "3300");
        assert!(!p.linhas[indice(&p, CampoDoPonto::CantoEsquerdo)].digitado);
        assert_eq!(
            pedido_de(&p),
            PedidoDoPonto::Inserir {
                distancia: 700.0,
                canto: Canto::Direito,
                altura: None
            }
        );
        // Depois, 500 no esquerdo: o direito vira 3500 e o pedido passa a ser pelo esquerdo.
        escolhe(&mut p, CampoDoPonto::CantoEsquerdo);
        digita(&mut p, "500");
        assert_eq!(texto(&p, CampoDoPonto::CantoDireito), "3500");
        assert_eq!(
            pedido_de(&p),
            PedidoDoPonto::Inserir {
                distancia: 500.0,
                canto: Canto::Esquerdo,
                altura: None
            }
        );
    }

    #[test]
    fn novo_digitar_no_direito_e_tocar_no_esquerdo_mantem_o_pedido() {
        let face = com_comodo(Vec::new(), Vec::new());
        let mut p = novo_em(1234.0, &face, FIRME);
        escolhe(&mut p, CampoDoPonto::CantoDireito);
        digita(&mut p, "700");
        escolhe(&mut p, CampoDoPonto::CantoEsquerdo);
        assert_eq!(texto(&p, CampoDoPonto::CantoEsquerdo), "3300");
        assert_eq!(
            pedido_de(&p),
            PedidoDoPonto::Inserir {
                distancia: 700.0,
                canto: Canto::Direito,
                altura: None
            }
        );
    }

    #[test]
    fn novo_digitar_4100_no_esquerdo_deixa_o_direito_vazio_e_cinza() {
        let face = com_comodo(Vec::new(), Vec::new());
        let mut p = novo_em(1234.0, &face, FIRME);
        escolhe(&mut p, CampoDoPonto::CantoEsquerdo);
        digita(&mut p, "4100");
        let direito = indice(&p, CampoDoPonto::CantoDireito);
        assert_eq!(texto(&p, CampoDoPonto::CantoDireito), "");
        assert!(p.cinza(direito));
        assert_eq!(
            pedido_de(&p),
            PedidoDoPonto::Inserir {
                distancia: 4100.0,
                canto: Canto::Esquerdo,
                altura: None
            }
        );
    }

    #[test]
    fn novo_limpar_a_distancia_pede_a_distancia() {
        let face = com_comodo(Vec::new(), Vec::new());
        let mut p = novo_em(1234.0, &face, FIRME);
        escolhe(&mut p, CampoDoPonto::CantoEsquerdo);
        p.tecla(TeclaDoValor::Limpar);
        assert_eq!(p.pedido(), Err("Digite a distância.".to_owned()));
    }

    #[test]
    fn novo_altura_digitada_vira_some_e_limpa_vira_none() {
        let face = com_comodo(Vec::new(), Vec::new());
        let mut p = novo_em(1234.0, &face, FIRME);
        escolhe(&mut p, CampoDoPonto::CantoEsquerdo);
        escolhe(&mut p, CampoDoPonto::Altura);
        digita(&mut p, "300");
        assert_eq!(
            pedido_de(&p),
            PedidoDoPonto::Inserir {
                distancia: 1230.0,
                canto: Canto::Esquerdo,
                altura: Some(300.0)
            }
        );
        p.tecla(TeclaDoValor::Limpar);
        assert_eq!(
            pedido_de(&p),
            PedidoDoPonto::Inserir {
                distancia: 1230.0,
                canto: Canto::Esquerdo,
                altura: None
            }
        );
        p.tecla(TeclaDoValor::Digito(0));
        assert_eq!(
            pedido_de(&p),
            PedidoDoPonto::Inserir {
                distancia: 1230.0,
                canto: Canto::Esquerdo,
                altura: Some(0.0)
            }
        );
    }

    #[test]
    fn largura_estimada_bloqueia_o_canto_direito() {
        let face = com_comodo(Vec::new(), Vec::new());
        let mut p = novo_em(1234.0, &face, ESTIMADA);
        escolhe(&mut p, CampoDoPonto::CantoDireito);
        assert!(p.bloqueado());
        assert!(
            !p.distancia_confirmada,
            "tocar no direito bloqueado não confirma"
        );
        p.tecla(TeclaDoValor::Digito(7));
        assert_eq!(texto(&p, CampoDoPonto::CantoDireito), "2770");
        assert!(!p.tem_digitado());
        assert!(p.cinza(indice(&p, CampoDoPonto::CantoDireito)));
    }

    #[test]
    fn parede_solta_e_sem_comodo_nao_tem_linha_direita() {
        let solta_face = solta(Vec::new());
        let p = novo_em(1234.0, &solta_face, FIRME);
        assert_eq!(p.linhas.len(), 2);
        assert_eq!(p.partir_da_esquerda, Some(PARTIR_DA_ESQUERDA));

        let espaco = sem_comodo(Vec::new(), Vec::new());
        let q = novo_em(1234.0, &espaco, FIRME);
        assert_eq!(q.linhas.len(), 2);
        assert_eq!(q.partir_da_esquerda, Some(SEM_COMODO));
        assert!(!q.direito_bloqueado);
    }

    #[test]
    fn x_mostrado_e_o_esquerdo_arredondado() {
        let face = com_comodo(Vec::new(), Vec::new());
        let p = novo_em(1234.0, &face, FIRME);
        assert_eq!(p.x_mostrado(), Some(1230.0));
    }

    #[test]
    fn x_mostrado_segue_o_direito_digitado() {
        let face = com_comodo(Vec::new(), Vec::new());
        let mut p = novo_em(1234.0, &face, FIRME);
        escolhe(&mut p, CampoDoPonto::CantoDireito);
        digita(&mut p, "700");
        assert_eq!(p.x_mostrado(), Some(3300.0));
    }

    // ----- ponto gravado -------------------------------------------------------------------

    fn gravado() -> (Face, Id<modelo::Ponto>) {
        let ponto = pt(1500.4, Some(300.0));
        let id = ponto.id;
        (com_comodo(Vec::new(), vec![ponto]), id)
    }

    #[test]
    fn gravado_a_1500_4_com_altura_300_abre_sem_campo_em_edicao() {
        let (face, id) = gravado();
        let mut p = PainelDoPonto::existente(id, &face, FIRME).expect("ponto da face");
        assert_eq!(p.ativo, None);
        assert_eq!(texto(&p, CampoDoPonto::CantoEsquerdo), "1500,4");
        assert_eq!(texto(&p, CampoDoPonto::CantoDireito), "2499,6");
        assert_eq!(texto(&p, CampoDoPonto::Altura), "300");
        assert!((0..p.linhas.len()).all(|i| !p.cinza(i)));

        p.tecla(TeclaDoValor::Digito(9));
        assert!(
            !p.tem_digitado(),
            "sem campo em edição, a tecla não faz nada"
        );
    }

    #[test]
    fn gravado_altura_igual_nao_muda_e_1100_muda_so_a_altura() {
        let (face, id) = gravado();
        let mut p = PainelDoPonto::existente(id, &face, FIRME).expect("ponto da face");
        escolhe(&mut p, CampoDoPonto::Altura);
        digita(&mut p, "300");
        assert_eq!(pedido_de(&p), PedidoDoPonto::Nada);

        let mut q = PainelDoPonto::existente(id, &face, FIRME).expect("ponto da face");
        escolhe(&mut q, CampoDoPonto::Altura);
        digita(&mut q, "1100");
        assert_eq!(
            pedido_de(&q),
            PedidoDoPonto::Alterar(MudancaDoPonto {
                distancia: None,
                canto: Canto::Esquerdo,
                altura: AlturaDoPonto::Definir(1100.0),
            })
        );
    }

    #[test]
    fn gravado_com_altura_apagada_vira_a_definir() {
        let (face, id) = gravado();
        let mut p = PainelDoPonto::existente(id, &face, FIRME).expect("ponto da face");
        escolhe(&mut p, CampoDoPonto::Altura);
        p.tecla(TeclaDoValor::Limpar);
        assert_eq!(
            pedido_de(&p),
            PedidoDoPonto::Alterar(MudancaDoPonto {
                distancia: None,
                canto: Canto::Esquerdo,
                altura: AlturaDoPonto::ADefinir,
            })
        );
    }

    #[test]
    fn gravado_sem_altura_digitar_e_limpar_da_nada() {
        let ponto = pt(1500.4, None);
        let id = ponto.id;
        let face = com_comodo(Vec::new(), vec![ponto]);
        let mut p = PainelDoPonto::existente(id, &face, FIRME).expect("ponto da face");
        assert_eq!(p.ativo, Some(indice(&p, CampoDoPonto::Altura)));
        digita(&mut p, "300");
        p.tecla(TeclaDoValor::Limpar);
        assert_eq!(pedido_de(&p), PedidoDoPonto::Nada);
    }

    #[test]
    fn existente_fora_da_face_nao_abre() {
        let (face, _) = gravado();
        assert!(PainelDoPonto::existente(Id::novo(), &face, FIRME).is_none());
    }

    // ----- varredura -----------------------------------------------------------------------

    #[derive(Clone, Copy, Debug)]
    enum Acao {
        Tocar(usize),
        Digitar(usize, &'static str),
    }

    fn acoes_de(p: &PainelDoPonto) -> Vec<Acao> {
        let mut acoes: Vec<Acao> = (0..p.linhas.len()).map(Acao::Tocar).collect();
        for (i, linha) in p.linhas.iter().enumerate() {
            let valores: [&'static str; 2] = match linha.campo {
                CampoDoPonto::Altura => ["300", "1100"],
                _ => ["700", "3100"],
            };
            acoes.extend(valores.into_iter().map(|v| Acao::Digitar(i, v)));
        }
        acoes
    }

    fn aplica(p: &mut PainelDoPonto, acao: Acao) {
        match acao {
            Acao::Tocar(i) => p.escolher(i),
            Acao::Digitar(i, v) => {
                p.escolher(i);
                digita(p, v);
            }
        }
    }

    /// Todas as sequências de 1 a `max` índices de ação.
    fn sequencias(n: usize, max: usize) -> Vec<Vec<usize>> {
        let mut todas = Vec::new();
        let mut atuais: Vec<Vec<usize>> = vec![Vec::new()];
        for _ in 0..max {
            let proximas: Vec<Vec<usize>> = atuais
                .iter()
                .flat_map(|s| {
                    (0..n).map(move |a| {
                        let mut t = s.clone();
                        t.push(a);
                        t
                    })
                })
                .collect();
            todas.extend(proximas.iter().cloned());
            atuais = proximas;
        }
        todas
    }

    /// Quanto o pedido grava no canto esquerdo, pela conta do próprio teste (não pelo módulo).
    fn esquerdo_gravado(pedido: PedidoDoPonto, exato: f64, largura: f64) -> Option<f64> {
        let do_canto = |d: f64, c: Canto| match c {
            Canto::Esquerdo => d,
            Canto::Direito => largura - d,
        };
        match pedido {
            PedidoDoPonto::Inserir {
                distancia, canto, ..
            } => Some(do_canto(distancia, canto)),
            PedidoDoPonto::Alterar(m) => Some(match m.distancia {
                Some(d) => do_canto(d, m.canto),
                None => exato,
            }),
            PedidoDoPonto::Nada => Some(exato),
            PedidoDoPonto::FaltaConfirmar => None,
        }
    }

    #[test]
    fn varredura_o_que_o_pedido_grava_bate_com_a_tela_no_canto_esquerdo() {
        let face_aresta = com_comodo(Vec::new(), Vec::new());
        let face_estimada = com_comodo(Vec::new(), Vec::new());
        let face_solta = solta(Vec::new());
        let ponto = pt(1500.4, Some(300.0));
        let id = ponto.id;
        let face_gravada = com_comodo(Vec::new(), vec![ponto]);
        let casos = [
            ("novo", novo_em(1234.0, &face_aresta, FIRME), 4000.0),
            (
                "novo, largura estimada",
                novo_em(1234.0, &face_estimada, ESTIMADA),
                4000.0,
            ),
            (
                "novo, parede solta",
                novo_em(1234.0, &face_solta, FIRME),
                4000.0,
            ),
            (
                "gravado",
                PainelDoPonto::existente(id, &face_gravada, FIRME).expect("ponto da face"),
                4000.0,
            ),
            (
                "gravado, largura estimada",
                PainelDoPonto::existente(id, &face_gravada, ESTIMADA).expect("ponto da face"),
                4000.0,
            ),
        ];
        let mut conferidos = 0usize;
        for (nome, inicial, largura) in casos {
            let acoes = acoes_de(&inicial);
            for seq in sequencias(acoes.len(), 4) {
                let mut p = inicial.clone();
                for &a in &seq {
                    aplica(&mut p, acoes[a]);
                }
                let pedido = p
                    .pedido()
                    .unwrap_or_else(|e| panic!("{nome} {seq:?}: pedido recusado: {e}"));
                let Some(gravado) = esquerdo_gravado(pedido, inicial.distancia, largura) else {
                    continue;
                };
                if texto(&p, CampoDoPonto::CantoEsquerdo).is_empty() {
                    // Sobra negativa: a tela não mostra o canto esquerdo, e o pedido tem de cair fora da parede.
                    assert!(
                        gravado < 0.0,
                        "{nome} {seq:?}: a tela não mostra o esquerdo e o pedido grava {gravado} ({pedido:?})"
                    );
                    conferidos += 1;
                    continue;
                }
                let mostrado: f64 = texto(&p, CampoDoPonto::CantoEsquerdo)
                    .replace(',', ".")
                    .parse()
                    .unwrap_or_else(|_| panic!("{nome} {seq:?}: canto esquerdo sem número"));
                assert!(
                    (mostrado - gravado).abs() <= 0.1,
                    "{nome} {seq:?}: a tela mostra {mostrado} e o pedido grava {gravado} ({pedido:?})"
                );
                conferidos += 1;
            }
        }
        assert!(conferidos > 1000, "varredura pequena demais: {conferidos}");
    }

    // ----- toque -------------------------------------------------------------------------

    #[test]
    fn ponto_a_10_px_ganha_da_cota_a_20_px_e_o_contrario() {
        let face = com_comodo(Vec::new(), Vec::new());
        let cotas = [cota_largura()];
        let toque = Ponto {
            x: 1500.0,
            y: 1000.0,
        };
        let id: Id<modelo::Ponto> = Id::novo();

        let pontos = [ponto_na_vista(
            id,
            Ponto {
                x: 1510.0,
                y: 1000.0,
            },
        )];
        let cotas_na_vista = [cota_na_vista(
            0,
            Ponto {
                x: 1500.0,
                y: 1020.0,
            },
        )];
        let na = NaVista {
            cotas: &cotas,
            cotas_na_vista: &cotas_na_vista,
            pontos: &pontos,
            moveis: &[],
            cotas_do_movel: &[],
            pecas: &[],
            cota_da_peca: None,
            camera: camera(),
            tela: tela(),
        };
        assert_eq!(
            alvo_do_toque(&face, &na, toque, false),
            Some(AlvoDoToque::Ponto(id))
        );

        let pontos = [ponto_na_vista(
            id,
            Ponto {
                x: 1500.0,
                y: 1020.0,
            },
        )];
        let cotas_na_vista = [cota_na_vista(
            0,
            Ponto {
                x: 1510.0,
                y: 1000.0,
            },
        )];
        let na = NaVista {
            cotas: &cotas,
            cotas_na_vista: &cotas_na_vista,
            pontos: &pontos,
            moveis: &[],
            cotas_do_movel: &[],
            pecas: &[],
            cota_da_peca: None,
            camera: camera(),
            tela: tela(),
        };
        assert_eq!(
            alvo_do_toque(&face, &na, toque, false),
            Some(AlvoDoToque::Vista(ToqueNaVista::Largura))
        );
    }

    #[test]
    fn guia_pega_o_ponto_com_e_sem_o_tipo_armado() {
        let ponto = pt(1000.0, None);
        let id = ponto.id;
        let face = com_comodo(Vec::new(), vec![ponto]);
        let pontos = pontos_na_vista(&face, camera(), tela());
        let toque = Ponto {
            x: 1500.0,
            y: 1000.0,
        };
        for armado in [false, true] {
            let na = NaVista {
                cotas: &[],
                cotas_na_vista: &[],
                pontos: &pontos,
                moveis: &[],
                cotas_do_movel: &[],
                pecas: &[],
                cota_da_peca: None,
                camera: camera(),
                tela: tela(),
            };
            assert_eq!(
                alvo_do_toque(&face, &na, toque, armado),
                Some(AlvoDoToque::Ponto(id)),
                "armado = {armado}"
            );
        }
    }

    #[test]
    fn armado_sobre_a_porta_da_ponto_novo() {
        let porta = ab(500.0, 800.0, 2100.0, 0.0, TipoAbertura::Porta);
        let face = com_comodo(vec![porta], Vec::new());
        let na = NaVista {
            cotas: &[],
            cotas_na_vista: &[],
            pontos: &[],
            moveis: &[],
            cotas_do_movel: &[],
            pecas: &[],
            cota_da_peca: None,
            camera: camera(),
            tela: tela(),
        };
        // Toque em x = 1000 mm (dentro da porta, que vai de 500 a 1300).
        let toque = Ponto {
            x: 1500.0,
            y: 1000.0,
        };
        assert_eq!(
            alvo_do_toque(&face, &na, toque, true),
            Some(AlvoDoToque::Novo { x: 1000.0 })
        );
    }

    #[test]
    fn armado_fora_da_parede_na_cota_do_trecho_da_a_cota() {
        let face = com_comodo(Vec::new(), Vec::new());
        let cotas = [cota_largura()];
        let cotas_na_vista = [cota_na_vista(
            0,
            Ponto {
                x: 100.0,
                y: 1000.0,
            },
        )];
        let na = NaVista {
            cotas: &cotas,
            cotas_na_vista: &cotas_na_vista,
            pontos: &[],
            moveis: &[],
            cotas_do_movel: &[],
            pecas: &[],
            cota_da_peca: None,
            camera: camera(),
            tela: tela(),
        };
        // x = -400 mm: fora da parede.
        assert_eq!(
            alvo_do_toque(
                &face,
                &na,
                Ponto {
                    x: 100.0,
                    y: 1000.0
                },
                true
            ),
            Some(AlvoDoToque::Vista(ToqueNaVista::Largura))
        );
    }

    #[test]
    fn bordas_da_parede_dao_novo() {
        let face = com_comodo(Vec::new(), Vec::new());
        let na = NaVista {
            cotas: &[],
            cotas_na_vista: &[],
            pontos: &[],
            moveis: &[],
            cotas_do_movel: &[],
            pecas: &[],
            cota_da_peca: None,
            camera: camera(),
            tela: tela(),
        };
        // x = 0 mm e x = 4000 mm, no meio da altura.
        assert_eq!(
            alvo_do_toque(
                &face,
                &na,
                Ponto {
                    x: 500.0,
                    y: 1000.0
                },
                true
            ),
            Some(AlvoDoToque::Novo { x: 0.0 })
        );
        assert_eq!(
            alvo_do_toque(
                &face,
                &na,
                Ponto {
                    x: 4500.0,
                    y: 1000.0
                },
                true
            ),
            Some(AlvoDoToque::Novo { x: 4000.0 })
        );
    }

    // ----- faltas e vão -------------------------------------------------------------------

    #[test]
    fn faltas_na_ordem_janela_porta_ponto_pe_direito() {
        let mut porta = ab(2000.0, 800.0, 2100.0, 0.0, TipoAbertura::Porta);
        porta.altura_a_definir = true;
        let mut janela = ab(500.0, 1000.0, 1200.0, 900.0, TipoAbertura::Janela);
        janela.peitoril_a_definir = true;
        let (id_porta, id_janela) = (porta.id, janela.id);
        let ponto = pt(100.0, None);
        let id_ponto = ponto.id;
        let face = com_comodo(vec![porta, janela], vec![ponto]);

        let lista = faltas(&face, ESTIMADA);
        assert_eq!(
            lista,
            vec![
                Falta::Abertura(id_janela),
                Falta::Abertura(id_porta),
                Falta::Ponto(id_ponto),
                Falta::PeDireito,
            ]
        );
        assert_eq!(
            texto_das_faltas(lista.len()).as_deref(),
            Some("Faltam 4 medidas nesta parede")
        );
        assert_eq!(
            texto_das_faltas(1).as_deref(),
            Some("Falta 1 medida nesta parede")
        );
        assert_eq!(texto_das_faltas(0), None);
    }

    #[test]
    fn faltas_sem_comodo_nao_pedem_o_pe_direito() {
        let face = sem_comodo(Vec::new(), vec![pt(100.0, None)]);
        assert_eq!(faltas(&face, ESTIMADA).len(), 1);
    }

    #[test]
    fn frase_do_vao_dentro_borda_acima_e_sem_altura() {
        let janela = ab(500.0, 1000.0, 1200.0, 900.0, TipoAbertura::Janela);
        let porta = ab(3000.0, 800.0, 2100.0, 0.0, TipoAbertura::Porta);
        let dentro = pt(1000.0, Some(1000.0));
        let na_borda = pt(500.0, Some(1000.0));
        let acima_da_porta = pt(3400.0, Some(2200.0));
        let sem_altura = pt(1000.0, None);
        let (id_dentro, id_borda, id_acima, id_sem) =
            (dentro.id, na_borda.id, acima_da_porta.id, sem_altura.id);
        let face = com_comodo(
            vec![janela, porta],
            vec![dentro, na_borda, acima_da_porta, sem_altura],
        );
        assert_eq!(
            frase_do_vao(&face, id_dentro),
            Some("Este ponto fica dentro da janela.")
        );
        assert_eq!(frase_do_vao(&face, id_borda), None);
        assert_eq!(frase_do_vao(&face, id_acima), None);
        assert_eq!(frase_do_vao(&face, id_sem), None);
    }

    // ----- toque no móvel (M3b-1) ----------------------------------------------------------

    fn movel_de(distancia: f64, largura: f64, base: f64, altura: f64) -> MovelDaFace {
        MovelDaFace {
            movel: Id::novo(),
            nome: "Balcão".to_owned(),
            distancia,
            largura,
            base,
            altura,
            profundidade: 560.0,
            afastamento: 0.0,
            no_piso: base == 0.0,
            muda_de_lugar: true,
            muda_de_medida: true,
        }
    }

    fn tocar_em(x: f64, y: f64) -> Ponto {
        camera().para_tela(PontoPlanta::novo(x, y), tela())
    }

    #[test]
    fn ponto_na_frente_do_movel_ganha() {
        let ponto = pt(1000.0, Some(1000.0));
        let id = ponto.id;
        let face = com_comodo(Vec::new(), vec![ponto]);
        let pontos = pontos_na_vista(&face, camera(), tela());
        let moveis = [movel_de(800.0, 600.0, 0.0, 2000.0)];
        let na = NaVista {
            cotas: &[],
            cotas_na_vista: &[],
            pontos: &pontos,
            moveis: &moveis,
            cotas_do_movel: &[],
            pecas: &[],
            cota_da_peca: None,
            camera: camera(),
            tela: tela(),
        };
        assert_eq!(
            alvo_do_toque(&face, &na, tocar_em(1000.0, 1000.0), false),
            Some(AlvoDoToque::Ponto(id))
        );
    }

    #[test]
    fn porta_na_frente_do_movel_ganha() {
        let porta = ab(900.0, 400.0, 2000.0, 0.0, TipoAbertura::Porta);
        let id = porta.id;
        let face = com_comodo(vec![porta], Vec::new());
        let moveis = [movel_de(800.0, 600.0, 0.0, 2000.0)];
        let na = NaVista {
            cotas: &[],
            cotas_na_vista: &[],
            pontos: &[],
            moveis: &moveis,
            cotas_do_movel: &[],
            pecas: &[],
            cota_da_peca: None,
            camera: camera(),
            tela: tela(),
        };
        assert_eq!(
            alvo_do_toque(&face, &na, tocar_em(1000.0, 1000.0), false),
            Some(AlvoDoToque::Vista(ToqueNaVista::Abertura {
                id,
                campo: None
            }))
        );
    }

    #[test]
    fn cota_do_movel_e_cota_da_parede_a_mais_perto_ganha_e_empate_e_da_parede() {
        let face = com_comodo(Vec::new(), Vec::new());
        let m = movel_de(800.0, 600.0, 0.0, 2000.0);
        let cotas_do = cotas_do_movel(&m, &face, FIRME, camera(), tela());
        let da_movel = cotas_do[0].clone();
        let toque = da_movel.texto;
        let cotas = [cota_largura()];
        let moveis = [m.clone()];
        // A cota da parede a 30 px: a do móvel (no toque) ganha.
        let longe = [cota_na_vista(
            0,
            Ponto {
                x: toque.x,
                y: toque.y + 30.0,
            },
        )];
        let na = NaVista {
            cotas: &cotas,
            cotas_na_vista: &longe,
            pontos: &[],
            moveis: &moveis,
            cotas_do_movel: &cotas_do,
            pecas: &[],
            cota_da_peca: None,
            camera: camera(),
            tela: tela(),
        };
        assert_eq!(
            alvo_do_toque(&face, &na, toque, false),
            Some(AlvoDoToque::Movel {
                movel: m.movel,
                campo: Some(da_movel.campo),
            })
        );
        // Mesma distância: a da parede.
        let empatada = [cota_na_vista(0, toque)];
        let na = NaVista {
            cotas_na_vista: &empatada,
            ..na
        };
        assert_eq!(
            alvo_do_toque(&face, &na, toque, false),
            Some(AlvoDoToque::Vista(ToqueNaVista::Largura))
        );
    }

    #[test]
    fn corpo_do_movel_sem_mais_nada_abre_o_movel() {
        let face = com_comodo(Vec::new(), Vec::new());
        let m = movel_de(800.0, 600.0, 0.0, 2000.0);
        let moveis = [m.clone()];
        let na = NaVista {
            cotas: &[],
            cotas_na_vista: &[],
            pontos: &[],
            moveis: &moveis,
            cotas_do_movel: &[],
            pecas: &[],
            cota_da_peca: None,
            camera: camera(),
            tela: tela(),
        };
        assert_eq!(
            alvo_do_toque(&face, &na, tocar_em(1000.0, 1000.0), false),
            Some(AlvoDoToque::Movel {
                movel: m.movel,
                campo: None
            })
        );
    }

    #[test]
    fn tipo_armado_dentro_do_movel_da_ponto_novo() {
        let face = com_comodo(Vec::new(), Vec::new());
        let moveis = [movel_de(800.0, 600.0, 0.0, 2000.0)];
        let na = NaVista {
            cotas: &[],
            cotas_na_vista: &[],
            pontos: &[],
            moveis: &moveis,
            cotas_do_movel: &[],
            pecas: &[],
            cota_da_peca: None,
            camera: camera(),
            tela: tela(),
        };
        match alvo_do_toque(&face, &na, tocar_em(1000.0, 1000.0), true) {
            Some(AlvoDoToque::Novo { x }) => assert!((x - 1000.0).abs() < 1e-6, "x {x}"),
            outro => panic!("esperava ponto novo, veio {outro:?}"),
        }
    }

    // ----- móvel contido numa abertura (M3b-1, contrato L2) ---------------------------------

    /// O vão de 1200 x 2100, a 1000 mm do canto esquerdo da face e do chão.
    fn vao() -> AberturaDaFace {
        ab(1000.0, 1200.0, 2100.0, 0.0, TipoAbertura::Vao)
    }

    fn alvo_no(
        face: &Face,
        moveis: &[MovelDaFace],
        pontos: &[PontoNaVista],
        toque: Ponto,
    ) -> Option<AlvoDoToque> {
        let na = NaVista {
            cotas: &[],
            cotas_na_vista: &[],
            pontos,
            moveis,
            cotas_do_movel: &[],
            pecas: &[],
            cota_da_peca: None,
            camera: camera(),
            tela: tela(),
        };
        alvo_do_toque(face, &na, toque, false)
    }

    #[test]
    fn peca_de_movel_contido_ganha_da_abertura_e_o_corpo_do_movel_da_a_peca() {
        let abertura = vao();
        let id = abertura.id;
        let face = com_comodo(vec![abertura], Vec::new());
        let nicho = movel_de(1300.0, 600.0, 1000.0, 600.0);
        let peca = IdDaPeca::Divisoria { vao: 7 };
        // Divisória de 10 mm no meio do nicho (x 1595 a 1605, z 1000 a 1600), com a zona igual à chapa.
        let pecas = [PecaNaParede {
            movel: nicho.movel,
            peca: croqui_movel::PecaDoMovel {
                peca,
                x0: 1595.0,
                x1: 1605.0,
                z0: 1000.0,
                z1: 1600.0,
                livre: 0.0,
                leva: croqui_movel::LevaJunto::default(),
                cabe: true,
            },
            zona: [1595.0, 1605.0, 1000.0, 1600.0],
        }];
        let moveis = [nicho.clone()];
        let na = NaVista {
            cotas: &[],
            cotas_na_vista: &[],
            pontos: &[],
            moveis: &moveis,
            cotas_do_movel: &[],
            pecas: &pecas,
            cota_da_peca: None,
            camera: camera(),
            tela: tela(),
        };
        assert_eq!(
            alvo_do_toque(&face, &na, tocar_em(1600.0, 1300.0), false),
            Some(AlvoDoToque::Peca {
                movel: nicho.movel,
                peca
            })
        );
        assert_eq!(
            alvo_do_toque(&face, &na, tocar_em(1450.0, 1300.0), false),
            Some(AlvoDoToque::Movel {
                movel: nicho.movel,
                campo: None
            })
        );
        assert_eq!(
            alvo_do_toque(&face, &na, tocar_em(1100.0, 300.0), false),
            Some(AlvoDoToque::Vista(ToqueNaVista::Abertura {
                id,
                campo: None
            }))
        );
        // Armado por cima da peça: marca um ponto novo, como antes.
        assert_eq!(
            alvo_do_toque(&face, &na, tocar_em(1600.0, 1300.0), true),
            Some(AlvoDoToque::Novo { x: 1600.0 })
        );
    }

    #[test]
    fn cota_da_peca_aberta_ganha_do_corpo_do_movel_que_esta_por_baixo() {
        let face = com_comodo(Vec::new(), Vec::new());
        let balcao = movel_de(1000.0, 600.0, 0.0, 870.0);
        let moveis = [balcao.clone()];
        let centro = tocar_em(1450.0, 500.0);
        let na = NaVista {
            cotas: &[],
            cotas_na_vista: &[],
            pontos: &[],
            moveis: &moveis,
            cotas_do_movel: &[],
            pecas: &[],
            cota_da_peca: Some(centro),
            camera: camera(),
            tela: tela(),
        };
        assert_eq!(
            alvo_do_toque(&face, &na, centro, false),
            Some(AlvoDoToque::CotaDaPeca)
        );
        assert_eq!(
            alvo_do_toque(&face, &na, tocar_em(1450.0, 300.0), false),
            Some(AlvoDoToque::Movel {
                movel: balcao.movel,
                campo: None
            })
        );
    }

    #[test]
    fn nicho_dentro_do_vao_ganha_o_toque_e_o_vao_fora_dele_a_abertura() {
        let abertura = vao();
        let id = abertura.id;
        let face = com_comodo(vec![abertura], Vec::new());
        // Nicho de 600 x 600, com o canto em (1300, 1000): cabe todo dentro do vão.
        let nicho = movel_de(1300.0, 600.0, 1000.0, 600.0);
        let moveis = [nicho.clone()];
        assert_eq!(
            alvo_no(&face, &moveis, &[], tocar_em(1600.0, 1300.0)),
            Some(AlvoDoToque::Movel {
                movel: nicho.movel,
                campo: None
            })
        );
        assert_eq!(
            alvo_no(&face, &moveis, &[], tocar_em(1100.0, 300.0)),
            Some(AlvoDoToque::Vista(ToqueNaVista::Abertura {
                id,
                campo: None
            }))
        );
    }

    #[test]
    fn movel_com_as_mesmas_bordas_do_vao_ganha() {
        let abertura = vao();
        let face = com_comodo(vec![abertura], Vec::new());
        let igual = movel_de(1000.0, 1200.0, 0.0, 2100.0);
        assert_eq!(
            alvo_no(
                &face,
                std::slice::from_ref(&igual),
                &[],
                tocar_em(1600.0, 1000.0)
            ),
            Some(AlvoDoToque::Movel {
                movel: igual.movel,
                campo: None
            })
        );
    }

    #[test]
    fn movel_que_passa_100_do_vao_abre_a_abertura_na_area_comum_e_o_movel_no_que_sobra() {
        let abertura = vao();
        let id = abertura.id;
        let face = com_comodo(vec![abertura], Vec::new());
        // De 1000 a 2300 mm: passa 100 mm do vão (que vai até 2200), então não cabe e não é contido.
        let passa = movel_de(1000.0, 1300.0, 0.0, 2100.0);
        let moveis = [passa.clone()];
        assert_eq!(
            alvo_no(&face, &moveis, &[], tocar_em(1500.0, 1000.0)),
            Some(AlvoDoToque::Vista(ToqueNaVista::Abertura {
                id,
                campo: None
            }))
        );
        assert_eq!(
            alvo_no(&face, &moveis, &[], tocar_em(2250.0, 1000.0)),
            Some(AlvoDoToque::Movel {
                movel: passa.movel,
                campo: None
            })
        );
    }

    #[test]
    fn ponto_na_frente_do_nicho_dentro_do_vao_ganha() {
        let abertura = vao();
        let ponto = pt(1500.0, Some(1300.0));
        let id = ponto.id;
        let face = com_comodo(vec![abertura], vec![ponto]);
        let pontos = pontos_na_vista(&face, camera(), tela());
        let nicho = movel_de(1300.0, 600.0, 1000.0, 600.0);
        assert_eq!(
            alvo_no(&face, &[nicho], &pontos, tocar_em(1500.0, 1300.0)),
            Some(AlvoDoToque::Ponto(id))
        );
    }

    // ----- cota da peça aberta (M3b-2) -------------------------------------------------------

    #[test]
    fn cota_da_peca_contra_a_da_parede_a_mais_perto_ganha_e_empate_e_da_parede() {
        let face = com_comodo(Vec::new(), Vec::new());
        let cotas = [cota_largura()];
        let toque = Ponto {
            x: 1500.0,
            y: 1000.0,
        };
        // A peça a 10 px e a parede a 20 px: a peça ganha.
        let parede_longe = [cota_na_vista(
            0,
            Ponto {
                x: 1500.0,
                y: 1020.0,
            },
        )];
        let na = NaVista {
            cotas: &cotas,
            cotas_na_vista: &parede_longe,
            pontos: &[],
            moveis: &[],
            cotas_do_movel: &[],
            pecas: &[],
            cota_da_peca: Some(Ponto {
                x: 1510.0,
                y: 1000.0,
            }),
            camera: camera(),
            tela: tela(),
        };
        assert_eq!(
            alvo_do_toque(&face, &na, toque, false),
            Some(AlvoDoToque::CotaDaPeca)
        );
        // A parede a 10 px e a peça a 20 px: a parede ganha.
        let parede_perto = [cota_na_vista(
            0,
            Ponto {
                x: 1510.0,
                y: 1000.0,
            },
        )];
        let na = NaVista {
            cotas_na_vista: &parede_perto,
            cota_da_peca: Some(Ponto {
                x: 1500.0,
                y: 1020.0,
            }),
            ..na
        };
        assert_eq!(
            alvo_do_toque(&face, &na, toque, false),
            Some(AlvoDoToque::Vista(ToqueNaVista::Largura))
        );
        // Empate, as duas a 10 px: a da parede.
        let parede_empatada = [cota_na_vista(
            0,
            Ponto {
                x: 1510.0,
                y: 1000.0,
            },
        )];
        let na = NaVista {
            cotas_na_vista: &parede_empatada,
            cota_da_peca: Some(Ponto {
                x: 1500.0,
                y: 1010.0,
            }),
            ..na
        };
        assert_eq!(
            alvo_do_toque(&face, &na, toque, false),
            Some(AlvoDoToque::Vista(ToqueNaVista::Largura))
        );
    }

    #[test]
    fn cota_da_peca_contra_a_do_movel_a_mais_perto_ganha_e_empate_e_a_do_movel() {
        let face = com_comodo(Vec::new(), Vec::new());
        let m = movel_de(800.0, 600.0, 0.0, 2000.0);
        let cotas_do = cotas_do_movel(&m, &face, FIRME, camera(), tela());
        let da_movel = cotas_do[0].clone();
        let t = da_movel.texto;
        let moveis = [m.clone()];
        let esperado = || {
            Some(AlvoDoToque::Movel {
                movel: m.movel,
                campo: Some(da_movel.campo),
            })
        };
        // A peça no toque (0 px) e o móvel a 10 px: a peça ganha.
        let no_toque = Ponto {
            x: t.x,
            y: t.y + 10.0,
        };
        let na = NaVista {
            cotas: &[],
            cotas_na_vista: &[],
            pontos: &[],
            moveis: &moveis,
            cotas_do_movel: &cotas_do,
            pecas: &[],
            cota_da_peca: Some(no_toque),
            camera: camera(),
            tela: tela(),
        };
        assert_eq!(
            alvo_do_toque(&face, &na, no_toque, false),
            Some(AlvoDoToque::CotaDaPeca)
        );
        // O móvel no toque (0 px) e a peça a 10 px: a do móvel.
        let na = NaVista {
            cota_da_peca: Some(Ponto {
                x: t.x,
                y: t.y + 20.0,
            }),
            ..na
        };
        assert_eq!(alvo_do_toque(&face, &na, t, false), esperado());
        // Empate, as duas a 10 px: a do móvel (já estava à frente).
        let na = NaVista {
            cota_da_peca: Some(Ponto {
                x: t.x,
                y: t.y + 20.0,
            }),
            ..na
        };
        assert_eq!(alvo_do_toque(&face, &na, no_toque, false), esperado());
    }

    /// A ordem inteira do toque na parede, num toque só: ponto, cota, peça de móvel contido, abertura, peça de móvel
    /// que passa do vão, móvel. Cada etapa tira o que venceu na anterior, e o toque cai nos mesmos 1600, 1300.
    #[test]
    fn ordem_do_toque_ponto_cota_peca_de_contido_abertura_peca_e_movel() {
        let abertura = vao();
        let id = abertura.id;
        // O ponto e a cota da parede: o ponto no toque, a cota a 10 px (o ponto ganha; sem ele, a cota ganha).
        let ponto = pt(1600.0, Some(1300.0));
        let id_ponto = ponto.id;
        let com_vao = com_comodo(vec![abertura], vec![ponto]);
        let pontos = pontos_na_vista(&com_vao, camera(), tela());
        let cotas = [cota_largura()];
        let cota_na = [cota_na_vista(
            0,
            Ponto {
                x: tocar_em(1600.0, 1300.0).x,
                y: tocar_em(1600.0, 1300.0).y + 10.0,
            },
        )];
        // O nicho dentro do vão, com a divisória no toque; e o balcão que passa 100 do vão, com a peça no toque.
        let nicho = movel_de(1300.0, 600.0, 1000.0, 600.0);
        let passa = movel_de(1000.0, 1300.0, 0.0, 2100.0);
        let peca_nicho = IdDaPeca::Divisoria { vao: 7 };
        let peca_passa = IdDaPeca::Divisoria { vao: 9 };
        let pecas_nicho = PecaNaParede {
            movel: nicho.movel,
            peca: croqui_movel::PecaDoMovel {
                peca: peca_nicho,
                x0: 1595.0,
                x1: 1605.0,
                z0: 1000.0,
                z1: 1600.0,
                livre: 0.0,
                leva: croqui_movel::LevaJunto::default(),
                cabe: true,
            },
            zona: [1595.0, 1605.0, 1000.0, 1600.0],
        };
        let pecas_passa = PecaNaParede {
            movel: passa.movel,
            peca: croqui_movel::PecaDoMovel {
                peca: peca_passa,
                x0: 1590.0,
                x1: 1620.0,
                z0: 1000.0,
                z1: 1600.0,
                livre: 0.0,
                leva: croqui_movel::LevaJunto::default(),
                cabe: true,
            },
            zona: [1590.0, 1620.0, 1000.0, 1600.0],
        };
        let duas_pecas = [pecas_nicho, pecas_passa];
        let toque = tocar_em(1600.0, 1300.0);
        let moveis = [nicho.clone(), passa.clone()];

        // 1. Ponto ganha da cota (que está a 10 px) e de tudo o que está embaixo.
        let na = NaVista {
            cotas: &cotas,
            cotas_na_vista: &cota_na,
            pontos: &pontos,
            moveis: &moveis,
            cotas_do_movel: &[],
            pecas: &duas_pecas,
            cota_da_peca: None,
            camera: camera(),
            tela: tela(),
        };
        assert_eq!(
            alvo_do_toque(&com_vao, &na, toque, false),
            Some(AlvoDoToque::Ponto(id_ponto)),
            "1: o ponto"
        );
        // 2. Sem o ponto: a cota.
        let na = NaVista { pontos: &[], ..na };
        assert_eq!(
            alvo_do_toque(&com_vao, &na, toque, false),
            Some(AlvoDoToque::Vista(ToqueNaVista::Largura)),
            "2: a cota"
        );
        // 3. Sem a cota: a peça do móvel contido no vão (o nicho), antes da abertura.
        let na = NaVista {
            cotas_na_vista: &[],
            ..na
        };
        assert_eq!(
            alvo_do_toque(&com_vao, &na, toque, false),
            Some(AlvoDoToque::Peca {
                movel: nicho.movel,
                peca: peca_nicho
            }),
            "3: a peça do móvel contido"
        );
        // 4. Sem o nicho: a abertura ganha da peça do móvel que passa do vão.
        let na = NaVista {
            moveis: std::slice::from_ref(&passa),
            pecas: std::slice::from_ref(&duas_pecas[1]),
            ..na
        };
        assert_eq!(
            alvo_do_toque(&com_vao, &na, toque, false),
            Some(AlvoDoToque::Vista(ToqueNaVista::Abertura {
                id,
                campo: None
            })),
            "4: a abertura"
        );
        // 5. Sem a abertura na face: a peça do móvel que passa.
        assert_eq!(
            alvo_do_toque(&com_comodo(Vec::new(), Vec::new()), &na, toque, false),
            Some(AlvoDoToque::Peca {
                movel: passa.movel,
                peca: peca_passa
            }),
            "5: a peça"
        );
        // 6. Sem peça: o móvel.
        let na = NaVista { pecas: &[], ..na };
        assert_eq!(
            alvo_do_toque(&com_comodo(Vec::new(), Vec::new()), &na, toque, false),
            Some(AlvoDoToque::Movel {
                movel: passa.movel,
                campo: None
            }),
            "6: o móvel"
        );
    }
}
