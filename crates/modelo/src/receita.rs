//! Receita do móvel paramétrico (motor de caixa única configurável).

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::catalogo::{ItemFerragem, Material};
use crate::geometria::Transformacao;
use crate::id::Id;
use crate::medida::{Medida, UM_POR_MM};
use crate::padrao::PadraoConstrutivo;

/// Quantos níveis a árvore de vãos de uma receita pode ter (o vão da raiz conta 1). A
/// validação recusa mais que isto com [`Erro::VaosProfundosDemais`](crate::Erro::VaosProfundosDemais).
///
/// Dezesseis níveis de divisão é muito mais do que um móvel real usa; o limite existe para que
/// todo projeto aceito pela transação também abra do arquivo (o leitor de JSON recusa
/// aninhamento acima de 128 níveis, e cada nível de vão gasta 5) e para manter as descidas
/// recursivas pela árvore curtas.
pub const PROFUNDIDADE_MAXIMA_VAOS: usize = 16;

/// Quantos trechos um móvel pode ter: 1 (reto), 2 (em L) ou 3 (em U). A validação recusa
/// mais que isto com [`Erro::TrechosDemais`](crate::Erro::TrechosDemais) e nenhum com
/// [`Erro::SemTrechos`](crate::Erro::SemTrechos).
pub const TRECHOS_MAXIMOS: usize = 3;

/// Nome de um trecho pela posição na lista: 0 = "A", 1 = "B", 2 = "C"... (depois do "Z" o nome
/// vira "?", o que a validação nunca deixa chegar: o máximo é [`TRECHOS_MAXIMOS`]).
pub fn nome_do_trecho(indice: usize) -> String {
    match u8::try_from(indice) {
        Ok(i) if i < 26 => char::from(b'A' + i).to_string(),
        _ => "?".to_owned(),
    }
}

/// Receita de um móvel: os trechos (cada um com caixa, interior e frentes) e a cópia do padrão
/// construtivo.
///
/// **Nós.** Cada vão do interior, cada item de vão e cada frente recebe um número de nó tirado
/// de `proximo_no`, que só cresce: número de nó nunca é reaproveitado no móvel, e o contador é
/// um só para todos os trechos. A transação exige números únicos (no móvel inteiro) e menores
/// que `proximo_no`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Receita {
    /// Versão do motor que gerou as chapas gravadas.
    pub motor: u32,
    /// De 1 a [`TRECHOS_MAXIMOS`] trechos, na ordem (o primeiro é o "A").
    pub trechos: Vec<Trecho>,
    /// Cantos entre trechos vizinhos: `cantos[i]` liga `trechos[i]` e `trechos[i + 1]`. Vazio
    /// para móvel de um trecho (ver [`Canto`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cantos: Vec<Canto>,
    /// Cópia do padrão da empresa no momento da criação.
    pub padrao: PadraoConstrutivo,
    /// Próximo número de nó livre.
    pub proximo_no: u32,
}

impl Receita {
    /// Receita de um móvel reto, com um trecho só.
    pub fn um_trecho(
        motor: u32,
        caixa: Caixa,
        interior: Vao,
        frentes: Vec<Frente>,
        padrao: PadraoConstrutivo,
        proximo_no: u32,
    ) -> Self {
        Receita {
            motor,
            trechos: vec![Trecho {
                caixa,
                interior,
                frentes,
                acabamentos: Acabamentos::default(),
            }],
            cantos: Vec::new(),
            padrao,
            proximo_no,
        }
    }

    /// O trecho de posição `indice`, se existe.
    pub fn trecho(&self, indice: usize) -> Option<&Trecho> {
        self.trechos.get(indice)
    }

    /// O trecho de posição `indice`, para alterar, se existe.
    pub fn trecho_mut(&mut self, indice: usize) -> Option<&mut Trecho> {
        self.trechos.get_mut(indice)
    }

    /// Posição do trecho que tem o nó `no` (vão, item ou frente), se algum tem.
    pub fn trecho_do_no(&self, no: u32) -> Option<usize> {
        self.trechos.iter().position(|t| t.tem_no(no))
    }

    /// Largura somada de todos os trechos (a do móvel inteiro, enquanto os trechos ficam lado
    /// a lado). Cada largura entra arredondada ao décimo de milímetro, como no motor.
    pub fn largura_total(&self) -> Medida {
        self.inicio_do_trecho(self.trechos.len())
    }

    /// Onde o trecho `indice` começa em X quando os trechos ficam lado a lado, sem canto: a soma
    /// das larguras dos anteriores, cada uma arredondada ao décimo de milímetro. Com cantos o
    /// motor não usa esta conta: cada trecho sai reto e é posicionado por
    /// [`Receita::transformacao_do_trecho`].
    pub fn inicio_do_trecho(&self, indice: usize) -> Medida {
        self.trechos
            .iter()
            .take(indice)
            .map(|t| t.caixa.largura.arredondar_decimo())
            .sum()
    }

    /// Transformação do trecho `indice` no móvel (F2a). Cada trecho sai do motor RETO, com a
    /// origem no canto frontal-esquerdo dele (X = 0, Y = 0; a frente em Y = 0, o corpo em Y
    /// positivo). Esta transformação (rotação de 90° e translação) leva esse sistema ao lugar no
    /// móvel. O trecho que passa pelo canto (o ancora: o único de um L que `passa`, o do meio de
    /// um U) fica na identidade, e um móvel de um trecho também. A receita tem que estar
    /// validada: sem canto que a case, o trecho fica na identidade.
    pub fn transformacao_do_trecho(&self, indice: usize) -> Transformacao {
        let n = self.trechos.len();
        let ancora = match (n, self.cantos.first()) {
            (2, Some(c)) if c.passa == Passa::Segundo => 1,
            (3, _) => 1,
            _ => 0,
        };
        if indice == ancora || indice >= n {
            return Transformacao::identidade();
        }
        // O canto que liga este trecho ao ancora: `cantos[indice]` se o trecho vem antes dele,
        // `cantos[ancora]` se vem depois.
        let indice_do_canto = if indice < ancora { indice } else { ancora };
        let Some(canto) = self.cantos.get(indice_do_canto) else {
            return Transformacao::identidade();
        };
        // Cada medida entra arredondada ao décimo de milímetro, como o motor monta o trecho.
        junta(
            canto.virada,
            self.trechos[ancora].caixa.largura.arredondar_decimo(),
            self.trechos[indice].caixa.largura.arredondar_decimo(),
            self.trechos[indice].caixa.profundidade.arredondar_decimo(),
            canto.regua_efetiva().arredondar_decimo(),
        )
    }

    /// Todos os números de nó usados (vãos, itens e frentes) em todos os trechos, na ordem em
    /// que aparecem (trecho a trecho).
    pub fn nos(&self) -> Vec<u32> {
        self.trechos.iter().flat_map(Trecho::nos).collect()
    }

    /// Números de nó dos vãos (os que uma frente pode cobrir) em todos os trechos.
    pub fn nos_de_vao(&self) -> Vec<u32> {
        self.trechos.iter().flat_map(Trecho::nos_de_vao).collect()
    }
}

