//! Os painéis da vista da parede de frente (P2b), sem tela: o que um toque abre e o que "Confirmar"
//! pede ao `croqui`. [`toque_na_vista`] acha o que foi tocado (uma cota, o corpo de uma abertura ou
//! o vazio); [`abrir`] monta o painel; os métodos de [`PainelDaAbertura`] e de [`PainelDoPeDireito`]
//! dizem o que está cinza, o que falta, o que digitar e o pedido de aplicação. A tela só desenha o
//! que sai daqui e repassa os toques. No P3, o mesmo [`PainelDaVista`] também leva o painel de um
//! ponto de instalação e a grade de tipos (ver `ponto_da_parede`).
//!
//! Tudo em mm (`f64`), menos o que diz px. Na vista, `x` cresce para a direita a partir do canto
//! esquerdo da face e `y` para cima a partir do piso.

use croqui::elevacao::{
    AberturaDaFace, AlvoDaFace, Canto, Face, ModoDaMudanca, MudancaDaAbertura, PeDireitoFeito,
};
use modelo::{Abertura, Id, TipoAbertura};

use crate::croqui_tela::{self as ct, Camera, CampoDeValor, TeclaDoValor, Tela};
use crate::elevacao_tela::{CotaDaFace, CotaNaVista, Estimados, QualCota};
use crate::gesto::Ponto;
use crate::movel_na_parede::PainelDoMovelNovo;
use crate::movel_tocado::PainelDoMovel;
use crate::peca_tocada::PainelDaPeca;
use crate::ponto_da_parede::PainelDoPonto;

/// Quanto um valor digitado pode diferir do exato e ainda contar como não mudado, em mm.
pub(crate) const TOLERANCIA_DO_DIGITADO_MM: f64 = 0.05;
/// Peitoril acima disto, em mm, tem linha no painel mesmo fora da janela.
const PEITORIL_COM_LINHA_MM: f64 = 0.5;
/// Diferença, em mm, abaixo da qual a altura de uma parede é "a mesma" na frase do pé-direito.
const TOLERANCIA_DA_FRASE_MM: f64 = 0.5;

/// Um campo do painel de uma abertura.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Campo {
    CantoEsquerdo,
    CantoDireito,
    Largura,
    Altura,
    Peitoril,
}

/// O que um toque na vista acertou.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ToqueNaVista {
    Largura,
    EntreAberturas,
    PeDireito,
    Abertura {
        id: Id<Abertura>,
        campo: Option<Campo>,
    },
}

/// O que um painel de abertura pede ao `croqui` quando se confirma.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pedido {
    Nada,
    Faltam,
    Aplicar {
        mudanca: MudancaDaAbertura,
        modo: ModoDaMudanca,
    },
}

/// Uma linha do painel: o campo, o texto da tela, se foi tocada e se foi digitada.
#[derive(Clone, Debug, PartialEq)]
pub struct LinhaDoCampo {
    pub campo: Campo,
    pub valor: CampoDeValor,
    pub tocado: bool,
    pub digitado: bool,
}

/// O painel de uma porta, janela ou vão. Os valores exatos ficam guardados (`exatos`) para a conta
/// e para o que a tela não mostra.
#[derive(Clone, Debug, PartialEq)]
pub struct PainelDaAbertura {
    pub id: Id<Abertura>,
    pub tipo: TipoAbertura,
    pub linhas: Vec<LinhaDoCampo>,
    /// Índice da linha que tem o foco.
    pub ativo: usize,
    /// O canto que manda na distância.
    pub canto: Canto,
    /// Frase que manda medir a partir do canto esquerdo (parede solta ou espaço sem cômodo).
    pub partir_da_esquerda: Option<&'static str>,
    /// Largura da parede estimada: o canto direito não aceita (só quando a linha existe).
    pub direito_bloqueado: bool,
    /// Altura ou peitoril "a definir".
    pub com_marca: bool,
    /// Já aplicou uma vez, com a marca ficando.
    pub aplicada: bool,
    pub aviso: Option<String>,
    pub erro: Option<String>,
    exatos: Exatos,
}

/// O painel do pé-direito do cômodo.
#[derive(Clone, Debug, PartialEq)]
pub struct PainelDoPeDireito {
    pub valor: CampoDeValor,
    pub digitado: bool,
    pub estimado: bool,
    pub erro: Option<String>,
    exato: f64,
}

/// O que se abre quando um toque é dado na vista.
#[derive(Clone, Debug, PartialEq)]
pub enum PainelDaVista {
    Abertura(PainelDaAbertura),
    PeDireito(PainelDoPeDireito),
    /// Um ponto de instalação: novo (tocado com um tipo armado) ou gravado.
    Ponto(PainelDoPonto),
    /// A grade de tipos, aberta pelo botão "Marcar ponto".
    Tipos,
    /// O "Móvel novo" do desenho de móvel na parede (M3a-1): o contorno riscado, o tipo e a prévia.
    MovelNovo(PainelDoMovelNovo),
    /// Um móvel tocado na parede (M3b-1): as medidas dele, os avisos e as pendências.
    Movel(Box<PainelDoMovel>),
    /// Uma divisória ou prateleira tocada na parede (M3b-2): o painel dela.
    Peca(Box<PainelDaPeca>),
    Explicacao {
        titulo: &'static str,
        texto: &'static str,
        ir_para_a_planta: bool,
    },
}

impl PainelDaVista {
    /// Se alguma linha (ou o pé-direito, ou o ponto) tem valor digitado: o toque no vazio não fecha nesse caso.
    pub fn tem_digitado(&self) -> bool {
        match self {
            PainelDaVista::Abertura(p) => p.linhas.iter().any(|l| l.digitado),
            PainelDaVista::PeDireito(p) => p.digitado,
            PainelDaVista::Ponto(p) => p.tem_digitado(),
            PainelDaVista::Movel(p) => p.tem_digitado(),
            PainelDaVista::Peca(p) => p.digitado,
            PainelDaVista::Tipos
            | PainelDaVista::Explicacao { .. }
            | PainelDaVista::MovelNovo(_) => false,
        }
    }
}

pub const PARTIR_DA_ESQUERDA: &str = "Parede solta: meça a partir da ponta esquerda.";
pub const CONFIRA_A_LARGURA: &str =
    "Confira a largura desta parede na planta antes de medir pelo canto direito.";
pub const SEM_A_GUARNICAO: &str = "Meça o vão, sem a guarnição.";
pub const VALE_PARA_O_COMODO: &str = "Vale para o cômodo todo.";
pub const SEM_COMODO: &str = "Este espaço não é um cômodo: meça a partir do canto esquerdo.";

/// Os valores exatos da abertura e a largura da face, como o `croqui` os leu.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Exatos {
    distancia: f64,
    largura: f64,
    altura: f64,
    peitoril: f64,
    largura_da_face: f64,
}

impl Exatos {
    fn da_abertura(ab: &AberturaDaFace, largura_da_face: f64) -> Self {
        Self {
            distancia: ab.distancia,
            largura: ab.largura,
            altura: ab.altura,
            peitoril: ab.peitoril,
            largura_da_face,
        }
    }

    /// O valor exato de um campo. A direita é a sobra entre a borda da abertura e o canto direito;
    /// sobra negativa dentro da tolerância é resíduo de ponto flutuante e conta como zero.
    fn do_campo(&self, campo: Campo) -> f64 {
        match campo {
            Campo::CantoEsquerdo => self.distancia,
            Campo::CantoDireito => {
                sobra_com_tolerancia(self.largura_da_face - self.distancia - self.largura)
            }
            Campo::Largura => self.largura,
            Campo::Altura => self.altura,
            Campo::Peitoril => self.peitoril,
        }
    }
}

/// A sobra do canto direito: dentro da tolerância abaixo de zero (resíduo de ponto flutuante ou arredondamento
/// digitado) conta como 0; o resto é a própria sobra. Vale igual para o exato e para o recalculado ao digitar.
pub(crate) fn sobra_com_tolerancia(sobra: f64) -> f64 {
    if (-TOLERANCIA_DO_DIGITADO_MM..0.0).contains(&sobra) {
        0.0
    } else {
        sobra
    }
}

/// Um campo com o valor dado. Sem valor, negativo ou não finito, o campo sai vazio (obra importada
/// pode trazer medida que a tela não aceita).
pub(crate) fn campo_de(valor: Option<f64>) -> CampoDeValor {
    match valor {
        Some(v) if v.is_finite() && v >= 0.0 => CampoDeValor::com_valor(v),
        _ => {
            let mut vazio = CampoDeValor::com_valor(0.0);
            vazio.tecla(TeclaDoValor::Limpar);
            vazio
        }
    }
}

/// O campo de distância de um canto.
fn campo_do_canto(canto: Canto) -> Campo {
    match canto {
        Canto::Esquerdo => Campo::CantoEsquerdo,
        Canto::Direito => Campo::CantoDireito,
    }
}

fn outro_canto(canto: Canto) -> Canto {
    match canto {
        Canto::Esquerdo => Canto::Direito,
        Canto::Direito => Canto::Esquerdo,
    }
}

/// O canto de um campo de distância; `None` para os outros campos.
fn canto_da_distancia(campo: Campo) -> Option<Canto> {
    match campo {
        Campo::CantoEsquerdo => Some(Canto::Esquerdo),
        Campo::CantoDireito => Some(Canto::Direito),
        Campo::Largura | Campo::Altura | Campo::Peitoril => None,
    }
}

/// Medidas finitas e positivas: a abertura que não é assim não recebe toque no corpo.
fn medidas_validas(ab: &AberturaDaFace) -> bool {
    [ab.distancia, ab.largura, ab.altura, ab.peitoril]
        .iter()
        .all(|v| v.is_finite())
        && ab.largura > 0.0
        && ab.altura > 0.0
}

/// O que o toque acertou. A cota vem primeiro (a de centro mais perto); sem cota, o corpo de uma
/// abertura (a de menor área); senão, `None`.
pub fn toque_na_vista(
    face: &Face,
    cotas: &[CotaDaFace],
    na_vista: &[CotaNaVista],
    camera: Camera,
    tela: Tela,
    toque: Ponto,
) -> Option<ToqueNaVista> {
    let centros: Vec<Option<Ponto>> = na_vista.iter().map(|c| Some(c.texto)).collect();
    if let Some(i) = ct::cota_sob_toque(toque, &centros) {
        let cota = cotas.get(na_vista.get(i)?.indice)?;
        return Some(match cota.qual {
            QualCota::Largura => ToqueNaVista::Largura,
            QualCota::PeDireito => ToqueNaVista::PeDireito,
            QualCota::LarguraDaAbertura(id) => ToqueNaVista::Abertura {
                id,
                campo: Some(Campo::Largura),
            },
            QualCota::AlturaDaAbertura(id) => ToqueNaVista::Abertura {
                id,
                campo: Some(Campo::Altura),
            },
            QualCota::Peitoril(id) => ToqueNaVista::Abertura {
                id,
                campo: Some(Campo::Peitoril),
            },
            QualCota::Trecho { antes, depois } => match (antes, depois) {
                (None, Some(a)) => ToqueNaVista::Abertura {
                    id: a,
                    campo: Some(Campo::CantoEsquerdo),
                },
                (Some(b), None) => ToqueNaVista::Abertura {
                    id: b,
                    campo: Some(Campo::CantoDireito),
                },
                (Some(_), Some(_)) => ToqueNaVista::EntreAberturas,
                (None, None) => ToqueNaVista::Largura,
            },
        });
    }
    corpo_da_abertura(face, camera, tela, toque)
        .map(|id| ToqueNaVista::Abertura { id, campo: None })
}

