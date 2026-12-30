//! O móvel tocado na parede (M3b-1), sem tela: o painel que abre quando a pessoa toca num móvel ou
//! numa cota dele (as medidas que o Windows deixa mudar aqui, as que só se leem, os avisos e as
//! pendências), o pedido do "Confirmar" para `croqui_movel::corrigir_movel` e as cotas do móvel na
//! vista. Sem `web_sys`; mm em `f64`, px em [`Ponto`]. Nada aqui grava: a tela é que leva o pedido ao
//! `croqui_movel`.

use croqui::elevacao::{AlvoDaFace, Canto, Face};
use croqui_movel::{
    AvisoDoMovel, MovelDaFace, MudancaDoMovel, OfertaDeModulos, SituacaoDoMovel, avisos,
    moveis_da_face, situacao_do_movel,
};
use modelo::{Id, Movel, PontoPlanta, Projeto};

use crate::croqui_tela::{self as ct, Camera, CampoDeValor, TeclaDoValor, Tela};
use crate::elevacao_tela::{Estimados, FOLGA_DO_TEXTO_PX, NIVEIS_DO_TEXTO_PX};
use crate::gesto::Ponto;
use crate::medir_parede::{
    PARTIR_DA_ESQUERDA, SEM_COMODO, TOLERANCIA_DO_DIGITADO_MM, campo_de, sobra_com_tolerancia,
};
use crate::modulos_na_parede::PerguntaDeModulos;

/// Frase do móvel cujo material ainda é "a definir" (as chapas vão ao corte depois).
pub const MATERIAL_A_DEFINIR: &str = "Material a definir no Windows antes do corte.";
/// Frase do móvel cujas medidas só se mudam no Windows.
pub const MEDIDAS_NO_WINDOWS: &str = "Mude as medidas deste móvel no Axiordos do Windows.";
/// Quantas pendências o painel lista; as outras viram "E mais N".
const PENDENCIAS_NO_PAINEL: usize = 3;
/// Trecho de cota de 0,5 mm ou menos não tem cota.
const TRECHO_SEM_COTA_MM: f64 = 0.5;
/// Sobra, em px na tela, abaixo da qual a vertical vai para o outro lado do móvel.
const SOBRA_DO_LADO_PX: f64 = 60.0;
/// Folga entre o texto de vertical que não cabe e a linha (a mesma de `elevacao_tela`, que é privada).
const FOLGA_DO_TEXTO_AO_LADO_PX: f64 = 6.0;
/// Normais na tela (Y para baixo): para cima, para baixo, para a direita e para a esquerda.
pub(crate) const CIMA: (f64, f64) = (0.0, -1.0);
const BAIXO: (f64, f64) = (0.0, 1.0);
pub(crate) const DIREITA: (f64, f64) = (1.0, 0.0);
const ESQUERDA: (f64, f64) = (-1.0, 0.0);
/// Os tipos de móvel que a frase de "corrigido" nomeia.
const TIPOS_NOMEADOS: [&str; 4] = ["Balcão", "Aéreo", "Nicho", "Torre"];

/// Um campo do móvel que a pessoa pode tocar na vista.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CampoDoMovel {
    CantoEsquerdo,
    CantoDireito,
    Largura,
    Altura,
    DoPiso,
    Profundidade,
}

/// Uma linha do painel: o campo, o texto da tela, e se foi digitada.
#[derive(Clone, Debug, PartialEq)]
pub struct LinhaDoMovel {
    pub campo: CampoDoMovel,
    pub valor: CampoDeValor,
    pub digitado: bool,
}

/// O painel do móvel tocado. Os valores exatos ficam guardados (`exato`) para a conta.
#[derive(Clone, Debug, PartialEq)]
pub struct PainelDoMovel {
    pub id: Id<Movel>,
    pub nome: String,
    pub linhas: Vec<LinhaDoMovel>,
    /// `None` até tocar num campo ou cota: sem teclado, só as medidas e os avisos.
    pub ativo: Option<usize>,
    /// O canto que manda na distância.
    pub canto: Canto,
    /// Frase que manda medir a partir do canto esquerdo (parede solta ou espaço sem cômodo).
    pub partir_da_esquerda: Option<&'static str>,
    /// Largura da parede estimada: o canto direito não aceita.
    pub direito_bloqueado: bool,
    /// Medidas só para ler ("Altura 870 mm"), dos campos que este móvel não deixa mudar aqui.
    pub so_ler: Vec<String>,
    /// Todos os avisos do móvel, já em frase.
    pub avisos: Vec<String>,
    pub material_a_definir: bool,
    /// Já cortadas em 3.
    pub pendencias: Vec<String>,
    pub mais_pendencias: usize,
    pub erro: Option<String>,
    /// A pergunta de "Apagar" está na tela (móvel que não é simples ou tem bancada): o miolo mostra só ela, e o
    /// rodapé é "Voltar e Apagar". Nasce `false`.
    pub apagando: bool,
    /// A pergunta "Dividir em módulos?" está na tela: o miolo mostra só ela. O digitado fica guardado nas linhas, e
    /// "Criar" lê o `pedido()` de novo. Nasce `None`.
    pub dividindo: Option<PerguntaDeModulos>,
    /// Quando a pergunta de dividir fechou (ms do relógio): um segundo toque rápido não age no painel que voltou.
    /// Nasce `None`.
    pub voltou_em_ms: Option<f64>,
    /// As peças do móvel que não cabem (ver `peca_tocada::frase_do_que_nao_cabe`): as frases e a primeira peça.
    pub nao_cabem: Option<(Vec<String>, croqui_movel::IdDaPeca)>,
    /// O móvel tem bancada visual (`Movel::bancada`): "Apagar" pergunta mesmo quando ele é simples.
    bancada: bool,
    exato: MovelDaFace,
    largura_da_face: f64,
}

/// O que o "Confirmar" pede ao `croqui_movel`: nada, ou a correção com o canto de onde a distância é medida.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PedidoDoMovel {
    Nada,
    Corrigir {
        mudanca: MudancaDoMovel,
        canto: Canto,
    },
}

/// Uma cota do móvel na vista, em px. `texto` é o centro do valor (onde se toca).
#[derive(Clone, Debug, PartialEq)]
pub struct CotaDoMovel {
    /// O móvel a que a cota pertence (o toque na cota abre o painel dele).
    pub movel: Id<Movel>,
    pub campo: CampoDoMovel,
    pub linha: (Ponto, Ponto),
    pub tracos: [(Ponto, Ponto); 2],
    pub texto: Ponto,
    pub angulo: f64,
    pub valor: String,
    pub estimada: bool,
}

/// Um número de mm para a tela, como `movel_na_parede::numero_mm` (privada lá): inteiro quando está a
/// menos de 0,05 do inteiro, senão uma casa com vírgula.
pub(crate) fn numero_mm(valor: f64) -> String {
    if (valor - valor.round()).abs() < 0.05 {
        format!("{valor:.0}")
    } else {
        format!("{valor:.1}").replace('.', ",")
    }
}

/// O valor exato de um campo, como o `croqui_movel` o lê. A direita é a sobra até o canto direito.
fn valor_exato(m: &MovelDaFace, largura_da_face: f64, campo: CampoDoMovel) -> f64 {
    match campo {
        CampoDoMovel::CantoEsquerdo => sobra_com_tolerancia(m.distancia),
        CampoDoMovel::CantoDireito => {
            sobra_com_tolerancia(largura_da_face - m.distancia - m.largura)
        }
        CampoDoMovel::Largura => m.largura,
        CampoDoMovel::Altura => m.altura,
        CampoDoMovel::DoPiso => m.base,
        CampoDoMovel::Profundidade => m.profundidade,
    }
}

fn campo_do_canto(canto: Canto) -> CampoDoMovel {
    match canto {
        Canto::Esquerdo => CampoDoMovel::CantoEsquerdo,
        Canto::Direito => CampoDoMovel::CantoDireito,
    }
}

fn outro_canto(canto: Canto) -> Canto {
    match canto {
        Canto::Esquerdo => Canto::Direito,
        Canto::Direito => Canto::Esquerdo,
    }
}

/// O canto de um campo de distância; `None` para os outros campos.
fn canto_da_distancia(campo: CampoDoMovel) -> Option<Canto> {
    match campo {
        CampoDoMovel::CantoEsquerdo => Some(Canto::Esquerdo),
        CampoDoMovel::CantoDireito => Some(Canto::Direito),
        CampoDoMovel::Largura
        | CampoDoMovel::Altura
        | CampoDoMovel::DoPiso
        | CampoDoMovel::Profundidade => None,
    }
}

/// Uma linha de "só para ler": nome e medida, como "Altura 870 mm".
fn leitura(campo: CampoDoMovel, valor: f64) -> String {
    format!("{} {} mm", PainelDoMovel::nome(campo), numero_mm(valor))
}

/// As medidas que este móvel não deixa mudar aqui, na ordem: canto esquerdo, largura, altura, do piso
/// (só fora do piso) e profundidade.
fn so_ler(m: &MovelDaFace) -> Vec<String> {
    let mut lidas = Vec::new();
    if !m.muda_de_lugar {
        lidas.push(leitura(
            CampoDoMovel::CantoEsquerdo,
            sobra_com_tolerancia(m.distancia),
        ));
    }
    if !m.muda_de_medida {
        lidas.push(leitura(CampoDoMovel::Largura, m.largura));
        lidas.push(leitura(CampoDoMovel::Altura, m.altura));
    }
    if !m.muda_de_lugar && !m.no_piso {
        lidas.push(leitura(CampoDoMovel::DoPiso, m.base));
    }
    if !m.muda_de_medida {
        lidas.push(leitura(CampoDoMovel::Profundidade, m.profundidade));
    }
    lidas
}

impl PainelDoMovel {
    /// O painel do móvel `movel` na `face`. `campo`: a cota tocada, se foi uma (abre com ele ativo).
    /// `None` se o móvel não está nesta parede.
    pub fn novo(
        projeto: &Projeto,
        face: &Face,
        estimados: Estimados,
        movel: Id<Movel>,
        campo: Option<CampoDoMovel>,
    ) -> Option<Self> {
        let exato = moveis_da_face(projeto, face)
            .ok()?
            .into_iter()
            .find(|m| m.movel == movel)?;
        let largura_da_face = face.largura;
        let solta = matches!(face.alvo, AlvoDaFace::Solta { .. });
        let sem_direito = solta || face.comodo.is_none();
        let direito_bloqueado = estimados.largura;

        let mut campos = Vec::new();
        if exato.muda_de_lugar {
            campos.push(CampoDoMovel::CantoEsquerdo);
            if !sem_direito {
                campos.push(CampoDoMovel::CantoDireito);
            }
        }
        if exato.muda_de_medida {
            campos.push(CampoDoMovel::Largura);
            campos.push(CampoDoMovel::Altura);
        }
        if exato.muda_de_lugar && !exato.no_piso {
            campos.push(CampoDoMovel::DoPiso);
        }
        if exato.muda_de_medida {
            campos.push(CampoDoMovel::Profundidade);
        }
        let linhas: Vec<LinhaDoMovel> = campos
            .into_iter()
            .map(|campo| LinhaDoMovel {
                campo,
                valor: campo_de(Some(valor_exato(&exato, largura_da_face, campo))),
                digitado: false,
            })
            .collect();

        // Sem canto direito, a cota dele abre no canto esquerdo.
        let pedido = match campo {
            Some(CampoDoMovel::CantoDireito) if sem_direito => Some(CampoDoMovel::CantoEsquerdo),
            outro => outro,
        };
        let ativo = pedido.and_then(|c| linhas.iter().position(|l| l.campo == c));
        let canto =
            if campo == Some(CampoDoMovel::CantoDireito) && !sem_direito && !direito_bloqueado {
                Canto::Direito
            } else {
                Canto::Esquerdo
            };

        let lista_avisos = avisos(projeto, face, movel)
            .ok()?
            .iter()
            .map(AvisoDoMovel::frase)
            .collect();
        let SituacaoDoMovel {
            material_a_definir,
            pendencias,
        } = situacao_do_movel(projeto, movel);
        let (pendencias, mais_pendencias) = cortar_pendencias(pendencias);

        Some(Self {
            id: movel,
            nome: exato.nome.clone(),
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
            so_ler: so_ler(&exato),
            avisos: lista_avisos,
            material_a_definir,
            pendencias,
            mais_pendencias,
            erro: None,
            apagando: false,
            dividindo: None,
            voltou_em_ms: None,
            nao_cabem: crate::peca_tocada::frase_do_que_nao_cabe(
                &croqui_movel::pecas_do_movel(projeto, face, movel).unwrap_or_default(),
            ),
            bancada: projeto.obter(movel).is_some_and(|m| m.bancada.is_some()),
            exato,
            largura_da_face,
        })
    }