/// Um trecho reto do móvel: a caixa, o interior e as frentes. Um móvel reto tem um trecho; o
/// em L e o em U têm dois e três (até [`TRECHOS_MAXIMOS`]).
///
/// **Posição.** Sem canto, os trechos ficam lado a lado em X, na ordem da lista. Com canto (ver
/// [`Canto`]), cada trecho sai reto e é girado 90° e posicionado por
/// [`Receita::transformacao_do_trecho`].
///
/// Cada frente só pode cobrir vãos do próprio trecho.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Trecho {
    pub caixa: Caixa,
    pub interior: Vao,
    pub frentes: Vec<Frente>,
    /// Chapas de acabamento por fora da caixa (tamponamento). Vazio (o normal) não é gravado.
    #[serde(default, skip_serializing_if = "Acabamentos::e_vazio")]
    pub acabamentos: Acabamentos,
}

/// Os lados de um trecho que levam chapa de acabamento por fora da caixa: o tamponamento (a
/// chapa inteira do lado) e o arremate (a régua que fecha a folga até a parede ou o teto). Ver
/// [`Trecho::acabamentos`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Acabamentos {
    /// Esquerda, direita, superior, inferior (a posição de cada lado é
    /// [`LadoDoTamponamento::indice`]).
    #[serde(default)]
    pub tamponamento: [Option<Tamponamento>; 4],
    /// Esquerdo, direito, superior (a posição de cada lado é [`LadoDoArremate::indice`]). Sem
    /// arremate nenhum, a chave não é gravada: o arquivo de quem não usa o arremate sai igual.
    #[serde(default, skip_serializing_if = "sem_arremate")]
    pub arremate: [Option<Arremate>; 3],
}

/// Se nenhum lado tem arremate (o campo então não é gravado).
fn sem_arremate(arremate: &[Option<Arremate>; 3]) -> bool {
    arremate.iter().all(Option::is_none)
}

impl Acabamentos {
    /// Se nenhum lado tem tamponamento nem arremate (então o trecho não grava nada disto).
    pub fn e_vazio(&self) -> bool {
        self.tamponamento.iter().all(Option::is_none) && sem_arremate(&self.arremate)
    }

    /// O tamponamento do lado `lado`, se há um.
    pub fn do_lado(&self, lado: LadoDoTamponamento) -> Option<Tamponamento> {
        self.tamponamento[lado.indice()]
    }

    /// O tamponamento do primeiro lado marcado (na ordem de [`LadoDoTamponamento::TODOS`]), se
    /// há um: o material e o avanço que a tela mostra para o trecho.
    pub fn primeiro_marcado(&self) -> Option<Tamponamento> {
        LadoDoTamponamento::TODOS
            .iter()
            .find_map(|lado| self.do_lado(*lado))
    }

    /// O arremate do lado `lado`, se há um.
    pub fn arremate_do_lado(&self, lado: LadoDoArremate) -> Option<Arremate> {
        self.arremate[lado.indice()]
    }

    /// O arremate do primeiro lado marcado (na ordem de [`LadoDoArremate::TODOS`]), se há um: a
    /// sobra, o retorno e o material comuns que a tela mostra para o trecho.
    pub fn primeiro_arremate_marcado(&self) -> Option<Arremate> {
        LadoDoArremate::TODOS
            .iter()
            .find_map(|lado| self.arremate_do_lado(*lado))
    }
}

/// Um dos quatro lados que o tamponamento pode vestir: esquerdo e direito (laterais), superior
/// e inferior (a chapa por cima e por baixo da caixa).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LadoDoTamponamento {
    Esquerdo,
    Direito,
    Superior,
    Inferior,
}

impl LadoDoTamponamento {
    /// Os quatro lados, na ordem de [`LadoDoTamponamento::indice`].
    pub const TODOS: [LadoDoTamponamento; 4] = [
        LadoDoTamponamento::Esquerdo,
        LadoDoTamponamento::Direito,
        LadoDoTamponamento::Superior,
        LadoDoTamponamento::Inferior,
    ];

    /// Posição do lado no array de [`Acabamentos::tamponamento`]: 0 esquerdo, 1 direito, 2
    /// superior, 3 inferior.
    pub const fn indice(self) -> usize {
        match self {
            LadoDoTamponamento::Esquerdo => 0,
            LadoDoTamponamento::Direito => 1,
            LadoDoTamponamento::Superior => 2,
            LadoDoTamponamento::Inferior => 3,
        }
    }

    /// O lado da posição `indice` do array, se existe.
    pub const fn de_indice(indice: usize) -> Option<LadoDoTamponamento> {
        match indice {
            0 => Some(LadoDoTamponamento::Esquerdo),
            1 => Some(LadoDoTamponamento::Direito),
            2 => Some(LadoDoTamponamento::Superior),
            3 => Some(LadoDoTamponamento::Inferior),
            _ => None,
        }
    }

    /// Nome do lado para a pessoa ("esquerdo", "direito", "superior", "inferior").
    pub const fn descricao(self) -> &'static str {
        match self {
            LadoDoTamponamento::Esquerdo => "esquerdo",
            LadoDoTamponamento::Direito => "direito",
            LadoDoTamponamento::Superior => "superior",
            LadoDoTamponamento::Inferior => "inferior",
        }
    }
}

/// Uma chapa de tamponamento: o material e o quanto ela passa da frente da caixa.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Tamponamento {
    /// Chapa do tamponamento; `None` = o material da frente do trecho.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material: Option<Id<Material>>,
    /// Quanto passa da frente da caixa (Y negativo); `None` = o padrão do motor
    /// (espessura da frente + 2 mm, mais o avanço das portas de correr por fora do trecho).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avanco_frontal: Option<Medida>,
}

/// Maior avanço frontal aceito para um tamponamento, em mm (ver [`Tamponamento::avanco_frontal`]).
pub const AVANCO_FRONTAL_MAXIMO_MM: f64 = 100.0;

/// Um dos três lados que o arremate pode fechar: a régua entre o móvel e a parede (esquerda e
/// direita) ou o teto (superior). Não há arremate inferior (fica para depois).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LadoDoArremate {
    Esquerdo,
    Direito,
    Superior,
}

impl LadoDoArremate {
    /// Os três lados, na ordem de [`LadoDoArremate::indice`].
    pub const TODOS: [LadoDoArremate; 3] = [
        LadoDoArremate::Esquerdo,
        LadoDoArremate::Direito,
        LadoDoArremate::Superior,
    ];

    /// Posição do lado no array de [`Acabamentos::arremate`]: 0 esquerdo, 1 direito, 2 superior.
    pub const fn indice(self) -> usize {
        match self {
            LadoDoArremate::Esquerdo => 0,
            LadoDoArremate::Direito => 1,
            LadoDoArremate::Superior => 2,
        }
    }

    /// O lado da posição `indice` do array, se existe.
    pub const fn de_indice(indice: usize) -> Option<LadoDoArremate> {
        match indice {
            0 => Some(LadoDoArremate::Esquerdo),
            1 => Some(LadoDoArremate::Direito),
            2 => Some(LadoDoArremate::Superior),
            _ => None,
        }
    }

