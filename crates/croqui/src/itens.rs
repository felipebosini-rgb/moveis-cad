//! Itens tocados no croqui: porta, janela e vão, e apagar parede ou abertura por toque.
//!
//! Cada função que muda o projeto é **uma transação** do `modelo`: se recusa, o projeto fica como
//! estava e a mensagem sai em português. Medidas em mm, `f64`, sem pânico.
//!
//! - [`inserir_abertura`]: a abertura fica centrada no toque, dentro do espaço útil do trecho da
//!   parede. O espaço útil é o trecho menos as margens das paredes que chegam nas pontas dele.
//! - [`alterar_abertura`]: as mesmas conferências, sem contar a própria abertura. Não tira a marca
//!   "A DEFINIR" da altura nem do peitoril (a da vista da parede é que tira).
//! - [`virar_porta`]: inverte a dobradiça e/ou o lado para onde a folha abre.
//! - [`apagar`]: apaga a abertura, ou a parede (e então o que ela leva e o que acontece com os
//!   cômodos). [`vai_junto`] diz o que sai antes, para a tela confirmar.
//! - [`item_em`]: o que está sob o toque, abertura antes de parede.

use std::collections::BTreeMap;

use modelo::{
    Abertura, Ambiente, ApoioDoPonto, Comodo, ETIQUETA_A_DEFINIR_ALTURA,
    ETIQUETA_A_DEFINIR_PEITORIL, Etiqueta, Fase, Id, LadoPorta, LadoReferencia, MedidaTravada,
    Nivel, Parede, PontoPlanta, Projeto, Registro, SentidoAbertura, TipoAbertura, TipoDaVista, Tx,
    VistaProjeto,
};

use crate::rede::{RAIO_DO_NO, Rede, Trecho};

/// Até onde a margem de uma parede quase paralela pode avançar sobre a outra, em mm.
const MARGEM_MAXIMA_MM: f64 = 300.0;

/// Tolerância, em mm, para duas pontas de contorno serem o mesmo vértice (mesma de `medidas`).
const EQUIVALENTE_MM: f64 = 0.5;

/// Folga numérica, em mm, nas comparações de posição.
pub(crate) const FOLGA_MM: f64 = 1e-9;

/// Abaixo desta distância do eixo, o toque é "no eixo" (e a folha abre para o lado de referência).
const NO_EIXO_MM: f64 = 1e-6;

/// Cruzamento de direções abaixo disto é parede colinear (não impõe margem).
const COLINEAR: f64 = 1e-9;

/// Limites de medida da abertura, iguais aos do desktop (`editor`).
pub(crate) const LARGURA_DA_ABERTURA: (f64, f64) = (50.0, 10_000.0);
pub(crate) const ALTURA_DA_ABERTURA: (f64, f64) = (50.0, 10_000.0);
pub(crate) const PEITORIL: (f64, f64) = (0.0, 10_000.0);

/// As medidas de uma abertura nova ou alterada: o que a pessoa escolhe para porta, janela ou vão.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ModeloDeAbertura {
    pub tipo: TipoAbertura,
    pub largura: f64,
    pub altura: f64,
    pub peitoril: f64,
}

impl ModeloDeAbertura {
    /// Porta de 800 × 2100 mm, sem peitoril.
    pub fn porta() -> Self {
        Self {
            tipo: TipoAbertura::Porta,
            largura: 800.0,
            altura: 2100.0,
            peitoril: 0.0,
        }
    }

    /// Janela de 1200 × 1200 mm, a 1000 mm do chão.
    pub fn janela() -> Self {
        Self {
            tipo: TipoAbertura::Janela,
            largura: 1200.0,
            altura: 1200.0,
            peitoril: 1000.0,
        }
    }

    /// Vão de 900 × 2100 mm, sem peitoril.
    pub fn vao() -> Self {
        Self {
            tipo: TipoAbertura::Vao,
            largura: 900.0,
            altura: 2100.0,
            peitoril: 0.0,
        }
    }
}

/// O que o toque encontrou: uma parede, ou uma abertura que está sobre ela.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    Parede(Id<Parede>),
    Abertura(Id<Abertura>),
}

/// O que sai junto com o item apagado (a tela mostra antes de confirmar).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VaiJunto {
    /// Aberturas da parede (a parede as leva).
    pub aberturas: usize,
    /// Pontos de instalação apoiados na parede.
    pub pontos: usize,
    /// Móveis encostados na parede (ficam soltos, não são apagados).
    pub moveis: usize,
    /// Vistas de elevação que apontam para a parede (ficam vazias, com aviso).
    pub vistas: usize,
    /// Cômodos que deixam de existir (somem junto com a parede).
    pub saem: Vec<String>,
    /// Cômodos que passam a ocupar o espaço: o contorno deles cresce até a parede que some.
    pub crescem: Vec<String>,
    /// Cômodos que ficam como estavam, sem acompanhar as paredes (piso, forro ou ponto impedem, ou já há
    /// outro cômodo no lugar).
    pub ficam: Vec<String>,
}

/// O que o apagar deixa para a tela dizer depois.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Apagado {
    pub avisos: Vec<String>,
}

/// Mensagem genérica quando a transação do modelo recusa a mudança. O detalhe técnico não sai na tela.
pub(crate) const MSG_RECUSA: &str =
    "Não foi possível fazer essa mudança: o projeto não a aceitaria.";

/// Número como o desktop escreve nas mensagens (sem separador de milhar, vírgula decimal).
pub(crate) fn numero(v: f64) -> String {
    if v == v.trunc() && v.abs() < 1e15 {
        format!("{v:.0}")
    } else {
        let s = format!("{v:.4}");
        s.trim_end_matches('0')
            .trim_end_matches('.')
            .replace('.', ",")
    }
}