/// A abertura cujo corpo tem o toque. Cada lado é aumentado por igual até o corpo ter 44 px na
/// escala da câmera (o mesmo lado do quadrado de toque das cotas).
fn corpo_da_abertura(
    face: &Face,
    camera: Camera,
    tela: Tela,
    toque: Ponto,
) -> Option<Id<Abertura>> {
    let p = camera.para_mundo(toque, tela);
    let escala = ct::limitar_escala(camera.px_por_mm);
    let minimo_mm = ct::LADO_DO_TOQUE_PX / escala;
    let mut melhor: Option<(f64, Id<Abertura>)> = None;
    for ab in &face.aberturas {
        if !medidas_validas(ab) {
            continue;
        }
        let folga_x = ((minimo_mm - ab.largura) / 2.0).max(0.0);
        let folga_y = ((minimo_mm - ab.altura) / 2.0).max(0.0);
        let dentro = p.x >= ab.distancia - folga_x
            && p.x <= ab.distancia + ab.largura + folga_x
            && p.y >= ab.peitoril - folga_y
            && p.y <= ab.peitoril + ab.altura + folga_y;
        if !dentro {
            continue;
        }
        // Menor área ganha; empate, a primeira da lista (o `<` estrito não troca).
        let area = ab.largura * ab.altura;
        if melhor.is_none_or(|(a, _)| area < a) {
            melhor = Some((area, ab.id));
        }
    }
    melhor.map(|(_, id)| id)
}

/// O painel que um toque abre. `None` quando não há o que abrir (abertura que não está na face).
pub fn abrir(toque: ToqueNaVista, face: &Face, estimados: Estimados) -> Option<PainelDaVista> {
    let solta = matches!(face.alvo, AlvoDaFace::Solta { .. });
    match toque {
        ToqueNaVista::Largura => Some(PainelDaVista::Explicacao {
            titulo: "Largura da parede",
            texto: "A largura da parede se corrige na planta.",
            ir_para_a_planta: true,
        }),
        ToqueNaVista::EntreAberturas => Some(PainelDaVista::Explicacao {
            titulo: "Entre aberturas",
            texto: "Medida calculada. Mude a distância ou a largura de uma das aberturas.",
            ir_para_a_planta: false,
        }),
        ToqueNaVista::PeDireito => Some(match face.comodo {
            Some(_) => PainelDaVista::PeDireito(PainelDoPeDireito {
                valor: CampoDeValor::com_valor(face.pe_direito),
                digitado: false,
                estimado: estimados.pe_direito,
                erro: None,
                exato: face.pe_direito,
            }),
            None => PainelDaVista::Explicacao {
                titulo: "Pé-direito",
                texto: if solta {
                    "Parede solta não tem pé-direito de cômodo."
                } else {
                    "Este espaço não é um cômodo. O pé-direito se define no cômodo."
                },
                ir_para_a_planta: false,
            },
        }),
        ToqueNaVista::Abertura { id, campo } => {
            PainelDaAbertura::nova(face, estimados, id, campo).map(PainelDaVista::Abertura)
        }
    }
}

impl PainelDaAbertura {
    /// O painel de uma abertura da face. `campo_aberto`: o campo tocado na cota, se foi uma.
    fn nova(
        face: &Face,
        estimados: Estimados,
        id: Id<Abertura>,
        campo_aberto: Option<Campo>,
    ) -> Option<Self> {
        let ab = face.aberturas.iter().find(|a| a.id == id)?;
        let solta = matches!(face.alvo, AlvoDaFace::Solta { .. });
        // Sem linha do canto direito: parede solta, ou espaço que não é cômodo.
        let sem_direito = solta || face.comodo.is_none();
        let exatos = Exatos::da_abertura(ab, face.largura);
        let direito_bloqueado = estimados.largura && !sem_direito;

        let mut campos = vec![Campo::CantoEsquerdo];
        if !sem_direito {
            campos.push(Campo::CantoDireito);
        }
        campos.push(Campo::Largura);
        campos.push(Campo::Altura);
        if ab.tipo == TipoAbertura::Janela || ab.peitoril > PEITORIL_COM_LINHA_MM {
            campos.push(Campo::Peitoril);
        }
        let mut linhas: Vec<LinhaDoCampo> = campos
            .into_iter()
            .map(|campo| LinhaDoCampo {
                campo,
                valor: campo_de(Some(exatos.do_campo(campo))),
                tocado: false,
                digitado: false,
            })
            .collect();

        // Sem canto direito, o trecho direito abre no campo do canto esquerdo.
        let pedido = match campo_aberto {
            Some(Campo::CantoDireito) if sem_direito => Some(Campo::CantoEsquerdo),
            outro => outro,
        };
        let mut ativo = 0;
        if let Some(campo) = pedido
            && let Some(i) = linhas.iter().position(|l| l.campo == campo)
        {
            ativo = i;
            if !(campo == Campo::CantoDireito && direito_bloqueado) {
                linhas[i].tocado = true;
            }
        }
        let canto =
            if campo_aberto == Some(Campo::CantoDireito) && !sem_direito && !direito_bloqueado {
                Canto::Direito
            } else {
                Canto::Esquerdo
            };

        Some(Self {
            id,
            tipo: ab.tipo,
            linhas,
            ativo,
            canto,
            partir_da_esquerda: if solta {
                Some(PARTIR_DA_ESQUERDA)
            } else if face.comodo.is_none() {
                Some(SEM_COMODO)
            } else {
                None
            },
            direito_bloqueado,
            com_marca: ab.altura_a_definir || ab.peitoril_a_definir,
            aplicada: false,
            aviso: None,
            erro: None,
            exatos,
        })
    }

    pub fn titulo(&self) -> &'static str {
        match self.tipo {
            TipoAbertura::Porta => "Porta",
            TipoAbertura::Janela => "Janela",
            TipoAbertura::Vao => "Vão",
        }
    }

    pub fn nome(campo: Campo) -> &'static str {
        match campo {
            Campo::CantoEsquerdo => "Do canto esquerdo",
            Campo::CantoDireito => "Do canto direito",
            Campo::Largura => "Largura",
            Campo::Altura => "Altura",
            Campo::Peitoril => "Peitoril",
        }
    }

    /// Se a linha `i` sai em cinza. Vazia, sempre. Com marca, também quando não foi tocada (nas
    /// distâncias, basta uma das duas tocada). Canto direito bloqueado: sempre. Linha inexistente: não.
    pub fn cinza(&self, i: usize) -> bool {
        let Some(linha) = self.linhas.get(i) else {
            return false;
        };
        if linha.campo == Campo::CantoDireito && self.direito_bloqueado {
            return true;
        }
        if linha.valor.texto().is_empty() {
            return true;
        }
        if !self.com_marca {
            return false;
        }
        match linha.campo {
            Campo::CantoEsquerdo | Campo::CantoDireito => !self.distancia_tocada(),
            Campo::Largura | Campo::Altura | Campo::Peitoril => !linha.tocado,
        }
    }

    /// Se a linha do campo ativo é o canto direito de uma parede com largura estimada.
    pub fn bloqueado(&self) -> bool {
        self.linhas
            .get(self.ativo)
            .is_some_and(|l| l.campo == Campo::CantoDireito && self.direito_bloqueado)
    }

    /// Dá o foco à linha `i` (fora da lista, não faz nada). Tocar uma distância passa o canto para
    /// ela, só se nem a outra distância nem a largura foram digitadas.
    pub fn escolher(&mut self, i: usize) {
        let Some(campo) = self.linhas.get(i).map(|l| l.campo) else {
            return;
        };
        self.erro = None;
        self.ativo = i;
        if campo == Campo::CantoDireito && self.direito_bloqueado {
            return;
        }
        if let Some(linha) = self.linhas.get_mut(i) {
            linha.tocado = true;
        }
        if let Some(canto) = canto_da_distancia(campo)
            && !self.digitada(campo_do_canto(outro_canto(canto)))
            && !self.digitada(Campo::Largura)
        {
            self.canto = canto;
        }
        self.refazer_aviso();
    }

    /// Dá o foco ao campo `campo` (o mesmo que tocar a linha dele). Se a abertura não tem essa linha, não faz nada.
    /// O que já foi digitado nas outras linhas fica como está.
    pub fn escolher_campo(&mut self, campo: Campo) {
        if let Some(i) = self.linhas.iter().position(|l| l.campo == campo) {
            self.escolher(i);
        }
    }

    /// Uma tecla no campo ativo. Canto bloqueado: nada. Distância digitada passa o canto para ela.
    /// Só a OUTRA distância é recalculada, quando se digita uma distância ou a largura.
    pub fn tecla(&mut self, tecla: TeclaDoValor) {
        self.erro = None;
        if self.bloqueado() {
            return;
        }
        let Some(linha) = self.linhas.get_mut(self.ativo) else {
            return;
        };
        linha.valor.tecla(tecla);
        linha.digitado = true;
        linha.tocado = true;
        let campo = linha.campo;
        if let Some(canto) = canto_da_distancia(campo) {
            self.canto = canto;
        }
        if matches!(
            campo,
            Campo::CantoEsquerdo | Campo::CantoDireito | Campo::Largura
        ) {
            self.recalcular_outra();
        }
        self.refazer_aviso();
    }

    /// Se há um aviso, ele é refeito com o que falta agora (vira `None` quando nada falta).
    fn refazer_aviso(&mut self) {
        if self.aviso.is_some() {
            self.aviso = frase_do_que_falta(&self.falta());
        }
    }

    /// Os campos que faltam antes de confirmar (só com marca). Ordem: distância, largura, altura e
    /// peitoril (se a linha existe).
    pub fn falta(&self) -> Vec<&'static str> {
        if !self.com_marca {
            return Vec::new();
        }
        let mut falta = Vec::new();
        if !self.distancia_tocada() {
            falta.push("distância");
        }
        if !self.tocado(Campo::Largura) {
            falta.push("largura");
        }
        if !self.tocado(Campo::Altura) {
            falta.push("altura");
        }
        if self.linhas.iter().any(|l| l.campo == Campo::Peitoril) && !self.tocado(Campo::Peitoril) {
            falta.push("peitoril");
        }
        falta
    }

    /// O que "Confirmar" pede ao `croqui`. Erro: uma linha digitada sem valor.
    pub fn pedido(&self) -> Result<Pedido, String> {
        let campo_canto = campo_do_canto(self.canto);
        for linha in &self.linhas {
            if !linha.digitado || linha.valor.valor().is_some() {
                continue;
            }
            let frase = match linha.campo {
                Campo::CantoEsquerdo | Campo::CantoDireito if linha.campo != campo_canto => {
                    continue;
                }
                Campo::CantoEsquerdo | Campo::CantoDireito => "Digite a distância.",
                Campo::Largura => "Digite a largura.",
                Campo::Altura => "Digite a altura.",
                Campo::Peitoril => "Digite o peitoril.",
            };
            return Err(frase.to_owned());
        }

        let mut mudanca = MudancaDaAbertura {
            distancia: None,
            largura: self.mudanca_digitada(Campo::Largura),
            altura: self.mudanca_digitada(Campo::Altura),
            peitoril: self.mudanca_digitada(Campo::Peitoril),
        };
        let largura_mudou = mudanca.largura.is_some();
        let distancia_do_canto = self.mudanca_digitada(campo_canto);
        mudanca.distancia = match distancia_do_canto {
            Some(d) => Some(d),
            None if self.canto == Canto::Direito && largura_mudou => {
                let exata = self.exatos.do_campo(Campo::CantoDireito);
                if exata < 0.0 {
                    return Err("Digite a distância.".to_owned());
                }
                Some(exata)
            }
            None => None,
        };

        if !self.com_marca {
            return Ok(if mudanca == MudancaDaAbertura::default() {
                Pedido::Nada
            } else {
                Pedido::Aplicar {
                    modo: self.modo(&mudanca, false),
                    mudanca,
                }
            });
        }
        if !self.falta().is_empty() {
            return Ok(if mudanca == MudancaDaAbertura::default() {
                Pedido::Faltam
            } else {
                Pedido::Aplicar {
                    modo: self.modo(&mudanca, true),
                    mudanca,
                }
            });
        }
        // Nada falta: tira as marcas, e altura e peitoril vão sempre (digitados ou exatos).
        mudanca.altura = self.parcela(Campo::Altura);
        mudanca.peitoril = self.parcela(Campo::Peitoril);
        Ok(Pedido::Aplicar {
            modo: self.modo(&mudanca, false),
            mudanca,
        })
    }

    /// Chamada quando o `croqui` aceitou. `true` se o painel fecha: não tinha marca, a abertura
    /// sumiu da face, ou ela não tem mais marca. Senão, relê os valores e fica aberto.
    pub fn depois_de_aplicar(&mut self, face: &Face) -> bool {
        if !self.com_marca {
            return true;
        }
        let Some(ab) = face.aberturas.iter().find(|a| a.id == self.id) else {
            return true;
        };
        if !(ab.altura_a_definir || ab.peitoril_a_definir) {
            return true;
        }
        self.exatos = Exatos::da_abertura(ab, face.largura);
        for linha in &mut self.linhas {
            linha.valor = campo_de(Some(self.exatos.do_campo(linha.campo)));
            linha.digitado = false;
        }
        self.aplicada = true;
        self.erro = None;
        self.aviso = frase_do_que_falta(&self.falta());
        false
    }

    fn modo(&self, mudanca: &MudancaDaAbertura, manter_marcas: bool) -> ModoDaMudanca {
        ModoDaMudanca {
            canto: if mudanca.distancia.is_some() {
                self.canto
            } else {
                Canto::Esquerdo
            },
            manter_marcas,
        }
    }

    fn linha(&self, campo: Campo) -> Option<&LinhaDoCampo> {
        self.linhas.iter().find(|l| l.campo == campo)
    }

    fn digitada(&self, campo: Campo) -> bool {
        self.linha(campo).is_some_and(|l| l.digitado)
    }

    fn tocado(&self, campo: Campo) -> bool {
        self.linha(campo).is_some_and(|l| l.tocado)
    }

    fn distancia_tocada(&self) -> bool {
        self.tocado(Campo::CantoEsquerdo) || self.tocado(Campo::CantoDireito)
    }

    /// O que entra na conta de um campo: o digitado, se a linha foi digitada (sem valor, `None`);
    /// senão, o exato.
    fn parcela(&self, campo: Campo) -> Option<f64> {
        match self.linha(campo) {
            Some(linha) if linha.digitado => linha.valor.valor(),
            _ => Some(self.exatos.do_campo(campo)).filter(|v| *v >= 0.0),
        }
    }

    /// O valor digitado de um campo, se a linha foi digitada e mudou do exato (mais de 0,05 mm).
    fn mudanca_digitada(&self, campo: Campo) -> Option<f64> {
        let linha = self.linha(campo).filter(|l| l.digitado)?;
        let valor = linha.valor.valor()?;
        ((valor - self.exatos.do_campo(campo)).abs() > TOLERANCIA_DO_DIGITADO_MM).then_some(valor)
    }

    /// Recalcula a distância que não é a do canto: a largura da face, menos a do canto e a da
    /// abertura. Sem valor para alguma das parcelas, ou negativo, a distância sai vazia.
    fn recalcular_outra(&mut self) {
        let campo_canto = campo_do_canto(self.canto);
        let outra = campo_do_canto(outro_canto(self.canto));
        let nova = self
            .parcela(campo_canto)
            .zip(self.parcela(Campo::Largura))
            .map(|(distancia, largura)| {
                sobra_com_tolerancia(self.exatos.largura_da_face - distancia - largura)
            });
        if let Some(linha) = self.linhas.iter_mut().find(|l| l.campo == outra) {
            linha.valor = campo_de(nova);
            linha.digitado = false;
        }
    }
}