    /// Nome do lado para a pessoa ("esquerdo", "direito", "superior").
    pub const fn descricao(self) -> &'static str {
        match self {
            LadoDoArremate::Esquerdo => "esquerdo",
            LadoDoArremate::Direito => "direito",
            LadoDoArremate::Superior => "superior",
        }
    }
}

/// Um arremate: a régua de acabamento que fecha a folga entre o móvel e a parede (ou o teto). Vai
/// no plano da frente, com um retorno escondido que a prende no móvel. Ver
/// [`Acabamentos::arremate`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Arremate {
    /// Folga medida em obra: da face de fora do móvel (contando o tamponamento) até a parede/teto.
    pub folga: Medida,
    /// Sobra para recorte em obra, somada só à peça da frente; `None` = padrão
    /// ([`SOBRA_PADRAO_DO_ARREMATE`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sobra: Option<Medida>,
    /// Largura do retorno; `None` = padrão ([`RETORNO_PADRAO_DO_ARREMATE`]); `Some(0)` = sem
    /// retorno.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retorno: Option<Medida>,
    /// Chapa do arremate; `None` = o material da frente do trecho.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material: Option<Id<Material>>,
}

/// A sobra padrão do arremate, quando a receita não diz outra: 10 mm, somada só à peça da frente
/// (o recorte em obra), nunca à medida externa do móvel.
pub const SOBRA_PADRAO_DO_ARREMATE: Medida = Medida::de_um(10 * UM_POR_MM);

/// O retorno padrão do arremate, quando a receita não diz outro: 50 mm.
pub const RETORNO_PADRAO_DO_ARREMATE: Medida = Medida::de_um(50 * UM_POR_MM);

/// Menor folga aceita para um arremate, em mm (zero não fecha folga nenhuma).
pub const FOLGA_MINIMA_DO_ARREMATE_MM: f64 = 0.1;

/// Maior folga aceita para um arremate lateral (esquerdo ou direito), em mm.
pub const FOLGA_MAXIMA_DO_ARREMATE_LATERAL_MM: f64 = 300.0;

/// Maior folga aceita para um arremate superior, em mm.
pub const FOLGA_MAXIMA_DO_ARREMATE_SUPERIOR_MM: f64 = 600.0;

/// Maior sobra aceita, em mm.
pub const SOBRA_MAXIMA_DO_ARREMATE_MM: f64 = 50.0;

/// Maior retorno aceito, em mm.
pub const RETORNO_MAXIMO_DO_ARREMATE_MM: f64 = 150.0;

/// Os dois lados de um trecho que encostam num canto, `[esquerdo, direito]`. O trecho que
/// **para** num canto encosta pela lateral dada por `virada` do outro (virada `Direita` → lado
/// esquerdo; `Esquerda` → direito, como em `canto::lateral_da_ponta`); o que **passa** encosta
/// pelo lado `virada` (`Esquerda` → esquerdo; `Direita` → direito). No U o trecho do meio passa
/// nos dois cantos, então tem os dois lados. Fora de canto, `[false, false]`.
pub fn lados_de_canto(receita: &Receita, indice: usize) -> [bool; 2] {
    let mut lados = [false; 2];
    for (i, canto) in receita.cantos.iter().enumerate() {
        let (passa, para) = match canto.passa {
            Passa::Primeiro => (i, i + 1),
            Passa::Segundo => (i + 1, i),
        };
        let lado = if indice == para {
            match canto.virada {
                Lado::Direita => 0,
                Lado::Esquerda => 1,
            }
        } else if indice == passa {
            match canto.virada {
                Lado::Esquerda => 0,
                Lado::Direita => 1,
            }
        } else {
            continue;
        };
        lados[lado] = true;
    }
    lados
}

/// Os lados de canto em que o trecho **passa** (chega à parede): `[esquerdo, direito]`, pela
/// virada do canto (`Esquerda` → esquerdo; `Direita` → direito). É a ponta de canto de quem passa
/// que fica contra a parede. Num canto em que o trecho para, ou fora dele, é `false`.
pub fn lados_de_passagem(receita: &Receita, indice: usize) -> [bool; 2] {
    let mut lados = [false; 2];
    for (i, canto) in receita.cantos.iter().enumerate() {
        let passa = match canto.passa {
            Passa::Primeiro => i,
            Passa::Segundo => i + 1,
        };
        if passa == indice {
            lados[match canto.virada {
                Lado::Esquerda => 0,
                Lado::Direita => 1,
            }] = true;
        }
    }
    lados
}

/// Por que um lado do trecho não pode levar tamponamento nesta receita. A frase é o `Display`:
/// a validação, o motor (pendência) e o editor (motivo) dizem a mesma coisa.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecusaDoTamponamento {
    /// O lado encosta no canto: a outra peça do canto ocupa a face.
    NoCanto {
        trecho: usize,
        lado: LadoDoTamponamento,
    },
    /// Inferior fora de móvel suspenso: com pés ou rodapé o rodapé ocupa o lugar; no chão não há
    /// espaço.
    InferiorSemSuspenso { trecho: usize },
    /// O trecho que para no canto (`vizinho`) é mais alto que o que passa (superior) ou tem a
    /// base mais baixa (inferior): a chapa do que passa bateria nele.
    AlturaNoCanto {
        trecho: usize,
        vizinho: usize,
        lado: LadoDoTamponamento,
    },
}

impl RecusaDoTamponamento {
    /// O motivo em poucas palavras, para a linha de lados do painel ("canto", "só em aéreo").
    pub const fn resumo(self) -> &'static str {
        match self {
            RecusaDoTamponamento::NoCanto { .. } => "canto",
            RecusaDoTamponamento::InferiorSemSuspenso { .. } => "só em aéreo",
            RecusaDoTamponamento::AlturaNoCanto { .. } => "altura do canto",
        }
    }
}

impl fmt::Display for RecusaDoTamponamento {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            RecusaDoTamponamento::NoCanto { trecho, lado } => write!(
                f,
                "o lado {} do trecho {} encosta no canto e não leva tamponamento",
                lado.descricao(),
                nome_do_trecho(trecho)
            ),
            RecusaDoTamponamento::InferiorSemSuspenso { trecho } => write!(
                f,
                "o tamponamento inferior do trecho {} só vai em móvel suspenso (aéreo); \
                 com pés ou rodapé, o rodapé ocupa o lugar",
                nome_do_trecho(trecho)
            ),
            RecusaDoTamponamento::AlturaNoCanto {
                trecho,
                vizinho,
                lado,
            } => {
                let (passa, para) = (nome_do_trecho(trecho), nome_do_trecho(vizinho));
                match lado {
                    LadoDoTamponamento::Inferior => write!(
                        f,
                        "o trecho {para} tem a base mais baixa que o {passa} no canto: o \
                         tamponamento inferior do {passa} bateria nele"
                    ),
                    _ => write!(
                        f,
                        "o trecho {para} é mais alto que o {passa} no canto: o tamponamento {} \
                         do {passa} bateria nele",
                        lado.descricao()
                    ),
                }
            }
        }
    }
}