/// `Err` com a mensagem se `v` não está em `faixa` (inclusive).
pub(crate) fn conferir(nome: &str, v: f64, faixa: (f64, f64)) -> Result<(), String> {
    if v.is_finite() && v >= faixa.0 && v <= faixa.1 {
        return Ok(());
    }
    Err(format!(
        "{nome} precisa estar entre {} e {} mm.",
        numero(faixa.0),
        numero(faixa.1)
    ))
}

pub(crate) fn conferir_medidas(m: &ModeloDeAbertura) -> Result<(), String> {
    conferir("A largura da abertura", m.largura, LARGURA_DA_ABERTURA)?;
    conferir("A altura da abertura", m.altura, ALTURA_DA_ABERTURA)?;
    conferir("O peitoril", m.peitoril, PEITORIL)
}

/// A abertura (peitoril + altura) não pode passar do topo da parede.
pub(crate) fn conferir_topo(
    peitoril: f64,
    altura: f64,
    altura_da_parede: f64,
) -> Result<(), String> {
    if peitoril + altura > altura_da_parede {
        return Err(format!(
            "A abertura (peitoril {} + altura {} = {} mm) passa do topo da parede ({} mm).",
            numero(peitoril),
            numero(altura),
            numero(peitoril + altura),
            numero(altura_da_parede)
        ));
    }
    Ok(())
}

/// Nome da abertura no começo da frase da recusa de espaço.
pub(crate) fn sujeito(tipo: TipoAbertura) -> &'static str {
    match tipo {
        TipoAbertura::Porta => "Uma porta",
        TipoAbertura::Janela => "Uma janela",
        TipoAbertura::Vao => "Um vão",
    }
}

/// Nome da transação de criação, como aparece no desfazer.
fn nome_da_criacao(tipo: TipoAbertura) -> &'static str {
    match tipo {
        TipoAbertura::Porta => "Porta",
        TipoAbertura::Janela => "Janela",
        TipoAbertura::Vao => "Vão",
    }
}

/// `v` limitado a `[lo, hi]`, sem pânico quando `hi < lo` (o espaço some por um fio de folga).
fn encaixa(v: f64, lo: f64, hi: f64) -> f64 {
    if hi < lo { lo } else { v.max(lo).min(hi) }
}

fn cruz(a: (f64, f64), b: (f64, f64)) -> f64 {
    a.0 * b.1 - a.1 * b.0
}

fn distancia_ao_segmento(p: PontoPlanta, a: PontoPlanta, b: PontoPlanta) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let c2 = dx * dx + dy * dy;
    let t = if c2 <= 0.0 {
        0.0
    } else {
        (((p.x - a.x) * dx + (p.y - a.y) * dy) / c2).clamp(0.0, 1.0)
    };
    (p.x - (a.x + t * dx)).hypot(p.y - (a.y + t * dy))
}

/// Distância com sinal de `p` ao longo da normal `n`, a partir de `o`.
fn ao_longo_da_normal(p: PontoPlanta, o: PontoPlanta, n: (f64, f64)) -> f64 {
    (p.x - o.x) * n.0 + (p.y - o.y) * n.1
}

fn deslocado(p: PontoPlanta, n: (f64, f64), d: f64) -> PontoPlanta {
    PontoPlanta::novo(p.x + n.0 * d, p.y + n.1 * d)
}

/// Corta um polígono convexo pelo semiplano `f(p) >= 0` (Sutherland-Hodgman).
fn recortar(poligono: Vec<PontoPlanta>, f: impl Fn(PontoPlanta) -> f64) -> Vec<PontoPlanta> {
    let n = poligono.len();
    let mut saida = Vec::with_capacity(n + 1);
    for i in 0..n {
        let (Some(&a), Some(&b)) = (poligono.get(i), poligono.get((i + 1) % n)) else {
            continue;
        };
        let (fa, fb) = (f(a), f(b));
        if fa >= 0.0 {
            saida.push(a);
        }
        if (fa >= 0.0) != (fb >= 0.0) {
            let t = fa / (fa - fb);
            saida.push(PontoPlanta::novo(
                a.x + (b.x - a.x) * t,
                a.y + (b.y - a.y) * t,
            ));
        }
    }
    saida
}

/// Quanto a parede `w` precisa ficar longe da ponta `n` do trecho (a real, não a do nó), no sentido
/// `sigma` (+1 para o trecho que segue para o fim da parede, −1 para o que volta ao início). `no` é o
/// nó dessa ponta, para achar as paredes que chegam nele. É o avanço, sobre o eixo de `w`, a partir
/// de `n`, do corpo das outras paredes que chegam ou cruzam no nó e entram no corpo de `w` (com a
/// folga de 1 mm nas faces). Parede colinear não conta; a margem de uma parede quase paralela para
/// em 300 mm.
fn margem_no_no(rede: &Rede, parede: Id<Parede>, no: usize, n: PontoPlanta, sigma: f64) -> f64 {
    let (Some(w), Some(noh)) = (rede.parede(parede), rede.nos().get(no)) else {
        return 0.0;
    };
    let u = w.direcao;
    let nw = w.normal();
    let (lo_w, hi_w) = w.faixa_do_corpo();
    let (lo_w, hi_w) = (lo_w - RAIO_DO_NO, hi_w + RAIO_DO_NO);
    let mut margem = 0.0_f64;
    for v in rede.paredes() {
        if v.id == w.id || cruz(v.direcao, u).abs() < COLINEAR {
            continue;
        }
        let chega = distancia_ao_segmento(noh.ponto, v.inicio, v.fim) <= RAIO_DO_NO
            || noh.pontas.iter().any(|p| {
                (p.x - v.inicio.x).hypot(p.y - v.inicio.y) <= FOLGA_MM
                    || (p.x - v.fim.x).hypot(p.y - v.fim.y) <= FOLGA_MM
            });
        if !chega {
            continue;
        }
        let (lo_v, hi_v) = v.faixa_do_corpo();
        let nv = v.normal();
        let corpo = vec![
            deslocado(v.inicio, nv, lo_v),
            deslocado(v.fim, nv, lo_v),
            deslocado(v.fim, nv, hi_v),
            deslocado(v.inicio, nv, hi_v),
        ];
        let dentro = recortar(corpo, |p| ao_longo_da_normal(p, w.inicio, nw) - lo_w);
        let dentro = recortar(dentro, |p| hi_w - ao_longo_da_normal(p, w.inicio, nw));
        let avanco = dentro
            .iter()
            .map(|p| sigma * ((p.x - n.x) * u.0 + (p.y - n.y) * u.1))
            .fold(0.0_f64, f64::max);
        margem = margem.max(avanco.min(MARGEM_MAXIMA_MM));
    }
    margem
}

