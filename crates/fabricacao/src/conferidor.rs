//! Conferidor independente do G-code: lê o texto como a máquina leria e prova que ele faz a
//! trajetória pedida.
//!
//! Este módulo **não gera G-code** e não usa nada de quem gera: a norma de leitura e a conta das
//! coordenadas estão escritas aqui, à parte, para que um engano de um lado apareça no outro. O
//! texto é lido linha a linha, com o estado da máquina na mão; cada corte volta às coordenadas da
//! chapa; e os cortes lidos são comparados, em ordem, com os da trajetória neutra.
//!
//! Na dúvida, recusa: um código que muda o sentido dos números (polegada, incremental, compensação
//! de raio, ciclo) é erro. O que só a máquina sabe responder (um M que não é da norma, um modo que
//! o programa não declara) é aviso.
//!
//! Unidades: micrômetros inteiros (`i64`); `f64` só para o ângulo do arco. Nas mensagens, mm.
//!
//! Coordenadas da chapa: `x` ao longo do comprimento, `y` ao longo da largura, zero no canto
//! inferior esquerdo; `z` = 0 no topo da chapa, negativo para dentro. As da máquina dependem do
//! canto do zero, do eixo do comprimento e do zero do Z da [`Mesa`].

use std::collections::BTreeSet;
use std::f64::consts::{PI, TAU};

use crate::maquina::{EixoDaMesa, Ferramenta, Mesa, ZeroZ};
use crate::perfil::Canto;
use crate::trajetoria::{Movimento, Operacao};

/// Quantas divergências o conferidor devolve no máximo: chegando nelas, ele para de ler.
pub const MAXIMO_DE_DIVERGENCIAS: usize = 20;

/// Maior parte inteira de um número do programa. Nenhuma medida, avanço ou rotação chega perto
/// disso, e abaixo dele nenhuma conta de micrômetros estoura.
const MAIOR_INTEIRO: i64 = 99_999_999;

/// O que o conferidor recebe: o texto, a trajetória esperada e o que a máquina e a chapa são.
pub struct ParaConferir<'a> {
    /// O texto do programa, como sai do gerador.
    pub texto: &'a str,
    /// A trajetória esperada, da chapa inteira.
    pub operacoes: &'a [Operacao],
    /// A mesa da máquina (curso, zero, altura segura).
    pub mesa: &'a Mesa,
    /// O cadastro de ferramentas da máquina, na ordem da posição.
    pub ferramentas: &'a [Ferramenta],
    /// Comprimento da chapa (X da chapa), em micrômetros.
    pub comprimento: i64,
    /// Largura da chapa, em micrômetros.
    pub largura: i64,
    /// Espessura da chapa, em micrômetros.
    pub espessura: i64,
    /// Quanto o corte pode passar do fundo, em micrômetros.
    pub passar: i64,
    /// Altura das viagens longas (antes do primeiro corte e depois do último de cada ferramenta), em
    /// micrômetros acima do topo da chapa.
    pub altura_de_troca: i64,
    /// Casas decimais do programa: 2 (passo de 10 µm) ou 3 (passo de 1 µm).
    pub casas: u8,
    /// Com `true`, a palavra T troca a ferramenta sozinha (sem M6).
    pub troca_so_com_t: bool,
}

/// O que o conferidor não sabe julgar, e os cortes lidos, já de volta às coordenadas da chapa.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Conferido {
    /// O que o conferidor não sabe julgar, para o usuário olhar: um por texto diferente.
    pub avisos: Vec<Aviso>,
    /// Os cortes lidos do programa, na ordem em que a máquina os faz.
    pub trechos: Vec<TrechoLido>,
}

/// O que o conferidor não sabe julgar. O texto não leva a linha: ele é a chave do "ciente" da pessoa, e
/// a linha muda de uma chapa para outra.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Aviso {
    /// A primeira linha do programa em que acontece, a partir de 1; 0 quando é do programa todo.
    pub linha: usize,
    /// O que conferir na máquina.
    pub mensagem: String,
}

/// Um corte lido do programa, já de volta às coordenadas da chapa.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrechoLido {
    /// Linha do programa, a partir de 1.
    pub linha: usize,
    /// Posição da ferramenta no cadastro (a T ativa na hora do corte).
    pub ferramenta: u32,
    /// Onde a ferramenta estava antes do corte, na chapa: (x, y, z) em micrômetros.
    pub inicio: (i64, i64, i64),
    /// O corte: nunca é `Rapido`.
    pub movimento: Movimento,
}

/// Um problema achado no programa: a linha (0 = o programa todo) e o que acontece na oficina.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Divergencia {
    /// Linha do programa, a partir de 1; 0 quando o problema é do programa todo.
    pub linha: usize,
    /// O que está errado e a consequência na oficina, com medidas em mm.
    pub mensagem: String,
}

/// Lê o programa e confere se ele faz a trajetória esperada.
///
/// Devolve os cortes lidos e os avisos quando o programa está de acordo. Senão devolve as
/// divergências (nunca vazias, no máximo [`MAXIMO_DE_DIVERGENCIAS`]): primeiro as da leitura, linha
/// por linha; se a leitura passou, a primeira da comparação com a trajetória.
pub fn conferir(p: &ParaConferir<'_>) -> Result<Conferido, Vec<Divergencia>> {
    let passo = match p.casas {
        2 => 10,
        3 => 1,
        outro => {
            return Err(vec![divergencia(
                0,
                format!(
                    "o conferidor só lê programa com 2 ou 3 casas decimais, não {outro}: corrija a configuração da máquina antes de usar o programa"
                ),
            )]);
        }
    };
    let mut leitor = Leitor::novo(p, passo);
    let mut erros = Vec::new();
    for (i, linha) in p.texto.split('\n').enumerate() {
        let linha = linha.strip_suffix('\r').unwrap_or(linha);
        if let Err(mensagem) = leitor.linha(i + 1, linha) {
            erros.push(divergencia(i + 1, mensagem));
            if erros.len() >= MAXIMO_DE_DIVERGENCIAS {
                return Err(erros);
            }
        }
    }
    // Só se sabe que era o último corte quando vem a troca ou o fim: a linha culpada ficou para trás.
    erros.extend(
        std::mem::take(&mut leitor.atrasados)
            .into_iter()
            .map(|(linha, mensagem)| divergencia(linha, mensagem)),
    );
    erros.sort_by_key(|d| d.linha);
    if !leitor.fim {
        erros.push(divergencia(
            0,
            "o programa não tem M2 nem M30: a máquina não sabe que acabou e pode ficar com o fuso girando".to_owned(),
        ));
    }
    let esperados = esperados(p.operacoes);
    if erros.is_empty() && leitor.trechos.is_empty() && !esperados.is_empty() {
        erros.push(divergencia(
            0,
            "o programa não corta nada, e a chapa tem cortes a fazer".to_owned(),
        ));
    }
    if erros.is_empty()
        && let Err(d) = comparar(&leitor.trechos, &esperados, passo)
    {
        erros.push(d);
    }
    if !erros.is_empty() {
        erros.truncate(MAXIMO_DE_DIVERGENCIAS);
        return Err(erros);
    }
    leitor.avisar_modos_nao_declarados();
    leitor.avisar_troca_sem_comprimento();
    Ok(Conferido {
        avisos: leitor.avisos,
        trechos: leitor.trechos,
    })
}

fn divergencia(linha: usize, mensagem: String) -> Divergencia {
    let mensagem = if linha == 0 {
        mensagem
    } else {
        format!("linha {linha}: {mensagem}")
    };
    Divergencia { linha, mensagem }
}

// ---------------------------------------------------------------------------------------------
// Coordenadas
// ---------------------------------------------------------------------------------------------

/// Leva da máquina para a chapa.
#[derive(Clone, Copy)]
struct Mapa {
    /// Quanto somar ao X e ao Y da máquina para medir do canto inferior esquerdo da chapa, com ela
    /// já deitada na mesa.
    soma_x: i64,
    soma_y: i64,
    /// Quanto tirar do Z da máquina para medir do topo da chapa.
    tira_z: i64,
    /// `Some(largura)` quando o comprimento corre no Y da mesa (chapa girada 90° anti-horário).
    girada: Option<i64>,
}