/// Por que o lado `lado` do trecho `trecho` não pode levar tamponamento nesta receita, ou `None`
/// se pode. É a regra que a validação, o motor e o editor usam:
///
/// - lado de canto (ver [`lados_de_canto`]);
/// - inferior fora de móvel suspenso;
/// - superior do trecho que passa num canto, quando o que para nele é mais alto que ele; e
///   inferior, quando o que para nele tem a base mais baixa (a chapa bateria no vizinho).
pub fn recusa_do_tamponamento(
    receita: &Receita,
    trecho: usize,
    lado: LadoDoTamponamento,
) -> Option<RecusaDoTamponamento> {
    let t = receita.trechos.get(trecho)?;
    let [no_esquerdo, no_direito] = lados_de_canto(receita, trecho);
    let no_canto = match lado {
        LadoDoTamponamento::Esquerdo => no_esquerdo,
        LadoDoTamponamento::Direito => no_direito,
        LadoDoTamponamento::Superior | LadoDoTamponamento::Inferior => false,
    };
    if no_canto {
        return Some(RecusaDoTamponamento::NoCanto { trecho, lado });
    }
    if lado == LadoDoTamponamento::Inferior && !matches!(t.caixa.base, Base::Suspenso) {
        return Some(RecusaDoTamponamento::InferiorSemSuspenso { trecho });
    }
    for (k, canto) in receita.cantos.iter().enumerate() {
        let (passa, para) = match canto.passa {
            Passa::Primeiro => (k, k + 1),
            Passa::Segundo => (k + 1, k),
        };
        if passa != trecho {
            continue;
        }
        let Some(vizinho) = receita.trechos.get(para) else {
            continue;
        };
        let alto = match lado {
            LadoDoTamponamento::Superior => vizinho.face_de_cima() > t.face_de_cima(),
            LadoDoTamponamento::Inferior => vizinho.face_de_baixo() < t.face_de_baixo(),
            LadoDoTamponamento::Esquerdo | LadoDoTamponamento::Direito => false,
        };
        if alto {
            return Some(RecusaDoTamponamento::AlturaNoCanto {
                trecho,
                vizinho: para,
                lado,
            });
        }
    }
    None
}

/// Por que um lado do trecho não pode levar arremate nesta receita. A frase é o `Display`: a
/// validação, o motor (pendência) e o editor (motivo) dizem a mesma coisa.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecusaDoArremate {
    /// O lado (esquerdo ou direito) encosta no canto: a outra peça do canto ocupa a face.
    NoCanto { trecho: usize, lado: LadoDoArremate },
    /// O superior do trecho que passa num canto, quando o que para nele é mais alto: a régua do
    /// que passa atravessaria a caixa do que para.
    AlturaNoCanto { trecho: usize, vizinho: usize },
    /// O superior de um trecho que está num canto diagonal (o que passa ou o que para). O canto
    /// diagonal ainda não tem arremate superior: a régua não sairia contra a parede certa.
    CantoDiagonal { trecho: usize },
}

impl fmt::Display for RecusaDoArremate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            RecusaDoArremate::NoCanto { trecho, lado } => write!(
                f,
                "o lado {} do trecho {} encosta no canto e não leva arremate",
                lado.descricao(),
                nome_do_trecho(trecho)
            ),
            RecusaDoArremate::CantoDiagonal { .. } => {
                write!(f, "o canto diagonal ainda não leva arremate superior")
            }
            RecusaDoArremate::AlturaNoCanto { trecho, vizinho } => write!(
                f,
                "o trecho {} é mais alto que o {} no canto: o arremate superior do {} \
                 atravessaria o {}",
                nome_do_trecho(vizinho),
                nome_do_trecho(trecho),
                nome_do_trecho(trecho),
                nome_do_trecho(vizinho)
            ),
        }
    }
}

/// Se o trecho participa de um canto diagonal, seja o que passa, seja o que para. O canto `i` liga
/// os trechos `i` e `i + 1` (como em [`lados_de_canto`]).
fn no_canto_diagonal(receita: &Receita, trecho: usize) -> bool {
    receita
        .cantos
        .iter()
        .enumerate()
        .any(|(i, c)| matches!(c.tipo, TipoDeCanto::Diagonal) && (trecho == i || trecho == i + 1))
}

/// Por que o lado `lado` do trecho `trecho` não pode levar arremate nesta receita, ou `None` se
/// pode. É a regra que a validação, o motor e o editor usam:
///
/// - lado de canto (esquerdo ou direito, ver [`lados_de_canto`]), a mesma regra do tamponamento;
/// - superior de qualquer trecho de um canto diagonal: o canto diagonal ainda não leva arremate
///   superior;
/// - superior do trecho que passa num canto, quando o trecho que para nele tem o topo mais alto.
///   O topo é a face de cima da caixa mais a espessura do tamponamento superior que sai (ver
///   `topo_com_tamponamento`); a chapa do arremate não entra na conta. `espessura_de` dá a
///   espessura de um material de chapa (`None` se não é chapa ou não existe: conta zero).
///   Topos iguais não recusam: o que para encosta no que passa, sem colidir.
pub fn recusa_do_arremate(
    receita: &Receita,
    trecho: usize,
    lado: LadoDoArremate,
    espessura_de: &dyn Fn(Id<Material>) -> Option<Medida>,
) -> Option<RecusaDoArremate> {
    receita.trechos.get(trecho)?;
    let [no_esquerdo, no_direito] = lados_de_canto(receita, trecho);
    let no_canto = match lado {
        LadoDoArremate::Esquerdo => no_esquerdo,
        LadoDoArremate::Direito => no_direito,
        LadoDoArremate::Superior => false,
    };
    if no_canto {
        return Some(RecusaDoArremate::NoCanto { trecho, lado });
    }
    if lado != LadoDoArremate::Superior {
        return None;
    }
    if no_canto_diagonal(receita, trecho) {
        return Some(RecusaDoArremate::CantoDiagonal { trecho });
    }
    for (k, canto) in receita.cantos.iter().enumerate() {
        let (passa, para) = match canto.passa {
            Passa::Primeiro => (k, k + 1),
            Passa::Segundo => (k + 1, k),
        };
        if passa != trecho {
            continue;
        }
        if receita.trechos.get(para).is_none() {
            continue;
        }
        let (topo_v, topo_t) = (
            topo_com_tamponamento(receita, para, espessura_de),
            topo_com_tamponamento(receita, trecho, espessura_de),
        );
        if topo_v > topo_t {
            return Some(RecusaDoArremate::AlturaNoCanto {
                trecho,
                vizinho: para,
            });
        }
    }
    None
}