/// O espaço útil de um trecho: de `a` a `b`, em mm ao longo da parede.
pub(crate) struct Espaco {
    pub(crate) a: f64,
    pub(crate) b: f64,
}

/// O espaço útil do trecho. A margem mede a partir da ponta real do trecho (`s0` e `s1` da parede),
/// não do nó: a divisória que começa na face de outra parede começa ali, não no eixo.
pub(crate) fn espaco_do_trecho(rede: &Rede, t: Trecho) -> Espaco {
    let Some(w) = rede.parede(t.parede) else {
        return Espaco { a: t.s0, b: t.s1 };
    };
    let (inicio, fim) = (w.ponto_em(t.s0), w.ponto_em(t.s1));
    Espaco {
        a: t.s0 + margem_no_no(rede, t.parede, t.de, inicio, 1.0),
        b: t.s1 - margem_no_no(rede, t.parede, t.ate, fim, -1.0),
    }
}

/// A rede do nível. Projeto sem nível (o desktop): as paredes sem nível valem para o nível dado.
pub(crate) fn rede_do_nivel(projeto: &Projeto, nivel: Id<Nivel>) -> Rede {
    Rede::do_nivel_com_mais_baixo(
        projeto,
        nivel,
        projeto.vista().nivel_mais_baixo().or(Some(nivel)),
    )
}

/// Sentido de uma porta sem sentido (projeto antigo, ou uma que passa a ser porta): dobradiça à
/// esquerda, abre para o lado de referência.
pub(crate) fn sentido_padrao() -> SentidoAbertura {
    SentidoAbertura {
        dobradica: LadoPorta::Esquerda,
        abre_para_referencia: true,
    }
}

/// O trecho da parede que contém `s` (mm do início da parede).
pub(crate) fn trecho_em(rede: &Rede, parede: Id<Parede>, s: f64) -> Option<Trecho> {
    rede.trechos()
        .iter()
        .copied()
        .find(|t| t.parede == parede && t.s0 - FOLGA_MM <= s && s <= t.s1 + FOLGA_MM)
}

/// Intervalos `(início, fim)` das aberturas da parede, sem a que se está alterando.
pub(crate) fn ocupados_da_parede(
    projeto: &Projeto,
    parede: Id<Parede>,
    excluir: Option<Id<Abertura>>,
) -> Vec<(f64, f64)> {
    projeto
        .aberturas()
        .iter()
        .filter(|(id, a)| a.parede == parede && Some(*id) != excluir)
        .map(|(_, a)| (a.posicao, a.posicao + a.largura))
        .collect()
}

/// A abertura de largura `largura` começando em `p` encosta em algum intervalo ocupado.
pub(crate) fn sobrepoe(p: f64, largura: f64, ocupados: &[(f64, f64)]) -> bool {
    ocupados
        .iter()
        .any(|&(o0, o1)| p < o1 - FOLGA_MM && o0 < p + largura - FOLGA_MM)
}

/// A posição (início, em mm do início da parede) da abertura no espaço, centrada em `centro` se
/// couber. Se não couber ali, a posição livre mais perto do centro no mesmo espaço (varrendo as
/// folgas entre as aberturas).
pub(crate) fn posicao_no_espaco(
    espaco: &Espaco,
    tipo: TipoAbertura,
    largura: f64,
    centro: f64,
    ocupados: &[(f64, f64)],
) -> Result<f64, String> {
    let livre = (espaco.b - espaco.a).max(0.0);
    if livre + FOLGA_MM < largura {
        return Err(format!(
            "{} de {} mm não cabe nesse trecho, que tem {} mm livres.",
            sujeito(tipo),
            numero(largura),
            numero(livre)
        ));
    }
    let centrada = encaixa(centro - largura / 2.0, espaco.a, espaco.b - largura);
    if !sobrepoe(centrada, largura, ocupados) {
        return Ok(centrada);
    }
    let mut ocupados_no_espaco: Vec<(f64, f64)> = ocupados
        .iter()
        .copied()
        .filter(|&(o0, o1)| o1 > espaco.a && o0 < espaco.b)
        .collect();
    ocupados_no_espaco.sort_by(|x, y| x.0.total_cmp(&y.0));
    let mut folgas: Vec<(f64, f64)> = Vec::new();
    let mut cursor = espaco.a;
    for (o0, o1) in ocupados_no_espaco {
        if o0 > cursor {
            folgas.push((cursor, o0));
        }
        cursor = cursor.max(o1);
    }
    if espaco.b > cursor {
        folgas.push((cursor, espaco.b));
    }
    let mut melhor: Option<(f64, f64)> = None;
    for (g0, g1) in folgas {
        if g1 - g0 + FOLGA_MM < largura {
            continue;
        }
        let p = encaixa(centro - largura / 2.0, g0, g1 - largura);
        let distancia = (p + largura / 2.0 - centro).abs();
        if melhor.is_none_or(|(d, _)| distancia < d) {
            melhor = Some((distancia, p));
        }
    }
    match melhor {
        Some((_, p)) => Ok(p),
        None => Err("Não há espaço livre nesse trecho da parede.".to_owned()),
    }
}