impl Mapa {
    fn de(p: &ParaConferir<'_>) -> Mapa {
        let girada = match p.mesa.comprimento_da_chapa_em {
            EixoDaMesa::X => None,
            EixoDaMesa::Y => Some(p.largura),
        };
        // Tamanho da chapa no X e no Y da mesa.
        let (no_x, no_y) = match girada {
            None => (p.comprimento, p.largura),
            Some(_) => (p.largura, p.comprimento),
        };
        let (direita, em_cima) = lados_do_zero(p.mesa.origem);
        Mapa {
            soma_x: if direita { no_x } else { 0 },
            soma_y: if em_cima { no_y } else { 0 },
            tira_z: match p.mesa.zero_z {
                ZeroZ::TopoDaChapa => 0,
                ZeroZ::MesaDeSacrificio => p.espessura,
            },
            girada,
        }
    }

    fn xy(&self, (x, y): (i64, i64)) -> (i64, i64) {
        let (xm, ym) = (x + self.soma_x, y + self.soma_y);
        match self.girada {
            None => (xm, ym),
            // Na mesa, xm = largura - y e ym = x: aqui é a volta.
            Some(largura) => (ym, largura - xm),
        }
    }

    fn z(&self, z: i64) -> i64 {
        z - self.tira_z
    }

    fn ponto(&self, p: Ponto) -> Ponto {
        let (x, y) = self.xy((p.0, p.1));
        (x, y, self.z(p.2))
    }
}

/// (x, y, z) em micrômetros.
type Ponto = (i64, i64, i64);

/// O zero fica à direita da mesa? Fica no lado de cima (o fundo)?
fn lados_do_zero(canto: Canto) -> (bool, bool) {
    match canto {
        Canto::InferiorEsquerdo => (false, false),
        Canto::InferiorDireito => (true, false),
        Canto::SuperiorEsquerdo => (false, true),
        Canto::SuperiorDireito => (true, true),
    }
}

// ---------------------------------------------------------------------------------------------
// Do texto às palavras
// ---------------------------------------------------------------------------------------------

/// Uma palavra do G-code: a letra, em maiúscula, e o número em milésimos (nos eixos, µm).
#[derive(Clone, Copy, Debug)]
struct Palavra {
    letra: char,
    milesimos: i64,
    com_ponto: bool,
}

/// A linha sem os comentários: `( ... )`, que fecha na mesma linha, e `;` até o fim.
pub(crate) fn sem_comentarios(linha: &str) -> Result<String, String> {
    // Um CR solto ou outro controle pode ser fim de linha para a máquina: o que parece comentário
    // aqui seria comando lá.
    if linha.chars().any(|c| c.is_control() && c != '\t') {
        return Err("caractere de controle no meio da linha: a máquina pode ler ali o começo de outra linha".to_owned());
    }
    let mut saida = String::new();
    let mut dentro = false;
    for c in linha.chars() {
        match (dentro, c) {
            (true, ')') => dentro = false,
            (true, _) => {}
            (false, '(') => {
                dentro = true;
                saida.push(' ');
            }
            (false, ';') => break,
            (false, outro) => saida.push(outro),
        }
    }
    if dentro {
        return Err(
            "comentário aberto com «(» e sem «)»: a máquina pode pular o comando que vem depois"
                .to_owned(),
        );
    }
    Ok(saida)
}

/// As palavras de uma linha sem comentários. Letra e número podem ter espaço entre si; dentro do
/// número, não.
fn ler_palavras(texto: &str) -> Result<Vec<Palavra>, String> {
    let mut saida: Vec<Palavra> = Vec::new();
    let mut resto = texto.trim_start();
    while let Some(c) = resto.chars().next() {
        if !c.is_ascii_alphabetic() {
            return Err(format!(
                "«{c}» não é G-code que o conferidor leia (o decimal é com ponto; variável e conta não são aceitas): a máquina pode ler outra medida"
            ));
        }
        let letra = c.to_ascii_uppercase();
        if !"FSTHPNOGMXYZIJ".contains(letra) {
            return Err(format!(
                "a palavra {letra} não é aceita: o conferidor não sabe o que a máquina faria com ela"
            ));
        }
        resto = resto.get(1..).unwrap_or("").trim_start();
        let sinal = usize::from(resto.starts_with(['+', '-']));
        let fim = resto
            .char_indices()
            .find(|(i, d)| *i >= sinal && !d.is_ascii_digit() && *d != '.')
            .map_or(resto.len(), |(i, _)| i);
        let numero = resto.get(..fim).unwrap_or("");
        let palavra = Palavra {
            letra,
            milesimos: milesimos(letra, numero)?,
            com_ponto: numero.contains('.'),
        };
        if !matches!(letra, 'G' | 'M') && saida.iter().any(|p| p.letra == letra) {
            return Err(format!(
                "a letra {letra} aparece duas vezes na linha: não dá para saber qual valor a máquina usa"
            ));
        }
        saida.push(palavra);
        resto = resto.get(fim..).unwrap_or("").trim_start();
    }
    Ok(saida)
}

/// O número em milésimos, por conta inteira. Até 3 casas; só os eixos, I, J e P (o tempo da espera)
/// podem ter fração, e só os eixos, I e J podem ser negativos.
fn milesimos(letra: char, numero: &str) -> Result<i64, String> {
    let ilegivel = || {
        if numero.is_empty() {
            format!("a letra {letra} está sem número")
        } else {
            format!("«{letra}{numero}» não é um número que o conferidor leia")
        }
    };
    let negativo = numero.starts_with('-');
    let corpo = numero.strip_prefix(['+', '-']).unwrap_or(numero);
    let (inteiro, fracao) = corpo.split_once('.').unwrap_or((corpo, ""));
    let so_digitos = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    if (inteiro.is_empty() && fracao.is_empty()) || !so_digitos(inteiro) || !so_digitos(fracao) {
        return Err(ilegivel());
    }
    if fracao.len() > 3 {
        return Err(format!(
            "{letra}{numero} tem mais de 3 casas decimais: a máquina arredonda ou recusa"
        ));
    }
    let inteiro: i64 = if inteiro.is_empty() {
        0
    } else {
        inteiro
            .parse()
            .ok()
            .filter(|v| *v <= MAIOR_INTEIRO)
            .ok_or_else(|| format!("{letra}{numero} é grande demais para ser medida ou código"))?
    };
    // "5" vira "500": completa os milésimos à direita.
    let fracao: i64 = format!("{fracao:0<3}").parse().map_err(|_| ilegivel())?;
    let valor = inteiro * 1000 + fracao;
    let eixo = matches!(letra, 'X' | 'Y' | 'Z' | 'I' | 'J');
    if !eixo && letra != 'P' && fracao != 0 {
        return Err(format!(
            "{letra}{numero}: o conferidor só lê {letra} com número inteiro"
        ));
    }
    if !eixo && negativo {
        return Err(format!("{letra}{numero}: {letra} não pode ser negativo"));
    }
    Ok(if negativo { -valor } else { valor })
}

/// As palavras de uma linha, por letra. Eixos em µm; as outras em número inteiro.
#[derive(Default)]
struct Bloco {
    g: Vec<i64>,
    m: Vec<i64>,
    t: Option<i64>,
    s: Option<i64>,
    f: Option<i64>,
    h: Option<i64>,
    tem_p: bool,
    x: Option<i64>,
    y: Option<i64>,
    z: Option<i64>,
    i: Option<i64>,
    j: Option<i64>,
    /// Eixo escrito sem ponto decimal (e diferente de zero).
    eixo_sem_ponto: bool,
}

impl Bloco {
    fn de(palavras: &[Palavra]) -> Bloco {
        let mut b = Bloco::default();
        for p in palavras {
            let v = p.milesimos;
            let inteiro = v / 1000;
            match p.letra {
                'G' => b.g.push(inteiro),
                'M' => b.m.push(inteiro),
                'T' => b.t = Some(inteiro),
                'S' => b.s = Some(inteiro),
                'F' => b.f = Some(inteiro),
                'H' => b.h = Some(inteiro),
                'P' => b.tem_p = true,
                'X' => b.x = Some(v),
                'Y' => b.y = Some(v),
                'Z' => b.z = Some(v),
                'I' => b.i = Some(v),
                'J' => b.j = Some(v),
                // N e O: número de linha e de programa.
                _ => {}
            }
            if "XYZIJ".contains(p.letra) && !p.com_ponto && v != 0 {
                b.eixo_sem_ponto = true;
            }
        }
        b
    }

    fn tem_eixo(&self) -> bool {
        self.x.is_some() || self.y.is_some() || self.z.is_some()
    }

    fn tem_centro(&self) -> bool {
        self.i.is_some() || self.j.is_some()
    }

    fn espera(&self) -> bool {
        self.g.contains(&4)
    }
}