    /// Se "Apagar" tira o móvel sem perguntar: ele é simples (muda de medida aqui) e não tem bancada. O que não é
    /// simples, e o que tem bancada, pede a pergunta. As medidas continuam editáveis do mesmo jeito.
    pub fn apaga_sem_perguntar(&self) -> bool {
        self.exato.muda_de_medida && !self.bancada
    }

    /// Abre a pergunta com a oferta (tira o erro).
    pub fn perguntar_modulos(&mut self, oferta: OfertaDeModulos, agora_ms: f64) {
        self.erro = None;
        self.dividindo = Some(PerguntaDeModulos::nova(oferta, self.nome.clone(), agora_ms));
    }

    /// Se uma pergunta (de apagar ou de dividir) esconde os campos.
    pub fn perguntando(&self) -> bool {
        self.apagando || self.dividindo.is_some()
    }

    /// Tira a pergunta "Dividir em módulos?" e o erro, e guarda a hora: o segundo toque de um toque duplo em "Voltar"
    /// cai no "Apagar" do rodapé normal, e `voltou_agora` faz a tela ignorá-lo.
    pub fn fechar_modulos(&mut self, agora_ms: f64) {
        self.dividindo = None;
        self.erro = None;
        self.voltou_em_ms = Some(agora_ms);
    }

    /// Se o painel acabou de voltar de uma pergunta de dividir (menos de 500 ms, ver `aplicar_cedo_demais`): o
    /// toque que chega agora não age nele. Sem volta, `false`.
    pub fn voltou_agora(&self, agora_ms: f64) -> bool {
        crate::croqui_tela::aplicar_cedo_demais(self.voltou_em_ms, agora_ms)
    }

    /// O nome do campo na tela.
    pub fn nome(campo: CampoDoMovel) -> &'static str {
        match campo {
            CampoDoMovel::CantoEsquerdo => "Do canto esquerdo",
            CampoDoMovel::CantoDireito => "Do canto direito",
            CampoDoMovel::Largura => "Largura",
            CampoDoMovel::Altura => "Altura",
            CampoDoMovel::DoPiso => "Do piso",
            CampoDoMovel::Profundidade => "Profundidade",
        }
    }

    /// Dá o foco à linha `i` (fora da lista, não faz nada). Tocar uma distância passa o canto para ela,
    /// só se nem a outra distância nem a largura foram digitadas.
    pub fn escolher(&mut self, i: usize) {
        let Some(campo) = self.linhas.get(i).map(|l| l.campo) else {
            return;
        };
        self.erro = None;
        self.ativo = Some(i);
        if campo == CampoDoMovel::CantoDireito && self.direito_bloqueado {
            return;
        }
        if let Some(canto) = canto_da_distancia(campo)
            && !self.digitada(campo_do_canto(outro_canto(canto)))
            && !self.digitada(CampoDoMovel::Largura)
        {
            self.canto = canto;
        }
    }

    /// Dá o foco ao campo `campo`. Se o móvel não tem essa linha, não faz nada.
    pub fn escolher_campo(&mut self, campo: CampoDoMovel) {
        if let Some(i) = self.linhas.iter().position(|l| l.campo == campo) {
            self.escolher(i);
        }
    }

    /// Uma tecla no campo ativo. Canto direito bloqueado, ou sem campo ativo: nada. Distância digitada
    /// passa o canto para ela; digitar distância ou largura recalcula só a OUTRA distância.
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
        if let Some(canto) = canto_da_distancia(campo) {
            self.canto = canto;
        }
        if matches!(
            campo,
            CampoDoMovel::CantoEsquerdo | CampoDoMovel::CantoDireito | CampoDoMovel::Largura
        ) {
            self.recalcular_outra();
        }
    }

    /// Se a linha `i` sai em cinza: o canto direito de largura estimada, ou a linha vazia.
    pub fn cinza(&self, i: usize) -> bool {
        let Some(linha) = self.linhas.get(i) else {
            return false;
        };
        (linha.campo == CampoDoMovel::CantoDireito && self.direito_bloqueado)
            || linha.valor.texto().is_empty()
    }

    /// Se a linha do campo ativo é o canto direito de uma parede com largura estimada.
    pub fn bloqueado(&self) -> bool {
        self.ativo
            .and_then(|i| self.linhas.get(i))
            .is_some_and(|l| l.campo == CampoDoMovel::CantoDireito && self.direito_bloqueado)
    }

    /// Se alguma linha tem valor digitado.
    pub fn tem_digitado(&self) -> bool {
        self.linhas.iter().any(|l| l.digitado)
    }

    /// O que "Confirmar" pede ao `croqui_movel`. Erro: uma linha digitada sem valor (só o canto que manda
    /// conta para a distância). Só entra o que foi digitado e difere do exato em mais de 0,05 mm; a
    /// distância é a do canto que manda. Com só a largura mudada, não vai distância: o `corrigir_movel`
    /// já deixa parada a borda do canto. O canto é o que manda se a distância ou a largura mudou.
    pub fn pedido(&self) -> Result<PedidoDoMovel, String> {
        let campo_canto = campo_do_canto(self.canto);
        for linha in &self.linhas {
            if !linha.digitado || linha.valor.valor().is_some() {
                continue;
            }
            let frase = match linha.campo {
                CampoDoMovel::CantoEsquerdo | CampoDoMovel::CantoDireito
                    if linha.campo != campo_canto =>
                {
                    continue;
                }
                CampoDoMovel::CantoEsquerdo | CampoDoMovel::CantoDireito => "Digite a distância.",
                CampoDoMovel::Largura => "Digite a largura.",
                CampoDoMovel::Altura => "Digite a altura.",
                CampoDoMovel::DoPiso => "Digite a altura do piso.",
                CampoDoMovel::Profundidade => "Digite a profundidade.",
            };
            return Err(frase.to_owned());
        }
        // Largura nova com o canto direito que manda e a sobra dele abaixo de zero (o móvel passa do
        // canto direito): sem a distância digitada, o motor não sabe onde pôr a borda.
        if self.canto == Canto::Direito
            && self.mudanca_digitada(CampoDoMovel::Largura).is_some()
            && self.mudanca_digitada(CampoDoMovel::CantoDireito).is_none()
            && valor_exato(
                &self.exato,
                self.largura_da_face,
                CampoDoMovel::CantoDireito,
            ) < 0.0
        {
            return Err("Digite a distância.".to_owned());
        }

        let mudanca = MudancaDoMovel {
            distancia: self.mudanca_digitada(campo_canto),
            largura: self.mudanca_digitada(CampoDoMovel::Largura),
            altura: self.mudanca_digitada(CampoDoMovel::Altura),
            base: self.mudanca_digitada(CampoDoMovel::DoPiso),
            profundidade: self.mudanca_digitada(CampoDoMovel::Profundidade),
        };
        if mudanca == MudancaDoMovel::default() {
            return Ok(PedidoDoMovel::Nada);
        }
        let canto = if mudanca.distancia.is_some() || mudanca.largura.is_some() {
            self.canto
        } else {
            Canto::Esquerdo
        };
        Ok(PedidoDoMovel::Corrigir { mudanca, canto })
    }

    fn linha(&self, campo: CampoDoMovel) -> Option<&LinhaDoMovel> {
        self.linhas.iter().find(|l| l.campo == campo)
    }

    fn digitada(&self, campo: CampoDoMovel) -> bool {
        self.linha(campo).is_some_and(|l| l.digitado)
    }

    /// O que entra na conta de um campo: o digitado, se a linha foi digitada; senão, o exato.
    fn parcela(&self, campo: CampoDoMovel) -> Option<f64> {
        match self.linha(campo) {
            Some(linha) if linha.digitado => linha.valor.valor(),
            _ => Some(valor_exato(&self.exato, self.largura_da_face, campo)),
        }
    }

    /// O valor digitado de um campo, se difere do exato em mais de 0,05 mm.
    fn mudanca_digitada(&self, campo: CampoDoMovel) -> Option<f64> {
        let linha = self.linha(campo).filter(|l| l.digitado)?;
        let valor = linha.valor.valor()?;
        ((valor - valor_exato(&self.exato, self.largura_da_face, campo)).abs()
            > TOLERANCIA_DO_DIGITADO_MM)
            .then_some(valor)
    }

    /// Recalcula a distância que não é a do canto que manda: a largura da face, menos a do canto e a
    /// largura do móvel. Sem valor, ou negativo, a outra sai vazia.
    fn recalcular_outra(&mut self) {
        let campo_canto = campo_do_canto(self.canto);
        let outra = campo_do_canto(outro_canto(self.canto));
        let nova = self
            .parcela(campo_canto)
            .zip(self.parcela(CampoDoMovel::Largura))
            .map(|(distancia, largura)| {
                sobra_com_tolerancia(self.largura_da_face - distancia - largura)
            });
        if let Some(linha) = self.linhas.iter_mut().find(|l| l.campo == outra) {
            linha.valor = campo_de(nova);
            linha.digitado = false;
        }
    }
}

/// A frase depois de confirmar: o nome do tipo ("Balcão corrigido.", "Torre corrigida."; sem tipo,
/// "Móvel corrigido."), o primeiro aviso e "E mais N aviso(s).".
pub fn frase_do_corrigido(nome: &str, avisos: &[AvisoDoMovel]) -> String {
    let frase = match tipo_do_nome(nome) {
        Some("Torre") => "Torre corrigida.".to_owned(),
        Some(tipo) => format!("{tipo} corrigido."),
        None => "Móvel corrigido.".to_owned(),
    };
    com_avisos(frase, avisos)
}

/// A frase com o primeiro aviso e "E mais N aviso(s).", depois do que a frase já diz (como em `frase_do_corrigido`).
pub(crate) fn com_avisos(frase: String, avisos: &[AvisoDoMovel]) -> String {
    let mut frase = frase;
    if let Some(primeiro) = avisos.first() {
        frase.push(' ');
        frase.push_str(&primeiro.frase());
        match avisos.len() - 1 {
            0 => {}
            1 => frase.push_str(" E mais 1 aviso."),
            n => frase.push_str(&format!(" E mais {n} avisos.")),
        }
    }
    frase
}

/// A pergunta de "Apagar" de um móvel que não é simples ou tem bancada (as partes feitas no Windows vão junto).
pub const PERGUNTA_DE_APAGAR: &str =
    "Este móvel tem partes feitas no Axiordos do Windows. Apagar mesmo assim?";