/// Arredonda a posição para 1 mm, se o resultado continua no espaço útil e sem sobrepor.
fn arredondada(p: f64, espaco: &Espaco, largura: f64, ocupados: &[(f64, f64)]) -> f64 {
    let r = p.round();
    let no_espaco = r >= espaco.a - FOLGA_MM && r <= espaco.b - largura + FOLGA_MM;
    if no_espaco && !sobrepoe(r, largura, ocupados) {
        r
    } else {
        p
    }
}

/// Porta: para que lado a folha abre. O lado do toque em relação ao eixo; no eixo, o de referência.
fn abre_para_referencia(parede: &Parede, toque: PontoPlanta) -> bool {
    let (dx, dy) = (
        parede.fim.x - parede.inicio.x,
        parede.fim.y - parede.inicio.y,
    );
    let comprimento = dx.hypot(dy);
    let cruzamento = dx * (toque.y - parede.inicio.y) - dy * (toque.x - parede.inicio.x);
    if comprimento <= 0.0 || cruzamento.abs() / comprimento <= NO_EIXO_MM {
        return true;
    }
    let esquerda_e_referencia = parede.lado_referencia != LadoReferencia::Direito;
    (cruzamento > 0.0) == esquerda_e_referencia
}

pub(crate) fn trocado(lado: LadoPorta) -> LadoPorta {
    match lado {
        LadoPorta::Esquerda => LadoPorta::Direita,
        LadoPorta::Direita => LadoPorta::Esquerda,
    }
}

/// Cor da marca "A DEFINIR" nova (laranja), a mesma do padrão do reconhecimento.
const COR_A_DEFINIR: [u8; 3] = [230, 126, 34];

/// Id da etiqueta "A DEFINIR" `nome`, na transação `tx`: a primeira etiqueta de mesmo nome que o
/// projeto já tem (com a cor e a visibilidade que tiver), ou uma nova, laranja e oculta. É a
/// `etiqueta_de_nome` do `reconhecimento`, que o `croqui` não pode usar.
fn etiqueta_a_definir(tx: &mut Tx<'_>, nome: &str) -> Id<Etiqueta> {
    let existente = tx
        .projeto()
        .etiquetas()
        .iter()
        .find(|(_, e)| e.nome == nome)
        .map(|(id, _)| id);
    existente.unwrap_or_else(|| {
        tx.inserir(Etiqueta {
            nome: nome.to_owned(),
            cor: COR_A_DEFINIR,
            visivel: false,
        })
    })
}

/// Insere porta, janela ou vão no toque (`ponto`, até `raio` mm de uma parede do nível). A abertura
/// nasce com a marca "A DEFINIR" da altura (e, na janela, do peitoril): veio do padrão, não de medida.
pub fn inserir_abertura(
    projeto: &mut Projeto,
    nivel: Id<Nivel>,
    ponto: PontoPlanta,
    raio: f64,
    modelo: &ModeloDeAbertura,
    dobradica: LadoPorta,
    fase: Fase,
) -> Result<(Id<Abertura>, Registro), String> {
    conferir_medidas(modelo)?;
    let rede = rede_do_nivel(projeto, nivel);
    let (parede_id, s, _) = rede
        .parede_perto(ponto, raio)
        .ok_or_else(|| "Toque sobre uma parede.".to_owned())?;
    let parede = projeto
        .paredes()
        .obter(parede_id)
        .ok_or_else(|| "Toque sobre uma parede.".to_owned())?;
    let sentido = SentidoAbertura {
        dobradica,
        abre_para_referencia: abre_para_referencia(parede, ponto),
    };
    inserir_abertura_na_parede(projeto, nivel, parede_id, s, modelo, Some(sentido), fase)
}

/// Insere a abertura na parede `parede_id`, com o centro em `s` (mm do início da parede), numa
/// transação só. `sentido` vale para a porta (sem ele, a porta sai com o padrão); janela e vão não
/// têm sentido. As conferências e as mensagens são as de [`inserir_abertura`]. Porta e vão levam a
/// marca "A DEFINIR" da altura; a janela leva também a do peitoril, nessa ordem. A etiqueta que
/// faltar nasce na mesma transação, então desfazer a inserção tira também a etiqueta.
pub(crate) fn inserir_abertura_na_parede(
    projeto: &mut Projeto,
    nivel: Id<Nivel>,
    parede_id: Id<Parede>,
    s: f64,
    modelo: &ModeloDeAbertura,
    sentido: Option<SentidoAbertura>,
    fase: Fase,
) -> Result<(Id<Abertura>, Registro), String> {
    conferir_medidas(modelo)?;
    let rede = rede_do_nivel(projeto, nivel);
    let altura_da_parede = projeto
        .paredes()
        .obter(parede_id)
        .map(|p| p.altura)
        .ok_or_else(|| "Toque sobre uma parede.".to_owned())?;
    conferir_topo(modelo.peitoril, modelo.altura, altura_da_parede)?;
    let trecho =
        trecho_em(&rede, parede_id, s).ok_or_else(|| "Toque sobre uma parede.".to_owned())?;
    let espaco = espaco_do_trecho(&rede, trecho);
    let ocupados = ocupados_da_parede(projeto, parede_id, None);
    let posicao = posicao_no_espaco(&espaco, modelo.tipo, modelo.largura, s, &ocupados)?;
    let posicao = arredondada(posicao, &espaco, modelo.largura, &ocupados);
    let sentido = match modelo.tipo {
        TipoAbertura::Porta => Some(sentido.unwrap_or_else(sentido_padrao)),
        _ => None,
    };
    let (id, registro) = projeto
        .transacao(nome_da_criacao(modelo.tipo), |tx| {
            let mut etiquetas = vec![etiqueta_a_definir(tx, ETIQUETA_A_DEFINIR_ALTURA)];
            if modelo.tipo == TipoAbertura::Janela {
                etiquetas.push(etiqueta_a_definir(tx, ETIQUETA_A_DEFINIR_PEITORIL));
            }
            Ok(tx.inserir(Abertura {
                parede: parede_id,
                tipo: modelo.tipo,
                posicao,
                largura: modelo.largura,
                altura: modelo.altura,
                peitoril: modelo.peitoril,
                sentido,
                detalhe: None,
                fase,
                etiquetas,
            }))
        })
        .map_err(|_| MSG_RECUSA.to_owned())?;
    Ok((id, registro))
}