/// O texto tem G43 em alguma linha: então a máquina compensa o comprimento da ferramenta por ele, e o Z
/// só quer dizer a altura da ponta com o H dela em vigor. A linha que não se lê é erro na leitura.
fn tem_g43(texto: &str) -> bool {
    texto.split('\n').any(|linha| {
        let linha = linha.strip_suffix('\r').unwrap_or(linha);
        sem_comentarios(linha)
            .and_then(|l| ler_palavras(&l))
            .is_ok_and(|p| p.iter().any(|p| p.letra == 'G' && p.milesimos == 43_000))
    })
}

/// Os M que o conferidor conhece. Os outros podem mover a máquina sem ele saber.
fn m_conhecido(m: i64) -> bool {
    matches!(m, 0..=9 | 30)
}

// ---------------------------------------------------------------------------------------------
// A máquina
// ---------------------------------------------------------------------------------------------

/// O que se sabe do Z, em coordenada de programa da máquina.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Altura {
    Conhecida(i64),
    /// Estava conhecida, mas depois o comprimento de ferramenta (G43, G49) mudou: a fresa não saiu
    /// do lugar, só que o número do programa já não é este.
    OutroComprimento(i64),
    /// No alto da máquina (`G53 Z0`), acima de tudo.
    Recolhida,
    /// Começo do programa, depois da troca ou depois de um M que o conferidor não conhece.
    Desconhecida,
}

/// G0, G1, G2 e G3.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Modo {
    Rapido,
    Reto,
    Arco { horario: bool },
}

impl Modo {
    fn de(g: i64) -> Option<Modo> {
        match g {
            0 => Some(Modo::Rapido),
            1 => Some(Modo::Reto),
            2 => Some(Modo::Arco { horario: true }),
            3 => Some(Modo::Arco { horario: false }),
            _ => None,
        }
    }
}

/// O estado da máquina enquanto o texto é lido.
struct Leitor<'a> {
    ferramentas: &'a [Ferramenta],
    troca_so_com_t: bool,
    mapa: Mapa,
    /// Curso em X e em Y, em coordenada da máquina.
    curso_x: (i64, i64),
    curso_y: (i64, i64),
    /// Altura segura e fundo permitido, em z da chapa.
    altura_segura: i64,
    /// Altura das viagens longas, em z da chapa.
    altura_de_troca: i64,
    fundo: i64,
    passo: i64,

    /// Já houve `%` ou comando.
    comecou: bool,
    /// M2 ou M30 já lido.
    fim: bool,
    x: Option<i64>,
    y: Option<i64>,
    z: Altura,
    modo: Option<Modo>,
    f: Option<i64>,
    s: Option<i64>,
    fuso: bool,
    /// T pedida que ainda não entrou no fuso.
    pedida: Option<&'a Ferramenta>,
    ativa: Option<&'a Ferramenta>,
    /// H que está valendo (G43); `None` sem compensação.
    comprimento: Option<u32>,
    /// O programa usa G43 em alguma linha: então todo Z e todo corte precisam do H da ferramenta ativa.
    usa_g43: bool,
    /// G54 a G59 em uso.
    origem: Option<i64>,
    /// Já houve movimento na origem ativa (o G53 não a usa).
    andou_na_origem: bool,
    /// O M desconhecido por causa do qual não se sabe o X e o Y, e o Z, com a linha dele. `None` quando
    /// a posição é conhecida ou se perdeu por outro motivo.
    m_do_xy: Option<MNaLinha>,
    m_do_z: Option<MNaLinha>,

    /// As ferramentas que já entraram no fuso, sem repetir.
    trocadas: Vec<u32>,
    /// Onde a ferramenta ativa cortou por último (X e Y da máquina). `None` = ainda não cortou.
    ultimo_corte: Option<(i64, i64)>,
    /// A ferramenta ativa já esteve abaixo da altura de troca sem ainda ter cortado.
    desceu: bool,
    /// A primeira linha em que ela saiu do lugar do último corte abaixo da altura de troca. Outro corte
    /// apaga: era só a passagem entre os dois.
    andou_baixo: Option<usize>,
    /// Divergências de linhas que já passaram (ver `cobrar_a_viagem`).
    atrasados: Vec<(usize, String)>,

    /// Os G de modo (G17, G21, G40, G49, G80, G90 e G94) já ditos.
    modos: Vec<i64>,
    /// Os que já estavam ditos na hora do primeiro movimento.
    no_primeiro_movimento: Option<Vec<i64>>,
    /// O texto de cada aviso já dado: o mesmo não se repete.
    avisados: BTreeSet<String>,
    avisos: Vec<Aviso>,
    trechos: Vec<TrechoLido>,
}

/// Um código M e a linha em que ele está.
type MNaLinha = (i64, usize);

/// O que todo corte precisa ter antes de sair do lugar.
struct Preparo {
    ferramenta: u32,
    avanco: u32,
    inicio: Ponto,
    fim: Ponto,
}

impl<'a> Leitor<'a> {
    fn novo(p: &ParaConferir<'a>, passo: i64) -> Self {
        let (direita, em_cima) = lados_do_zero(p.mesa.origem);
        let curso = |tamanho: i64, negativo: bool| {
            if negativo {
                (-tamanho, 0)
            } else {
                (0, tamanho)
            }
        };
        Leitor {
            ferramentas: p.ferramentas,
            troca_so_com_t: p.troca_so_com_t,
            mapa: Mapa::de(p),
            curso_x: curso(i64::from(p.mesa.tamanho_x.um()), direita),
            curso_y: curso(i64::from(p.mesa.tamanho_y.um()), em_cima),
            altura_segura: i64::from(p.mesa.altura_segura.um()),
            altura_de_troca: p.altura_de_troca,
            fundo: -(p.espessura + p.passar),
            passo,
            comecou: false,
            fim: false,
            x: None,
            y: None,
            z: Altura::Desconhecida,
            modo: None,
            f: None,
            s: None,
            fuso: false,
            pedida: None,
            ativa: None,
            comprimento: None,
            usa_g43: tem_g43(p.texto),
            origem: None,
            andou_na_origem: false,
            m_do_xy: None,
            m_do_z: None,
            trocadas: Vec::new(),
            ultimo_corte: None,
            desceu: false,
            andou_baixo: None,
            atrasados: Vec::new(),
            modos: Vec::new(),
            no_primeiro_movimento: None,
            avisados: BTreeSet::new(),
            avisos: Vec::new(),
            trechos: Vec::new(),
        }
    }

    /// Guarda o aviso, se o mesmo texto ainda não saiu. A `mensagem` nunca leva número de linha.
    fn avisar(&mut self, linha: usize, mensagem: String) {
        if self.avisados.insert(mensagem.clone()) {
            self.avisos.push(Aviso { linha, mensagem });
        }
    }

    /// Lê e executa uma linha. No erro, o que faltava da linha não é executado.
    fn linha(&mut self, n: usize, texto: &str) -> Result<(), String> {
        let texto = sem_comentarios(texto)?;
        if texto.trim() == "%" {
            // Em muitos controles o segundo `%` é o fim da fita: o que vem depois não roda.
            if self.comecou && !self.fim {
                return Err("«%» antes de M2 ou M30: muitas máquinas param de ler ali, com a fresa onde estiver".to_owned());
            }
            self.comecou = true;
            return Ok(());
        }
        let palavras = ler_palavras(&texto)?;
        if self.fim && !palavras.is_empty() {
            return Err("comando depois do fim do programa (M2 ou M30): a máquina não executa, e o que falta não é cortado".to_owned());
        }
        if palavras.iter().all(|p| matches!(p.letra, 'N' | 'O')) {
            return Ok(());
        }
        self.comecou = true;
        let b = Bloco::de(&palavras);
        let modo = conferir_forma(&b)?;
        self.executar(n, &b, modo)
    }

    /// Executa na ordem da norma: T, M6, S e F, fuso, os outros M, G sem movimento, movimento e,
    /// por último, o fim do programa.
    fn executar(&mut self, n: usize, b: &Bloco, modo: Option<Modo>) -> Result<(), String> {
        self.ferramenta(n, b)?;
        if let Some(s) = b.s {
            self.s = Some(s);
        }
        if let Some(f) = b.f {
            // Em algumas máquinas o F da linha de G4 é o tempo; em outras, o avanço. Depois dela o
            // corte tem de dizer o F de novo.
            self.f = if b.espera() { None } else { Some(f) };
        }
        if b.m.contains(&3) {
            self.fuso = true;
        }
        if b.m.contains(&5) {
            self.fuso = false;
        }
        for &m in b.m.iter().filter(|m| !m_conhecido(**m)) {
            self.avisar(
                n,
                format!("o conferidor não conhece M{m}: confira na máquina o que ele faz"),
            );
            self.perder_posicao(Some((m, n)));
        }
        // Refrigeração na fresadora; na router, a saída pode ser aspirador, sopro ou broca. Não move os
        // eixos: a posição continua conhecida.
        for &m in b.m.iter().filter(|m| (7..=9).contains(*m)) {
            self.avisar(
                n,
                format!("M{m} liga ou desliga uma saída da máquina: confira qual"),
            );
        }
        for &g in &b.g {
            self.preparatorio(n, g, b.h)?;
        }
        self.mover(n, b, modo)?;
        if b.m.contains(&2) || b.m.contains(&30) {
            self.fim = true;
            self.cobrar_a_viagem();
            self.conferir_altura_no_fim()?;
            if self.fuso {
                return Err("o programa acaba com o fuso ligado, e nem toda máquina o desliga sozinha: alguém pode ir tirar a peça com a ferramenta girando; falta M5 antes do fim".to_owned());
            }
        }
        Ok(())
    }