/// O topo do trecho `indice` para a regra do arremate: a face de cima da caixa mais a espessura
/// do tamponamento superior, se ele sai (existe, não é recusado e o material é chapa). Material
/// que `espessura_de` não dá conta como zero. Sem receita no índice, zero.
fn topo_com_tamponamento(
    receita: &Receita,
    indice: usize,
    espessura_de: &dyn Fn(Id<Material>) -> Option<Medida>,
) -> Medida {
    let Some(t) = receita.trechos.get(indice) else {
        return Medida::ZERO;
    };
    let espessura = match t.acabamentos.do_lado(LadoDoTamponamento::Superior) {
        Some(tamp)
            if recusa_do_tamponamento(receita, indice, LadoDoTamponamento::Superior).is_none() =>
        {
            espessura_de(tamp.material.unwrap_or(t.caixa.material_frente)).unwrap_or(Medida::ZERO)
        }
        _ => Medida::ZERO,
    };
    t.face_de_cima() + espessura
}

impl Base {
    /// Altura da base (pés ou rodapé), onde a caixa começa: zero no chão e no suspenso.
    pub fn altura_da_base(&self) -> Medida {
        match self {
            Base::Pes { altura, .. } | Base::Rodape { altura, .. } => altura.arredondar_decimo(),
            Base::Chao | Base::Suspenso => Medida::ZERO,
        }
    }
}

impl Trecho {
    /// A face de baixo da caixa: a altura da base (zero no chão e no suspenso).
    pub fn face_de_baixo(&self) -> Medida {
        self.caixa.base.altura_da_base()
    }

    /// A face de cima da caixa: a face de baixo mais a altura da caixa (sem os pés ou o rodapé).
    pub fn face_de_cima(&self) -> Medida {
        self.face_de_baixo() + self.caixa.altura.arredondar_decimo()
    }
}

impl Trecho {
    /// Números de nó do trecho (vãos, itens e frentes), na ordem em que aparecem.
    pub fn nos(&self) -> Vec<u32> {
        let mut nos = Vec::new();
        self.interior.coletar_nos(&mut nos);
        nos.extend(self.frentes.iter().map(|f| f.no));
        nos
    }

    /// Números de nó dos vãos do trecho (os que uma frente dele pode cobrir).
    pub fn nos_de_vao(&self) -> Vec<u32> {
        let mut nos = Vec::new();
        self.interior.coletar_nos_de_vao(&mut nos);
        nos
    }

    /// Se o nó `no` (vão, item ou frente) é deste trecho.
    pub fn tem_no(&self, no: u32) -> bool {
        self.nos().contains(&no)
    }
}

/// De que lado um trecho encosta no outro, visto de frente para o trecho que passa.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Lado {
    /// Na extremidade de X = 0 do trecho que passa (à esquerda de quem está de frente).
    Esquerda,
    /// Na extremidade de X = largura do trecho que passa (à direita de quem está de frente).
    Direita,
}

/// Qual dos dois trechos de um canto chega até a parede (passa pelo canto) e qual para na
/// frente dele. "Primeiro" é o trecho de índice `i`; "Segundo" é o de índice `i + 1`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Passa {
    Primeiro,
    Segundo,
}

/// Tipo de canto. No canto cego o trecho que para fica encostado na frente do que passa e a parte
/// do canto atrás dele não tem acesso (régua em [`Canto::regua`]). No canto aberto (F2c) o trecho
/// que PARA não tem lateral no canto: o vão do canto é um só, recebe a prateleira de canto em L
/// e o reforço de canto, e a régua é a coluna de canto ([`Canto::regua_efetiva`]): a mesma folga
/// e a mesma peça do cego, ao lado do reforço.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TipoDeCanto {
    Cego,
    Aberto,
    /// Módulo de canto com frente a 45° (uma porta girada que liga a quina de fora de P à quina
    /// de fora de S). Sem régua: a régua gravada não vale ([`Canto::regua_efetiva`]). O motor é
    /// que confere se o móvel serve; quando não serve, o canto sai como aberto, com pendência.
    Diagonal,
}

/// Maior folga de régua de um canto, em mm (ver [`Canto::regua`]).
pub const REGUA_MAXIMA_MM: f64 = 300.0;

/// Por que a lista de cantos não serve para um móvel de `trechos` trechos, ou `None` se serve.
/// É a regra que a validação do projeto usa e que a edição do canto (sessão) confere antes de
/// mudar a receita: um canto por par de trechos vizinhos, em U o do meio passa nos dois e os
/// lados são diferentes, e a régua fica entre 0 e [`REGUA_MAXIMA_MM`]. O canto cego e o aberto
/// são aceitos com as mesmas regras; a compatibilidade dos trechos de um canto aberto é do motor.
pub fn motivo_de_canto_invalido(trechos: usize, cantos: &[Canto]) -> Option<&'static str> {
    if cantos.len() != trechos.saturating_sub(1) {
        return Some(if trechos == 1 {
            "um móvel de um trecho não leva canto"
        } else {
            "cada par de trechos vizinhos precisa de um canto"
        });
    }
    if trechos == 3 {
        let (a, b) = (cantos[0], cantos[1]);
        if a.passa != Passa::Segundo || b.passa != Passa::Primeiro {
            return Some("em U, o trecho do meio tem que passar nos dois cantos");
        }
        if a.virada == b.virada {
            return Some("em U, os dois cantos têm que ser de lados diferentes");
        }
    }
    if cantos.iter().any(|c| {
        c.regua < Medida::ZERO || c.regua > Medida::de_mm(REGUA_MAXIMA_MM).unwrap_or(Medida::ZERO)
    }) {
        return Some("a régua do canto fica entre 0 e 300 mm");
    }
    None
}

/// O mínimo de `t = wP − dS` do canto diagonal (onda 3, I2): abaixo disso a porta e as dobradiças
/// não cabem. Vale para a inserção, para a troca pelo painel e para o motor (que recusa o canto).
pub const T_MINIMO_DO_DIAGONAL: Medida = Medida::de_decimos(1500);

/// A largura mínima do trecho que para (S) no canto diagonal. Também é o mínimo do trecho que para
/// num canto cego, sem parte cega (`conferir_larguras_do_canto`, no editor): se este valor mudar,
/// o desse caso muda junto.
pub const LARGURA_MINIMA_DO_DIAGONAL_QUE_PARA: Medida = Medida::de_decimos(1200);

/// O ângulo da frente do canto diagonal, `atan2(wS, t)`, em graus: entre estes dois limites (I2).
/// Fora deles a porta fica quase paralela a S (perto de 90°) ou quase na lateral de P.
pub const ANGULO_MINIMO_DA_FRENTE_DIAGONAL: f64 = 30.0;
/// Ver [`ANGULO_MINIMO_DA_FRENTE_DIAGONAL`].
pub const ANGULO_MAXIMO_DA_FRENTE_DIAGONAL: f64 = 60.0;

/// Por que as larguras de um canto diagonal não valem (ver [`recusa_do_diagonal`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RecusaDoDiagonal {
    /// A largura de P não passa da profundidade de S.
    NaoPassa {
        /// A profundidade de S, arredondada ao décimo.
        profundidade_s: Medida,
    },
    /// A largura de S fica abaixo de [`LARGURA_MINIMA_DO_DIAGONAL_QUE_PARA`].
    LarguraDeSPequena,
    /// `t = wP − dS` fica abaixo de [`T_MINIMO_DO_DIAGONAL`].
    TPequeno {
        t: Medida,
        /// A profundidade de S, arredondada ao décimo.
        profundidade_s: Medida,
    },
    /// A frente sairia fora de [`ANGULO_MINIMO_DA_FRENTE_DIAGONAL`] a
    /// [`ANGULO_MAXIMO_DA_FRENTE_DIAGONAL`].
    Angulo { graus: f64 },
}