impl PainelDoPeDireito {
    /// Digita no pé-direito (zera o erro e marca como digitado).
    pub fn tecla(&mut self, tecla: TeclaDoValor) {
        self.erro = None;
        self.valor.tecla(tecla);
        self.digitado = true;
    }

    /// O pé-direito a aplicar: `Err` se digitado sem valor; `None` se não há o que fazer.
    pub fn pedido(&self) -> Result<Option<f64>, String> {
        if self.digitado {
            let Some(valor) = self.valor.valor() else {
                return Err("Digite o pé-direito.".to_owned());
            };
            if (valor - self.exato).abs() > TOLERANCIA_DO_DIGITADO_MM {
                return Ok(Some(valor));
            }
        }
        Ok(self.estimado.then_some(self.exato))
    }
}

/// A faixa com o que falta, ou `None` se nada falta.
pub fn frase_do_que_falta(falta: &[&str]) -> Option<String> {
    if falta.is_empty() {
        return None;
    }
    Some(format!(
        "Toque em cada medida para confirmar. Falta: {}.",
        falta.join(", ")
    ))
}

/// A faixa depois de aplicar o pé-direito: o valor, quantas paredes acompanharam e quantas ficaram
/// com outra altura. Se uma parede da face ficou de fora, a frase começa por ela.
pub fn frase_do_pe_direito(
    antes: &Face,
    depois: &Face,
    valor: f64,
    feito: PeDireitoFeito,
) -> String {
    let ficaram_de_fora = depois
        .paredes
        .iter()
        .filter(|p| {
            (p.altura - valor).abs() > TOLERANCIA_DA_FRASE_MM
                && antes
                    .paredes
                    .iter()
                    .find(|a| a.parede == p.parede)
                    .is_some_and(|a| (p.altura - a.altura).abs() <= TOLERANCIA_DA_FRASE_MM)
        })
        .count();
    let mut frase = String::new();
    if ficaram_de_fora > 0 {
        frase.push_str("Esta parede tem outra altura e ficou como estava. ");
    }
    frase.push_str(&format!(
        "Pé-direito do cômodo: {} mm.",
        ct::texto_do_valor(valor, false)
    ));
    match feito.ajustadas {
        0 => {}
        1 => frase.push_str(" 1 parede acompanhou."),
        n => frase.push_str(&format!(" {n} paredes acompanharam.")),
    }
    match feito.mantidas.saturating_sub(ficaram_de_fora) {
        0 => {}
        1 => frase.push_str(" 1 parede tem outra altura e ficou como estava."),
        n => frase.push_str(&format!(
            " {n} paredes têm outra altura e ficaram como estavam."
        )),
    }
    frase
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::elevacao_tela::estimados;
    use croqui::elevacao::{ParedeDaFace, definir_abertura_com, face, face_no_toque};
    use modelo::{
        Ambiente, Comodo, ETIQUETA_A_DEFINIR_ALTURA, ETIQUETA_A_DEFINIR_PEITORIL, Etiqueta, Fase,
        LadoReferencia, Nivel, Parede, PontoPlanta, Projeto,
    };

    use crate::croqui_tela::TeclaDoValor;
    use crate::elevacao_tela::{CotaDaFace, CotaNaVista, Estimados, QualCota};

    const FIRME: Estimados = Estimados {
        largura: false,
        pe_direito: false,
    };
    const ESTIMADA: Estimados = Estimados {
        largura: true,
        pe_direito: true,
    };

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

    /// Face montada à mão: uma parede sem cômodo (`Solta`).
    fn face_com(largura: f64, pe_direito: f64, aberturas: Vec<AberturaDaFace>) -> Face {
        let parede = Id::novo();
        Face {
            alvo: AlvoDaFace::Solta {
                parede,
                esquerdo: PontoPlanta::novo(0.0, 0.0),
                direito: PontoPlanta::novo(largura, 0.0),
            },
            nivel: Id::novo(),
            comodo: None,
            largura,
            pe_direito,
            paredes: Vec::new(),
            aberturas,
            pontos: Vec::new(),
        }
    }

    /// Face de uma aresta de cômodo (vista de dentro).
    fn aresta_com(largura: f64, pe_direito: f64, aberturas: Vec<AberturaDaFace>) -> Face {
        Face {
            alvo: AlvoDaFace::Aresta {
                esquerdo: PontoPlanta::novo(0.0, 0.0),
                direito: PontoPlanta::novo(largura, 0.0),
            },
            comodo: Some(Id::novo()),
            ..face_com(largura, pe_direito, aberturas)
        }
    }

    /// Face de uma aresta de espaço que não é cômodo (vista de dentro, sem cômodo).
    fn aresta_sem_comodo(largura: f64, pe_direito: f64, aberturas: Vec<AberturaDaFace>) -> Face {
        Face {
            comodo: None,
            ..aresta_com(largura, pe_direito, aberturas)
        }
    }

    /// Face de 4000 com uma porta de 800 x 2100 a 500 do canto esquerdo, medida firme.
    fn exemplo() -> (Face, Id<Abertura>) {
        let porta = ab(500.0, 800.0, 2100.0, 0.0, TipoAbertura::Porta);
        let id = porta.id;
        (aresta_com(4000.0, 2700.0, vec![porta]), id)
    }

    /// A mesma porta, com a marca "A DEFINIR" de altura (e de peitoril, que a porta não tem linha).
    fn exemplo_marcado() -> (Face, Id<Abertura>) {
        let mut porta = ab(500.0, 800.0, 2100.0, 0.0, TipoAbertura::Porta);
        porta.altura_a_definir = true;
        porta.peitoril_a_definir = true;
        let id = porta.id;
        (aresta_com(4000.0, 2700.0, vec![porta]), id)
    }

    fn painel(toque: ToqueNaVista, face: &Face, estimados: Estimados) -> PainelDaAbertura {
        match abrir(toque, face, estimados) {
            Some(PainelDaVista::Abertura(p)) => p,
            outro => panic!("painel de abertura esperado, veio {outro:?}"),
        }
    }

    fn corpo(id: Id<Abertura>) -> ToqueNaVista {
        ToqueNaVista::Abertura { id, campo: None }
    }

    fn no_campo(id: Id<Abertura>, campo: Campo) -> ToqueNaVista {
        ToqueNaVista::Abertura {
            id,
            campo: Some(campo),
        }
    }

    fn indice(p: &PainelDaAbertura, campo: Campo) -> usize {
        p.linhas
            .iter()
            .position(|l| l.campo == campo)
            .expect("linha do campo")
    }

    fn texto(p: &PainelDaAbertura, campo: Campo) -> String {
        p.linhas[indice(p, campo)].valor.texto().to_owned()
    }

    fn escolhe(p: &mut PainelDaAbertura, campo: Campo) {
        let i = indice(p, campo);
        p.escolher(i);
    }

    fn digita(p: &mut PainelDaAbertura, s: &str) {
        for c in s.chars() {
            let tecla = match c {
                ',' => TeclaDoValor::Virgula,
                d => TeclaDoValor::Digito(d.to_digit(10).expect("dígito") as u8),
            };
            p.tecla(tecla);
        }
    }

    /// Com a largura digitada, tocar na altura leva o foco a ela e a largura digitada continua.
    #[test]
    fn escolher_campo_mantem_a_largura_digitada() {
        let (face, id) = exemplo();
        let mut p = painel(corpo(id), &face, FIRME);
        escolhe(&mut p, Campo::Largura);
        digita(&mut p, "900");
        p.escolher_campo(Campo::Altura);
        assert_eq!(texto(&p, Campo::Largura), "900");
        assert!(p.linhas[indice(&p, Campo::Largura)].digitado);
        assert_eq!(p.ativo, indice(&p, Campo::Altura));
    }

    /// Uma linha que a abertura não tem (a porta não tem peitoril) não muda o foco nem a digitação.
    #[test]
    fn escolher_campo_sem_linha_nao_faz_nada() {
        let (face, id) = exemplo();
        let mut p = painel(corpo(id), &face, FIRME);
        escolhe(&mut p, Campo::Largura);
        digita(&mut p, "900");
        let antes = p.clone();
        p.escolher_campo(Campo::Peitoril);
        assert_eq!(p, antes);
    }

    fn pedido_aplicar(p: &PainelDaAbertura) -> (MudancaDaAbertura, ModoDaMudanca) {
        match p.pedido() {
            Ok(Pedido::Aplicar { mudanca, modo }) => (mudanca, modo),
            outro => panic!("pedido de aplicar esperado, veio {outro:?}"),
        }
    }

    fn cota(qual: QualCota) -> CotaDaFace {
        CotaDaFace {
            qual,
            de: PontoPlanta::novo(0.0, 0.0),
            ate: PontoPlanta::novo(0.0, 0.0),
            valor: 0.0,
            estimada: false,
            faixa: 0,
            eixo: false,
        }
    }

    fn na_vista(indice: usize, x: f64) -> CotaNaVista {
        CotaNaVista {
            indice,
            linha: (Ponto { x, y: 100.0 }, Ponto { x, y: 100.0 }),
            tracos: [
                (Ponto { x, y: 100.0 }, Ponto { x, y: 100.0 }),
                (Ponto { x, y: 100.0 }, Ponto { x, y: 100.0 }),
            ],
            texto: Ponto { x, y: 100.0 },
            angulo: 0.0,
            valor: String::new(),
            chamada: None,
        }
    }

    fn tela() -> Tela {
        Tela {
            largura: 1000.0,
            altura: 800.0,
        }
    }

    // ----- toque na vista -------------------------------------------------------------------

    #[test]
    fn cada_tipo_de_cota_vira_o_seu_toque() {
        let a: Id<Abertura> = Id::novo();
        let b: Id<Abertura> = Id::novo();
        let qualidades = [
            QualCota::Largura,
            QualCota::PeDireito,
            QualCota::LarguraDaAbertura(a),
            QualCota::AlturaDaAbertura(a),
            QualCota::Peitoril(a),
            QualCota::Trecho {
                antes: None,
                depois: Some(a),
            },
            QualCota::Trecho {
                antes: Some(a),
                depois: None,
            },
            QualCota::Trecho {
                antes: Some(a),
                depois: Some(b),
            },
            QualCota::Trecho {
                antes: None,
                depois: None,
            },
        ];
        let esperados = [
            ToqueNaVista::Largura,
            ToqueNaVista::PeDireito,
            no_campo(a, Campo::Largura),
            no_campo(a, Campo::Altura),
            no_campo(a, Campo::Peitoril),
            no_campo(a, Campo::CantoEsquerdo),
            no_campo(a, Campo::CantoDireito),
            ToqueNaVista::EntreAberturas,
            ToqueNaVista::Largura,
        ];
        let cotas: Vec<CotaDaFace> = qualidades.iter().map(|q| cota(*q)).collect();
        let n = cotas.len();
        // A lista da vista vem ao contrário: o toque tem de seguir `indice`, não a posição.
        let vista: Vec<CotaNaVista> = (0..n)
            .map(|k| na_vista(n - 1 - k, 50.0 + 100.0 * (n - 1 - k) as f64))
            .collect();
        let face = face_com(4000.0, 2700.0, Vec::new());
        let camera = Camera {
            centro: PontoPlanta::novo(2000.0, 1350.0),
            px_por_mm: 1.0,
        };
        for (i, esperado) in esperados.iter().enumerate() {
            let toque = Ponto {
                x: 50.0 + 100.0 * i as f64,
                y: 100.0,
            };
            assert_eq!(
                toque_na_vista(&face, &cotas, &vista, camera, tela(), toque),
                Some(*esperado),
                "cota {i}"
            );
        }
    }

    #[test]
    fn toque_no_corpo_da_abertura() {
        let (face, id) = exemplo();
        let camera = Camera {
            centro: PontoPlanta::novo(2000.0, 1350.0),
            px_por_mm: 1.0,
        };
        let tela = Tela {
            largura: 4000.0,
            altura: 2700.0,
        };
        // (900, 1050) em mm: dentro da porta. Em px: x = 2000 + (900 - 2000); y = 1350 - (1050 - 1350).
        let toque = Ponto {
            x: 900.0,
            y: 1650.0,
        };
        assert_eq!(
            toque_na_vista(&face, &[], &[], camera, tela, toque),
            Some(corpo(id))
        );
    }

    #[test]
    fn porta_estreita_pega_toque_a_20_px_da_borda() {
        // 20 mm a 0,1 px/mm: 2 px de largura. O corpo cresce 21 px de cada lado até 44 px.
        let porta = ab(1990.0, 20.0, 2100.0, 0.0, TipoAbertura::Porta);
        let id = porta.id;
        let face = aresta_com(4000.0, 2700.0, vec![porta]);
        let camera = Camera {
            centro: PontoPlanta::novo(2000.0, 1050.0),
            px_por_mm: 0.1,
        };
        let tela = Tela {
            largura: 800.0,
            altura: 600.0,
        };
        let a_20_px = Ponto { x: 379.0, y: 300.0 };
        let a_23_px = Ponto { x: 376.0, y: 300.0 };
        assert_eq!(
            toque_na_vista(&face, &[], &[], camera, tela, a_20_px),
            Some(corpo(id))
        );
        assert_eq!(toque_na_vista(&face, &[], &[], camera, tela, a_23_px), None);
    }

    #[test]
    fn sobreposta_ganha_a_de_menor_area_e_empate_a_primeira() {
        let janela = ab(500.0, 2000.0, 2000.0, 0.0, TipoAbertura::Janela);
        let porta = ab(1000.0, 400.0, 2100.0, 0.0, TipoAbertura::Porta);
        let (id_porta, id_janela) = (porta.id, janela.id);
        let face = aresta_com(4000.0, 2700.0, vec![janela, porta]);
        let camera = Camera {
            centro: PontoPlanta::novo(2000.0, 1000.0),
            px_por_mm: 1.0,
        };
        let tela = Tela {
            largura: 4000.0,
            altura: 2000.0,
        };
        // (1200, 500) em mm: na janela e na porta.
        let toque = Ponto {
            x: 1200.0,
            y: 1500.0,
        };
        assert_eq!(
            toque_na_vista(&face, &[], &[], camera, tela, toque),
            Some(corpo(id_porta))
        );
        assert_ne!(
            toque_na_vista(&face, &[], &[], camera, tela, toque),
            Some(corpo(id_janela))
        );

        // Duas do mesmo tamanho: a primeira da lista.
        let p1 = ab(1000.0, 400.0, 2100.0, 0.0, TipoAbertura::Porta);
        let p2 = ab(1000.0, 400.0, 2100.0, 0.0, TipoAbertura::Porta);
        let primeira = p1.id;
        let face = aresta_com(4000.0, 2700.0, vec![p1, p2]);
        assert_eq!(
            toque_na_vista(&face, &[], &[], camera, tela, toque),
            Some(corpo(primeira))
        );
    }

    #[test]
    fn toque_no_vazio_nao_acerta_nada() {
        let (face, _) = exemplo();
        let camera = Camera {
            centro: PontoPlanta::novo(2000.0, 1350.0),
            px_por_mm: 1.0,
        };
        let tela = Tela {
            largura: 4000.0,
            altura: 2700.0,
        };
        assert_eq!(
            toque_na_vista(&face, &[], &[], camera, tela, Ponto { x: 10.0, y: 10.0 }),
            None
        );
    }

    #[test]
    fn abertura_com_medida_invalida_nao_recebe_toque() {
        let ruim = ab(500.0, 0.0, 2100.0, 0.0, TipoAbertura::Porta);
        let face = aresta_com(4000.0, 2700.0, vec![ruim]);
        let camera = Camera {
            centro: PontoPlanta::novo(2000.0, 1350.0),
            px_por_mm: 1.0,
        };
        let tela = Tela {
            largura: 4000.0,
            altura: 2700.0,
        };
        // Sem a abertura válida, este toque (no meio da parede) não acerta nada.
        let toque = Ponto {
            x: 900.0,
            y: 1650.0,
        };
        assert_eq!(toque_na_vista(&face, &[], &[], camera, tela, toque), None);
    }

    // ----- abrir ----------------------------------------------------------------------------

    #[test]
    fn largura_e_entre_aberturas_so_explicam() {
        let (face, _) = exemplo();
        assert_eq!(
            abrir(ToqueNaVista::Largura, &face, FIRME),
            Some(PainelDaVista::Explicacao {
                titulo: "Largura da parede",
                texto: "A largura da parede se corrige na planta.",
                ir_para_a_planta: true,
            })
        );
        assert_eq!(
            abrir(ToqueNaVista::EntreAberturas, &face, FIRME),
            Some(PainelDaVista::Explicacao {
                titulo: "Entre aberturas",
                texto: "Medida calculada. Mude a distância ou a largura de uma das aberturas.",
                ir_para_a_planta: false,
            })
        );
    }

    #[test]
    fn pe_direito_sem_comodo_explica_pela_face() {
        let solta = face_com(4000.0, 2700.0, Vec::new());
        assert_eq!(
            abrir(ToqueNaVista::PeDireito, &solta, FIRME),
            Some(PainelDaVista::Explicacao {
                titulo: "Pé-direito",
                texto: "Parede solta não tem pé-direito de cômodo.",
                ir_para_a_planta: false,
            })
        );
        let aresta = aresta_sem_comodo(4000.0, 2700.0, Vec::new());
        assert_eq!(
            abrir(ToqueNaVista::PeDireito, &aresta, FIRME),
            Some(PainelDaVista::Explicacao {
                titulo: "Pé-direito",
                texto: "Este espaço não é um cômodo. O pé-direito se define no cômodo.",
                ir_para_a_planta: false,
            })
        );
    }

    #[test]
    fn abre_pelo_corpo_com_as_quatro_linhas() {
        let (face, id) = exemplo();
        let p = painel(corpo(id), &face, FIRME);
        assert_eq!(p.titulo(), "Porta");
        let campos: Vec<Campo> = p.linhas.iter().map(|l| l.campo).collect();
        assert_eq!(
            campos,
            vec![
                Campo::CantoEsquerdo,
                Campo::CantoDireito,
                Campo::Largura,
                Campo::Altura
            ]
        );
        assert_eq!(texto(&p, Campo::CantoEsquerdo), "500");
        assert_eq!(texto(&p, Campo::CantoDireito), "2700");
        assert_eq!(texto(&p, Campo::Largura), "800");
        assert_eq!(texto(&p, Campo::Altura), "2100");
        assert_eq!(p.ativo, 0);
        assert!(p.linhas.iter().all(|l| !l.tocado && !l.digitado));
        assert_eq!(p.pedido(), Ok(Pedido::Nada));
    }

    #[test]
    fn toque_no_campo_abre_com_ele_ativo_e_tocado() {
        let (face, id) = exemplo();
        let p = painel(no_campo(id, Campo::Largura), &face, FIRME);
        assert_eq!(p.ativo, indice(&p, Campo::Largura));
        assert!(p.linhas[p.ativo].tocado);
        assert_eq!(p.canto, Canto::Esquerdo);
        assert!(!p.linhas[indice(&p, Campo::CantoEsquerdo)].tocado);
    }

    #[test]
    fn vao_e_janela_tem_peitoril_so_quando_deve() {
        let vao = ab(500.0, 800.0, 2100.0, 0.0, TipoAbertura::Vao);
        let id_vao = vao.id;
        let janela = ab(500.0, 800.0, 1000.0, 0.0, TipoAbertura::Janela);
        let id_janela = janela.id;
        let porta_com_peitoril = ab(500.0, 800.0, 2100.0, 900.0, TipoAbertura::Porta);
        let id_porta = porta_com_peitoril.id;
        let face = aresta_com(4000.0, 2700.0, vec![vao, janela, porta_com_peitoril]);

        let p = painel(corpo(id_vao), &face, FIRME);
        assert_eq!(p.titulo(), "Vão");
        assert!(p.linhas.iter().all(|l| l.campo != Campo::Peitoril));
        let p = painel(corpo(id_janela), &face, FIRME);
        assert_eq!(p.titulo(), "Janela");
        assert!(p.linhas.iter().any(|l| l.campo == Campo::Peitoril));
        assert_eq!(texto(&p, Campo::Peitoril), "0");
        let p = painel(corpo(id_porta), &face, FIRME);
        assert!(p.linhas.iter().any(|l| l.campo == Campo::Peitoril));
    }

    #[test]
    fn nomes_e_titulos() {
        assert_eq!(
            PainelDaAbertura::nome(Campo::CantoEsquerdo),
            "Do canto esquerdo"
        );
        assert_eq!(
            PainelDaAbertura::nome(Campo::CantoDireito),
            "Do canto direito"
        );
        assert_eq!(PainelDaAbertura::nome(Campo::Largura), "Largura");
        assert_eq!(PainelDaAbertura::nome(Campo::Altura), "Altura");
        assert_eq!(PainelDaAbertura::nome(Campo::Peitoril), "Peitoril");
        let (face, id) = exemplo();
        assert_eq!(painel(corpo(id), &face, FIRME).titulo(), "Porta");
        let janela = ab(500.0, 800.0, 1000.0, 0.0, TipoAbertura::Janela);
        let id = janela.id;
        let face = aresta_com(4000.0, 2700.0, vec![janela]);
        assert_eq!(painel(corpo(id), &face, FIRME).titulo(), "Janela");
    }

    #[test]
    fn abertura_fora_da_face_nao_abre() {
        let (face, _) = exemplo();
        assert_eq!(abrir(corpo(Id::novo()), &face, FIRME), None);
    }

    // ----- distâncias e larguras --------------------------------------------------------------

    #[test]
    fn digitar_no_direito_recalcula_o_esquerdo() {
        let (face, id) = exemplo();
        let mut p = painel(no_campo(id, Campo::CantoDireito), &face, FIRME);
        digita(&mut p, "1000");
        assert_eq!(texto(&p, Campo::CantoEsquerdo), "2200");
        assert!(!p.linhas[indice(&p, Campo::CantoEsquerdo)].digitado);
        assert_eq!(p.canto, Canto::Direito);
        assert_eq!(
            p.pedido(),
            Ok(Pedido::Aplicar {
                mudanca: MudancaDaAbertura {
                    distancia: Some(1000.0),
                    ..Default::default()
                },
                modo: ModoDaMudanca {
                    canto: Canto::Direito,
                    manter_marcas: false,
                },
            })
        );
    }

    #[test]
    fn largura_depois_da_distancia_mantem_o_canto_direito() {
        let (face, id) = exemplo();
        let mut p = painel(no_campo(id, Campo::CantoDireito), &face, FIRME);
        digita(&mut p, "1000");
        escolhe(&mut p, Campo::Largura);
        digita(&mut p, "900");
        assert_eq!(texto(&p, Campo::CantoEsquerdo), "2100");
        assert_eq!(
            p.pedido(),
            Ok(Pedido::Aplicar {
                mudanca: MudancaDaAbertura {
                    distancia: Some(1000.0),
                    largura: Some(900.0),
                    ..Default::default()
                },
                modo: ModoDaMudanca {
                    canto: Canto::Direito,
                    manter_marcas: false,
                },
            })
        );
    }

    #[test]
    fn so_a_largura_pelo_corpo_mede_pelo_esquerdo() {
        let (face, id) = exemplo();
        let mut p = painel(corpo(id), &face, FIRME);
        escolhe(&mut p, Campo::Largura);
        digita(&mut p, "900");
        assert_eq!(texto(&p, Campo::CantoDireito), "2600");
        assert_eq!(
            p.pedido(),
            Ok(Pedido::Aplicar {
                mudanca: MudancaDaAbertura {
                    largura: Some(900.0),
                    ..Default::default()
                },
                modo: ModoDaMudanca {
                    canto: Canto::Esquerdo,
                    manter_marcas: false,
                },
            })
        );
    }

    #[test]
    fn tocou_no_direito_e_digitou_a_largura() {
        let (face, id) = exemplo();
        let mut p = painel(corpo(id), &face, FIRME);
        escolhe(&mut p, Campo::CantoDireito);
        assert_eq!(p.canto, Canto::Direito);
        escolhe(&mut p, Campo::Largura);
        digita(&mut p, "900");
        assert_eq!(texto(&p, Campo::CantoEsquerdo), "400");
        assert_eq!(
            p.pedido(),
            Ok(Pedido::Aplicar {
                mudanca: MudancaDaAbertura {
                    distancia: Some(2700.0),
                    largura: Some(900.0),
                    ..Default::default()
                },
                modo: ModoDaMudanca {
                    canto: Canto::Direito,
                    manter_marcas: false,
                },
            })
        );
    }

    #[test]
    fn digitou_no_esquerdo_e_so_tocou_no_direito_canto_fica() {
        let (face, id) = exemplo();
        let mut p = painel(corpo(id), &face, FIRME);
        escolhe(&mut p, Campo::CantoEsquerdo);
        digita(&mut p, "600");
        assert_eq!(p.canto, Canto::Esquerdo);
        escolhe(&mut p, Campo::CantoDireito);
        assert_eq!(p.canto, Canto::Esquerdo);
        assert_eq!(texto(&p, Campo::CantoDireito), "2600");
    }

    #[test]
    fn distancia_fora_da_parede_sai_assim_mesmo() {
        let (face, id) = exemplo();
        let mut p = painel(corpo(id), &face, FIRME);
        escolhe(&mut p, Campo::CantoEsquerdo);
        digita(&mut p, "5000");
        assert_eq!(texto(&p, Campo::CantoDireito), "");
        assert!(p.cinza(indice(&p, Campo::CantoDireito)));
        assert_eq!(
            p.pedido(),
            Ok(Pedido::Aplicar {
                mudanca: MudancaDaAbertura {
                    distancia: Some(5000.0),
                    ..Default::default()
                },
                modo: ModoDaMudanca {
                    canto: Canto::Esquerdo,
                    manter_marcas: false,
                },
            })
        );
    }

    #[test]
    fn digitado_sem_valor_pede_o_campo() {
        let (face, id) = exemplo();
        let mut p = painel(corpo(id), &face, FIRME);
        escolhe(&mut p, Campo::Altura);
        p.tecla(TeclaDoValor::Digito(3));
        p.tecla(TeclaDoValor::Apagar);
        assert_eq!(p.pedido(), Err("Digite a altura.".to_owned()));
    }

    #[test]
    fn distancia_que_nao_e_do_canto_nao_conta_no_erro() {
        let (face, id) = exemplo();
        let mut p = painel(corpo(id), &face, FIRME);
        escolhe(&mut p, Campo::CantoDireito);
        assert_eq!(p.canto, Canto::Direito);
        // Linha do esquerdo digitada e vazia, mas o canto é o direito: não é a que conta.
        let i = indice(&p, Campo::CantoEsquerdo);
        p.linhas[i].digitado = true;
        p.linhas[i].valor.tecla(TeclaDoValor::Limpar);
        assert!(p.pedido().is_ok());
        // Já o canto (direito) digitado e vazio conta.
        let j = indice(&p, Campo::CantoDireito);
        p.linhas[j].digitado = true;
        p.linhas[j].valor.tecla(TeclaDoValor::Limpar);
        assert_eq!(p.pedido(), Err("Digite a distância.".to_owned()));
    }

    #[test]
    fn valor_exato_com_virgula_nao_vai_sem_digitar() {
        let porta = ab(500.03, 800.0, 2100.0, 0.0, TipoAbertura::Porta);
        let id = porta.id;
        let face = aresta_com(4000.0, 2700.0, vec![porta]);
        let mut p = painel(corpo(id), &face, FIRME);
        assert_eq!(texto(&p, Campo::CantoEsquerdo), "500");
        escolhe(&mut p, Campo::CantoEsquerdo);
        assert_eq!(p.pedido(), Ok(Pedido::Nada));
        // Digitado "500,03": a 0,05 mm do exato, conta como não mudado (mas continua tocado).
        digita(&mut p, "500,03");
        assert_eq!(p.pedido(), Ok(Pedido::Nada));
        assert!(p.linhas[indice(&p, Campo::CantoEsquerdo)].tocado);
    }

    #[test]
    fn valor_negativo_da_obra_abre_vazio() {
        // Distância maior que a face: o canto direito dá negativo e a tela mostra vazio.
        let porta = ab(3500.0, 800.0, 2100.0, 0.0, TipoAbertura::Porta);
        let id = porta.id;
        let face = aresta_com(4000.0, 2700.0, vec![porta]);
        let p = painel(corpo(id), &face, FIRME);
        assert_eq!(texto(&p, Campo::CantoDireito), "");
        assert!(p.cinza(indice(&p, Campo::CantoDireito)));
    }

    #[test]
    fn cinza_sem_marca_so_no_vazio() {
        let (face, id) = exemplo();
        let mut p = painel(corpo(id), &face, FIRME);
        assert!((0..p.linhas.len()).all(|i| !p.cinza(i)));
        escolhe(&mut p, Campo::CantoEsquerdo);
        digita(&mut p, "5000");
        assert!(p.cinza(indice(&p, Campo::CantoDireito)));
    }

    // ----- largura estimada e solta -----------------------------------------------------------

    #[test]
    fn canto_direito_bloqueado_nao_aceita_digito() {
        let (face, id) = exemplo();
        let mut p = painel(no_campo(id, Campo::CantoDireito), &face, ESTIMADA);
        assert!(p.direito_bloqueado);
        assert!(p.bloqueado());
        assert_eq!(p.canto, Canto::Esquerdo);
        assert!(!p.linhas[indice(&p, Campo::CantoDireito)].tocado);
        let antes = texto(&p, Campo::CantoDireito);
        p.tecla(TeclaDoValor::Digito(5));
        assert_eq!(texto(&p, Campo::CantoDireito), antes);
        assert!(!p.linhas[indice(&p, Campo::CantoDireito)].digitado);
        assert!(p.cinza(indice(&p, Campo::CantoDireito)));
        assert_eq!(p.pedido(), Ok(Pedido::Nada));
    }

    #[test]
    fn parede_solta_nao_tem_canto_direito() {
        let porta = ab(500.0, 800.0, 2100.0, 0.0, TipoAbertura::Porta);
        let id = porta.id;
        let face = face_com(4000.0, 2700.0, vec![porta]);
        let p = painel(no_campo(id, Campo::CantoDireito), &face, ESTIMADA);
        assert_eq!(p.partir_da_esquerda, Some(PARTIR_DA_ESQUERDA));
        assert!(!p.direito_bloqueado);
        assert!(p.linhas.iter().all(|l| l.campo != Campo::CantoDireito));
        // O trecho direito abre a última abertura no campo do canto esquerdo.
        assert_eq!(p.linhas[p.ativo].campo, Campo::CantoEsquerdo);
        assert!(p.linhas[p.ativo].tocado);
        assert_eq!(p.canto, Canto::Esquerdo);
        // Digitar a largura não mexe em canto direito (não existe).
        let mut p = p;
        escolhe(&mut p, Campo::Largura);
        digita(&mut p, "900");
        assert_eq!(texto(&p, Campo::CantoEsquerdo), "500");
    }

    // ----- marcas "A DEFINIR" -----------------------------------------------------------------

    #[test]
    fn cinza_segue_as_marcas() {
        let (face, id) = exemplo_marcado();
        let mut p = painel(corpo(id), &face, FIRME);
        assert!(p.com_marca);
        assert!(p.cinza(indice(&p, Campo::CantoEsquerdo)));
        assert!(p.cinza(indice(&p, Campo::Largura)));
        assert!(p.cinza(indice(&p, Campo::Altura)));
        escolhe(&mut p, Campo::Largura);
        assert!(!p.cinza(indice(&p, Campo::Largura)));
        // Uma distância tocada tira o cinza das duas.
        escolhe(&mut p, Campo::CantoDireito);
        assert!(!p.cinza(indice(&p, Campo::CantoEsquerdo)));
        assert!(!p.cinza(indice(&p, Campo::CantoDireito)));
    }

    #[test]
    fn com_marca_sem_nada_tocado_faltam_medidas() {
        let (face, id) = exemplo_marcado();
        let p = painel(corpo(id), &face, FIRME);
        assert_eq!(p.falta(), vec!["distância", "largura", "altura"]);
        assert_eq!(p.pedido(), Ok(Pedido::Faltam));
    }

    #[test]
    fn com_marca_tocou_altura_e_largura_e_digitou_altura() {
        let (face, id) = exemplo_marcado();
        let mut p = painel(corpo(id), &face, FIRME);
        escolhe(&mut p, Campo::Largura);
        escolhe(&mut p, Campo::Altura);
        digita(&mut p, "2110");
        assert_eq!(
            p.pedido(),
            Ok(Pedido::Aplicar {
                mudanca: MudancaDaAbertura {
                    altura: Some(2110.0),
                    ..Default::default()
                },
                modo: ModoDaMudanca {
                    canto: Canto::Esquerdo,
                    manter_marcas: true,
                },
            })
        );
        // Depois de aplicar, a marca fica: a face lida ainda tem a altura "a definir".
        let mut depois = face.clone();
        depois.aberturas[0].altura = 2110.0;
        assert!(!p.depois_de_aplicar(&depois));
        assert!(p.aplicada);
        assert_eq!(p.erro, None);
        assert_eq!(
            p.aviso.as_deref(),
            Some("Toque em cada medida para confirmar. Falta: distância.")
        );
        assert_eq!(texto(&p, Campo::Altura), "2110");
        assert!(!p.linhas[indice(&p, Campo::Altura)].digitado);
        // Campo já tocado sai do cinza.
        assert!(!p.cinza(indice(&p, Campo::Altura)));
    }

    #[test]
    fn com_marca_tudo_tocado_e_nada_digitado_tira_as_marcas() {
        let janela = ab(600.0, 1200.0, 2100.0, 0.0, TipoAbertura::Janela);
        let id = janela.id;
        let mut janela = janela;
        janela.altura_a_definir = true;
        janela.peitoril_a_definir = true;
        let face = aresta_com(4000.0, 2700.0, vec![janela]);
        let mut p = painel(corpo(id), &face, FIRME);
        for campo in [
            Campo::CantoEsquerdo,
            Campo::Largura,
            Campo::Altura,
            Campo::Peitoril,
        ] {
            escolhe(&mut p, campo);
        }
        assert_eq!(p.falta(), Vec::<&str>::new());
        let (mudanca, modo) = pedido_aplicar(&p);
        assert_eq!(
            mudanca,
            MudancaDaAbertura {
                altura: Some(2100.0),
                peitoril: Some(0.0),
                ..Default::default()
            }
        );
        assert_eq!(
            modo,
            ModoDaMudanca {
                canto: Canto::Esquerdo,
                manter_marcas: false,
            }
        );
    }

    #[test]
    fn com_marca_nada_falta_pede_altura_e_peitoril_da_porta_sem_linha() {
        // A porta não tem linha de peitoril, mas o pedido leva o peitoril exato mesmo assim.
        let mut porta = ab(500.0, 800.0, 2100.0, 0.0, TipoAbertura::Porta);
        porta.altura_a_definir = true;
        let id = porta.id;
        let face = aresta_com(4000.0, 2700.0, vec![porta]);
        let mut p = painel(corpo(id), &face, FIRME);
        for campo in [Campo::CantoEsquerdo, Campo::Largura, Campo::Altura] {
            escolhe(&mut p, campo);
        }
        let (mudanca, _) = pedido_aplicar(&p);
        assert_eq!(mudanca.altura, Some(2100.0));
        assert_eq!(mudanca.peitoril, Some(0.0));
    }

    #[test]
    fn depois_de_aplicar_fecha_quando_a_marca_sai() {
        let (face, id) = exemplo_marcado();
        let mut p = painel(corpo(id), &face, FIRME);
        let mut sem_marca = face.clone();
        sem_marca.aberturas[0].altura_a_definir = false;
        sem_marca.aberturas[0].peitoril_a_definir = false;
        assert!(p.depois_de_aplicar(&sem_marca));
        // Sumiu da face: também fecha.
        let vazia = aresta_com(4000.0, 2700.0, Vec::new());
        assert!(p.depois_de_aplicar(&vazia));
        // Sem marca desde o começo: fecha.
        let (face, id) = exemplo();
        let mut p = painel(corpo(id), &face, FIRME);
        assert!(p.depois_de_aplicar(&face));
    }

    #[test]
    fn depois_de_aplicar_relê_os_valores_e_zera_digitado() {
        let (face, id) = exemplo_marcado();
        let mut p = painel(corpo(id), &face, FIRME);
        escolhe(&mut p, Campo::Altura);
        digita(&mut p, "2110");
        let mut depois = face.clone();
        depois.aberturas[0].altura = 2110.0;
        assert!(!p.depois_de_aplicar(&depois));
        let linha = &p.linhas[indice(&p, Campo::Altura)];
        assert_eq!(linha.valor.texto(), "2110");
        assert!(!linha.digitado);
        assert!(linha.tocado);
    }

    // ----- ponta a ponta com projeto de verdade ---------------------------------------------

    /// Sala de 4000 x 3000 (interior) com quatro paredes e o cômodo detectado.
    fn sala_com_nivel() -> (Projeto, Id<Nivel>, Vec<Id<Parede>>) {
        let p = PontoPlanta::novo;
        let trechos = [
            (p(-75.0, -75.0), p(4075.0, -75.0)),
            (p(4075.0, -75.0), p(4075.0, 3075.0)),
            (p(4075.0, 3075.0), p(-75.0, 3075.0)),
            (p(-75.0, 3075.0), p(-75.0, -75.0)),
        ];
        let mut projeto = Projeto::novo("teste");
        let nivel = Id::novo();
        let ambiente = Id::novo();
        let mut paredes = Vec::new();
        projeto
            .transacao("montar", |tx| {
                tx.inserir_com_id(
                    nivel,
                    Nivel {
                        nome: "Térreo".into(),
                        elevacao: 0.0,
                        pe_direito: 2700.0,
                        ordem: 0,
                        etiquetas: vec![],
                    },
                )?;
                tx.inserir_com_id(
                    ambiente,
                    Ambiente {
                        nome: "Ambiente".into(),
                        pe_direito: 2700.0,
                        ordem: 0,
                        nivel: Some(nivel),
                        etiquetas: vec![],
                        codigo: 0,
                    },
                )?;
                for (inicio, fim) in trechos {
                    paredes.push(tx.inserir(Parede {
                        ambiente,
                        nivel: None,
                        inicio,
                        fim,
                        espessura: 150.0,
                        altura: 2700.0,
                        lado_referencia: LadoReferencia::Centro,
                        fase: Fase::Existente,
                        etiquetas: vec![],
                        material_face_esquerda: None,
                        material_face_direita: None,
                    }));
                }
                Ok(())
            })
            .expect("paredes de teste");
        let contornos = projeto.detectar_contornos_de_ambiente(ambiente);
        projeto
            .transacao("comodos", |tx| {
                for contorno in &contornos {
                    tx.inserir(Comodo {
                        nome: "Sala".to_owned(),
                        nivel,
                        ambiente: Some(ambiente),
                        contorno: contorno.clone(),
                        pe_direito: Some(2700.0),
                        etiquetas: vec![],
                        medidas_travadas: vec![],
                    });
                }
                Ok(())
            })
            .expect("cômodos de teste");
        (projeto, nivel, paredes)
    }

    #[test]
    fn ponta_a_ponta_com_porta_marcada_no_projeto() {
        let (mut projeto, nivel, paredes) = sala_com_nivel();
        let parede = paredes[0];
        let toque = PontoPlanta::novo(2000.0, 1500.0);
        let alvo = face_no_toque(&projeto, nivel, parede, toque).expect("alvo da face");
        let sem_porta = face(&projeto, nivel, &alvo).expect("face");
        let posicao = sem_porta
            .paredes
            .iter()
            .find(|w| w.parede == parede)
            .expect("parede na face")
            .posicao_da_abertura(500.0, 800.0);
        projeto
            .transacao("porta marcada", |tx| {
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
                Ok(tx.inserir(Abertura {
                    parede,
                    tipo: TipoAbertura::Porta,
                    posicao,
                    largura: 800.0,
                    altura: 2100.0,
                    peitoril: 0.0,
                    sentido: None,
                    detalhe: None,
                    fase: Fase::Existente,
                    etiquetas: vec![altura, peitoril],
                }))
            })
            .expect("porta de teste");

        let f = face(&projeto, nivel, &alvo).expect("face com a porta");
        let id = f.aberturas[0].id;
        assert!((f.aberturas[0].distancia - 500.0).abs() < 1e-6);
        assert!(f.aberturas[0].altura_a_definir && f.aberturas[0].peitoril_a_definir);

        let est = estimados(&projeto, nivel, &f);
        let mut painel = painel(corpo(id), &f, est);
        assert!(painel.com_marca);
        for i in 0..painel.linhas.len() {
            painel.escolher(i);
        }
        let (mudanca, modo) = pedido_aplicar(&painel);
        assert!(!modo.manter_marcas);
        definir_abertura_com(&mut projeto, nivel, &alvo, id, &mudanca, modo)
            .expect("a mudança cabe");

        let depois = face(&projeto, nivel, &alvo).expect("face depois de aplicar");
        assert!(painel.depois_de_aplicar(&depois));
        let ab = depois
            .aberturas
            .iter()
            .find(|a| a.id == id)
            .expect("a abertura continua");
        assert!(!ab.altura_a_definir && !ab.peitoril_a_definir);
    }

    // ----- pé-direito -------------------------------------------------------------------------

    fn face_de_paredes(paredes: Vec<ParedeDaFace>) -> Face {
        Face {
            comodo: Some(Id::novo()),
            paredes,
            ..aresta_com(4000.0, 2600.0, Vec::new())
        }
    }

    fn parede_de(parede: Id<Parede>, altura: f64) -> ParedeDaFace {
        ParedeDaFace {
            parede,
            x0: 0.0,
            x1: 1000.0,
            altura,
            comprimento: 1000.0,
            origem: 0.0,
            crescente: true,
            referencia: true,
        }
    }

    fn pe_direito(face: &Face, estimados: Estimados) -> PainelDoPeDireito {
        match abrir(ToqueNaVista::PeDireito, face, estimados) {
            Some(PainelDaVista::PeDireito(p)) => p,
            outro => panic!("painel do pé-direito esperado, veio {outro:?}"),
        }
    }

    fn digita_pe(p: &mut PainelDoPeDireito, s: &str) {
        for c in s.chars() {
            let tecla = match c {
                ',' => TeclaDoValor::Virgula,
                d => TeclaDoValor::Digito(d.to_digit(10).expect("dígito") as u8),
            };
            p.tecla(tecla);
        }
    }

    #[test]
    fn pe_direito_abre_com_o_valor_da_face() {
        let face = face_de_paredes(Vec::new());
        let p = pe_direito(&face, ESTIMADA);
        assert_eq!(p.valor.texto(), "2600");
        assert!(p.estimado);
        assert!(!p.digitado);
        assert_eq!(p.erro, None);
    }

    #[test]
    fn pe_direito_pedido_conforme_digitado_e_estimado() {
        let face = face_de_paredes(Vec::new());
        // Estimado, sem digitar: manda o exato.
        assert_eq!(pe_direito(&face, ESTIMADA).pedido(), Ok(Some(2600.0)));
        // Firme, sem digitar: nada a fazer.
        assert_eq!(pe_direito(&face, FIRME).pedido(), Ok(None));
        // Digitado diferente do exato: manda o digitado.
        let mut p = pe_direito(&face, FIRME);
        digita_pe(&mut p, "2500");
        assert_eq!(p.pedido(), Ok(Some(2500.0)));
        // Digitado igual ao exato, firme: nada; estimado: manda o exato.
        let mut p = pe_direito(&face, FIRME);
        digita_pe(&mut p, "2600");
        assert_eq!(p.pedido(), Ok(None));
        let mut p = pe_direito(&face, ESTIMADA);
        digita_pe(&mut p, "2600");
        assert_eq!(p.pedido(), Ok(Some(2600.0)));
    }

    #[test]
    fn pe_direito_digitado_sem_valor_recusa() {
        let face = face_de_paredes(Vec::new());
        let mut p = pe_direito(&face, FIRME);
        p.tecla(TeclaDoValor::Digito(2));
        p.tecla(TeclaDoValor::Apagar);
        assert_eq!(p.pedido(), Err("Digite o pé-direito.".to_owned()));
    }

    fn pe_direito_feito(ajustadas: usize, mantidas: usize) -> PeDireitoFeito {
        PeDireitoFeito {
            ajustadas,
            mantidas,
        }
    }

    #[test]
    fn frase_do_pe_direito_com_zero_um_e_dois() {
        let p1: Id<Parede> = Id::novo();
        let face = face_de_paredes(vec![parede_de(p1, 2600.0)]);
        assert_eq!(
            frase_do_pe_direito(&face, &face, 2600.0, pe_direito_feito(0, 0)),
            "Pé-direito do cômodo: 2600 mm."
        );
        assert_eq!(
            frase_do_pe_direito(&face, &face, 2600.0, pe_direito_feito(1, 0)),
            "Pé-direito do cômodo: 2600 mm. 1 parede acompanhou."
        );
        assert_eq!(
            frase_do_pe_direito(&face, &face, 2600.0, pe_direito_feito(4, 0)),
            "Pé-direito do cômodo: 2600 mm. 4 paredes acompanharam."
        );
        assert_eq!(
            frase_do_pe_direito(&face, &face, 2600.0, pe_direito_feito(0, 1)),
            "Pé-direito do cômodo: 2600 mm. 1 parede tem outra altura e ficou como estava."
        );
        assert_eq!(
            frase_do_pe_direito(&face, &face, 2600.0, pe_direito_feito(0, 2)),
            "Pé-direito do cômodo: 2600 mm. 2 paredes têm outra altura e ficaram como estavam."
        );
    }

    #[test]
    fn frase_do_pe_direito_com_a_parede_da_vista_de_fora() {
        let p1: Id<Parede> = Id::novo();
        // A parede da vista ficou com 2500 (antes e depois): de fora.
        let antes = face_de_paredes(vec![parede_de(p1, 2500.0)]);
        let depois = face_de_paredes(vec![parede_de(p1, 2500.0)]);
        assert_eq!(
            frase_do_pe_direito(&antes, &depois, 2600.0, pe_direito_feito(0, 1)),
            "Esta parede tem outra altura e ficou como estava. Pé-direito do cômodo: 2600 mm."
        );
    }

    #[test]
    fn frase_do_pe_direito_com_ela_e_outra() {
        let p1: Id<Parede> = Id::novo();
        let antes = face_de_paredes(vec![parede_de(p1, 2500.0)]);
        let depois = face_de_paredes(vec![parede_de(p1, 2500.0)]);
        // A outra parede (fora da face) também ficou: mantidas = 2, e a da vista desconta uma.
        assert_eq!(
            frase_do_pe_direito(&antes, &depois, 2600.0, pe_direito_feito(1, 2)),
            "Esta parede tem outra altura e ficou como estava. Pé-direito do cômodo: 2600 mm. 1 parede acompanhou. 1 parede tem outra altura e ficou como estava."
        );
    }

    #[test]
    fn pe_direito_sem_comodo_nao_tem_teclado() {
        let face = aresta_sem_comodo(4000.0, 2600.0, Vec::new());
        assert!(matches!(
            abrir(ToqueNaVista::PeDireito, &face, ESTIMADA),
            Some(PainelDaVista::Explicacao {
                titulo: "Pé-direito",
                ..
            })
        ));
    }

    #[test]
    fn frase_do_que_falta_e_vazia_quando_nada_falta() {
        assert_eq!(frase_do_que_falta(&[]), None);
        assert_eq!(
            frase_do_que_falta(&["distância", "largura"]),
            Some("Toque em cada medida para confirmar. Falta: distância, largura.".to_owned())
        );
    }

    #[test]
    fn constantes_de_texto() {
        assert_eq!(
            PARTIR_DA_ESQUERDA,
            "Parede solta: meça a partir da ponta esquerda."
        );
        assert_eq!(
            CONFIRA_A_LARGURA,
            "Confira a largura desta parede na planta antes de medir pelo canto direito."
        );
        assert_eq!(SEM_A_GUARNICAO, "Meça o vão, sem a guarnição.");
        assert_eq!(VALE_PARA_O_COMODO, "Vale para o cômodo todo.");
    }

    #[test]
    fn prova_distancia_do_canto_direito_com_largura() {
        // Tocou no direito (sem digitar) e digitou a largura: a distância vai como Some(exata da direita).
        let (face, id) = exemplo();
        let mut p = painel(corpo(id), &face, FIRME);
        escolhe(&mut p, Campo::CantoDireito);
        escolhe(&mut p, Campo::Largura);
        digita(&mut p, "900");
        let (mudanca, _) = pedido_aplicar(&p);
        assert_eq!(mudanca.distancia, Some(2700.0));
    }

    fn numero(s: &str) -> f64 {
        s.replace(',', ".").parse::<f64>().expect("número na tela")
    }

    // ----- item 1: o que se vê é o que se grava -----------------------------------------------

    #[test]
    fn tocou_no_esquerdo_depois_da_largura_nao_muda_o_canto() {
        let (face, id) = exemplo();
        let mut p = painel(corpo(id), &face, FIRME);
        escolhe(&mut p, Campo::Largura);
        digita(&mut p, "900");
        escolhe(&mut p, Campo::CantoDireito);
        assert_eq!(p.canto, Canto::Esquerdo);
        assert_eq!(texto(&p, Campo::CantoEsquerdo), "500");
        assert_eq!(texto(&p, Campo::CantoDireito), "2600");
        assert_eq!(
            p.pedido(),
            Ok(Pedido::Aplicar {
                mudanca: MudancaDaAbertura {
                    largura: Some(900.0),
                    ..Default::default()
                },
                modo: ModoDaMudanca {
                    canto: Canto::Esquerdo,
                    manter_marcas: false,
                },
            })
        );
    }

    #[test]
    fn tocou_no_direito_depois_da_largura_mantem_o_canto_direito() {
        let (face, id) = exemplo();
        let mut p = painel(corpo(id), &face, FIRME);
        escolhe(&mut p, Campo::CantoDireito);
        escolhe(&mut p, Campo::Largura);
        digita(&mut p, "900");
        assert_eq!(texto(&p, Campo::CantoEsquerdo), "400");
        escolhe(&mut p, Campo::CantoEsquerdo);
        assert_eq!(p.canto, Canto::Direito);
        assert_eq!(texto(&p, Campo::CantoEsquerdo), "400");
        assert_eq!(
            p.pedido(),
            Ok(Pedido::Aplicar {
                mudanca: MudancaDaAbertura {
                    distancia: Some(2700.0),
                    largura: Some(900.0),
                    ..Default::default()
                },
                modo: ModoDaMudanca {
                    canto: Canto::Direito,
                    manter_marcas: false,
                },
            })
        );
    }

    /// Projeto de verdade: uma porta de 800 a 500 do canto esquerdo, sem marca. Devolve o projeto,
    /// o nível, o alvo da face e o id da porta.
    fn porta_no_projeto() -> (Projeto, Id<Nivel>, AlvoDaFace, Id<Abertura>) {
        let (mut projeto, nivel, paredes) = sala_com_nivel();
        let parede = paredes[0];
        let toque = PontoPlanta::novo(2000.0, 1500.0);
        let alvo = face_no_toque(&projeto, nivel, parede, toque).expect("alvo da face");
        let sem_porta = face(&projeto, nivel, &alvo).expect("face");
        let posicao = sem_porta
            .paredes
            .iter()
            .find(|w| w.parede == parede)
            .expect("parede na face")
            .posicao_da_abertura(500.0, 800.0);
        let (id, _) = projeto
            .transacao("porta de teste", |tx| {
                Ok(tx.inserir(Abertura {
                    parede,
                    tipo: TipoAbertura::Porta,
                    posicao,
                    largura: 800.0,
                    altura: 2100.0,
                    peitoril: 0.0,
                    sentido: None,
                    detalhe: None,
                    fase: Fase::Existente,
                    etiquetas: vec![],
                }))
            })
            .expect("porta de teste");
        (projeto, nivel, alvo, id)
    }

    #[test]
    fn ponta_a_ponta_largura_e_depois_toque_no_direito() {
        let (mut projeto, nivel, alvo, id) = porta_no_projeto();
        let f = face(&projeto, nivel, &alvo).expect("face");
        assert_eq!(f.largura, 4000.0);
        let mut p = painel(corpo(id), &f, FIRME);
        escolhe(&mut p, Campo::Largura);
        digita(&mut p, "900");
        escolhe(&mut p, Campo::CantoDireito);
        let (mudanca, modo) = pedido_aplicar(&p);
        definir_abertura_com(&mut projeto, nivel, &alvo, id, &mudanca, modo)
            .expect("a mudança cabe");
        let depois = face(&projeto, nivel, &alvo).expect("face depois");
        let ab = depois
            .aberturas
            .iter()
            .find(|a| a.id == id)
            .expect("abertura");
        assert!((ab.distancia - numero(&texto(&p, Campo::CantoEsquerdo))).abs() < 0.05);
        assert!((ab.largura - numero(&texto(&p, Campo::Largura))).abs() < 0.05);
        assert!((ab.distancia - 500.0).abs() < 0.05);
        assert!((ab.largura - 900.0).abs() < 0.05);
        assert!(
            (f.largura - ab.distancia - ab.largura - numero(&texto(&p, Campo::CantoDireito))).abs()
                < 0.05
        );
    }

    #[test]
    fn ponta_a_ponta_toque_no_direito_e_depois_no_esquerdo() {
        let (mut projeto, nivel, alvo, id) = porta_no_projeto();
        let f = face(&projeto, nivel, &alvo).expect("face");
        let mut p = painel(corpo(id), &f, FIRME);
        escolhe(&mut p, Campo::CantoDireito);
        escolhe(&mut p, Campo::Largura);
        digita(&mut p, "900");
        escolhe(&mut p, Campo::CantoEsquerdo);
        let (mudanca, modo) = pedido_aplicar(&p);
        assert_eq!(mudanca.distancia, Some(2700.0));
        assert_eq!(modo.canto, Canto::Direito);
        definir_abertura_com(&mut projeto, nivel, &alvo, id, &mudanca, modo)
            .expect("a mudança cabe");
        let depois = face(&projeto, nivel, &alvo).expect("face depois");
        let ab = depois
            .aberturas
            .iter()
            .find(|a| a.id == id)
            .expect("abertura");
        // A face guarda a borda esquerda: 400 (2700 do direito), como a tela mostra.
        assert!((ab.distancia - 400.0).abs() < 0.05);
        assert!((ab.largura - 900.0).abs() < 0.05);
        assert!((ab.distancia - numero(&texto(&p, Campo::CantoEsquerdo))).abs() < 0.05);
        assert!((ab.largura - numero(&texto(&p, Campo::Largura))).abs() < 0.05);
        assert!(
            (f.largura - ab.distancia - ab.largura - numero(&texto(&p, Campo::CantoDireito))).abs()
                < 0.05
        );
    }

    /// Varredura: toda sequência de até 4 ações entre as seis abaixo. "Digitar" limpa o campo antes
    /// (o primeiro dígito o substitui) e depois digita o valor. O que `pedido()` grava, calculado
    /// a partir de `mudanca` e `modo`, tem que bater com as linhas da tela (a 0,05 mm).
    #[test]
    fn varredura_grava_o_que_as_linhas_mostram() {
        const ACOES: usize = 6;
        const F: f64 = 4000.0;
        const ORIG_DIST: f64 = 500.0;
        const ORIG_LARG: f64 = 800.0;
        let (face, id) = exemplo();
        let mut sequencias = 0;
        for tamanho in 0..=4u32 {
            for codigo in 0..ACOES.pow(tamanho) {
                let mut p = painel(corpo(id), &face, FIRME);
                let mut c = codigo;
                for _ in 0..tamanho {
                    let acao = c % ACOES;
                    c /= ACOES;
                    match acao {
                        0 => escolhe(&mut p, Campo::CantoEsquerdo),
                        1 => escolhe(&mut p, Campo::CantoDireito),
                        2 => escolhe(&mut p, Campo::Largura),
                        3 => {
                            escolhe(&mut p, Campo::CantoEsquerdo);
                            p.tecla(TeclaDoValor::Limpar);
                            digita(&mut p, "600");
                        }
                        4 => {
                            escolhe(&mut p, Campo::CantoDireito);
                            p.tecla(TeclaDoValor::Limpar);
                            digita(&mut p, "700");
                        }
                        _ => {
                            escolhe(&mut p, Campo::Largura);
                            p.tecla(TeclaDoValor::Limpar);
                            digita(&mut p, "900");
                        }
                    }
                }
                sequencias += 1;
                let (esq, dir, larg) = (
                    numero(&texto(&p, Campo::CantoEsquerdo)),
                    numero(&texto(&p, Campo::CantoDireito)),
                    numero(&texto(&p, Campo::Largura)),
                );
                let (grava_esq, grava_larg) = match p.pedido() {
                    Ok(Pedido::Nada) => (ORIG_DIST, ORIG_LARG),
                    Ok(Pedido::Aplicar { mudanca, modo }) => {
                        let w = mudanca.largura.unwrap_or(ORIG_LARG);
                        let e = match (mudanca.distancia, modo.canto) {
                            (None, _) => ORIG_DIST,
                            (Some(x), Canto::Esquerdo) => x,
                            (Some(x), Canto::Direito) => F - x - w,
                        };
                        (e, w)
                    }
                    outro => panic!("sequência {codigo} de {tamanho}: pedido {outro:?}"),
                };
                let grava_dir = F - grava_esq - grava_larg;
                assert!(
                    (grava_esq - esq).abs() <= 0.05
                        && (grava_larg - larg).abs() <= 0.05
                        && (grava_dir - dir).abs() <= 0.05,
                    "sequência {codigo} de {tamanho}: grava {grava_esq}/{grava_larg}/{grava_dir}, a tela mostra {esq}/{larg}/{dir}"
                );
            }
        }
        assert_eq!(sequencias, 1555);
    }

    // ----- item 2: o aviso acompanha o que falta ----------------------------------------------

    #[test]
    fn aviso_acompanha_o_que_falta() {
        let (face, id) = exemplo_marcado();
        let mut p = painel(corpo(id), &face, FIRME);
        p.aviso = Some("velho".to_owned());
        escolhe(&mut p, Campo::CantoEsquerdo);
        assert_eq!(
            p.aviso.as_deref(),
            Some("Toque em cada medida para confirmar. Falta: largura, altura.")
        );
        escolhe(&mut p, Campo::Largura);
        p.tecla(TeclaDoValor::Digito(9));
        assert_eq!(
            p.aviso.as_deref(),
            Some("Toque em cada medida para confirmar. Falta: altura.")
        );
        escolhe(&mut p, Campo::Altura);
        assert_eq!(p.aviso, None);
    }

    #[test]
    fn aviso_sem_aviso_continua_sem_aviso() {
        let (face, id) = exemplo_marcado();
        let mut p = painel(corpo(id), &face, FIRME);
        escolhe(&mut p, Campo::CantoEsquerdo);
        assert_eq!(p.aviso, None);
    }

    // ----- item 3: resíduo de ponto flutuante e direito negativo ------------------------------

    #[test]
    fn direito_com_residuo_de_ponto_flutuante_conta_como_zero() {
        // 4000 - 3200 - (800 + 1e-13) = -1e-13: resíduo, conta como 0.
        let porta = ab(3200.0, 800.0 + 1e-13, 2100.0, 0.0, TipoAbertura::Porta);
        let id = porta.id;
        let face = aresta_com(4000.0, 2700.0, vec![porta]);
        let mut p = painel(corpo(id), &face, FIRME);
        assert_eq!(texto(&p, Campo::CantoDireito), "0");
        escolhe(&mut p, Campo::CantoDireito);
        escolhe(&mut p, Campo::Largura);
        digita(&mut p, "900");
        let (mudanca, _) = pedido_aplicar(&p);
        assert_eq!(mudanca.distancia, Some(0.0));
    }

    #[test]
    fn direito_negativo_de_verdade_fica_vazio_e_pede_a_distancia() {
        // Porta importada 15 mm além do canto direito: o direito dá -15.
        let porta = ab(3215.0, 800.0, 2100.0, 0.0, TipoAbertura::Porta);
        let id = porta.id;
        let face = aresta_com(4000.0, 2700.0, vec![porta]);
        let mut p = painel(corpo(id), &face, FIRME);
        assert_eq!(texto(&p, Campo::CantoDireito), "");
        assert!(p.cinza(indice(&p, Campo::CantoDireito)));
        // Sem mexer na distância, nada pede o direito: não há erro.
        assert_eq!(p.pedido(), Ok(Pedido::Nada));
        // Pela direita, com a largura mudada, o pedido precisa do exato: recusa, sem mandar -15.
        escolhe(&mut p, Campo::CantoDireito);
        escolhe(&mut p, Campo::Largura);
        digita(&mut p, "900");
        assert_eq!(p.pedido(), Err("Digite a distância.".to_owned()));
        // Digitar uma distância resolve.
        escolhe(&mut p, Campo::CantoDireito);
        p.tecla(TeclaDoValor::Limpar);
        digita(&mut p, "500");
        let (mudanca, modo) = pedido_aplicar(&p);
        assert_eq!(mudanca.distancia, Some(500.0));
        assert_eq!(modo.canto, Canto::Direito);
    }

    #[test]
    fn sobra_de_residuo_no_canto_esquerdo_mostra_zero_no_direito() {
        // Face de 3999,97 mm, porta de 800: com a distância esquerda digitada em 3200, a sobra dá -0,03,
        // dentro da tolerância. O direito mostra 0, não vazio.
        let porta = ab(500.0, 800.0, 2100.0, 0.0, TipoAbertura::Porta);
        let id = porta.id;
        let face = aresta_com(3999.97, 2700.0, vec![porta]);
        let mut p = painel(corpo(id), &face, FIRME);
        escolhe(&mut p, Campo::CantoEsquerdo);
        p.tecla(TeclaDoValor::Limpar);
        digita(&mut p, "3200");
        assert_eq!(texto(&p, Campo::CantoDireito), "0");
    }

    #[test]
    fn sobra_fora_da_tolerancia_no_canto_esquerdo_deixa_direito_vazio() {
        // Com 3300 digitado a sobra é -100,03: fora da tolerância, o direito fica vazio.
        let porta = ab(500.0, 800.0, 2100.0, 0.0, TipoAbertura::Porta);
        let id = porta.id;
        let face = aresta_com(3999.97, 2700.0, vec![porta]);
        let mut p = painel(corpo(id), &face, FIRME);
        escolhe(&mut p, Campo::CantoEsquerdo);
        p.tecla(TeclaDoValor::Limpar);
        digita(&mut p, "3300");
        assert_eq!(texto(&p, Campo::CantoDireito), "");
    }

    // ----- item 4: espaço que não é cômodo -----------------------------------------------------

    #[test]
    fn espaco_sem_comodo_nao_tem_linha_do_direito() {
        let porta = ab(500.0, 800.0, 2100.0, 0.0, TipoAbertura::Porta);
        let id = porta.id;
        let face = aresta_sem_comodo(4000.0, 2700.0, vec![porta]);
        let p = painel(no_campo(id, Campo::CantoDireito), &face, ESTIMADA);
        assert_eq!(
            p.partir_da_esquerda,
            Some("Este espaço não é um cômodo: meça a partir do canto esquerdo.")
        );
        assert!(p.linhas.iter().all(|l| l.campo != Campo::CantoDireito));
        assert_eq!(p.linhas[p.ativo].campo, Campo::CantoEsquerdo);
        assert!(p.linhas[p.ativo].tocado);
        assert!(!p.direito_bloqueado);
    }

    #[test]
    fn com_comodo_nao_ha_frase_de_partida() {
        let (face, id) = exemplo();
        let p = painel(corpo(id), &face, ESTIMADA);
        assert_eq!(p.partir_da_esquerda, None);
        assert!(p.direito_bloqueado);
    }

    // ----- item 5: tem_digitado ----------------------------------------------------------------

    #[test]
    fn tem_digitado_so_com_valor_digitado() {
        let (face, id) = exemplo();
        let mut p = PainelDaVista::Abertura(painel(corpo(id), &face, FIRME));
        assert!(!p.tem_digitado());
        if let PainelDaVista::Abertura(a) = &mut p {
            a.tecla(TeclaDoValor::Digito(5));
        }
        assert!(p.tem_digitado());
        let pe = abrir(ToqueNaVista::PeDireito, &face, FIRME).expect("pé-direito");
        assert!(!pe.tem_digitado());
        let explicacao = abrir(ToqueNaVista::Largura, &face, FIRME).expect("explicação");
        assert!(!explicacao.tem_digitado());
    }
}