    /// Na troca e no fim: se a ferramenta saiu baixa do lugar do último corte, aquela viagem não era
    /// entre dois cortes, e a linha dela é que está errada.
    fn cobrar_a_viagem(&mut self) {
        if let Some(linha) = self.andou_baixo.take() {
            self.atrasados.push((
                linha,
                format!(
                    "a ferramenta sai do lugar depois do último corte dela abaixo da altura de troca ({} mm): ela pode bater num batente ou numa pinça no caminho; falta subir antes",
                    mm(self.altura_de_troca)
                ),
            ));
        }
    }

    /// `por` = o M desconhecido que pode ter movido a máquina; `None` na troca.
    fn perder_posicao(&mut self, por: Option<MNaLinha>) {
        self.x = None;
        self.y = None;
        self.z = Altura::Desconhecida;
        self.m_do_xy = por;
        self.m_do_z = por;
    }

    /// Com a T pedida e nunca trocada, a saída que falta na recusa: quem esqueceu de dizer que a T troca
    /// sozinha leria só a consequência (o G43 ou o corte sem ferramenta) e mexeria no lugar errado.
    fn falta_trocar(&self) -> Option<String> {
        let pedida = self.pedida?;
        Some(format!(
            "a T{} foi pedida, mas falta o M6 para ela entrar no fuso; se nesta máquina a T troca sozinha, ligue `troca_so_com_t`",
            pedida.posicao
        ))
    }

    /// T e M6.
    fn ferramenta(&mut self, n: usize, b: &Bloco) -> Result<(), String> {
        if let Some(t) = b.t {
            let cadastro: &'a [Ferramenta] = self.ferramentas;
            let nova = cadastro
                .iter()
                .find(|f| i64::from(f.posicao) == t)
                .ok_or_else(|| {
                    format!("T{t} não está no cadastro da máquina: a troca pegaria uma ferramenta que ninguém conferiu, ou nenhuma")
                })?;
            if self.troca_so_com_t {
                // O M6 na mesma linha, se houver, é esta mesma troca.
                return self.trocar(nova);
            }
            if let Some(antiga) = self.pedida
                && antiga.posicao != nova.posicao
            {
                self.avisar(n, format!(
                    "o programa pede a T{} e, sem usá-la, pede a T{}: vale a última; confira se a máquina não busca as duas",
                    antiga.posicao, nova.posicao
                ));
            }
            self.pedida = Some(nova);
        }
        if b.m.contains(&6) {
            let nova = self.pedida.take().ok_or_else(|| match self.ativa {
                Some(ativa) if self.troca_so_com_t => format!(
                    "M6 sem T: a T{} já entrou no fuso só com a palavra T, porque `troca_so_com_t` está ligado; se é o M6 que troca nesta máquina, desligue `troca_so_com_t`; só tire o M6 se a T troca mesmo sozinha",
                    ativa.posicao
                ),
                _ => "M6 sem T: o programa não diz qual ferramenta a máquina deve pegar".to_owned(),
            })?;
            self.trocar(nova)?;
        }
        Ok(())
    }

    /// Com o Z desconhecido a troca é aceita: quem leva a ferramenta ao alto é a própria máquina.
    fn trocar(&mut self, nova: &'a Ferramenta) -> Result<(), String> {
        self.cobrar_a_viagem();
        if self.fuso {
            return Err(format!(
                "troca para a T{} com o fuso ligado: a máquina pode quebrar a ferramenta ou o magazine; falta M5 antes",
                nova.posicao
            ));
        }
        if let Altura::Conhecida(z) | Altura::OutroComprimento(z) = self.z
            && !(self.alto_o_bastante(z) && self.na_altura_de_troca(z))
        {
            return Err(format!(
                "troca para a T{} com a ferramenta a Z {} mm da chapa, abaixo da altura de troca ({} mm): faltou subir antes",
                nova.posicao,
                mm(self.mapa.z(z)),
                mm(self.altura_de_troca.max(self.altura_segura))
            ));
        }
        self.ativa = Some(nova);
        if !self.trocadas.contains(&nova.posicao) {
            self.trocadas.push(nova.posicao);
        }
        self.ultimo_corte = None;
        self.desceu = false;
        // O H que valia era o da ferramenta que saiu.
        self.comprimento = None;
        self.perder_posicao(None);
        Ok(())
    }

    /// Os G que não são movimento.
    fn preparatorio(&mut self, n: usize, g: i64, h: Option<i64>) -> Result<(), String> {
        if matches!(g, 17 | 21 | 40 | 49 | 80 | 90 | 94) && !self.modos.contains(&g) {
            self.modos.push(g);
        }
        match g {
            // Movimento, espera e coordenada da máquina: tratados em `mover`.
            0..=4 | 53 => {}
            17 | 21 | 40 | 61 | 64 | 90 | 94 => {}
            // G80 cancela o ciclo e, em parte das máquinas, também o modo de movimento.
            80 => self.modo = None,
            54..=59 => {
                match self.origem {
                    Some(antes) if antes != g => self.avisar(n, format!(
                        "o programa passa de G{antes} para G{g}: as duas origens precisam estar no mesmo ponto da máquina"
                    )),
                    None if self.andou_na_origem => self.avisar(n, format!(
                        "o programa só diz a origem G{g} depois de já ter andado, e até ali vale a que estiver ativa na máquina: se as duas não são o mesmo ponto, os cortes saem fora do lugar; diga em `inicio` a origem dos cortes"
                    )),
                    _ => {}
                }
                self.origem = Some(g);
            }
            49 => self.mudar_comprimento(None),
            43 => {
                let ativa = self.ativa.ok_or_else(|| match self.falta_trocar() {
                    Some(saida) => format!("G43 sem ferramenta no fuso: {saida}"),
                    None => {
                        "G43 sem ferramenta no fuso: não há comprimento para compensar".to_owned()
                    }
                })?;
                match h {
                    Some(h) if h == i64::from(ativa.posicao) => {
                        self.mudar_comprimento(Some(ativa.posicao));
                    }
                    Some(h) if self.pedida.is_some_and(|p| i64::from(p.posicao) == h) => {
                        return Err(format!(
                            "G43 H{h} com a T{} ainda no fuso: {}",
                            ativa.posicao,
                            self.falta_trocar().unwrap_or_default()
                        ));
                    }
                    Some(h) => {
                        return Err(format!(
                            "G43 H{h} com a T{} no fuso: a altura sairia com o comprimento de outra ferramenta",
                            ativa.posicao
                        ));
                    }
                    None => {
                        return Err(
                            "G43 sem H: a máquina não sabe qual comprimento de ferramenta usar"
                                .to_owned(),
                        );
                    }
                }
            }
            20 => {
                return Err(
                    "G20 põe a máquina em polegadas: cada medida sairia 25,4 vezes maior"
                        .to_owned(),
                );
            }
            91 => {
                return Err("G91 põe a máquina em coordenada incremental: cada medida se somaria à anterior, e a fresa iria para outro lugar; tire o G91 e, se ele era para recolher o Z (G91 G28 Z0), use `G0 G53 Z0`, se o comando o aceita e o Z0 da máquina é o alto do eixo".to_owned());
            }
            28 | 30 => {
                return Err(format!(
                    "G{g} não é aceito: a máquina passa por um ponto do meio que depende do modo em vigor; para recolher o Z, use `G0 G53 Z0`, se o comando o aceita e o Z0 da máquina é o alto do eixo"
                ));
            }
            41 | 42 => {
                return Err(format!(
                    "G{g} liga a compensação de raio: a trajetória já é a do centro da fresa, e a peça sairia com outra medida"
                ));
            }
            _ => {
                return Err(format!(
                    "G{g} não é aceito: ele pode mudar o sentido do programa, e o conferidor não consegue provar o corte"
                ));
            }
        }
        Ok(())
    }