/// A frase depois de apagar, com o desfazer: o nome do tipo ("Balcão apagado.", "Torre apagada."; sem
/// tipo, "Móvel apagado."), e "Desfazer volta atrás.".
pub fn frase_do_apagado(nome: &str) -> String {
    let frase = match tipo_do_nome(nome) {
        Some("Torre") => "Torre apagada.".to_owned(),
        Some(tipo) => format!("{tipo} apagado."),
        None => "Móvel apagado.".to_owned(),
    };
    format!("{frase} Desfazer volta atrás.")
}

/// O tipo de móvel que o começo do nome diz: o nome igual, ou seguido de espaço ("Torre 2").
pub(crate) fn tipo_do_nome(nome: &str) -> Option<&'static str> {
    TIPOS_NOMEADOS.into_iter().find(|tipo| {
        nome == *tipo
            || nome
                .strip_prefix(*tipo)
                .is_some_and(|resto| resto.starts_with(' '))
    })
}

/// O final das frases de `frase_dos_encostados`, igual para um móvel e para vários.
const FINAL_DA_FRASE_DOS_ENCOSTADOS: &str = " ou fora dela. Arrume no Axiordos do Windows.";

/// A faixa dos móveis encostados nesta parede que a vista não mostra; `None` se não há nenhum.
pub fn frase_dos_encostados(nomes: &[String]) -> Option<String> {
    match nomes {
        [] => None,
        [um] => Some(format!(
            "O móvel \"{um}\" está encostado nesta parede, mas girado{FINAL_DA_FRASE_DOS_ENCOSTADOS}"
        )),
        varios => Some(format!(
            "{} móveis estão encostados nesta parede, mas girados{FINAL_DA_FRASE_DOS_ENCOSTADOS}",
            varios.len()
        )),
    }
}

/// Se `texto` termina com uma frase de `frase_dos_encostados`, com qualquer nome ou número de móveis.
pub fn e_frase_dos_encostados(texto: &str) -> bool {
    let Some(resto) = texto.strip_suffix(FINAL_DA_FRASE_DOS_ENCOSTADOS) else {
        return false;
    };
    let um = resto.contains("O móvel \"")
        && resto.ends_with("\" está encostado nesta parede, mas girado");
    let varios = resto
        .strip_suffix(" móveis estão encostados nesta parede, mas girados")
        .and_then(|antes| antes.rsplit(' ').next())
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
    um || varios
}

/// As pendências que o painel mostra (as três primeiras) e quantas sobraram (viram "E mais N").
fn cortar_pendencias(mut todas: Vec<String>) -> (Vec<String>, usize) {
    let sobra = todas.len().saturating_sub(PENDENCIAS_NO_PAINEL);
    todas.truncate(PENDENCIAS_NO_PAINEL);
    (todas, sobra)
}

/// As cotas do móvel tocado na vista: as horizontais (canto esquerdo, largura e canto direito) na altura
/// do topo se o móvel está no piso, senão na base; no piso, se a faixa de cima sairia da vista, as três
/// ficam por dentro do móvel, abaixo do topo. A altura e, fora do piso, a do piso, do lado direito do
/// móvel, ou do esquerdo se a sobra à direita é pequena na tela.
pub fn cotas_do_movel(
    m: &MovelDaFace,
    face: &Face,
    estimados: Estimados,
    camera: Camera,
    tela: Tela,
) -> Vec<CotaDoMovel> {
    let solta = matches!(face.alvo, AlvoDaFace::Solta { .. });
    let sem_direito = solta || face.comodo.is_none();
    let (x0, x1) = (m.distancia, m.distancia + m.largura);
    let topo = m.base + m.altura;
    let ponto = |x: f64, y: f64| camera.para_tela(PontoPlanta::novo(x, y), tela);

    let (y_horizontal, normal_horizontal) = if m.no_piso {
        (topo, CIMA)
    } else {
        (m.base, BAIXO)
    };
    let mut horizontais = Vec::new();
    for (campo, de, ate, estimada) in [
        (CampoDoMovel::CantoEsquerdo, 0.0, x0, false),
        (CampoDoMovel::Largura, x0, x1, false),
        (
            CampoDoMovel::CantoDireito,
            x1,
            face.largura,
            estimados.largura,
        ),
    ] {
        if campo == CampoDoMovel::CantoDireito && sem_direito {
            continue;
        }
        if ate - de <= TRECHO_SEM_COTA_MM {
            continue;
        }
        horizontais.push((campo, de, ate, estimada));
    }
    let cabe = |de: f64, ate: f64| {
        cabe_na_linha(ponto(de, y_horizontal), ponto(ate, y_horizontal), ate - de)
    };
    // A largura que não cabe na linha sai para mais longe só se um dos cantos que existem também não cabe:
    // assim o texto da largura não cai em cima do texto do canto.
    let canto_nao_cabe = horizontais
        .iter()
        .any(|&(campo, de, ate, _)| campo != CampoDoMovel::Largura && !cabe(de, ate));
    let recuo_de = |campo: CampoDoMovel, de: f64, ate: f64| {
        if campo == CampoDoMovel::Largura && canto_nao_cabe && !cabe(de, ate) {
            NIVEIS_DO_TEXTO_PX[1]
        } else {
            NIVEIS_DO_TEXTO_PX[0]
        }
    };
    // No piso, as cotas ficam em cima do topo. Se a faixa delas sairia da vista (o topo na tela, menos o recuo da
    // linha, o recuo do texto que não cabe e meia altura do texto, dá menos que 0), as três vão para dentro do
    // móvel, abaixo do topo. Soma igual a 0 ainda é em cima.
    let recuo_de_fora = horizontais
        .iter()
        .filter(|&&(_, de, ate, _)| !cabe(de, ate))
        .map(|&(campo, de, ate, _)| recuo_de(campo, de, ate))
        .fold(0.0_f64, f64::max);
    let sai_da_vista = ponto(0.0, y_horizontal).y
        - ct::DESLOCAMENTO_NA_PAREDE_PX
        - recuo_de_fora
        - ct::ALTURA_DO_VALOR_PX / 2.0
        < 0.0;
    let normal_horizontal = if m.no_piso && sai_da_vista {
        BAIXO
    } else {
        normal_horizontal
    };
    let mut cotas = Vec::new();
    for (campo, de, ate, estimada) in horizontais {
        let recuo = recuo_de(campo, de, ate);
        cotas.push(cota_pronta(
            m.movel,
            campo,
            (ponto(de, y_horizontal), ponto(ate, y_horizontal)),
            normal_horizontal,
            ate - de,
            estimada,
            recuo,
        ));
    }

    // A vertical vai do lado direito do móvel; do esquerdo se a sobra até o canto direito é pequena na
    // tela e a do canto esquerdo não é. Sobra negativa (o móvel passa do canto) é pequena. Móvel que
    // ocupa a parede toda: lado direito.
    let sobra_direita_px = ponto(face.largura, 0.0).x - ponto(x1, 0.0).x;
    let sobra_esquerda_px = ponto(x0, 0.0).x - ponto(0.0, 0.0).x;
    let (x_do_lado, normal_vertical) =
        if sobra_direita_px < SOBRA_DO_LADO_PX && sobra_esquerda_px >= SOBRA_DO_LADO_PX {
            (x0, ESQUERDA)
        } else {
            (x1, DIREITA)
        };
    if m.altura > TRECHO_SEM_COTA_MM {
        cotas.push(cota_pronta(
            m.movel,
            CampoDoMovel::Altura,
            (ponto(x_do_lado, m.base), ponto(x_do_lado, topo)),
            normal_vertical,
            m.altura,
            false,
            NIVEIS_DO_TEXTO_PX[0],
        ));
    }
    if !m.no_piso && m.base > TRECHO_SEM_COTA_MM {
        cotas.push(cota_pronta(
            m.movel,
            CampoDoMovel::DoPiso,
            (ponto(x_do_lado, 0.0), ponto(x_do_lado, m.base)),
            normal_vertical,
            m.base,
            false,
            NIVEIS_DO_TEXTO_PX[0],
        ));
    }
    cotas
}

/// Se o texto do valor `valor_mm` cabe na linha de `de` a `ate` (px), com a folga do texto.
fn cabe_na_linha(de: Ponto, ate: Ponto, valor_mm: f64) -> bool {
    let texto = ct::texto_do_valor(valor_mm, false);
    let largura_texto = ct::largura_do_texto_px(&texto, ct::ALTURA_DO_VALOR_PX);
    (ate.x - de.x).hypot(ate.y - de.y) >= largura_texto + FOLGA_DO_TEXTO_PX
}

/// Onde sai o texto da cota de `linha` (a geometria `g` dela) e o ângulo dele. Cabe na linha: o centro da
/// geometria, como ela vem. Não cabe: a vertical deitada ao lado da linha; a horizontal `recuo_px` na direção
/// da normal, sem ângulo. Usada também pela cota da peça (`peca_tocada::cota_da_peca`).
pub(crate) fn texto_da_cota(
    linha: (Ponto, Ponto),
    g: &ct::GeometriaDaCota,
    valor_mm: f64,
    vertical: bool,
    normal: (f64, f64),
    recuo_px: f64,
) -> (Ponto, f64) {
    if cabe_na_linha(linha.0, linha.1, valor_mm) {
        return (g.texto, g.angulo);
    }
    if vertical {
        let valor = ct::texto_do_valor(valor_mm, false);
        let largura_texto = ct::largura_do_texto_px(&valor, ct::ALTURA_DO_VALOR_PX);
        let lado = if normal.0 > 0.0 { 1.0 } else { -1.0 };
        (
            Ponto {
                x: g.linha.0.x + lado * (largura_texto / 2.0 + FOLGA_DO_TEXTO_AO_LADO_PX),
                y: g.texto.y,
            },
            0.0,
        )
    } else {
        (
            Ponto {
                x: g.texto.x + normal.0 * recuo_px,
                y: g.texto.y + normal.1 * recuo_px,
            },
            0.0,
        )
    }
}

/// Uma cota pronta: a geometria da cota, o texto e o que ocupa. Texto que não cabe na linha sai para
/// fora dela: a horizontal `recuo_px` na direção da normal, sem ângulo (a vertical não usa o recuo); a
/// vertical deitada ao lado.
fn cota_pronta(
    movel: Id<Movel>,
    campo: CampoDoMovel,
    linha: (Ponto, Ponto),
    normal: (f64, f64),
    valor_mm: f64,
    estimada: bool,
    recuo_px: f64,
) -> CotaDoMovel {
    // Altura e do piso são as verticais; as outras, horizontais.
    let vertical = matches!(campo, CampoDoMovel::Altura | CampoDoMovel::DoPiso);
    let valor = ct::texto_do_valor(valor_mm, false);
    let g = ct::geometria_da_cota_na_parede(linha.0, linha.1, normal);
    let (texto, angulo) = texto_da_cota(linha, &g, valor_mm, vertical, normal, recuo_px);
    CotaDoMovel {
        movel,
        campo,
        linha: g.linha,
        tracos: g.tracos,
        texto,
        angulo,
        valor,
        estimada,
    }
}

/// O móvel sob o toque: a caixa do móvel, cada lado aumentado até 44 px (como `corpo_da_abertura`). Entre
/// os que têm o toque, o de menor área; empate, o primeiro da lista.
pub fn movel_sob_toque(
    moveis: &[MovelDaFace],
    camera: Camera,
    tela: Tela,
    toque: Ponto,
) -> Option<Id<Movel>> {
    let p = camera.para_mundo(toque, tela);
    let escala = ct::limitar_escala(camera.px_por_mm);
    let minimo_mm = ct::LADO_DO_TOQUE_PX / escala;
    let mut melhor: Option<(f64, Id<Movel>)> = None;
    for m in moveis {
        let folga_x = ((minimo_mm - m.largura) / 2.0).max(0.0);
        let folga_y = ((minimo_mm - m.altura) / 2.0).max(0.0);
        let dentro = p.x >= m.distancia - folga_x
            && p.x <= m.distancia + m.largura + folga_x
            && p.y >= m.base - folga_y
            && p.y <= m.base + m.altura + folga_y;
        if !dentro {
            continue;
        }
        let area = m.largura * m.altura;
        if melhor.is_none_or(|(a, _)| area < a) {
            melhor = Some((area, m.movel));
        }
    }
    melhor.map(|(_, id)| id)
}