/// Altera as medidas e o tipo da abertura, mantendo o centro (ou a posição livre mais perto dele).
/// Se a largura não mudou, a posição fica como está: só o topo e os limites são conferidos.
/// A marca "A DEFINIR" não sai aqui, nem a da altura nem a do peitoril: a marca sai na vista da
/// parede, quando a medida foi conferida (`croqui::elevacao::definir_abertura`). A exceção é a do
/// peitoril, quando o tipo deixa de ser janela (o campo deixa de existir). Trocar o tipo para
/// janela não põe a marca do peitoril: a tela não troca o tipo, e quem passar a trocar decide.
pub fn alterar_abertura(
    projeto: &mut Projeto,
    id: Id<Abertura>,
    modelo: &ModeloDeAbertura,
) -> Result<Registro, String> {
    conferir_medidas(modelo)?;
    let atual = projeto
        .aberturas()
        .obter(id)
        .cloned()
        .ok_or_else(|| "A abertura não existe mais.".to_owned())?;
    let parede_id = atual.parede;
    let (altura_da_parede, nivel) = {
        let vista = projeto.vista();
        let p = projeto
            .paredes()
            .obter(parede_id)
            .ok_or_else(|| "A parede da abertura não existe mais.".to_owned())?;
        // Sem nível no projeto, um nível provisório: as paredes sem nível valem para ele.
        let nivel = vista
            .nivel_da_parede(p)
            .or(vista.nivel_mais_baixo())
            .unwrap_or_else(Id::novo);
        (p.altura, nivel)
    };
    conferir_topo(modelo.peitoril, modelo.altura, altura_da_parede)?;
    let posicao = if (modelo.largura - atual.largura).abs() < FOLGA_MM {
        atual.posicao
    } else {
        let rede = rede_do_nivel(projeto, nivel);
        let centro = atual.posicao + atual.largura / 2.0;
        let trecho = trecho_em(&rede, parede_id, centro)
            .ok_or_else(|| "A abertura não está numa parede do croqui.".to_owned())?;
        let espaco = espaco_do_trecho(&rede, trecho);
        let ocupados = ocupados_da_parede(projeto, parede_id, Some(id));
        let livre = posicao_no_espaco(&espaco, modelo.tipo, modelo.largura, centro, &ocupados)?;
        arredondada(livre, &espaco, modelo.largura, &ocupados)
    };
    // Sentido: a mesma porta (tipo igual) mantém o que tem, até o "sem sentido". Vira porta, usa
    // o que tinha ou o padrão. Sai de porta, não tem mais sentido.
    let sentido = if modelo.tipo == atual.tipo {
        atual.sentido
    } else if modelo.tipo == TipoAbertura::Porta {
        atual.sentido.or(Some(sentido_padrao()))
    } else {
        None
    };
    // A DEFINIR: a planta não tira marca de altura nem de peitoril. Só sai a do peitoril, quando o
    // tipo muda para um que não tem peitoril (o campo deixa de existir).
    let marcas = if modelo.tipo != atual.tipo && modelo.tipo != TipoAbertura::Janela {
        projeto.marcas_a_definir(&atual.etiquetas, &[ETIQUETA_A_DEFINIR_PEITORIL])
    } else {
        Vec::new()
    };
    let (_, registro) = projeto
        .transacao("Alterar porta/janela/vão", |tx| {
            tx.alterar(id, |a| {
                a.tipo = modelo.tipo;
                a.posicao = posicao;
                a.largura = modelo.largura;
                a.altura = modelo.altura;
                a.peitoril = modelo.peitoril;
                a.sentido = sentido;
                a.etiquetas.retain(|e| !marcas.contains(e));
            })
        })
        .map_err(|_| MSG_RECUSA.to_owned())?;
    Ok(registro)
}

/// Inverte a dobradiça (`dobradica`) e/ou o lado para onde a folha abre (`lado`) de uma porta.
pub fn virar_porta(
    projeto: &mut Projeto,
    id: Id<Abertura>,
    dobradica: bool,
    lado: bool,
) -> Result<Registro, String> {
    let atual = projeto
        .aberturas()
        .obter(id)
        .ok_or_else(|| "A abertura não existe mais.".to_owned())?;
    if atual.tipo != TipoAbertura::Porta {
        return Err("Só uma porta tem dobradiça e lado para virar.".to_owned());
    }
    if !dobradica && !lado {
        return Err("Escolha o que virar: a dobradiça, o lado ou os dois.".to_owned());
    }
    let (_, registro) = projeto
        .transacao("Virar porta", |tx| {
            tx.alterar(id, |a| {
                // Porta sem sentido (projeto antigo) parte do padrão.
                let mut s = a.sentido.unwrap_or_else(sentido_padrao);
                if dobradica {
                    s.dobradica = trocado(s.dobradica);
                }
                if lado {
                    s.abre_para_referencia = !s.abre_para_referencia;
                }
                a.sentido = Some(s);
            })
        })
        .map_err(|_| MSG_RECUSA.to_owned())?;
    Ok(registro)
}