    fn mudar_comprimento(&mut self, novo: Option<u32>) {
        if self.comprimento != novo
            && let Altura::Conhecida(z) = self.z
        {
            self.z = Altura::OutroComprimento(z);
        }
        self.comprimento = novo;
    }

    fn mover(&mut self, n: usize, b: &Bloco, modo: Option<Modo>) -> Result<(), String> {
        if b.espera() {
            return Ok(());
        }
        if modo.is_some() {
            self.modo = modo;
        }
        if !b.tem_eixo() && !b.tem_centro() {
            return Ok(());
        }
        let modo = self.modo.ok_or_else(|| {
            "coordenada sem G0, G1, G2 ou G3 em vigor: a máquina pode andar rápido onde deveria cortar".to_owned()
        })?;
        if b.tem_centro() && !matches!(modo, Modo::Arco { .. }) {
            return Err("I e J fora de um arco (G2 ou G3): o programa queria uma curva e a máquina faria uma reta".to_owned());
        }
        if b.eixo_sem_ponto {
            self.avisar(n, "há coordenada sem ponto decimal: algumas máquinas leem X100 como 0,1 mm, e não 100 mm".to_owned());
        }
        self.no_primeiro_movimento
            .get_or_insert_with(|| self.modos.clone());
        self.andou_na_origem |= !b.g.contains(&53);
        match modo {
            Modo::Rapido if b.g.contains(&53) => self.rapido_da_maquina(n, b),
            Modo::Rapido => self.rapido(n, b),
            Modo::Reto => {
                let p = self.preparo(b)?;
                let (x, y, z) = self.mapa.ponto(p.fim);
                self.cortar(
                    n,
                    &p,
                    Movimento::Corte {
                        x,
                        y,
                        z,
                        avanco: p.avanco,
                    },
                );
                Ok(())
            }
            Modo::Arco { horario } => self.arco(n, b, horario),
        }
    }

    /// `G0 G53`: coordenada da própria máquina.
    fn rapido_da_maquina(&mut self, n: usize, b: &Bloco) -> Result<(), String> {
        if b.x.is_some() || b.y.is_some() {
            if self.z != Altura::Recolhida {
                return Err(format!(
                    "G53 em X ou Y sem o Z recolhido numa linha anterior: a ferramenta atravessaria a mesa numa altura que ninguém conferiu{}",
                    depois_do_m(self.m_do_z)
                ));
            }
            if b.z.is_some_and(|z| z != 0) {
                return Err("G53 em X ou Y descendo o Z na mesma linha: a ferramenta andaria na diagonal, para uma altura que ninguém conferiu".to_owned());
            }
            self.x = None;
            self.y = None;
            self.m_do_xy = None;
        }
        if b.z.is_some() {
            self.m_do_z = None;
        }
        match b.z {
            None => {}
            Some(0) => self.z = Altura::Recolhida,
            Some(z) => {
                self.z = Altura::Desconhecida;
                self.avisar(n, format!(
                    "G53 Z{} não é o alto da máquina (Z0): confira na máquina que altura é essa",
                    mm(z)
                ));
            }
        }
        Ok(())
    }

    fn rapido(&mut self, n: usize, b: &Bloco) -> Result<(), String> {
        let muda_xy = b.x.is_some() && b.x != self.x || b.y.is_some() && b.y != self.y;
        let muda_z = b.z.is_some_and(|z| self.z != Altura::Conhecida(z));
        if let Some(z) = b.z
            && !self.alto_o_bastante(z)
        {
            return Err(format!(
                "rápido até Z {} mm da chapa, abaixo da altura segura ({} mm): a ferramenta bateria no material em velocidade máxima",
                mm(self.mapa.z(z)),
                mm(self.altura_segura)
            ));
        }
        if b.z.is_some() || (muda_xy && matches!(self.z, Altura::Conhecida(_))) {
            self.conferir_comprimento("rápido")?;
        }
        if muda_xy {
            match self.z {
                Altura::Recolhida => {}
                Altura::Conhecida(z) if self.alto_o_bastante(z) => {}
                Altura::Conhecida(z) => {
                    return Err(format!(
                        "rápido em X ou Y com a ferramenta a Z {} mm da chapa, abaixo da altura segura ({} mm): ela arrastaria pela chapa; faltou subir antes",
                        mm(self.mapa.z(z)),
                        mm(self.altura_segura)
                    ));
                }
                Altura::OutroComprimento(_) => {
                    return Err("rápido em X ou Y depois de mudar o comprimento da ferramenta (G43 ou G49) e antes de dizer o Z: a altura de verdade é outra, e a ferramenta pode bater".to_owned());
                }
                Altura::Desconhecida => {
                    return Err(format!(
                        "rápido em X ou Y sem o programa ter dito o Z: a ferramenta pode estar baixa e bater na chapa{}",
                        depois_do_m(self.m_do_z)
                    ));
                }
            }
            if muda_z {
                return Err("rápido mudando X ou Y junto com Z: a ferramenta anda na diagonal e pode bater; são duas linhas".to_owned());
            }
            if self.desceu && self.ultimo_corte.is_none() {
                return Err(format!(
                    "rápido em X ou Y antes do primeiro corte da ferramenta, depois de ela descer abaixo da altura de troca ({} mm): ela desceu fora do lugar do corte e pode bater num batente ou numa pinça",
                    mm(self.altura_de_troca)
                ));
            }
        }
        if let Some(z) = b.z
            && !self.na_altura_de_troca(z)
            && (self.x.is_none() || self.y.is_none())
        {
            return Err(format!(
                "a ferramenta desce a Z {} mm da chapa, abaixo da altura de troca ({} mm), sem se saber o X e o Y dela: pode haver um batente, uma pinça ou o magazine embaixo; falta ir antes ao ponto do corte{}",
                mm(self.mapa.z(z)),
                mm(self.altura_de_troca),
                depois_do_m_sem_xy(self.m_do_xy)
            ));
        }
        self.no_curso(b.x, b.y, self.passo / 2)?;
        self.x = b.x.or(self.x);
        self.y = b.y.or(self.y);
        if let Some(z) = b.z {
            self.z = Altura::Conhecida(z);
            self.m_do_z = None;
        }
        if let Altura::Conhecida(z) = self.z
            && !self.na_altura_de_troca(z)
        {
            match self.ultimo_corte {
                None => self.desceu = true,
                Some((x, y)) if (Some(x), Some(y)) != (self.x, self.y) => {
                    self.andou_baixo.get_or_insert(n);
                }
                Some(_) => {}
            }
        }
        Ok(())
    }

    /// Num programa com G43, o Z só é a altura da ponta com o comprimento da ferramenta ativa em vigor.
    /// Sem ele, ou com o da ferramenta anterior, `Z10` pode ser o nariz do fuso a 10 mm da chapa.
    fn conferir_comprimento(&self, o_que: &str) -> Result<(), String> {
        if !self.usa_g43 {
            return Ok(());
        }
        let Some(ativa) = self.ativa else {
            if let Some(saida) = self.falta_trocar() {
                return Err(format!("{o_que} sem ferramenta no fuso: {saida}"));
            }
            return Err(format!(
                "{o_que} antes da primeira troca, sem o comprimento da ferramenta (G43): a ponta da que estiver no fuso pode ir muito mais baixo que o Z escrito"
            ));
        };
        if self.comprimento == Some(ativa.posicao) {
            return Ok(());
        }
        Err(format!(
            "{o_que} da T{0} sem o comprimento dela (G43 H{0}) em vigor: a ponta não fica no Z escrito, e a ferramenta pode atravessar a chapa",
            ativa.posicao
        ))
    }