/// A cota do móvel sob o toque: a de centro mais perto entre as que têm o toque no quadrado de 44 px, e a
/// distância em px até o centro dela.
pub fn cota_do_movel_sob_toque(cotas: &[CotaDoMovel], toque: Ponto) -> Option<(CampoDoMovel, f64)> {
    let centros: Vec<Option<Ponto>> = cotas.iter().map(|c| Some(c.texto)).collect();
    let i = ct::cota_sob_toque(toque, &centros)?;
    let centro = cotas[i].texto;
    Some((
        cotas[i].campo,
        (toque.x - centro.x).hypot(toque.y - centro.y),
    ))
}

#[cfg(test)]
mod testes {
    use super::*;
    use croqui::elevacao::{face, face_no_toque};
    use croqui_movel::{
        IdsAleatorios, Retangulo, TipoDeMovel, corrigir_movel, criar_movel, encostados_fora,
        moveis_da_face as moveis, oferta_de_modulos, situacao_do_movel,
    };
    use modelo::{
        Ambiente, BancadaVisual, Canto as ModeloCanto, Comodo, Fase, Frente, Lado, LadoReferencia,
        Material, Medida, Nivel, Parede, Passa, Projeto, Sobreposicao, TipoDeCanto, TipoFrente,
        TipoMaterial, Transformacao,
    };

    const FIRME: Estimados = Estimados {
        largura: false,
        pe_direito: false,
    };
    const ESTIMADA: Estimados = Estimados {
        largura: true,
        pe_direito: true,
    };
    /// A largura da face da sala de teste, em mm.
    const F: f64 = 4000.0;

    /// A sala de x 0..4000 e y 0..3000 (paredes de 150 mm, lado Centro), como a de `movel_na_parede`
    /// (copiada: ela é privada lá). Com ou sem cômodo.
    struct Sala {
        projeto: Projeto,
        nivel: Id<Nivel>,
        baixo: Id<Parede>,
    }

    fn parede(amb: Id<Ambiente>, a: (f64, f64), b: (f64, f64)) -> Parede {
        Parede {
            ambiente: amb,
            nivel: None,
            inicio: PontoPlanta::novo(a.0, a.1),
            fim: PontoPlanta::novo(b.0, b.1),
            espessura: 150.0,
            altura: 2700.0,
            lado_referencia: LadoReferencia::Centro,
            fase: Fase::Existente,
            etiquetas: vec![],
            material_face_esquerda: None,
            material_face_direita: None,
        }
    }

    fn sala(com_comodo: bool) -> Sala {
        let mut projeto = Projeto::novo("teste");
        let ((nivel, amb, baixo), _) = projeto
            .transacao("montar", |tx| {
                let nivel = tx.inserir(Nivel {
                    nome: "Térreo".into(),
                    elevacao: 0.0,
                    pe_direito: 2700.0,
                    ordem: 0,
                    etiquetas: vec![],
                });
                let amb = tx.inserir(Ambiente {
                    codigo: 0,
                    nome: "Sala".into(),
                    pe_direito: 2700.0,
                    ordem: 0,
                    nivel: Some(nivel),
                    etiquetas: vec![],
                });
                let baixo = tx.inserir(parede(amb, (-75.0, -75.0), (4075.0, -75.0)));
                tx.inserir(parede(amb, (4075.0, -75.0), (4075.0, 3075.0)));
                tx.inserir(parede(amb, (4075.0, 3075.0), (-75.0, 3075.0)));
                tx.inserir(parede(amb, (-75.0, 3075.0), (-75.0, -75.0)));
                Ok((nivel, amb, baixo))
            })
            .expect("sala");
        if com_comodo {
            let contorno = projeto.detectar_contornos_de_ambiente(amb);
            projeto
                .transacao("cômodo", |tx| {
                    Ok(tx.inserir(Comodo {
                        nome: "Sala".into(),
                        nivel,
                        ambiente: Some(amb),
                        contorno: contorno[0].clone(),
                        pe_direito: None,
                        etiquetas: vec![],
                        medidas_travadas: vec![],
                    }))
                })
                .expect("cômodo");
        }
        Sala {
            projeto,
            nivel,
            baixo,
        }
    }

    /// Uma parede solta de (0,0) a (4000,0), sem cômodo.
    fn parede_solta() -> Sala {
        let mut projeto = Projeto::novo("teste");
        let ((nivel, solta), _) = projeto
            .transacao("montar", |tx| {
                let nivel = tx.inserir(Nivel {
                    nome: "Térreo".into(),
                    elevacao: 0.0,
                    pe_direito: 2700.0,
                    ordem: 0,
                    etiquetas: vec![],
                });
                let amb = tx.inserir(Ambiente {
                    codigo: 0,
                    nome: "Sala".into(),
                    pe_direito: 2700.0,
                    ordem: 0,
                    nivel: Some(nivel),
                    etiquetas: vec![],
                });
                let solta = tx.inserir(parede(amb, (0.0, 0.0), (4000.0, 0.0)));
                Ok((nivel, solta))
            })
            .expect("parede solta");
        Sala {
            projeto,
            nivel,
            baixo: solta,
        }
    }

    /// A face de frente da parede de baixo, vista pelo toque em (2000, −75).
    fn face_de_baixo(s: &Sala) -> Face {
        let alvo = face_no_toque(
            &s.projeto,
            s.nivel,
            s.baixo,
            PontoPlanta::novo(2000.0, -75.0),
        )
        .expect("o toque acha a face");
        face(&s.projeto, s.nivel, &alvo).expect("a face existe")
    }

    fn ret(x0: f64, x1: f64, z0: f64, z1: f64) -> Retangulo {
        Retangulo { x0, x1, z0, z1 }
    }

    /// Cria o móvel do `tipo` no retângulo, na face de baixo.
    fn criar(s: &mut Sala, tipo: TipoDeMovel, r: Retangulo) -> Id<Movel> {
        let f = face_de_baixo(s);
        criar_movel(&mut s.projeto, &f, tipo, &r, &mut IdsAleatorios)
            .expect("o móvel é criado")
            .0
            .movel
    }

    fn balcao(s: &mut Sala) -> Id<Movel> {
        criar(s, TipoDeMovel::Base, ret(500.0, 1300.0, 0.0, 870.0))
    }

    /// Muda a translação do móvel (a posição de x, o y e o z ficam como estão).
    fn mudar_x(s: &mut Sala, id: Id<Movel>, x: f64) {
        s.projeto
            .transacao("mudar a posição", |tx| {
                tx.alterar(id, |m: &mut Movel| m.posicao.translacao[0] = x)?;
                Ok(())
            })
            .expect("a posição muda");
    }

    fn painel(s: &Sala, id: Id<Movel>, campo: Option<CampoDoMovel>) -> PainelDoMovel {
        PainelDoMovel::novo(&s.projeto, &face_de_baixo(s), FIRME, id, campo).expect("o painel abre")
    }

    fn indice(p: &PainelDoMovel, campo: CampoDoMovel) -> usize {
        p.linhas
            .iter()
            .position(|l| l.campo == campo)
            .expect("linha do campo")
    }

    fn texto(p: &PainelDoMovel, campo: CampoDoMovel) -> String {
        p.linhas[indice(p, campo)].valor.texto().to_owned()
    }

    fn escolhe(p: &mut PainelDoMovel, campo: CampoDoMovel) {
        p.escolher_campo(campo);
    }

    fn digita(p: &mut PainelDoMovel, s: &str) {
        for c in s.chars() {
            let tecla = match c {
                ',' => TeclaDoValor::Virgula,
                d => TeclaDoValor::Digito(d.to_digit(10).expect("dígito") as u8),
            };
            p.tecla(tecla);
        }
    }

    fn corrigir(s: &mut Sala, id: Id<Movel>, pedido: PedidoDoMovel) -> Result<(), String> {
        let PedidoDoMovel::Corrigir { mudanca, canto } = pedido else {
            return Err("pedido de nada".into());
        };
        let f = face_de_baixo(s);
        corrigir_movel(&mut s.projeto, &f, id, &mudanca, canto, &mut IdsAleatorios).map(|_| ())
    }

    fn pedido_de(p: &PainelDoMovel) -> (MudancaDoMovel, Canto) {
        match p.pedido() {
            Ok(PedidoDoMovel::Corrigir { mudanca, canto }) => (mudanca, canto),
            outro => panic!("pedido de corrigir esperado, veio {outro:?}"),
        }
    }

    fn campos(p: &PainelDoMovel) -> Vec<CampoDoMovel> {
        p.linhas.iter().map(|l| l.campo).collect()
    }

    fn dos_campos(p: &PainelDoMovel) -> Vec<String> {
        p.linhas
            .iter()
            .map(|l| l.valor.texto().to_owned())
            .collect()
    }

    fn numero(s: &str) -> f64 {
        s.replace(',', ".").parse().expect("número")
    }

    #[test]
    fn balcao_abre_com_as_medidas_e_sem_do_piso() {
        let mut s = sala(true);
        let id = balcao(&mut s);
        let p = painel(&s, id, None);
        assert_eq!(
            campos(&p),
            vec![
                CampoDoMovel::CantoEsquerdo,
                CampoDoMovel::CantoDireito,
                CampoDoMovel::Largura,
                CampoDoMovel::Altura,
                CampoDoMovel::Profundidade,
            ]
        );
        assert_eq!(dos_campos(&p), vec!["500", "2700", "800", "870", "560"]);
        assert!(p.so_ler.is_empty());
        assert_eq!(p.ativo, None, "sem teclado antes de tocar");
        assert_eq!(p.canto, Canto::Esquerdo);
        assert_eq!(p.pedido(), Ok(PedidoDoMovel::Nada));
    }

    #[test]
    fn aereo_tem_do_piso() {
        let mut s = sala(true);
        let id = criar(
            &mut s,
            TipoDeMovel::Aereo,
            ret(500.0, 1300.0, 1400.0, 2100.0),
        );
        let p = painel(&s, id, None);
        assert!(campos(&p).contains(&CampoDoMovel::DoPiso));
        assert_eq!(texto(&p, CampoDoMovel::DoPiso), "1400");
    }

    #[test]
    fn digitar_600_no_esquerdo_mostra_2600_no_direito_e_pede_600_pelo_esquerdo() {
        let mut s = sala(true);
        let id = balcao(&mut s);
        let mut p = painel(&s, id, Some(CampoDoMovel::CantoEsquerdo));
        digita(&mut p, "600");
        assert_eq!(texto(&p, CampoDoMovel::CantoDireito), "2600");
        let (mudanca, canto) = pedido_de(&p);
        assert_eq!(mudanca.distancia, Some(600.0));
        assert_eq!(canto, Canto::Esquerdo);
        assert_eq!(mudanca.largura, None);
    }

    #[test]
    fn digitar_100_no_direito_pede_100_pelo_direito_e_mostra_3100_no_esquerdo() {
        let mut s = sala(true);
        let id = balcao(&mut s);
        let mut p = painel(&s, id, Some(CampoDoMovel::CantoDireito));
        digita(&mut p, "100");
        assert_eq!(texto(&p, CampoDoMovel::CantoEsquerdo), "3100");
        let (mudanca, canto) = pedido_de(&p);
        assert_eq!(mudanca.distancia, Some(100.0));
        assert_eq!(canto, Canto::Direito);
    }