/// O que está sob o toque: a abertura cujo retângulo (o trecho dela sobre o corpo da parede) está
/// a até `raio` mm, senão a parede. Empate: a mais perto, depois a de menor `Id`.
pub fn item_em(projeto: &Projeto, nivel: Id<Nivel>, ponto: PontoPlanta, raio: f64) -> Option<Item> {
    let rede = rede_do_nivel(projeto, nivel);
    let mut melhor: Option<(f64, Id<Abertura>)> = None;
    for (aid, ab) in projeto.aberturas().iter() {
        let Some(w) = rede.parede(ab.parede) else {
            continue;
        };
        let rel = (ponto.x - w.inicio.x, ponto.y - w.inicio.y);
        let s = rel.0 * w.direcao.0 + rel.1 * w.direcao.1;
        let d = rel.0 * w.normal().0 + rel.1 * w.normal().1;
        let (lo, hi) = w.faixa_do_corpo();
        let fora_em_s = (ab.posicao - s).max(s - (ab.posicao + ab.largura)).max(0.0);
        let fora_em_d = (lo - d).max(d - hi).max(0.0);
        let dist = fora_em_s.hypot(fora_em_d);
        if dist <= raio && melhor.is_none_or(|(md, mid)| dist < md || (dist == md && aid < mid)) {
            melhor = Some((dist, aid));
        }
    }
    if let Some((_, aid)) = melhor {
        return Some(Item::Abertura(aid));
    }
    rede.parede_perto(ponto, raio)
        .map(|(id, _, _)| Item::Parede(id))
}

fn tem_coisas(vista: VistaProjeto<'_>, comodo: Id<Comodo>) -> bool {
    vista.pisos().iter().any(|(_, p)| p.comodo == comodo)
        || vista.forros().iter().any(|(_, f)| f.comodo == comodo)
        || vista.pontos().iter().any(|(_, pt)| {
            matches!(
                pt.apoio,
                ApoioDoPonto::Forro { comodo: c, .. } | ApoioDoPonto::Piso { comodo: c, .. }
                if c == comodo
            )
        })
}

/// Dois contornos são o mesmo: cada vértice perto de um vértice do outro.
fn equivalentes(a: &[PontoPlanta], b: &[PontoPlanta]) -> bool {
    let perto = |p: &PontoPlanta, c: &[PontoPlanta]| {
        c.iter()
            .any(|q| (p.x - q.x).hypot(p.y - q.y) <= EQUIVALENTE_MM)
    };
    !a.is_empty()
        && a.len() == b.len()
        && a.iter().all(|p| perto(p, b))
        && b.iter().all(|q| perto(q, a))
}

fn area_do(contorno: &[PontoPlanta]) -> f64 {
    modelo::area_poligono(contorno)
}

/// `interno` cabe em `externo`: todos os vértices dentro ou na borda, e não é maior.
fn contem(externo: &[PontoPlanta], interno: &[PontoPlanta]) -> bool {
    if interno.is_empty() || area_do(interno) > area_do(externo) + EQUIVALENTE_MM {
        return false;
    }
    interno
        .iter()
        .all(|p| dentro_ou_na_borda(externo, *p, EQUIVALENTE_MM))
}

fn dentro_ou_na_borda(poligono: &[PontoPlanta], p: PontoPlanta, tol: f64) -> bool {
    let n = poligono.len();
    for i in 0..n {
        let (Some(&a), Some(&b)) = (poligono.get(i), poligono.get((i + 1) % n)) else {
            continue;
        };
        if distancia_ao_segmento(p, a, b) <= tol {
            return true;
        }
    }
    let mut dentro = false;
    for i in 0..n {
        let (Some(&a), Some(&b)) = (poligono.get(i), poligono.get((i + 1) % n)) else {
            continue;
        };
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
            dentro = !dentro;
        }
    }
    dentro
}

/// A trava vale depois da mudança se as duas pontas caem numa aresta do contorno novo.
fn travas_que_sobram(travadas: &[MedidaTravada], contorno: &[PontoPlanta]) -> Vec<MedidaTravada> {
    let perto = |a: PontoPlanta, b: PontoPlanta| (a.x - b.x).hypot(a.y - b.y) <= EQUIVALENTE_MM;
    let n = contorno.len();
    travadas
        .iter()
        .copied()
        .filter(|t| {
            (0..n).any(|i| {
                let (Some(&a), Some(&b)) = (contorno.get(i), contorno.get((i + 1) % n)) else {
                    return false;
                };
                (perto(t.de, a) && perto(t.ate, b)) || (perto(t.de, b) && perto(t.ate, a))
            })
        })
        .collect()
}

/// Um cômodo que muda (ou sai) quando a parede some.
enum Acao {
    Remover(Id<Comodo>),
    Refazer {
        comodo: Id<Comodo>,
        contorno: Vec<PontoPlanta>,
        travadas: Vec<MedidaTravada>,
    },
}

/// O que a remoção de uma parede faz com os cômodos, já decidido.
#[derive(Default)]
struct PlanoDosComodos {
    acoes: Vec<Acao>,
    avisos: Vec<String>,
    saem: Vec<String>,
    crescem: Vec<String>,
    ficam: Vec<String>,
}

/// As duas travas são a mesma medida (nas duas direções), com a tolerância de vértice.
fn mesma_trava(a: &MedidaTravada, b: &MedidaTravada) -> bool {
    let perto = |p: PontoPlanta, q: PontoPlanta| (p.x - q.x).hypot(p.y - q.y) <= EQUIVALENTE_MM;
    (perto(a.de, b.de) && perto(a.ate, b.ate)) || (perto(a.de, b.ate) && perto(a.ate, b.de))
}

/// As travas de todos os cômodos do grupo que ainda são arestas do contorno novo, sem repetir.
fn travas_do_grupo(
    guarda: &Comodo,
    saem: &[(Id<Comodo>, Comodo)],
    contorno: &[PontoPlanta],
) -> Vec<MedidaTravada> {
    let mut todas = guarda.medidas_travadas.clone();
    for (_, c) in saem {
        todas.extend(c.medidas_travadas.iter().copied());
    }
    let mut sobram: Vec<MedidaTravada> = Vec::new();
    for t in travas_que_sobram(&todas, contorno) {
        if !sobram.iter().any(|s| mesma_trava(s, &t)) {
            sobram.push(t);
        }
    }
    sobram
}