    /// Confere o que vale para todo corte e devolve de onde e até onde ele vai, na máquina.
    fn preparo(&self, b: &Bloco) -> Result<Preparo, String> {
        let ativa = self.ativa.ok_or_else(|| {
            let motivo = self
                .falta_trocar()
                .unwrap_or_else(|| "o programa não trocou nenhuma até aqui".to_owned());
            format!("corte sem ferramenta no fuso: {motivo}")
        })?;
        if !self.fuso {
            return Err(
                "corte com o fuso parado: a ferramenta quebra ao encostar na chapa; falta M3"
                    .to_owned(),
            );
        }
        if self.s != Some(i64::from(ativa.rotacao)) {
            let dito = self.s.map_or("sem S".to_owned(), |s| format!("com S{s}"));
            return Err(format!(
                "corte {dito}, e a T{} é de {} rotações por minuto: na rotação errada a ferramenta queima ou quebra",
                ativa.posicao, ativa.rotacao
            ));
        }
        let avanco = self
            .f
            .and_then(|f| u32::try_from(f).ok())
            .filter(|f| *f > 0)
            .ok_or_else(|| {
                "corte sem F maior que zero em vigor: a máquina não sabe a velocidade, e para ou usa a do último programa".to_owned()
            })?;
        self.conferir_comprimento("corte")?;
        let (Some(x), Some(y)) = (self.x, self.y) else {
            return Err(format!(
                "corte sem o programa ter dito o X e o Y de partida: a ferramenta entraria na chapa em qualquer lugar{}",
                depois_do_m_sem_xy(self.m_do_xy)
            ));
        };
        let Altura::Conhecida(z) = self.z else {
            return Err(format!(
                "corte sem o programa ter dito o Z de partida com esta ferramenta: a descida começaria de uma altura que ninguém conferiu{}",
                depois_do_m(self.m_do_z)
            ));
        };
        let fim = (b.x.unwrap_or(x), b.y.unwrap_or(y), b.z.unwrap_or(z));
        self.no_curso(Some(fim.0), Some(fim.1), self.passo / 2)?;
        let fundo = self.mapa.z(fim.2);
        if fundo < self.fundo - self.passo / 2 {
            return Err(format!(
                "corte até Z {} mm da chapa, abaixo do limite de {} mm: a ferramenta entraria na mesa de sacrifício além do permitido",
                mm(fundo),
                mm(self.fundo)
            ));
        }
        Ok(Preparo {
            ferramenta: ativa.posicao,
            avanco,
            inicio: (x, y, z),
            fim,
        })
    }

    fn cortar(&mut self, linha: usize, p: &Preparo, movimento: Movimento) {
        self.trechos.push(TrechoLido {
            linha,
            ferramenta: p.ferramenta,
            inicio: self.mapa.ponto(p.inicio),
            movimento,
        });
        self.x = Some(p.fim.0);
        self.y = Some(p.fim.1);
        self.z = Altura::Conhecida(p.fim.2);
        self.ultimo_corte = Some((p.fim.0, p.fim.1));
        self.andou_baixo = None;
    }

    /// G2 e G3, com o centro em I e J a partir do ponto inicial.
    fn arco(&mut self, n: usize, b: &Bloco, horario: bool) -> Result<(), String> {
        let p = self.preparo(b)?;
        if !b.tem_centro() {
            return Err(
                "arco sem I nem J: a máquina não sabe onde fica o centro, e para ou corta em reta"
                    .to_owned(),
            );
        }
        let inicio = (p.inicio.0, p.inicio.1);
        let fim = (p.fim.0, p.fim.1);
        if fim == inicio {
            return Err("arco que acaba onde começou: a máquina daria a volta inteira".to_owned());
        }
        let centro = (inicio.0 + b.i.unwrap_or(0), inicio.1 + b.j.unwrap_or(0));
        let raio = distancia(inicio, centro);
        let raio_no_fim = distancia(fim, centro);
        let folga_raio = 2 * self.passo + 2;
        if raio == 0 || (raio - raio_no_fim).abs() > folga_raio {
            return Err(format!(
                "arco com raio de {} mm no início e {} mm no fim: o centro (I e J) está errado, e a máquina para ou sai do desenho",
                mm(raio),
                mm(raio_no_fim)
            ));
        }
        let varrido = varrido(angulo(inicio, centro), angulo(fim, centro), horario);
        if varrido > PI + folga_de_angulo(self.passo, raio) {
            return Err("arco de mais de meia volta: a trajetória nunca pede isso; o sentido (G2 ou G3) ou o centro está trocado, e a fresa cortaria pelo outro lado".to_owned());
        }
        // Os pontos em que o arco cruza os eixos do centro são os mais distantes dele: a barriga
        // pode sair da mesa com as duas pontas dentro. A folga é a do raio, porque o centro vem de
        // números arredondados.
        for (angulo_do_eixo, dx, dy) in [
            (0.0, 1, 0),
            (PI / 2.0, 0, 1),
            (PI, -1, 0),
            (-PI / 2.0, 0, -1),
        ] {
            let ate_o_eixo = self::varrido(angulo(inicio, centro), angulo_do_eixo, horario);
            if ate_o_eixo < varrido {
                self.no_curso(
                    Some(centro.0 + dx * raio),
                    Some(centro.1 + dy * raio),
                    folga_raio,
                )?;
            }
        }
        let (x, y, z) = self.mapa.ponto(p.fim);
        let (cx, cy) = self.mapa.xy(centro);
        self.cortar(
            n,
            &p,
            Movimento::Arco {
                x,
                y,
                z,
                cx,
                cy,
                // A chapa só gira sobre a mesa, nunca espelha: o sentido é o mesmo nas duas.
                horario,
                avanco: p.avanco,
            },
        );
        Ok(())
    }

    /// A folga é só a do arredondamento.
    fn no_curso(&self, x: Option<i64>, y: Option<i64>, folga: i64) -> Result<(), String> {
        for (eixo, valor, (menor, maior)) in [("X", x, self.curso_x), ("Y", y, self.curso_y)] {
            if let Some(v) = valor
                && (v < menor - folga || v > maior + folga)
            {
                return Err(format!(
                    "a ferramenta iria a {eixo} {} mm, fora do curso da mesa ({} a {} mm): a máquina bate no fim de curso ou para no meio do corte",
                    mm(v),
                    mm(menor),
                    mm(maior)
                ));
            }
        }
        Ok(())
    }

    /// Na altura segura ou acima, com a folga do arredondamento.
    fn alto_o_bastante(&self, z_da_maquina: i64) -> bool {
        self.mapa.z(z_da_maquina) + self.passo / 2 >= self.altura_segura
    }

    /// Na altura das viagens longas ou acima, com a mesma folga.
    fn na_altura_de_troca(&self, z_da_maquina: i64) -> bool {
        self.mapa.z(z_da_maquina) + self.passo / 2 >= self.altura_de_troca
    }

    fn conferir_altura_no_fim(&self) -> Result<(), String> {
        match self.z {
            Altura::Recolhida => Ok(()),
            Altura::Conhecida(z) | Altura::OutroComprimento(z) if self.alto_o_bastante(z) => Ok(()),
            Altura::Conhecida(z) | Altura::OutroComprimento(z) => Err(format!(
                "o programa acaba com a ferramenta a Z {} mm da chapa, abaixo da altura segura ({} mm): ela fica no material, e o próximo movimento a quebra",
                mm(self.mapa.z(z)),
                mm(self.altura_segura)
            )),
            Altura::Desconhecida => Err(format!(
                "o programa acaba sem se saber a altura da ferramenta: ela pode ter ficado no material{}",
                depois_do_m(self.m_do_z)
            )),
        }
    }

    /// Os modos que o programa supõe e não diz antes do primeiro movimento.
    fn avisar_modos_nao_declarados(&mut self) {
        let Some(ditos) = self.no_primeiro_movimento.take() else {
            return;
        };
        let tem_arco = self
            .trechos
            .iter()
            .any(|t| matches!(t.movimento, Movimento::Arco { .. }));
        for (precisa, codigo, modo) in [
            (true, 90, "em coordenada absoluta"),
            (true, 21, "em milímetros"),
            (tem_arco, 17, "no plano XY, para os arcos"),
        ] {
            if precisa && !ditos.contains(&codigo) {
                self.avisar(
                    0,
                    format!("o programa não diz G{codigo}: a máquina precisa já estar {modo}"),
                );
            }
        }
        let faltam: Vec<String> = [40, 49, 80, 94]
            .iter()
            .filter(|g| !ditos.contains(g))
            .map(|g| format!("G{g}"))
            .collect();
        if let Some((ultimo, outros)) = faltam.split_last() {
            let quais = if outros.is_empty() {
                ultimo.clone()
            } else {
                format!("{} e {ultimo}", outros.join(", "))
            };
            self.avisar(0, format!(
                "o programa não diz {quais}: a compensação de ferramenta, o ciclo ou o avanço por rotação que o programa anterior deixou ligado continua valendo"
            ));
        }
    }

    /// Sem G43, só a própria máquina pode saber que as ferramentas têm comprimentos diferentes.
    fn avisar_troca_sem_comprimento(&mut self) {
        if self.trocadas.len() > 1 && !self.usa_g43 {
            self.avisar(0, "o programa usa mais de uma ferramenta e nenhum G43: a máquina precisa acertar sozinha o comprimento de cada uma na troca".to_owned());
        }
    }
}