    #[test]
    fn largura_com_canto_direito_pede_so_a_largura_e_a_borda_direita_fica_em_2700() {
        let mut s = sala(true);
        let id = balcao(&mut s);
        let mut p = painel(&s, id, Some(CampoDoMovel::CantoDireito));
        escolhe(&mut p, CampoDoMovel::Largura);
        digita(&mut p, "900");
        let (mudanca, canto) = pedido_de(&p);
        assert_eq!(
            mudanca.distancia, None,
            "sem distância: o canto segura a borda"
        );
        assert_eq!(mudanca.largura, Some(900.0));
        assert_eq!(canto, Canto::Direito);
        corrigir(&mut s, id, PedidoDoMovel::Corrigir { mudanca, canto }).expect("corrige");
        let m = moveis(&s.projeto, &face_de_baixo(&s))
            .expect("a face")
            .into_iter()
            .find(|m| m.movel == id)
            .expect("o móvel");
        assert!((m.largura - 900.0).abs() < 1e-6, "largura {}", m.largura);
        assert!(
            (F - (m.distancia + m.largura) - 2700.0).abs() < 1e-6,
            "a borda direita fica a 2700 do canto: distância {}",
            m.distancia
        );
    }

    #[test]
    fn digitar_o_mesmo_valor_nao_pede_nada() {
        let mut s = sala(true);
        let id = balcao(&mut s);
        let mut p = painel(&s, id, Some(CampoDoMovel::CantoEsquerdo));
        digita(&mut p, "500");
        assert_eq!(p.pedido(), Ok(PedidoDoMovel::Nada));
    }

    #[test]
    fn apagar_a_largura_pede_a_largura() {
        let mut s = sala(true);
        let id = balcao(&mut s);
        let mut p = painel(&s, id, Some(CampoDoMovel::Largura));
        digita(&mut p, "7");
        p.tecla(TeclaDoValor::Apagar);
        assert_eq!(p.pedido(), Err("Digite a largura.".to_owned()));
    }

    #[test]
    fn largura_estimada_deixa_o_direito_cinza_e_a_tecla_sem_efeito() {
        let mut s = sala(true);
        let id = balcao(&mut s);
        let f = face_de_baixo(&s);
        let mut p = PainelDoMovel::novo(
            &s.projeto,
            &f,
            ESTIMADA,
            id,
            Some(CampoDoMovel::CantoDireito),
        )
        .expect("o painel abre");
        let i = indice(&p, CampoDoMovel::CantoDireito);
        assert!(p.direito_bloqueado);
        assert!(p.cinza(i));
        assert!(p.bloqueado());
        let antes = p.clone();
        p.tecla(TeclaDoValor::Digito(9));
        assert_eq!(p, antes, "tecla sem efeito no canto bloqueado");
        assert_eq!(p.pedido(), Ok(PedidoDoMovel::Nada));
    }

    #[test]
    fn parede_solta_nao_tem_canto_direito() {
        let mut s = parede_solta();
        let id = criar(&mut s, TipoDeMovel::Base, ret(500.0, 1300.0, 0.0, 870.0));
        let p = painel(&s, id, None);
        assert!(!campos(&p).contains(&CampoDoMovel::CantoDireito));
        assert_eq!(p.partir_da_esquerda, Some(PARTIR_DA_ESQUERDA));
    }

    #[test]
    fn movel_a_menos_20_do_canto_tem_esquerdo_vazio_e_pede_altura() {
        let mut s = sala(true);
        let id = balcao(&mut s);
        // Distância −20: a origem vai para x = 4020 do mundo (o canto esquerdo da face é o x = 4000).
        mudar_x(&mut s, id, 4020.0);
        let mut p = painel(&s, id, None);
        assert_eq!(texto(&p, CampoDoMovel::CantoEsquerdo), "");
        assert!(p.cinza(indice(&p, CampoDoMovel::CantoEsquerdo)));
        escolhe(&mut p, CampoDoMovel::Altura);
        digita(&mut p, "800");
        let (mudanca, _) = pedido_de(&p);
        assert_eq!(mudanca.altura, Some(800.0));
        assert_eq!(mudanca.distancia, None, "a distância não foi digitada");
        corrigir(&mut s, id, p.pedido().expect("pedido")).expect("a altura muda");
    }

    #[test]
    fn movel_com_frente_de_basculante_so_posicao_editavel() {
        let mut s = sala(true);
        let id = balcao(&mut s);
        s.projeto
            .transacao("basculante", |tx| {
                tx.alterar(id, |m: &mut Movel| {
                    if let Some(r) = m.receita.as_mut() {
                        r.proximo_no = 9100;
                        r.trechos[0].frentes.push(Frente {
                            no: 9000,
                            cobre: vec![],
                            tipo: TipoFrente::Basculante,
                            sobreposicao: Sobreposicao::Total,
                            dobradica: None,
                            puxador: None,
                            pistao: None,
                            ligacao: None,
                            correr: None,
                        });
                    }
                })?;
                Ok(())
            })
            .expect("a frente entra");
        let p = painel(&s, id, None);
        assert_eq!(
            campos(&p),
            vec![CampoDoMovel::CantoEsquerdo, CampoDoMovel::CantoDireito]
        );
        assert_eq!(
            p.so_ler,
            vec![
                "Largura 800 mm".to_string(),
                "Altura 870 mm".to_string(),
                "Profundidade 560 mm".to_string()
            ]
        );
    }

    #[test]
    fn dois_trechos_nenhuma_linha_tudo_em_so_ler() {
        let mut s = sala(true);
        let id = balcao(&mut s);
        s.projeto
            .transacao("dois trechos", |tx| {
                tx.alterar(id, |m: &mut Movel| {
                    if let Some(r) = m.receita.as_mut() {
                        let mut outro = r.trechos[0].clone();
                        outro.interior.no = 9200;
                        r.proximo_no = 9300;
                        r.trechos.push(outro);
                        r.cantos.push(ModeloCanto {
                            virada: Lado::Esquerda,
                            passa: Passa::Primeiro,
                            tipo: TipoDeCanto::Cego,
                            regua: Medida::ZERO,
                        });
                    }
                })?;
                Ok(())
            })
            .expect("o segundo trecho entra");
        let p = painel(&s, id, None);
        assert!(p.linhas.is_empty());
        assert_eq!(
            p.so_ler,
            vec![
                "Do canto esquerdo 500 mm".to_string(),
                "Largura 800 mm".to_string(),
                "Altura 870 mm".to_string(),
                "Profundidade 560 mm".to_string()
            ]
        );
    }

    #[test]
    fn pendencias_do_painel_cortam_em_tres() {
        let mut s = sala(true);
        let id = balcao(&mut s);
        // Com material comum, as ferragens vazias aparecem como pendência.
        let trocar: Vec<Id<modelo::Material>> = s
            .projeto
            .materiais()
            .iter()
            .filter(|(_, m)| m.a_definir())
            .map(|(id, _)| id)
            .collect();
        s.projeto
            .transacao("material comum", |tx| {
                for (k, mat) in trocar.into_iter().enumerate() {
                    tx.alterar(mat, |m: &mut modelo::Material| {
                        m.codigo = if k == 0 { "MDF-B18" } else { "MDF-B06" }.into();
                    })?;
                }
                Ok(())
            })
            .expect("troca de material");
        let total = situacao_do_movel(&s.projeto, id).pendencias.len();
        let p = painel(&s, id, None);
        assert_eq!(p.pendencias.len(), total.min(3));
        assert_eq!(p.mais_pendencias, total.saturating_sub(3));
    }

    #[test]
    fn frases_do_corrigido_com_tipo_e_sem_tipo() {
        let aviso = |quanto: f64| AvisoDoMovel::LongeDaParede { quanto };
        assert_eq!(frase_do_corrigido("Balcão", &[]), "Balcão corrigido.");
        assert_eq!(frase_do_corrigido("Aéreo", &[]), "Aéreo corrigido.");
        assert_eq!(frase_do_corrigido("Nicho", &[]), "Nicho corrigido.");
        assert_eq!(frase_do_corrigido("Torre", &[]), "Torre corrigida.");
        assert_eq!(frase_do_corrigido("Torre 2", &[]), "Torre corrigida.");
        assert_eq!(frase_do_corrigido("Balcão 3", &[]), "Balcão corrigido.");
        assert_eq!(frase_do_corrigido("Torreão", &[]), "Móvel corrigido.");
        assert_eq!(frase_do_corrigido("Gaveteiro", &[]), "Móvel corrigido.");
        assert_eq!(
            frase_do_corrigido("Balcão", &[aviso(30.0)]),
            "Balcão corrigido. O móvel está a 30 mm da parede."
        );
        assert_eq!(
            frase_do_corrigido("Aéreo", &[aviso(30.0), aviso(40.0)]),
            "Aéreo corrigido. O móvel está a 30 mm da parede. E mais 1 aviso."
        );
        assert_eq!(
            frase_do_corrigido(
                "Nicho",
                &[aviso(30.0), aviso(40.0), aviso(50.0), aviso(60.0)]
            ),
            "Nicho corrigido. O móvel está a 30 mm da parede. E mais 3 avisos."
        );
    }

    /// O balcão de `balcao` com um segundo trecho (como em `dois_trechos_nenhuma_linha_tudo_em_so_ler`): não é simples.
    fn balcao_em_dois_trechos(s: &mut Sala) -> Id<Movel> {
        let id = balcao(s);
        s.projeto
            .transacao("dois trechos", |tx| {
                tx.alterar(id, |m: &mut Movel| {
                    if let Some(r) = m.receita.as_mut() {
                        let mut outro = r.trechos[0].clone();
                        outro.interior.no = 9200;
                        r.proximo_no = 9300;
                        r.trechos.push(outro);
                        r.cantos.push(ModeloCanto {
                            virada: Lado::Esquerda,
                            passa: Passa::Primeiro,
                            tipo: TipoDeCanto::Cego,
                            regua: Medida::ZERO,
                        });
                    }
                })?;
                Ok(())
            })
            .expect("o segundo trecho entra");
        id
    }

    #[test]
    fn apagar_so_pergunta_fora_do_movel_simples() {
        let mut s = sala(true);
        let simples = balcao(&mut s);
        let p = painel(&s, simples, None);
        assert!(!p.apagando, "o painel nasce sem a pergunta");
        assert!(
            p.apaga_sem_perguntar(),
            "o balcão simples, sem bancada, apaga sem perguntar"
        );

        let mut t = sala(true);
        let dois = balcao_em_dois_trechos(&mut t);
        let q = painel(&t, dois, None);
        assert!(!q.apagando, "o painel nasce sem a pergunta");
        assert!(
            !q.apaga_sem_perguntar(),
            "móvel com dois trechos pergunta antes de apagar"
        );
    }

    /// Um material de bancada, no projeto (a bancada referencia um material cadastrado).
    fn material_de_bancada(s: &mut Sala) -> Id<Material> {
        s.projeto
            .transacao("material da bancada", |tx| {
                Ok(tx.inserir(Material {
                    nome: "Quartzo branco".into(),
                    codigo: "QTZ-BRANCO".into(),
                    revisao: 1,
                    codigos_externos: Default::default(),
                    tipo: TipoMaterial::Outro,
                    cor: Some([240, 240, 240]),
                    textura: None,
                    aparencia: None,
                }))
            })
            .expect("o material entra")
            .0
    }