/// As regras de medida do canto diagonal, numa só função para a inserção, a troca pelo painel e
/// o motor (I2, M3). As três medidas são as do trecho que passa (`largura_p`), a profundidade e a
/// largura do que para (`profundidade_s`, `largura_s`). Elas entram arredondadas ao décimo, como
/// no motor. `None` quando o canto vale.
pub fn recusa_do_diagonal(
    largura_p: Medida,
    profundidade_s: Medida,
    largura_s: Medida,
) -> Option<RecusaDoDiagonal> {
    let w_p = largura_p.arredondar_decimo();
    let d_s = profundidade_s.arredondar_decimo();
    let w_s = largura_s.arredondar_decimo();
    if w_p <= d_s {
        return Some(RecusaDoDiagonal::NaoPassa {
            profundidade_s: d_s,
        });
    }
    if w_s < LARGURA_MINIMA_DO_DIAGONAL_QUE_PARA {
        return Some(RecusaDoDiagonal::LarguraDeSPequena);
    }
    let t = w_p - d_s;
    if t < T_MINIMO_DO_DIAGONAL {
        return Some(RecusaDoDiagonal::TPequeno {
            t,
            profundidade_s: d_s,
        });
    }
    let graus = f64::atan2(w_s.mm(), t.mm()).to_degrees();
    if !(ANGULO_MINIMO_DA_FRENTE_DIAGONAL..=ANGULO_MAXIMO_DA_FRENTE_DIAGONAL).contains(&graus) {
        return Some(RecusaDoDiagonal::Angulo { graus });
    }
    None
}

/// Canto entre dois trechos vizinhos de uma receita em L ou U.
///
/// **Geometria (F2a).** Cada trecho é calculado reto, com a origem no canto frontal-esquerdo
/// do próprio trecho (X = 0, Y = 0, Z = 0; a frente em Y = 0). O trecho que passa fica na
/// origem. O que para fica na frente dele (Y negativo), com as costas na parede do lado de
/// `virada`, e o motor o gira 90° e o posiciona no fim. A folga de `regua` (mm) separa a frente
/// do que passa da ponta do que para: sem peça, fica aberta (ver a especificação do F2a).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Canto {
    /// De que lado o trecho que para encosta no que passa.
    pub virada: Lado,
    /// Qual dos dois trechos passa pelo canto.
    pub passa: Passa,
    /// Tipo do canto.
    pub tipo: TipoDeCanto,
    /// Folga entre a frente do que passa e o que para (0 = encostado). Entre 0 e
    /// [`REGUA_MAXIMA_MM`]. No canto aberto é a coluna de canto: a mesma folga e a mesma peça do
    /// cego ([`Canto::regua_efetiva`]). No canto diagonal não vale (a régua efetiva é zero).
    /// Fica gravada nos três tipos (voltar a cego ou aberto recupera o valor).
    pub regua: Medida,
}

impl Canto {
    /// A folga que vale na geometria: `regua` no cego e no aberto (no aberto é a coluna de canto,
    /// a mesma folga e a mesma peça do cego, ao lado do reforço); zero no diagonal, que não tem
    /// régua (a frente a 45° encosta na quina).
    #[must_use]
    pub fn regua_efetiva(&self) -> Medida {
        match self.tipo {
            TipoDeCanto::Cego | TipoDeCanto::Aberto => self.regua,
            TipoDeCanto::Diagonal => Medida::ZERO,
        }
    }
}

/// A caixa do móvel. A espessura de cada chapa vem do material.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Caixa {
    pub largura: Medida,
    /// Sem os pés ou o rodapé.
    pub altura: Medida,
    /// Sem a porta.
    pub profundidade: Medida,
    /// Material do tipo chapa das peças da caixa.
    pub material_caixa: Id<Material>,
    /// Material do tipo chapa do fundo.
    pub material_fundo: Id<Material>,
    /// Material do tipo chapa das frentes.
    pub material_frente: Id<Material>,
    /// Fita (material do tipo fita) que o motor aplica nas peças da caixa.
    pub material_fita_caixa: Option<Id<Material>>,
    /// Fita (material do tipo fita) que o motor aplica nas frentes.
    pub material_fita_frente: Option<Id<Material>>,
    pub tampo: Tampo,
    pub base: Base,
    /// Esquerda, direita: define fita e tamponamento.
    pub lateral_a_vista: [bool; 2],
}

/// Como a caixa fecha em cima.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum Tampo {
    /// Tampo inteiro.
    Inteiro,
    /// Travessas frontal e traseira, para receber tampo de pedra ou MDF por cima.
    Travessas { largura: Medida },
    /// Sem tampo.
    Nenhum,
}

/// Como a caixa apoia embaixo.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum Base {
    /// Pés reguláveis, com rodapé de encaixe na frente, recuado `recuo_rodape` da frente da
    /// caixa (a altura do rodapé é a dos pés).
    Pes {
        altura: Medida,
        recuo_rodape: Medida,
    },
    /// Rodapé de chapa recuado da frente.
    Rodape { altura: Medida, recuo: Medida },
    /// Direto no chão.
    Chao,
    /// Preso na parede (aéreo).
    Suspenso,
}

/// Um vão do interior: livre (com itens) ou dividido em partes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Vao {
    pub no: u32,
    pub conteudo: Conteudo,
}

impl Vao {
    fn coletar_nos(&self, nos: &mut Vec<u32>) {
        nos.push(self.no);
        match &self.conteudo {
            Conteudo::Livre(itens) => nos.extend(itens.iter().map(Item::no)),
            Conteudo::Dividido { partes, .. } => {
                for parte in partes {
                    parte.vao.coletar_nos(nos);
                }
            }
        }
    }

    fn coletar_nos_de_vao(&self, nos: &mut Vec<u32>) {
        nos.push(self.no);
        if let Conteudo::Dividido { partes, .. } = &self.conteudo {
            for parte in partes {
                parte.vao.coletar_nos_de_vao(nos);
            }
        }
    }

    /// Quantos níveis de vão há a partir deste (este conta 1; um vão dividido soma o nível
    /// da parte mais funda). Ver
    /// [`PROFUNDIDADE_MAXIMA_VAOS`](crate::PROFUNDIDADE_MAXIMA_VAOS).
    pub fn profundidade(&self) -> usize {
        match &self.conteudo {
            Conteudo::Livre(_) => 1,
            Conteudo::Dividido { partes, .. } => {
                1 + partes
                    .iter()
                    .map(|p| p.vao.profundidade())
                    .max()
                    .unwrap_or(0)
            }
        }
    }
}