/// As regras de uma linha que não dependem do estado da máquina. Devolve o G de movimento dela.
fn conferir_forma(b: &Bloco) -> Result<Option<Modo>, String> {
    let mut movimentos = b.g.iter().filter_map(|g| Modo::de(*g));
    let modo = movimentos.next();
    if movimentos.next().is_some() {
        return Err("dois G de movimento na mesma linha: não dá para saber se a máquina corta ou anda rápido".to_owned());
    }
    let sem_efeito_junto = [
        (b.g.contains(&43) && b.g.contains(&49), "G43 e G49"),
        (b.m.contains(&3) && b.m.contains(&5), "M3 e M5"),
        (
            b.g.iter().filter(|g| (54..=59).contains(*g)).count() > 1,
            "duas origens (G54 a G59)",
        ),
    ];
    if let Some((_, quais)) = sem_efeito_junto.iter().find(|(junto, _)| *junto) {
        return Err(format!(
            "{quais} na mesma linha: não dá para saber qual a máquina obedece"
        ));
    }
    if b.m.contains(&4) {
        return Err("M4 gira o fuso ao contrário: a ferramenta não corta, queima a chapa e pode soltar; use M3".to_owned());
    }
    if b.espera() && (modo.is_some() || b.g.contains(&53) || b.tem_centro()) {
        return Err(
            "espera (G4) e movimento na mesma linha: não dá para saber se o eixo é tempo ou lugar"
                .to_owned(),
        );
    }
    if b.g.contains(&53) && modo != Some(Modo::Rapido) {
        return Err("G53 sem G0 na mesma linha: o conferidor só aceita coordenada da máquina em movimento rápido".to_owned());
    }
    if b.h.is_some() && !b.g.contains(&43) {
        return Err("H sem G43 na mesma linha: não dá para saber se a máquina muda o comprimento da ferramenta".to_owned());
    }
    let desconhecido = b.m.iter().find(|m| !m_conhecido(**m));
    if let Some(m) = desconhecido
        && (b.tem_eixo() || b.tem_centro())
    {
        return Err(format!(
            "M{m} com coordenada na mesma linha: o conferidor não conhece M{m} e não sabe para onde a máquina vai"
        ));
    }
    if b.tem_p && !b.espera() && desconhecido.is_none() {
        return Err(
            "P fora de uma espera (G4): o conferidor não sabe o que a máquina faria com ele"
                .to_owned(),
        );
    }
    Ok(modo)
}

// ---------------------------------------------------------------------------------------------
// Comparação com a trajetória
// ---------------------------------------------------------------------------------------------

/// Um corte que a trajetória pede.
struct Esperado<'a> {
    peca: &'a str,
    ferramenta: u32,
    inicio: Option<Ponto>,
    fim: Ponto,
    avanco: u32,
    /// Centro e sentido, quando é arco.
    arco: Option<((i64, i64), bool)>,
}

fn esperados(operacoes: &[Operacao]) -> Vec<Esperado<'_>> {
    let mut saida = Vec::new();
    for op in operacoes {
        let mut inicio = None;
        for m in &op.movimentos {
            let (fim, corte) = match *m {
                Movimento::Rapido { x, y, z } => ((x, y, z), None),
                Movimento::Corte { x, y, z, avanco } => ((x, y, z), Some((avanco, None))),
                Movimento::Arco {
                    x,
                    y,
                    z,
                    cx,
                    cy,
                    horario,
                    avanco,
                } => ((x, y, z), Some((avanco, Some(((cx, cy), horario))))),
            };
            if let Some((avanco, arco)) = corte {
                saida.push(Esperado {
                    peca: &op.peca,
                    ferramenta: op.ferramenta,
                    inicio,
                    fim,
                    avanco,
                    arco,
                });
            }
            inicio = Some(fim);
        }
    }
    saida
}