/// O contorno novo do guardião cobre um cômodo do mesmo nível, fora do grupo, que o contorno antigo
/// dele não cobria: crescer ali seria pôr um cômodo por cima de outro.
fn cresceria_por_cima(
    vista: VistaProjeto<'_>,
    guarda: (Id<Comodo>, &Comodo),
    saem: &[(Id<Comodo>, Comodo)],
    contorno: &[PontoPlanta],
) -> bool {
    vista.comodos().iter().any(|(id, x)| {
        id != guarda.0
            && !saem.iter().any(|(s, _)| *s == id)
            && x.nivel == guarda.1.nivel
            && contem(contorno, &x.contorno)
            && !contem(&guarda.1.contorno, &x.contorno)
            && !saem.iter().any(|(_, s)| contem(&s.contorno, &x.contorno))
    })
}

/// Índice do maior contorno novo (que não existia antes) contido no contorno antigo do cômodo.
/// É um "refazer" do cômodo, não um "abriu".
fn novo_dentro_do_antigo(
    antes: &[Vec<PontoPlanta>],
    depois: &[Vec<PontoPlanta>],
    antigo: &[PontoPlanta],
) -> Option<usize> {
    depois
        .iter()
        .enumerate()
        .filter(|(_, n)| !antes.iter().any(|k| equivalentes(n, k)) && contem(antigo, n))
        .max_by(|(_, a), (_, b)| area_do(a).total_cmp(&area_do(b)))
        .map(|(k, _)| k)
}

/// O nível do ambiente, como a planta o usa: o dele, ou o mais baixo do projeto. Sem nível
/// nenhum (o desktop), um provisório que nenhum cômodo tem.
fn nivel_do_ambiente(vista: VistaProjeto<'_>, ambiente: Id<Ambiente>) -> Id<Nivel> {
    vista
        .obter(ambiente)
        .and_then(|a| a.nivel.or(vista.nivel_mais_baixo()))
        .unwrap_or_else(Id::novo)
}

/// Decide o destino dos cômodos da parede que some, dados os contornos do ambiente antes e depois
/// (que a tela e o apagar calculam do mesmo jeito). Cômodo desenhado à mão, que não equivale a um
/// contorno detectado que sumiu, não é tocado.
fn plano_dos_comodos(
    vista: VistaProjeto<'_>,
    nivel: Id<Nivel>,
    ambiente: Id<Ambiente>,
    antes: &[Vec<PontoPlanta>],
    depois: &[Vec<PontoPlanta>],
) -> PlanoDosComodos {
    let afetados: Vec<(Id<Comodo>, Comodo)> = vista
        .comodos()
        .iter()
        .filter(|(_, c)| {
            c.ambiente == Some(ambiente)
                && c.nivel == nivel
                && antes.iter().any(|k| equivalentes(&c.contorno, k))
                && !depois.iter().any(|n| equivalentes(&c.contorno, n))
        })
        .map(|(id, c)| (id, c.clone()))
        .collect();

    // Grupos: os que cabem no mesmo contorno novo se juntaram; os que não cabem em nenhum, e
    // também não viram um contorno novo dentro deles, abriram para fora (cada um sozinho).
    let mut juntados: BTreeMap<usize, Vec<(Id<Comodo>, Comodo)>> = BTreeMap::new();
    let mut abertos: Vec<(Id<Comodo>, Comodo)> = Vec::new();
    for (id, c) in afetados {
        // Só contorno que não existia antes: um contorno que já estava lá (a sala, por exemplo)
        // não é "o que o cômodo virou". Entre os que contêm o cômodo, vale o de menor área.
        let novo_que_contem = depois
            .iter()
            .enumerate()
            .filter(|(_, n)| !antes.iter().any(|k| equivalentes(n, k)) && contem(n, &c.contorno))
            .min_by(|(_, a), (_, b)| area_do(a).total_cmp(&area_do(b)))
            .map(|(k, _)| k);
        if let Some(k) = novo_que_contem {
            juntados.entry(k).or_default().push((id, c));
        } else if let Some(k) = novo_dentro_do_antigo(antes, depois, &c.contorno) {
            juntados.entry(k).or_default().push((id, c));
        } else {
            abertos.push((id, c));
        }
    }

    let mut plano = PlanoDosComodos::default();
    for (k, mut membros) in juntados {
        // O maior cômodo (área; empate, o de menor Id) fica com o contorno novo.
        membros.sort_by(|a, b| {
            area_do(&b.1.contorno)
                .total_cmp(&area_do(&a.1.contorno))
                .then(a.0.cmp(&b.0))
        });
        let mut it = membros.into_iter();
        let Some((guarda_id, guarda)) = it.next() else {
            continue;
        };
        let saem: Vec<(Id<Comodo>, Comodo)> = it.collect();
        let contorno_novo = depois.get(k).cloned().unwrap_or_default();
        plano_do_grupo(
            vista,
            Some((guarda_id, &guarda, &contorno_novo)),
            &saem,
            &mut plano,
        );
    }
    for (id, c) in &abertos {
        plano_do_grupo(
            vista,
            None,
            std::slice::from_ref(&(*id, c.clone())),
            &mut plano,
        );
    }
    plano
}