    #[test]
    fn balcao_simples_com_bancada_pergunta_e_as_medidas_seguem_editaveis() {
        let mut s = sala(true);
        let id = balcao(&mut s);
        assert!(
            painel(&s, id, None).apaga_sem_perguntar(),
            "sem bancada, o balcão simples apaga sem perguntar"
        );

        let material = material_de_bancada(&mut s);
        s.projeto
            .transacao("bancada no balcão", |tx| {
                tx.alterar(id, |m: &mut Movel| {
                    m.bancada = Some(BancadaVisual::com_material(material));
                })?;
                Ok(())
            })
            .expect("a bancada entra no balcão");

        let p = painel(&s, id, None);
        assert!(
            !p.apaga_sem_perguntar(),
            "com bancada, o balcão simples pergunta antes de apagar"
        );
        assert!(
            p.linhas.iter().any(|l| l.campo == CampoDoMovel::Largura),
            "com bancada, a largura segue editável"
        );
        assert!(
            p.linhas.iter().any(|l| l.campo == CampoDoMovel::Altura),
            "com bancada, a altura segue editável"
        );
        assert!(
            p.linhas
                .iter()
                .any(|l| l.campo == CampoDoMovel::Profundidade),
            "com bancada, a profundidade segue editável"
        );
    }

    #[test]
    fn frases_do_apagado_com_tipo_e_sem_tipo() {
        let depois = "Desfazer volta atrás.";
        assert_eq!(
            frase_do_apagado("Balcão"),
            format!("Balcão apagado. {depois}")
        );
        assert_eq!(
            frase_do_apagado("Aéreo"),
            format!("Aéreo apagado. {depois}")
        );
        assert_eq!(
            frase_do_apagado("Nicho"),
            format!("Nicho apagado. {depois}")
        );
        assert_eq!(
            frase_do_apagado("Torre"),
            format!("Torre apagada. {depois}")
        );
        assert_eq!(
            frase_do_apagado("Torre 2"),
            format!("Torre apagada. {depois}")
        );
        assert_eq!(
            frase_do_apagado("Balcão 3"),
            format!("Balcão apagado. {depois}")
        );
        assert_eq!(
            frase_do_apagado("Torreão"),
            format!("Móvel apagado. {depois}")
        );
        assert_eq!(
            frase_do_apagado("Gaveteiro"),
            format!("Móvel apagado. {depois}")
        );
    }

    #[test]
    fn frases_dos_encostados() {
        assert_eq!(frase_dos_encostados(&[]), None);
        assert_eq!(
            frase_dos_encostados(&["Balcão".to_string()]),
            Some(
                "O móvel \"Balcão\" está encostado nesta parede, mas girado ou fora dela. Arrume no Axiordos do Windows."
                    .to_string()
            )
        );
        assert_eq!(
            frase_dos_encostados(&["Balcão".to_string(), "Aéreo".to_string()]),
            Some(
                "2 móveis estão encostados nesta parede, mas girados ou fora dela. Arrume no Axiordos do Windows."
                    .to_string()
            )
        );
    }