/// Uma parte de um vão dividido: o tamanho dela e o vão que ela forma.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Parte {
    pub tamanho: Tamanho,
    pub vao: Vao,
}

impl Parte {
    pub fn nova(tamanho: Tamanho, vao: Vao) -> Self {
        Parte { tamanho, vao }
    }
}

/// O que há dentro de um vão.
///
/// No JSON: `{"tipo": "livre", "valor": [...]}` ou
/// `{"tipo": "dividido", "valor": {"sentido": ..., "partes": [{"tamanho": ..., "vao": ...}]}}`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "tipo", content = "valor", rename_all = "snake_case")]
pub enum Conteudo {
    Livre(Vec<Item>),
    /// Partes na ordem: da esquerda para a direita (vertical) ou de cima para baixo
    /// (horizontal). A sobra do arredondamento vai para a última parte.
    Dividido {
        sentido: Sentido,
        partes: Vec<Parte>,
    },
}

/// Sentido da divisão de um vão.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sentido {
    /// Divisórias verticais: as partes ficam lado a lado, ao longo da largura.
    Vertical,
    /// Divisões horizontais: as partes ficam empilhadas, ao longo da altura.
    Horizontal,
}

/// Tamanho de uma parte: fixo, ou uma proporção da sobra (peso relativo entre as partes
/// proporcionais).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "tipo", content = "valor", rename_all = "snake_case")]
pub enum Tamanho {
    Fixo(Medida),
    Proporcao(u16),
}

/// Item colocado num vão livre.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum Item {
    /// Prateleira fixa; `altura` é a posição da face de cima, a partir do fundo do vão.
    PrateleiraFixa { no: u32, altura: Tamanho },
    /// Prateleiras reguláveis distribuídas por igual; `recuo` a partir da frente.
    PrateleirasRegulaveis {
        no: u32,
        quantidade: u8,
        recuo: Medida,
    },
    /// Gaveteiro; frentes de cima para baixo, a sobra vai para a última. `puxador` vai
    /// centralizado em cada frente de gaveta (`None` = sem puxador, a não ser que a frente que
    /// cobre exatamente este vão traga um).
    Gaveteiro {
        no: u32,
        frentes: Vec<Tamanho>,
        corredica: Id<ItemFerragem>,
        puxador: Option<Id<ItemFerragem>>,
        /// Medidas de construção deste gaveteiro que diferem do padrão do móvel. Vazia (o
        /// normal) = tudo do padrão, e então nem é gravada no arquivo.
        #[serde(default, skip_serializing_if = "ConstrucaoDoGaveteiro::vazia")]
        construcao: ConstrucaoDoGaveteiro,
    },
    /// Ferragem de canto (carrossel, meia-lua ou canto mágico) num vão livre do canto: não gera
    /// chapa, só furos nas peças do vão (base e tampo, ou a lateral da abertura). O item tem a
    /// regra [`RegraFuracao::FerragemDeCanto`](crate::RegraFuracao::FerragemDeCanto).
    ///
    /// Decisão de conflito (política do gerente): o vão com ferragem de canto leva só ela. Outro
    /// item no mesmo vão (prateleiras, gaveteiro) é conflito, e a mensagem diz "a ferragem de
    /// canto pede o vão só para ela". As prateleiras atravessariam a ferragem.
    FerragemDeCanto { no: u32, item: Id<ItemFerragem> },
    /// Cabideiro: um tubo (oblongo, de metal) preso por suportes nas faces laterais do vão. Só
    /// cabe num vão folha vazio (é o único item dele). `tubo` e `suporte` são itens do catálogo
    /// do projeto; `suporte` = `None` é o tubo sem suporte (o motor avisa). `distancia_topo` vai
    /// do eixo do tubo até a face de baixo da peça de cima do vão; `None` = a da regra do tubo.
    Cabideiro {
        no: u32,
        tubo: Id<ItemFerragem>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        suporte: Option<Id<ItemFerragem>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        distancia_topo: Option<Medida>,
    },
}

/// Maior valor aceito em cada medida de [`ConstrucaoDoGaveteiro`] (1 m: nenhuma folga, recuo ou
/// altura mínima de caixa de gaveta chega perto disso; o limite só barra o erro de digitação,
/// como "7200" cm no lugar de "72"). A validação recusa mais que isto com
/// [`Erro::ForaDaFaixa`](crate::Erro::ForaDaFaixa).
pub const MEDIDA_MAXIMA_DA_CONSTRUCAO_DO_GAVETEIRO: Medida = Medida::de_decimos(10_000);

/// Medidas de construção de um gaveteiro que sobrescrevem o padrão do móvel
/// (`receita.padrao`). `None` em um campo = usa o padrão. Ver [`ConstrucaoDoGaveteiro::efetiva`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ConstrucaoDoGaveteiro {
    /// Material (chapa) das laterais, da contrafrente e da traseira da gaveta; a espessura vem
    /// dele. `None` = o `material_caixa` do trecho.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material_caixa: Option<Id<Material>>,
    /// Material (chapa) do fundo da gaveta. `None` = o `material_fundo` do trecho.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material_fundo: Option<Id<Material>>,
    /// Sobrescreve `padrao.gaveta.recuo_baixo`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recuo_baixo: Option<Medida>,
    /// Sobrescreve `padrao.gaveta.recuo_cima`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recuo_cima: Option<Medida>,
    /// Sobrescreve `padrao.gaveta.folga_vao`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folga_vao: Option<Medida>,
    /// Sobrescreve `padrao.gaveta.altura_minima` (maior que zero).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub altura_minima: Option<Medida>,
    /// Sobrescreve `padrao.folgas.entre_gavetas` só neste gaveteiro.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folga_entre_frentes: Option<Medida>,
    /// A caixa da gaveta (e a corrediça) começa este tanto atrás da posição de fábrica; o
    /// comprimento nominal da corrediça é escolhido na profundidade que sobra. `None` = zero.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recuo_frontal: Option<Medida>,
}

/// Os valores finais da construção de um gaveteiro: o que o motor e a tela usam, já com o
/// padrão do móvel nos campos sem sobrescrita.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ConstrucaoEfetiva {
    pub material_caixa: Id<Material>,
    pub material_fundo: Id<Material>,
    pub recuo_baixo: Medida,
    pub recuo_cima: Medida,
    pub folga_vao: Medida,
    pub altura_minima: Medida,
    pub folga_entre_frentes: Medida,
    pub recuo_frontal: Medida,
}

impl ConstrucaoDoGaveteiro {
    /// Se nenhum campo foi sobrescrito (então o gaveteiro não grava nada disto).
    pub const fn vazia(&self) -> bool {
        self.material_caixa.is_none()
            && self.material_fundo.is_none()
            && self.recuo_baixo.is_none()
            && self.recuo_cima.is_none()
            && self.folga_vao.is_none()
            && self.altura_minima.is_none()
            && self.folga_entre_frentes.is_none()
            && self.recuo_frontal.is_none()
    }