/// Os cortes lidos têm de ser os pedidos, na mesma ordem. Para na primeira diferença: dali em
/// diante tudo estaria fora de lugar e as mensagens só repetiriam.
fn comparar(
    trechos: &[TrechoLido],
    esperados: &[Esperado<'_>],
    passo: i64,
) -> Result<(), Divergencia> {
    let mut resto = trechos;
    for e in esperados {
        let Some(t) = resto.first() else {
            return Err(divergencia(
                0,
                format!(
                    "o programa acaba antes do corte até {}{}: a chapa sai com corte faltando",
                    ponto_mm(e.fim),
                    da_peca(e)
                ),
            ));
        };
        let usados = conferir_corte(t, resto, e, passo).map_err(|m| {
            divergencia(
                t.linha.max(m.linha),
                format!("{}{}", m.mensagem, da_peca(e)),
            )
        })?;
        resto = resto.get(usados..).unwrap_or(&[]);
    }
    match resto.first() {
        None => Ok(()),
        Some(t) => Err(divergencia(
            t.linha,
            "corte a mais: a trajetória já acabou, e a ferramenta cortaria onde ninguém pediu"
                .to_owned(),
        )),
    }
}

fn da_peca(e: &Esperado<'_>) -> String {
    if e.peca.is_empty() {
        String::new()
    } else {
        format!(" (peça {})", e.peca)
    }
}

/// Confere o corte pedido `e` contra os lidos a partir de `t`, e diz quantos ele usou. A divergência
/// vem sem o prefixo da linha: quem põe é `comparar`.
fn conferir_corte(
    t: &TrechoLido,
    resto: &[TrechoLido],
    e: &Esperado<'_>,
    passo: i64,
) -> Result<usize, Divergencia> {
    let erro = |mensagem: String| Divergencia {
        linha: t.linha,
        mensagem,
    };
    let inicio = e.inicio.ok_or_else(|| {
        erro(
            "a trajetória não diz de onde este corte parte: não dá para provar o programa"
                .to_owned(),
        )
    })?;
    conferir_ferramenta_e_avanco(t, e)?;
    if !perto(t.inicio, inicio, passo) {
        return Err(erro(format!(
            "o corte começa em {}, e a trajetória pede {}: falta, sobra ou está trocado o movimento de antes",
            ponto_mm(t.inicio),
            ponto_mm(inicio)
        )));
    }
    match (e.arco, t.movimento) {
        (None, Movimento::Corte { x, y, z, .. }) => {
            conferir_fim(t, (x, y, z), e, passo)?;
            Ok(1)
        }
        (
            Some((centro, pedido)),
            Movimento::Arco {
                x,
                y,
                z,
                cx,
                cy,
                horario,
                ..
            },
        ) => {
            if horario != pedido {
                return Err(erro(format!(
                    "o arco gira no sentido {}, e a trajetória pede o {}: a curva sai para o lado errado",
                    sentido(horario),
                    sentido(pedido)
                )));
            }
            if (cx - centro.0).abs() > 2 * passo || (cy - centro.1).abs() > 2 * passo {
                return Err(erro(format!(
                    "o centro do arco cai em X {} Y {} mm da chapa, e a trajetória pede X {} Y {}: a curva sai com outra forma",
                    mm(cx),
                    mm(cy),
                    mm(centro.0),
                    mm(centro.1)
                )));
            }
            conferir_fim(t, (x, y, z), e, passo)?;
            Ok(1)
        }
        (Some((centro, horario)), Movimento::Corte { .. }) => {
            conferir_arco_em_retas(resto, e, inicio, centro, horario, passo)
        }
        (None, _) => Err(erro(format!(
            "o programa faz uma curva onde a trajetória pede uma reta até {}",
            ponto_mm(e.fim)
        ))),
        (Some(_), _) => Err(erro(format!(
            "o programa não faz a curva até {} que a trajetória pede",
            ponto_mm(e.fim)
        ))),
    }
}

fn conferir_ferramenta_e_avanco(t: &TrechoLido, e: &Esperado<'_>) -> Result<(), Divergencia> {
    let erro = |mensagem: String| Divergencia {
        linha: t.linha,
        mensagem,
    };
    if t.ferramenta != e.ferramenta {
        return Err(erro(format!(
            "corte com a T{}, e a trajetória pede a T{}: a peça sai com outra medida",
            t.ferramenta, e.ferramenta
        )));
    }
    if let Movimento::Corte { avanco, .. } | Movimento::Arco { avanco, .. } = t.movimento
        && avanco != e.avanco
    {
        return Err(erro(format!(
            "corte a F{avanco}, e a trajetória pede F{}: rápido demais quebra a ferramenta, devagar demais queima a chapa",
            e.avanco
        )));
    }
    Ok(())
}

fn conferir_fim(
    t: &TrechoLido,
    fim: Ponto,
    e: &Esperado<'_>,
    passo: i64,
) -> Result<(), Divergencia> {
    if perto(fim, e.fim, passo) {
        return Ok(());
    }
    Err(Divergencia {
        linha: t.linha,
        mensagem: format!(
            "o corte vai até {}, e a trajetória pede {}: a peça sai com outra medida",
            ponto_mm(fim),
            ponto_mm(e.fim)
        ),
    })
}

/// Um arco pedido feito com retas (G1): cada ponta e cada meio de reta perto do círculo, andando
/// sempre no sentido pedido, sem passar do fim, e com o Z descendo por igual ao longo do ângulo.
fn conferir_arco_em_retas(
    trechos: &[TrechoLido],
    e: &Esperado<'_>,
    inicio: Ponto,
    centro: (i64, i64),
    horario: bool,
    passo: i64,
) -> Result<usize, Divergencia> {
    let raio = distancia((inicio.0, inicio.1), centro);
    let angulo_inicial = angulo((inicio.0, inicio.1), centro);
    let total = varrido(angulo_inicial, angulo((e.fim.0, e.fim.1), centro), horario);
    let limite = total + folga_de_angulo(passo, raio);
    // O ângulo de um passo do texto andado ao longo da curva.
    let um_passo = passo as f64 / raio.max(1) as f64;
    let mut andado = 0.0;
    let mut anterior = inicio;
    let mut angulo_anterior = angulo_inicial;
    let mut linha = 0;
    for (k, t) in trechos.iter().enumerate() {
        let Movimento::Corte { x, y, z, .. } = t.movimento else {
            break;
        };
        // Trocou de ferramenta ou subiu no meio: o arco parou antes do fim.
        if k > 0 && (t.ferramenta != e.ferramenta || !perto(t.inicio, anterior, passo)) {
            break;
        }
        linha = t.linha;
        conferir_ferramenta_e_avanco(t, e)?;
        let erro = |mensagem: String| Divergencia {
            linha: t.linha,
            mensagem,
        };
        let fim = (x, y, z);
        let meio = (
            (t.inicio.0 + x) / 2,
            (t.inicio.1 + y) / 2,
            (t.inicio.2 + z) / 2,
        );
        for ponto in [fim, meio] {
            let r = distancia((ponto.0, ponto.1), centro);
            if (r - raio).abs() > 30 + 2 * passo {
                return Err(erro(format!(
                    "a reta passa a {} mm do centro da curva, e a trajetória pede raio de {} mm: a curva sai com degrau ou com outra forma",
                    mm(r),
                    mm(raio)
                )));
            }
        }
        let chegou = perto(fim, e.fim, passo);
        // Uma reta só, do começo ao fim: o arco é tão curto que o ângulo dela é só arredondamento.
        if chegou && k == 0 {
            // A não ser que as pontas estejam perto porque o arco dá quase a volta toda. Até 4 µm, a
            // volta é só as duas pontas invertidas pelo arredondamento da trajetória.
            let pontas = distancia((inicio.0, inicio.1), (e.fim.0, e.fim.1));
            if total > PI + folga_de_angulo(passo, raio) && pontas > 4 {
                return Err(erro(format!(
                    "uma reta de {} mm no lugar de uma curva de mais de meia volta: a volta fica sem cortar",
                    mm(pontas)
                )));
            }
            return Ok(1);
        }
        let angulo_final = angulo((x, y), centro);
        let avanco = varrido(angulo_anterior, angulo_final, horario);
        if avanco <= 0.0 || avanco >= PI {
            return Err(erro(format!(
                "a reta não anda no sentido {} da curva: a ferramenta para ou volta sobre o corte",
                sentido(horario)
            )));
        }
        let z_no_angulo =
            |a: f64| inicio.2 as f64 + (e.fim.2 - inicio.2) as f64 * (a / total).clamp(0.0, 1.0);
        // O ângulo é o do ponto arredondado: até um passo ao longo da curva, o caminho pedido pode
        // estar em outro Z, e vale a faixa entre os dois. Numa descida íngreme (3 µm de Z por µm
        // andado) isso são 3 passos; numa rampa suave (0,04 µm por µm) não chega a um décimo de passo,
        // e a folga continua a ser a dos 2 passos do próprio Z.
        let fora_do_z = |z: i64, a: f64| {
            let (z, folga) = (z as f64, (2 * passo) as f64);
            let (antes, depois) = (z_no_angulo(a - um_passo), z_no_angulo(a + um_passo));
            z < antes.min(depois) - folga || z > antes.max(depois) + folga
        };
        if fora_do_z(meio.2, andado + avanco / 2.0) || fora_do_z(z, andado + avanco) {
            return Err(erro(format!(
                "a ferramenta está a Z {} mm da chapa neste ponto da curva, e deveria descer por igual até {} mm",
                mm(z),
                mm(e.fim.2)
            )));
        }
        andado += avanco;
        if andado > limite {
            return Err(erro(format!(
                "a curva passa do fim, que é {}: a ferramenta corta além do pedido",
                ponto_mm(e.fim)
            )));
        }
        if chegou {
            return Ok(k + 1);
        }
        anterior = fim;
        angulo_anterior = angulo_final;
    }
    Err(Divergencia {
        linha,
        mensagem: format!(
            "a curva para em {} e não chega a {}: fica um pedaço sem cortar",
            ponto_mm(anterior),
            ponto_mm(e.fim)
        ),
    })
}

// ---------------------------------------------------------------------------------------------
// Contas e textos
// ---------------------------------------------------------------------------------------------

/// O fim da recusa quando a posição se perdeu num M que o conferidor não conhece (o do vácuo, por
/// exemplo): qual foi, onde, e o que escrever depois dele. Vazio se o motivo é outro.
fn depois_do_m(m: Option<MNaLinha>) -> String {
    m.map_or(String::new(), |(m, linha)| {
        format!(
            "; depois do M{m} (linha {linha}) não se sabe onde a ferramenta está: diga o Z de novo, com `G0 Z{{z_de_troca}}` logo depois dele ou, se o comando o aceita e o Z0 da máquina é o alto do eixo, `G0 G53 Z0`"
        )
    })
}

/// Como [`depois_do_m`], quando o que falta é o X e o Y: dizer só o Z de novo não resolve.
fn depois_do_m_sem_xy(m: Option<MNaLinha>) -> String {
    m.map_or(String::new(), |(m, linha)| {
        format!(
            "; depois do M{m} (linha {linha}) não se sabe onde a ferramenta está: diga o Z de novo, com `G0 Z{{z_de_troca}}`, e em seguida o X e o Y, com G0, antes de descer"
        )
    })
}

/// Dois pontos a até `folga` µm em cada eixo.
fn perto(a: Ponto, b: Ponto, folga: i64) -> bool {
    (a.0 - b.0).abs() <= folga && (a.1 - b.1).abs() <= folga && (a.2 - b.2).abs() <= folga
}

/// Distância entre dois pontos do plano, em µm inteiros (para baixo).
fn distancia(a: (i64, i64), b: (i64, i64)) -> i64 {
    let quadrado = |v: i64| u128::from(v.unsigned_abs()).pow(2);
    let soma = quadrado(a.0 - b.0) + quadrado(a.1 - b.1);
    i64::try_from(soma.isqrt()).unwrap_or(i64::MAX)
}

/// Ângulo do ponto visto do centro, em radianos.
fn angulo(ponto: (i64, i64), centro: (i64, i64)) -> f64 {
    ((ponto.1 - centro.1) as f64).atan2((ponto.0 - centro.0) as f64)
}

/// Quanto se gira de um ângulo ao outro no sentido pedido, de 0 a uma volta, em radianos.
fn varrido(de: f64, ate: f64, horario: bool) -> f64 {
    if horario { de - ate } else { ate - de }.rem_euclid(TAU)
}

/// Quanto o arredondamento das coordenadas pode mudar o ângulo de um arco, em radianos.
fn folga_de_angulo(passo: i64, raio: i64) -> f64 {
    (4.0 * (passo + 1) as f64 / raio.max(1) as f64).min(0.5)
}

fn sentido(horario: bool) -> &'static str {
    if horario {
        "horário (G2)"
    } else {
        "anti-horário (G3)"
    }
}

fn ponto_mm(p: Ponto) -> String {
    format!("X {} Y {} Z {} mm", mm(p.0), mm(p.1), mm(p.2))
}

/// Micrômetros em mm, com três casas.
fn mm(v: i64) -> String {
    let sinal = if v < 0 { "-" } else { "" };
    let v = v.unsigned_abs();
    format!("{sinal}{}.{:03}", v / 1000, v % 1000)
}