    /// Põe o balcão girado 90° em torno de z, dentro da sala (a origem em x 3500 e y 560, de pé e de lado).
    fn girar_na_sala(s: &mut Sala, id: Id<Movel>) {
        s.projeto
            .transacao("girar o balcão", |tx| {
                tx.alterar(id, |m: &mut Movel| {
                    m.posicao = Transformacao {
                        translacao: [3500.0, 560.0, 0.0],
                        rotacao: [[0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
                    }
                })?;
                Ok(())
            })
            .expect("o balcão gira");
    }

    #[test]
    fn encostados_fora_alimenta_a_frase_do_balcao_girado() {
        let mut s = sala(true);
        let id = balcao(&mut s);
        girar_na_sala(&mut s, id);
        let f = face_de_baixo(&s);
        let nomes = encostados_fora(&s.projeto, &f).expect("a face");
        assert_eq!(nomes, vec!["Balcão".to_string()]);
        assert_eq!(
            frase_dos_encostados(&nomes).as_deref(),
            Some(
                "O móvel \"Balcão\" está encostado nesta parede, mas girado ou fora dela. Arrume no Axiordos do Windows."
            )
        );
    }

    #[test]
    fn balcao_a_menos_20_recalcula_o_direito_com_a_largura_900() {
        let mut s = sala(true);
        let id = balcao(&mut s);
        mudar_x(&mut s, id, 4020.0);
        let mut p = painel(&s, id, None);
        assert_eq!(texto(&p, CampoDoMovel::CantoEsquerdo), "");
        assert_eq!(texto(&p, CampoDoMovel::CantoDireito), "3220");
        escolhe(&mut p, CampoDoMovel::Largura);
        digita(&mut p, "900");
        assert_eq!(texto(&p, CampoDoMovel::CantoDireito), "3120");
        let (mudanca, canto) = pedido_de(&p);
        assert_eq!(mudanca.largura, Some(900.0));
        assert_eq!(mudanca.distancia, None);
        assert_eq!(canto, Canto::Esquerdo);
        corrigir(&mut s, id, p.pedido().expect("pedido")).expect("a largura muda");
    }

    #[test]
    fn balcao_passando_100_a_direita_mostra_so_o_esquerdo() {
        let mut s = sala(true);
        let id = balcao(&mut s);
        mudar_x(&mut s, id, 700.0);
        let p = painel(&s, id, None);
        assert_eq!(texto(&p, CampoDoMovel::CantoEsquerdo), "3300");
        assert_eq!(texto(&p, CampoDoMovel::CantoDireito), "");
    }

    #[test]
    fn passando_a_direita_tocar_o_direito_e_mudar_a_largura_pede_a_distancia() {
        let mut s = sala(true);
        let id = balcao(&mut s);
        mudar_x(&mut s, id, 700.0);
        let mut p = painel(&s, id, None);
        escolhe(&mut p, CampoDoMovel::CantoDireito);
        escolhe(&mut p, CampoDoMovel::Largura);
        digita(&mut p, "900");
        assert_eq!(p.pedido(), Err("Digite a distância.".to_owned()));
    }

    #[test]
    fn passando_a_direita_digitar_0_no_direito_com_largura_900_grava_pelo_direito() {
        let mut s = sala(true);
        let id = balcao(&mut s);
        mudar_x(&mut s, id, 700.0);
        let mut p = painel(&s, id, None);
        escolhe(&mut p, CampoDoMovel::CantoDireito);
        escolhe(&mut p, CampoDoMovel::Largura);
        digita(&mut p, "900");
        escolhe(&mut p, CampoDoMovel::CantoDireito);
        digita(&mut p, "0");
        assert_eq!(texto(&p, CampoDoMovel::CantoEsquerdo), "3100");
        let (mudanca, canto) = pedido_de(&p);
        assert_eq!(mudanca.distancia, Some(0.0));
        assert_eq!(mudanca.largura, Some(900.0));
        assert_eq!(canto, Canto::Direito);
        corrigir(&mut s, id, p.pedido().expect("pedido")).expect("o móvel muda");
    }

    #[test]
    fn passando_a_direita_so_a_largura_pelo_esquerdo_nao_da_erro() {
        let mut s = sala(true);
        let id = balcao(&mut s);
        mudar_x(&mut s, id, 700.0);
        let mut p = painel(&s, id, None);
        escolhe(&mut p, CampoDoMovel::Largura);
        digita(&mut p, "900");
        let (mudanca, canto) = pedido_de(&p);
        assert_eq!(mudanca.distancia, None);
        assert_eq!(mudanca.largura, Some(900.0));
        assert_eq!(canto, Canto::Esquerdo);
    }

    #[test]
    fn movel_que_passa_500_do_canto_direito_tem_a_vertical_a_esquerda() {
        let mut s = sala(true);
        let id = balcao(&mut s);
        // Distância 3700: a borda direita vai 500 mm além do canto (a 0,2 px/mm, 100 px, mais que 60).
        mudar_x(&mut s, id, 300.0);
        let f = face_de_baixo(&s);
        let (camera, tela) = camera_de_teste();
        let m = moveis_da_vista(&s)
            .into_iter()
            .find(|m| m.movel == id)
            .expect("o móvel");
        assert!(
            (m.distancia - 3700.0).abs() < 1e-6,
            "distância {}",
            m.distancia
        );
        let cotas = cotas_do_movel(&m, &f, FIRME, camera, tela);
        let x0_px = camera
            .para_tela(PontoPlanta::novo(m.distancia, 0.0), tela)
            .x;
        assert!(cota(&cotas, CampoDoMovel::Altura).linha.0.x < x0_px);
    }

    #[test]
    fn texto_de_cotas_que_se_cobrem_fica_em_niveis_diferentes() {
        let mut s = sala(true);
        let id = criar(&mut s, TipoDeMovel::Base, ret(100.0, 300.0, 0.0, 870.0));
        let f = face_de_baixo(&s);
        let (camera, tela) = camera_de_teste();
        let m = moveis_da_vista(&s)
            .into_iter()
            .find(|m| m.movel == id)
            .expect("o móvel");
        let cotas = cotas_do_movel(&m, &f, FIRME, camera, tela);
        let esquerdo = cota(&cotas, CampoDoMovel::CantoEsquerdo);
        let largura = cota(&cotas, CampoDoMovel::Largura);
        assert_eq!(esquerdo.valor, "100");
        assert_eq!(largura.valor, "200");
        // A caixa do texto: centro ± metade da largura estimada, 13 px de altura.
        let caixa = |c: &CotaDoMovel| {
            let meia = ct::largura_do_texto_px(&c.valor, ct::ALTURA_DO_VALOR_PX) / 2.0;
            (
                c.texto.x - meia,
                c.texto.x + meia,
                c.texto.y - 6.5,
                c.texto.y + 6.5,
            )
        };
        let (a, b) = (caixa(esquerdo), caixa(largura));
        let cruzam = a.0 < b.1 && b.0 < a.1 && a.2 < b.3 && b.2 < a.3;
        assert!(
            !cruzam,
            "os textos de 100 e de 200 se cruzam: {a:?} e {b:?}"
        );
    }

    #[test]
    fn largura_sozinha_fora_da_linha_fica_a_22() {
        let mut s = sala(true);
        // Canto esquerdo de 500 mm (100 px) e largura de 200 mm (40 px): só a largura não cabe.
        let id = criar(&mut s, TipoDeMovel::Base, ret(500.0, 700.0, 0.0, 870.0));
        let f = face_de_baixo(&s);
        let (camera, tela) = camera_de_teste();
        let m = moveis_da_vista(&s)
            .into_iter()
            .find(|m| m.movel == id)
            .expect("o móvel");
        let cotas = cotas_do_movel(&m, &f, FIRME, camera, tela);
        let largura = cota(&cotas, CampoDoMovel::Largura);
        assert!((largura.linha.0.y - largura.texto.y - 22.0).abs() < 1e-9);
    }

    #[test]
    fn valor_exato_e_leitura_do_canto_quase_zero_saem_zero() {
        let mut s = sala(true);
        let id = balcao(&mut s);
        // Distância −1e-13: o ponto flutuante não chega a ela pela posição, então muda-se a medida direto.
        let mut m = moveis_da_vista(&s)
            .into_iter()
            .find(|m| m.movel == id)
            .expect("o móvel");
        m.distancia = -1e-13;
        assert_eq!(valor_exato(&m, F, CampoDoMovel::CantoEsquerdo), 0.0);
        assert_eq!(
            campo_de(Some(valor_exato(&m, F, CampoDoMovel::CantoEsquerdo))).texto(),
            "0"
        );

        // O móvel de dois trechos lê o canto esquerdo (ele não muda de lugar aqui).
        s.projeto
            .transacao("dois trechos", |tx| {
                tx.alterar(id, |m: &mut Movel| {
                    if let Some(r) = m.receita.as_mut() {
                        let mut outro = r.trechos[0].clone();
                        outro.interior.no = 9200;
                        r.proximo_no = 9300;
                        r.trechos.push(outro);
                        r.cantos.push(ModeloCanto {
                            virada: Lado::Esquerda,
                            passa: Passa::Primeiro,
                            tipo: TipoDeCanto::Cego,
                            regua: Medida::ZERO,
                        });
                    }
                })?;
                Ok(())
            })
            .expect("o segundo trecho entra");
        let mut m = moveis_da_vista(&s)
            .into_iter()
            .find(|m| m.movel == id)
            .expect("o móvel");
        m.distancia = -1e-13;
        assert_eq!(so_ler(&m)[0], "Do canto esquerdo 0 mm");
    }

    #[test]
    fn e_frase_dos_encostados_pega_a_frase_com_ou_sem_prefixo() {
        let um = frase_dos_encostados(&["Balcão".to_string()]).expect("uma frase");
        let varios =
            frase_dos_encostados(&["Balcão".to_string(), "Aéreo".to_string()]).expect("uma frase");
        let prefixo = "A largura desta parede ainda é estimada. Confira na planta. ";
        assert!(e_frase_dos_encostados(&um));
        assert!(e_frase_dos_encostados(&varios));
        assert!(e_frase_dos_encostados(&format!("{prefixo}{um}")));
        assert!(e_frase_dos_encostados(&format!("{prefixo}{varios}")));
        assert!(!e_frase_dos_encostados(MATERIAL_A_DEFINIR));
        assert!(!e_frase_dos_encostados(""));
    }

    #[test]
    fn cortar_pendencias_mostra_tres_e_conta_o_resto() {
        for (n, sobra) in [(0usize, 0usize), (3, 0), (4, 1), (5, 2)] {
            let todas: Vec<String> = (0..n).map(|k| format!("Pendência {k}.")).collect();
            let (mostradas, mais) = cortar_pendencias(todas);
            assert_eq!(mostradas.len(), n.min(3), "com {n} pendências");
            assert_eq!(mais, sobra, "com {n} pendências");
        }
    }

    /// Camera e tela de teste das cotas: 0,2 px/mm, o centro da face em (2000, 435), tela 1000 x 600.
    fn camera_de_teste() -> (Camera, Tela) {
        (
            Camera {
                centro: PontoPlanta::novo(2000.0, 435.0),
                px_por_mm: 0.2,
            },
            Tela {
                largura: 1000.0,
                altura: 600.0,
            },
        )
    }

    fn moveis_da_vista(s: &Sala) -> Vec<MovelDaFace> {
        moveis(&s.projeto, &face_de_baixo(s)).expect("a face")
    }

    fn cota(cotas: &[CotaDoMovel], campo: CampoDoMovel) -> &CotaDoMovel {
        cotas
            .iter()
            .find(|c| c.campo == campo)
            .expect("a cota do campo")
    }

    #[test]
    fn balcao_tem_tres_horizontais_acima_do_topo_e_a_altura_a_direita() {
        let mut s = sala(true);
        let id = balcao(&mut s);
        let f = face_de_baixo(&s);
        let (camera, tela) = camera_de_teste();
        let m = moveis_da_vista(&s)
            .into_iter()
            .find(|m| m.movel == id)
            .expect("o móvel");
        let cotas = cotas_do_movel(&m, &f, FIRME, camera, tela);
        let topo_px = camera.para_tela(PontoPlanta::novo(0.0, 870.0), tela).y;
        let direita_px = camera.para_tela(PontoPlanta::novo(1300.0, 0.0), tela).x;
        assert_eq!(cotas.len(), 4);
        assert_eq!(cota(&cotas, CampoDoMovel::CantoEsquerdo).valor, "500");
        assert_eq!(cota(&cotas, CampoDoMovel::Largura).valor, "800");
        assert_eq!(cota(&cotas, CampoDoMovel::CantoDireito).valor, "2700");
        for campo in [
            CampoDoMovel::CantoEsquerdo,
            CampoDoMovel::Largura,
            CampoDoMovel::CantoDireito,
        ] {
            assert!(
                cota(&cotas, campo).linha.0.y < topo_px,
                "{campo:?} acima do topo"
            );
        }
        let altura = cota(&cotas, CampoDoMovel::Altura);
        assert_eq!(altura.valor, "870");
        assert!(altura.linha.0.x > direita_px, "a altura à direita do móvel");
    }

    #[test]
    fn aereo_tem_horizontais_abaixo_da_base_e_do_piso() {
        let mut s = sala(true);
        let id = criar(
            &mut s,
            TipoDeMovel::Aereo,
            ret(500.0, 1300.0, 1400.0, 2100.0),
        );
        let f = face_de_baixo(&s);
        let (camera, tela) = camera_de_teste();
        let m = moveis_da_vista(&s)
            .into_iter()
            .find(|m| m.movel == id)
            .expect("o móvel");
        let cotas = cotas_do_movel(&m, &f, FIRME, camera, tela);
        let base_px = camera.para_tela(PontoPlanta::novo(0.0, 1400.0), tela).y;
        for campo in [
            CampoDoMovel::CantoEsquerdo,
            CampoDoMovel::Largura,
            CampoDoMovel::CantoDireito,
        ] {
            assert!(
                cota(&cotas, campo).linha.0.y > base_px,
                "{campo:?} abaixo da base"
            );
        }
        assert_eq!(cota(&cotas, CampoDoMovel::DoPiso).valor, "1400");
    }

    #[test]
    fn movel_encostado_no_canto_direito_tem_a_vertical_a_esquerda() {
        let mut s = sala(true);
        let id = criar(&mut s, TipoDeMovel::Base, ret(3200.0, 4000.0, 0.0, 870.0));
        let f = face_de_baixo(&s);
        let (camera, tela) = camera_de_teste();
        let m = moveis_da_vista(&s)
            .into_iter()
            .find(|m| m.movel == id)
            .expect("o móvel");
        assert!(
            (m.distancia - 3200.0).abs() < 1e-6,
            "distância {}",
            m.distancia
        );
        let cotas = cotas_do_movel(&m, &f, FIRME, camera, tela);
        assert!(
            !cotas.iter().any(|c| c.campo == CampoDoMovel::CantoDireito),
            "sobra zero não tem cota"
        );
        let esquerda_px = camera
            .para_tela(PontoPlanta::novo(m.distancia, 0.0), tela)
            .x;
        assert!(cota(&cotas, CampoDoMovel::Altura).linha.0.x < esquerda_px);
    }

    #[test]
    fn movel_encostado_no_canto_esquerdo_nao_tem_cota_do_canto() {
        let mut s = sala(true);
        let id = criar(&mut s, TipoDeMovel::Base, ret(0.0, 800.0, 0.0, 870.0));
        let f = face_de_baixo(&s);
        let (camera, tela) = camera_de_teste();
        let m = moveis_da_vista(&s)
            .into_iter()
            .find(|m| m.movel == id)
            .expect("o móvel");
        let cotas = cotas_do_movel(&m, &f, FIRME, camera, tela);
        assert!(!cotas.iter().any(|c| c.campo == CampoDoMovel::CantoEsquerdo));
    }

    #[test]
    fn toque_no_centro_da_cota_acha_o_campo_e_no_corpo_acha_o_movel() {
        let mut s = sala(true);
        let id = balcao(&mut s);
        let f = face_de_baixo(&s);
        let (camera, tela) = camera_de_teste();
        let m = moveis_da_vista(&s)
            .into_iter()
            .find(|m| m.movel == id)
            .expect("o móvel");
        let cotas = cotas_do_movel(&m, &f, FIRME, camera, tela);
        let centro = cota(&cotas, CampoDoMovel::Largura).texto;
        let achado = cota_do_movel_sob_toque(&cotas, centro).expect("a cota");
        assert_eq!(achado.0, CampoDoMovel::Largura);
        assert!(achado.1 < 1e-9);

        let corpo = camera.para_tela(PontoPlanta::novo(900.0, 400.0), tela);
        assert_eq!(
            movel_sob_toque(&moveis_da_vista(&s), camera, tela, corpo),
            Some(id)
        );
    }

    #[test]
    fn dois_moveis_sobrepostos_ganha_o_menor() {
        let mut s = sala(true);
        let grande = balcao(&mut s);
        let pequeno = criar(&mut s, TipoDeMovel::Nicho, ret(600.0, 900.0, 400.0, 700.0));
        assert_ne!(grande, pequeno);
        let (camera, tela) = camera_de_teste();
        let toque = camera.para_tela(PontoPlanta::novo(750.0, 550.0), tela);
        assert_eq!(
            movel_sob_toque(&moveis_da_vista(&s), camera, tela, toque),
            Some(pequeno)
        );
    }

    /// Roda toda sequência de até 4 ações sobre `base` (tocar cada campo, digitar 7, apagar) e confere o
    /// que o pedido grava com o que as linhas mostram (a 0,05 mm). `dist0`, `dir0` e `larg0` são as
    /// medidas originais: a distância do canto esquerdo, a sobra do direito e a largura, que o pedido
    /// grava quando o campo não muda.
    fn varredura(base: &PainelDoMovel, dist0: f64, dir0: f64, larg0: f64) {
        let campos_da_tela = campos(base);
        let acoes = campos_da_tela.len() + 2;
        let mut sequencias = 0usize;
        for tamanho in 0..=4u32 {
            for codigo in 0..acoes.pow(tamanho) {
                let mut p = base.clone();
                let mut c = codigo;
                for _ in 0..tamanho {
                    let acao = c % acoes;
                    c /= acoes;
                    if acao < campos_da_tela.len() {
                        p.escolher_campo(campos_da_tela[acao]);
                    } else if acao == campos_da_tela.len() {
                        p.tecla(TeclaDoValor::Digito(7));
                    } else {
                        p.tecla(TeclaDoValor::Apagar);
                    }
                }
                sequencias += 1;
                let pedido = p.pedido();
                let (grava_esq, grava_larg) = match pedido {
                    Ok(PedidoDoMovel::Nada) => (dist0, larg0),
                    Ok(PedidoDoMovel::Corrigir { mudanca, canto }) => {
                        let w = mudanca.largura.unwrap_or(larg0);
                        let d = mudanca.distancia.unwrap_or(match canto {
                            Canto::Esquerdo => dist0,
                            Canto::Direito => dir0,
                        });
                        let e = match canto {
                            Canto::Esquerdo => d,
                            Canto::Direito => F - d - w,
                        };
                        (e, w)
                    }
                    Err(frase) => {
                        // Vazia a linha digitada, ou o caso do canto direito que passa do canto (ver `pedido`).
                        let linha_vazia = p
                            .linhas
                            .iter()
                            .any(|l| l.digitado && l.valor.valor().is_none());
                        let caso_do_direito = frase == "Digite a distância."
                            && p.canto == Canto::Direito
                            && valor_exato(&p.exato, p.largura_da_face, CampoDoMovel::CantoDireito)
                                < 0.0;
                        assert!(
                            linha_vazia || caso_do_direito,
                            "sequência {codigo} de {tamanho}: erro {frase} sem linha vazia"
                        );
                        continue;
                    }
                };
                let texto_esq = texto(&p, CampoDoMovel::CantoEsquerdo);
                let texto_dir = texto(&p, CampoDoMovel::CantoDireito);
                let larg = numero(&texto(&p, CampoDoMovel::Largura));
                let grava_dir = F - grava_esq - grava_larg;
                // Vazio na tela é a distância que passa do canto (a sobra negativa, sem campo).
                let confere = |texto: &str, grava: f64| {
                    if texto.is_empty() {
                        grava < 0.0
                    } else {
                        (grava - numero(texto)).abs() <= 0.05
                    }
                };
                assert!(
                    confere(&texto_esq, grava_esq)
                        && (grava_larg - larg).abs() <= 0.05
                        && confere(&texto_dir, grava_dir),
                    "sequência {codigo} de {tamanho}: grava {grava_esq}/{grava_larg}/{grava_dir}, a tela mostra {texto_esq:?}/{larg}/{texto_dir:?}"
                );
            }
        }
        assert_eq!(sequencias, 2801);
    }

    #[test]
    fn varredura_grava_o_que_as_linhas_mostram() {
        let mut s = sala(true);
        let id = balcao(&mut s);
        let base = painel(&s, id, None);
        varredura(&base, 500.0, 2700.0, 800.0);
    }

    #[test]
    fn varredura_com_o_balcao_a_menos_20() {
        let mut s = sala(true);
        let id = balcao(&mut s);
        mudar_x(&mut s, id, 4020.0);
        let base = painel(&s, id, None);
        varredura(&base, -20.0, 3220.0, 800.0);
    }

    #[test]
    fn varredura_com_o_balcao_passando_100_a_direita() {
        let mut s = sala(true);
        let id = balcao(&mut s);
        mudar_x(&mut s, id, 700.0);
        let base = painel(&s, id, None);
        varredura(&base, 3300.0, -100.0, 800.0);
    }

    #[test]
    fn varredura_com_o_balcao_estimado() {
        let mut s = sala(true);
        let id = balcao(&mut s);
        let base = PainelDoMovel::novo(&s.projeto, &face_de_baixo(&s), ESTIMADA, id, None)
            .expect("o painel abre");
        varredura(&base, 500.0, 2700.0, 800.0);
    }

    #[test]
    fn toque_sem_campo_ativo_nao_muda_nada() {
        let mut s = sala(true);
        let id = balcao(&mut s);
        let mut p = painel(&s, id, None);
        let antes = p.clone();
        p.tecla(TeclaDoValor::Digito(4));
        assert_eq!(p, antes);
        assert!(!p.tem_digitado());
    }

    #[test]
    fn movel_fora_da_parede_nao_abre() {
        let s = sala(true);
        let f = face_de_baixo(&s);
        assert!(PainelDoMovel::novo(&s.projeto, &f, FIRME, Id::novo(), None).is_none());
    }

    #[test]
    fn nomes_dos_campos() {
        assert_eq!(
            PainelDoMovel::nome(CampoDoMovel::CantoEsquerdo),
            "Do canto esquerdo"
        );
        assert_eq!(
            PainelDoMovel::nome(CampoDoMovel::CantoDireito),
            "Do canto direito"
        );
        assert_eq!(PainelDoMovel::nome(CampoDoMovel::Largura), "Largura");
        assert_eq!(PainelDoMovel::nome(CampoDoMovel::Altura), "Altura");
        assert_eq!(PainelDoMovel::nome(CampoDoMovel::DoPiso), "Do piso");
        assert_eq!(
            PainelDoMovel::nome(CampoDoMovel::Profundidade),
            "Profundidade"
        );
    }

    /// As três horizontais de um móvel (canto esquerdo, largura e canto direito) da vista, na câmera e na tela dadas.
    fn horizontais_na_vista(
        s: &Sala,
        id: Id<Movel>,
        camera: Camera,
        tela: Tela,
    ) -> (Vec<CotaDoMovel>, f64) {
        let f = face_de_baixo(s);
        let m = moveis_da_vista(s)
            .into_iter()
            .find(|m| m.movel == id)
            .expect("o móvel");
        let topo_px = camera
            .para_tela(PontoPlanta::novo(0.0, m.base + m.altura), tela)
            .y;
        (cotas_do_movel(&m, &f, FIRME, camera, tela), topo_px)
    }

    #[test]
    fn torre_com_o_topo_a_28_px_do_alto_tem_as_horizontais_por_dentro_do_movel() {
        let mut s = sala(true);
        let id = criar(&mut s, TipoDeMovel::Torre, ret(500.0, 1100.0, 0.0, 2700.0));
        // 0,5 px/mm e tela 1000 x 600: o topo (2700 mm) cai a 28 px do alto da vista.
        let camera = Camera {
            centro: PontoPlanta::novo(2000.0, 2156.0),
            px_por_mm: 0.5,
        };
        let tela = Tela {
            largura: 1000.0,
            altura: 600.0,
        };
        let (cotas, topo_px) = horizontais_na_vista(&s, id, camera, tela);
        assert_eq!(topo_px, 28.0);
        for campo in [
            CampoDoMovel::CantoEsquerdo,
            CampoDoMovel::Largura,
            CampoDoMovel::CantoDireito,
        ] {
            let c = cota(&cotas, campo);
            assert!(
                c.linha.0.y > topo_px,
                "{campo:?} abaixo do topo ({} > {topo_px})",
                c.linha.0.y
            );
            assert!(
                c.texto.y > 0.0 && c.texto.y < tela.altura,
                "{campo:?} com o texto à vista (y {})",
                c.texto.y
            );
        }
    }

    #[test]
    fn no_limite_da_faixa_soma_zero_as_horizontais_ficam_em_cima() {
        let mut s = sala(true);
        let id = criar(&mut s, TipoDeMovel::Torre, ret(500.0, 1100.0, 0.0, 2700.0));
        // Topo a 35 px: 35 - 26 - 9 = 0, e soma igual a 0 é em cima.
        let camera = Camera {
            centro: PontoPlanta::novo(2000.0, 2170.0),
            px_por_mm: 0.5,
        };
        let tela = Tela {
            largura: 1000.0,
            altura: 600.0,
        };
        let (cotas, topo_px) = horizontais_na_vista(&s, id, camera, tela);
        assert_eq!(topo_px, 35.0);
        for campo in [
            CampoDoMovel::CantoEsquerdo,
            CampoDoMovel::Largura,
            CampoDoMovel::CantoDireito,
        ] {
            assert!(
                cota(&cotas, campo).linha.0.y < topo_px,
                "{campo:?} em cima do topo"
            );
        }
    }

    #[test]
    fn limite_do_recuo_so_a_largura_fora_da_linha_no_piso_em_57_e_56_px() {
        // Balcão estreito de 120 mm no piso: a largura não cabe na linha (a 0,25 px/mm são 30 px, e o texto
        // "120" pede 46 px), mas os dois cantos cabem. Só a largura leva o recuo de 22 px, e o recuo entra na
        // conta do topo: 26 + 22 + 9 = 57. Com o topo a 57 px do alto da vista, as horizontais ficam em cima;
        // a 56 px, por dentro do móvel.
        let mut s = sala(true);
        let id = criar(&mut s, TipoDeMovel::Base, ret(500.0, 620.0, 0.0, 870.0));
        let tela = Tela {
            largura: 1000.0,
            altura: 600.0,
        };
        for (centro_y, topo, em_cima) in [(-102.0, 57.0, true), (-106.0, 56.0, false)] {
            let camera = Camera {
                centro: PontoPlanta::novo(2000.0, centro_y),
                px_por_mm: 0.25,
            };
            let (cotas, topo_px) = horizontais_na_vista(&s, id, camera, tela);
            assert_eq!(topo_px, topo, "o topo a {topo} px do alto");
            let largura = cota(&cotas, CampoDoMovel::Largura);
            assert!(
                !cabe_na_linha(largura.linha.0, largura.linha.1, 120.0),
                "a largura de 120 mm não cabe na linha"
            );
            for campo in [CampoDoMovel::CantoEsquerdo, CampoDoMovel::CantoDireito] {
                let c = cota(&cotas, campo);
                assert!(
                    cabe_na_linha(c.linha.0, c.linha.1, c.valor.parse().expect("mm")),
                    "{campo:?} cabe na linha"
                );
            }
            for campo in [
                CampoDoMovel::CantoEsquerdo,
                CampoDoMovel::Largura,
                CampoDoMovel::CantoDireito,
            ] {
                let y = cota(&cotas, campo).linha.0.y;
                if em_cima {
                    assert!(
                        y < topo_px,
                        "{campo:?} em cima do topo a {topo_px} px ({y})"
                    );
                } else {
                    assert!(
                        y > topo_px,
                        "{campo:?} por dentro do móvel com o topo a {topo_px} px ({y})"
                    );
                }
            }
        }
    }

    #[test]
    fn painel_nasce_sem_pergunta_e_a_pergunta_nao_muda_o_digitado() {
        let mut s = sala(true);
        let id = balcao(&mut s);
        let mut p = painel(&s, id, None);
        assert!(p.dividindo.is_none());
        assert!(!p.perguntando());
        escolhe(&mut p, CampoDoMovel::Largura);
        digita(&mut p, "3000");
        p.erro = Some("Digite a largura.".into());
        let antes = dos_campos(&p);
        let pedido_antes = p.pedido();
        let oferta = OfertaDeModulos {
            total: 3000.0,
            limite: "da chapa (2750 × 1850 mm)".into(),
            cada_ate: None,
            minimo: 2,
            maximo: 8,
            sem_aviso: None,
            ao_lado: None,
        };
        p.perguntar_modulos(oferta, 0.0);
        assert!(p.perguntando());
        assert!(p.erro.is_none(), "a pergunta tira o erro");
        assert_eq!(dos_campos(&p), antes, "o digitado continua nas linhas");
        assert_eq!(p.pedido(), pedido_antes, "o pedido não muda com a pergunta");
    }

    #[test]
    fn voltar_da_pergunta_segura_um_toque_rapido_so_ate_500_ms() {
        let mut s = sala(true);
        let id = balcao(&mut s);
        let mut p = painel(&s, id, None);
        assert!(
            !p.voltou_agora(0.0),
            "o painel que nasce não voltou de nada"
        );
        let oferta = OfertaDeModulos {
            total: 3000.0,
            limite: "da chapa (2750 × 1850 mm)".into(),
            cada_ate: None,
            minimo: 2,
            maximo: 8,
            sem_aviso: None,
            ao_lado: None,
        };
        p.perguntar_modulos(oferta, 0.0);
        p.fechar_modulos(1000.0);
        assert!(!p.perguntando(), "a pergunta saiu");
        assert!(
            p.voltou_agora(1499.0),
            "499 ms depois, o toque rápido não age"
        );
        assert!(!p.voltou_agora(1500.0), "500 ms depois, age");
    }

    #[test]
    fn balcao_vazio_com_3000_tem_oferta_de_dois_modulos() {
        let mut s = sala(true);
        let id = balcao(&mut s);
        let mut p = painel(&s, id, None);
        escolhe(&mut p, CampoDoMovel::Largura);
        digita(&mut p, "3000");
        let (mudanca, canto) = pedido_de(&p);
        let oferta = oferta_de_modulos(&s.projeto, &face_de_baixo(&s), id, &mudanca, canto)
            .expect("a oferta não dá erro")
            .expect("há oferta de dividir");
        assert_eq!(oferta.minimo, 2);
    }

    #[test]
    fn balcao_com_espaco_no_alto_da_vista_fica_em_cima_como_antes() {
        let mut s = sala(true);
        let id = balcao(&mut s);
        let (camera, tela) = camera_de_teste();
        let (cotas, topo_px) = horizontais_na_vista(&s, id, camera, tela);
        assert!(topo_px > 35.0, "o balcão tem espaço acima dele ({topo_px})");
        for campo in [
            CampoDoMovel::CantoEsquerdo,
            CampoDoMovel::Largura,
            CampoDoMovel::CantoDireito,
        ] {
            assert!(
                cota(&cotas, campo).linha.0.y < topo_px,
                "{campo:?} em cima do topo"
            );
        }
    }

    #[test]
    fn constantes_de_texto() {
        assert_eq!(
            MATERIAL_A_DEFINIR,
            "Material a definir no Windows antes do corte."
        );
        assert_eq!(
            MEDIDAS_NO_WINDOWS,
            "Mude as medidas deste móvel no Axiordos do Windows."
        );
    }
}