    /// Os valores finais: cada campo sobrescrito, ou o do padrão do móvel (`padrao.gaveta`,
    /// `padrao.folgas.entre_gavetas`) e os materiais da caixa do trecho. Sem arredondamento: o
    /// motor arredonda como sempre fez.
    pub fn efetiva(&self, padrao: &PadraoConstrutivo, caixa: &Caixa) -> ConstrucaoEfetiva {
        ConstrucaoEfetiva {
            material_caixa: self.material_caixa.unwrap_or(caixa.material_caixa),
            material_fundo: self.material_fundo.unwrap_or(caixa.material_fundo),
            recuo_baixo: self.recuo_baixo.unwrap_or(padrao.gaveta.recuo_baixo),
            recuo_cima: self.recuo_cima.unwrap_or(padrao.gaveta.recuo_cima),
            folga_vao: self.folga_vao.unwrap_or(padrao.gaveta.folga_vao),
            altura_minima: self.altura_minima.unwrap_or(padrao.gaveta.altura_minima),
            folga_entre_frentes: self
                .folga_entre_frentes
                .unwrap_or(padrao.folgas.entre_gavetas),
            recuo_frontal: self.recuo_frontal.unwrap_or(Medida::ZERO),
        }
    }
}

impl Item {
    /// Número de nó do item.
    pub const fn no(&self) -> u32 {
        match self {
            Item::PrateleiraFixa { no, .. }
            | Item::PrateleirasRegulaveis { no, .. }
            | Item::Gaveteiro { no, .. }
            | Item::FerragemDeCanto { no, .. }
            | Item::Cabideiro { no, .. } => *no,
        }
    }
}

/// Uma frente que cobre um ou mais vãos.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Frente {
    pub no: u32,
    /// Nós de vão cobertos por esta frente (precisam existir no interior).
    pub cobre: Vec<u32>,
    pub tipo: TipoFrente,
    pub sobreposicao: Sobreposicao,
    pub dobradica: Option<Id<ItemFerragem>>,
    pub puxador: Option<Id<ItemFerragem>>,
    /// Pistão a gás (articulador) da frente basculante: um em cada lateral. Só a frente
    /// basculante usa; ausente no JSON vale `None`, e `None` não é gravado.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pistao: Option<Id<ItemFerragem>>,
    /// Dobradiça de ligação entre as duas folhas da porta de canto (a folha de P e a de S).
    /// Só a frente [`TipoFrente::PortaDeCanto`] usa; ausente no JSON vale `None`, e `None` não é
    /// gravado.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ligacao: Option<Id<ItemFerragem>>,
    /// As folhas da porta de correr. Só a frente [`TipoFrente::Correr`] usa (e precisa dele); a
    /// validação recusa o contrário. Ausente no JSON vale `None`, e `None` não é gravado.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub correr: Option<FolhasDeCorrer>,
}

/// Menor número de folhas de uma frente de correr.
pub const FOLHAS_MINIMAS: usize = 2;
/// Maior número de folhas de uma frente de correr (limite do programador: seis folhas já são
/// mais do que um vão de móvel comporta; o limite barra o erro de digitação).
pub const FOLHAS_MAXIMAS: usize = 6;

/// Onde o trilho e as folhas da porta de correr ficam em relação à caixa.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MontagemCorrer {
    /// **Por dentro da caixa**: o trilho vai entre o tampo e a base, as folhas entre as
    /// laterais, e o interior do vão recua para dar lugar a ele.
    #[default]
    Interna,
    /// **Por fora da caixa**: as folhas correm na frente das laterais (em Y negativo, como a
    /// porta de abrir sobreposta) e o trilho fica na parte do tampo e da base que **avança**
    /// para a frente da caixa; o interior não muda. Só vale para um vão que vai da base ao
    /// tampo.
    Externa,
}

impl MontagemCorrer {
    /// Se é a montagem por dentro (a inicial).
    pub const fn e_interna(&self) -> bool {
        matches!(self, MontagemCorrer::Interna)
    }
}

/// As folhas de uma frente de correr e o trilho e as roldanas que a movem.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FolhasDeCorrer {
    pub montagem: MontagemCorrer,
    /// Uma entrada por folha, da esquerda para a direita (de [`FOLHAS_MINIMAS`] a
    /// [`FOLHAS_MAXIMAS`]). [`Tamanho::Fixo`] é a largura da folha; [`Tamanho::Proporcao`]
    /// divide o que sobra entre as folhas proporcionais.
    pub larguras: Vec<Tamanho>,
    /// O trilho (item com regra [`RegraFuracao::Trilho`](crate::RegraFuracao::Trilho)). `None`
    /// = o motor gera as folhas e relata a pendência da falta do trilho.
    pub trilho: Option<Id<ItemFerragem>>,
    /// O kit de roldanas, um por folha (item de regra sem furação). `None` = folhas sem
    /// roldanas.
    pub roldanas: Option<Id<ItemFerragem>>,
}

/// Lado de uma porta, definido pelo lado das dobradiças (visto de frente).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LadoPorta {
    Esquerda,
    Direita,
}

/// Tipo de frente.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "tipo", rename_all = "snake_case")]
pub enum TipoFrente {
    /// Porta de abrir, com as dobradiças do lado indicado.
    Porta {
        lado: LadoPorta,
    },
    ParDePortas,
    Basculante,
    Fixa,
    /// Vão aberto, sem frente.
    Aberto,
    /// Portas de correr (duas ou mais folhas num trilho): os dados ficam em
    /// [`Frente::correr`].
    Correr,
    /// Porta do vão do canto do trecho que passa (P). No canto **aberto** sai em L: a folha de P
    /// e a folha de S (a do trecho que para) unidas pela dobradiça de ligação
    /// ([`Frente::ligacao`]). No canto **cego** sai só a folha de P, na parte visível do vão.
    PortaDeCanto,
}

/// Como a frente fica em relação à caixa.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sobreposicao {
    Total,
    Meia,
    Embutida,
}

/// A transformação de um trecho que para (S), encostado na frente do ancora (P) com a folga
/// `regua` entre as duas. Em P, a frente fica em Y = 0 e o corpo em Y positivo; S fica em
/// Y negativo, com as costas na parede do lado de `virada` (X = 0 ou X = largura de P) e a
/// frente de S apontando para dentro do móvel. Os eixos de S são 90° de P (determinante +1);
/// a altura (Z) não muda. Ver a especificação do F2a e os testes de `crates/chapas/tests/canto.rs`.
fn junta(
    virada: Lado,
    largura_p: Medida,
    largura_s: Medida,
    profundidade_s: Medida,
    regua: Medida,
) -> Transformacao {
    let (wp, ws, ds, r) = (
        largura_p.mm(),
        largura_s.mm(),
        profundidade_s.mm(),
        regua.mm(),
    );
    match virada {
        // Costas de S na parede X = 0; a frente de S aponta para X positivo.
        Lado::Esquerda => Transformacao {
            translacao: [ds, -r - ws, 0.0],
            rotacao: [[0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
        },
        // Costas de S na parede X = largura de P; a frente de S aponta para X negativo.
        Lado::Direita => Transformacao {
            translacao: [wp - ds, -r, 0.0],
            rotacao: [[0.0, 1.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
        },
    }
}