/// Um grupo de cômodos afetados. Se algum dos que sairiam tem piso, forro ou ponto, ou se o
/// guardião cresceria por cima de outro cômodo, nenhum do grupo muda e vai o aviso. Senão, o que
/// sai é removido e o guarda pega o contorno novo.
fn plano_do_grupo(
    vista: VistaProjeto<'_>,
    guarda: Option<(Id<Comodo>, &Comodo, &[PontoPlanta])>,
    saem: &[(Id<Comodo>, Comodo)],
    plano: &mut PlanoDosComodos,
) {
    // O grupo que não muda: os que sairiam e o guardião continuam como estavam.
    let ficam_como_estavam = |plano: &mut PlanoDosComodos| {
        plano.ficam.extend(saem.iter().map(|(_, c)| c.nome.clone()));
        if let Some((_, g, _)) = guarda {
            plano.ficam.push(g.nome.clone());
        }
    };
    let bloqueia = saem.iter().any(|(id, _)| tem_coisas(vista, *id));
    if bloqueia {
        for (id, c) in saem {
            if tem_coisas(vista, *id) {
                plano.avisos.push(format!(
                    "O cômodo \"{}\" tem piso, forro ou ponto e ficou como estava. Confira o contorno dele.",
                    c.nome
                ));
            }
        }
        ficam_como_estavam(plano);
        return;
    }
    if let Some((gid, g, contorno)) = guarda
        && cresceria_por_cima(vista, (gid, g), saem, contorno)
    {
        plano.avisos.push(format!(
            "O cômodo \"{}\" ficou como estava, porque já há outro cômodo no lugar. Confira o contorno dele.",
            g.nome
        ));
        ficam_como_estavam(plano);
        return;
    }
    for (id, c) in saem {
        plano.acoes.push(Acao::Remover(*id));
        plano.saem.push(c.nome.clone());
    }
    if let Some((gid, g, contorno)) = guarda {
        plano.acoes.push(Acao::Refazer {
            comodo: gid,
            contorno: contorno.to_vec(),
            travadas: travas_do_grupo(g, saem, contorno),
        });
        plano.crescem.push(g.nome.clone());
    }
}

/// O plano da parede, para `vai_junto`: a remoção é ensaiada num clone (o projeto de quem chama
/// não muda). O `apagar` faz a mesma conta dentro da própria transação, sem clonar.
fn plano_da_parede(projeto: &Projeto, parede: Id<Parede>) -> Result<PlanoDosComodos, String> {
    let ambiente = projeto
        .paredes()
        .obter(parede)
        .ok_or_else(|| "A parede não existe mais.".to_owned())?
        .ambiente;
    let antes = projeto.detectar_contornos_de_ambiente(ambiente);
    let nivel = nivel_do_ambiente(projeto.vista(), ambiente);
    let mut ensaio = projeto.clone();
    let (plano, _) = ensaio
        .transacao("Ensaio", |tx| {
            tx.remover_parede_em_cascata(parede)?;
            let depois = tx.projeto().detectar_contornos_de_ambiente(ambiente);
            Ok(plano_dos_comodos(
                tx.projeto(),
                nivel,
                ambiente,
                &antes,
                &depois,
            ))
        })
        .map_err(|_| MSG_RECUSA.to_owned())?;
    Ok(plano)
}

/// Diz o que sai junto com o item, sem mudar nada.
pub fn vai_junto(projeto: &Projeto, item: Item) -> VaiJunto {
    match item {
        Item::Abertura(_) => VaiJunto::default(),
        Item::Parede(p) => {
            let plano = plano_da_parede(projeto, p).unwrap_or_default();
            VaiJunto {
                aberturas: projeto
                    .aberturas()
                    .iter()
                    .filter(|(_, a)| a.parede == p)
                    .count(),
                pontos: projeto
                    .pontos()
                    .iter()
                    .filter(|(_, pt)| matches!(pt.apoio, ApoioDoPonto::Parede { parede, .. } if parede == p))
                    .count(),
                moveis: projeto
                    .moveis()
                    .iter()
                    .filter(|(_, m)| m.encostado_em == Some(p))
                    .count(),
                vistas: projeto
                    .vistas()
                    .iter()
                    .filter(|(_, v)| matches!(v.tipo, TipoDaVista::Elevacao { parede, .. } if parede == p))
                    .count(),
                saem: plano.saem,
                crescem: plano.crescem,
                ficam: plano.ficam,
            }
        }
    }
}

/// Apaga a abertura, ou a parede com o que ela leva e com o destino dos cômodos (ver
/// [`vai_junto`]). Devolve os avisos e o registro para desfazer. O "depois" dos contornos é
/// detectado dentro da própria transação.
pub fn apagar(projeto: &mut Projeto, item: Item) -> Result<(Apagado, Registro), String> {
    match item {
        Item::Parede(p) => {
            let ambiente = projeto
                .paredes()
                .obter(p)
                .ok_or_else(|| "A parede não existe mais.".to_owned())?
                .ambiente;
            let antes = projeto.detectar_contornos_de_ambiente(ambiente);
            let nivel = nivel_do_ambiente(projeto.vista(), ambiente);
            let (plano, registro) = projeto
                .transacao("Apagar parede", |tx| {
                    tx.remover_parede_em_cascata(p)?;
                    let depois = tx.projeto().detectar_contornos_de_ambiente(ambiente);
                    let plano = plano_dos_comodos(tx.projeto(), nivel, ambiente, &antes, &depois);
                    for acao in &plano.acoes {
                        match acao {
                            Acao::Remover(c) => tx.remover_comodo_em_cascata(*c)?,
                            Acao::Refazer {
                                comodo,
                                contorno,
                                travadas,
                            } => tx.alterar(*comodo, |c| {
                                c.contorno = contorno.clone();
                                c.medidas_travadas = travadas.clone();
                            })?,
                        }
                    }
                    Ok(plano)
                })
                .map_err(|_| MSG_RECUSA.to_owned())?;
            Ok((
                Apagado {
                    avisos: plano.avisos,
                },
                registro,
            ))
        }
        Item::Abertura(a) => {
            if !projeto.aberturas().contem(a) {
                return Err("A abertura não existe mais.".to_owned());
            }
            let (_, registro) = projeto
                .transacao("Apagar porta/janela/vão", |tx| tx.remover(a).map(|_| ()))
                .map_err(|_| MSG_RECUSA.to_owned())?;
            Ok((Apagado::default(), registro))
        }
    }
}
