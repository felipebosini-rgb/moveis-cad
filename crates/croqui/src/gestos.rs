//! Gestos da caneta no croqui: o traço reconhecido vira apagar, janela, porta ou parede.
//!
//! Na dúvida é parede: um gesto mal lido incomoda mais que um gesto não lido, porque as ferramentas
//! por toque já existem. A ordem das regras é a do contrato: rabisco (apagar), janela, porta e, no
//! resto, parede. Tudo em mm, `f64`, Y para cima.
//!
//! - [`reconhecer`]: classifica o traço. Não falha e não entra em pânico; entrada ruim vira parede.
//! - [`inserir`]: grava a porta ou a janela numa transação só, com lado e dobradiça do gesto.
//! - [`inserir_pelo_arraste`]: porta, janela ou vão pelo traço do dedo junto da parede (botão ligado): a
//!   largura é a extensão que o traço cobre ao longo da parede, qualquer que seja a forma do traço.
//!
//! Apagar não é gravado aqui: a tela o faz com `itens::vai_junto` e `itens::apagar`.

use modelo::{
    Abertura, Fase, Id, LadoPorta, LadoReferencia, Nivel, Parede, PontoPlanta, Projeto, Registro,
    SentidoAbertura, TipoAbertura,
};

use crate::itens::{self, Item, ModeloDeAbertura};
use crate::rede::{ParedeDaRede, Rede};
use crate::traco::{MAX_PONTOS_DE_ENTRADA, cantos, simplificar};

/// Travessias completas de um item (parede ou abertura) para o traço ser rabisco. Uma travessia é uma passada
/// de um lado do corpo ao outro (ver [`travessias_do_corpo`]). Com 4 passadas o traço é parede: o contrato
/// mantém as 4 passadas como parede, e só 5 ou mais apagam.
const TRAVESSIAS_DO_RABISCO: usize = 5;
/// Espalhamento do rabisco: as travessias do item se espalham em `s` (do menor ao maior) por pelo menos isto vezes a
/// tolerância. Quem reforça a mesma linha atravessa sempre no mesmo lugar (ao longo de 80 mm, por exemplo) e não é
/// rabisco, em nenhuma tolerância.
const ESPALHAMENTO_DO_RABISCO_EM_TOLERANCIAS: f64 = 6.0;
/// O intervalo das travessias (do menor ao maior `s`) é dividido em tantas faixas iguais...
const FAIXAS_DO_RABISCO: usize = 5;
/// ... e as travessias têm de ocupar pelo menos tantas faixas. Quem repassa uma sala atravessa em dois lugares
/// (as duas pontas), e quem rabisca vai andando pela parede.
const FAIXAS_OCUPADAS_DO_RABISCO: usize = 3;
/// Giro total com sinal do traço simplificado, em módulo, a partir do qual o traço não é rabisco. Quem repassa
/// duas ou três vezes uma sala por cima de uma parede a atravessa 4 a 6 vezes, mas gira 360° por volta, e o
/// giro soma. O vaivém de um rabisco gira para um lado e para o outro e se anula: cada virada das pontas tem
/// sinal contrário ao da anterior. Medido no traço simplificado, para o tremor não contar.
const GIRO_MAXIMO_DO_RABISCO_GRAUS: f64 = 360.0;
/// Tolerância (em tolerâncias da tela) da simplificação em que o giro é medido. Ver [`rabisco`].
const GIRO_EM_TOLERANCIAS: f64 = 3.0;
/// A diagonal da caixa do traço é pelo menos isto vezes a tolerância: um tremor pequeno não é rabisco.
const DIAGONAL_POR_TOLERANCIA: f64 = 4.0;
/// Janela: extensão ao longo da parede, em mm (mínima e máxima).
const JANELA_AO_LONGO: (f64, f64) = (300.0, 4000.0);
/// Janela: a folga além de cada face é até o maior de `encaixe` e isto (mm). A transversal mede no
/// máximo a espessura mais duas folgas.
const FOLGA_DA_JANELA_MM: f64 = 150.0;
/// Janela: a folga nunca passa disto (mm), mesmo com encaixe grande. Sem isto, um cômodo de 700 mm de
/// lado centrado na parede (com encaixe de 300) cabia como janela. Com tolerância de 40 ou mais, o cômodo de 700 mm
/// centrado vira janela (ver `comodo_centrado_de_perto_e_parede_e_de_longe_e_janela` em `tests/gestos.rs`).
const FOLGA_MAXIMA_DA_JANELA_MM: f64 = 200.0;
/// Janela: a transversal pode chegar a esta quantidade de tolerâncias (até [`ALTURA_MAXIMA_DA_JANELA_MM`]).
/// Em tolerância 56,8 (o dedo no iPhone), 24 tolerâncias são cerca de 1.360 mm: o limite é o teto de 1.200 mm.
/// O dedo erra em pixels, não em milímetros: com zoom afastado, uma tolerância cobre mais milímetros, e 24
/// tolerâncias são ~96 px na tela. Antes o teto era só a espessura mais a folga (550 mm), e um desenho feito
/// com o dedo na tela pequena não passava como janela.
const ALTURA_DA_JANELA_EM_TOLERANCIAS: f64 = 24.0;
/// Janela: teto da transversal (mm), qualquer que seja a tolerância. Ver [`ALTURA_DA_JANELA_EM_TOLERANCIAS`].
const ALTURA_MAXIMA_DA_JANELA_MM: f64 = 1200.0;
/// Janela: o centro do traço pode ficar a até esta fração da transversal do meio do corpo. O dedo erra o
/// centro em pixels, e uma transversal grande erra em milímetros: um desvio de 0,12 da transversal ainda é
/// janela, e de 0,3 já é parede (testes em `tests/gestos.rs`). Vale o maior entre este desvio, um quarto da
/// espessura e meia tolerância (ver a conta em [`janela`]). Tolerância maior pedida pelo Felipe em
/// 29/12/2026; o valor saiu dos testes.
const DESVIO_DO_CENTRO: f64 = 0.15;
/// Porta e janela: o tamanho é arredondado a este passo (mm).
const PASSO_DO_TAMANHO_MM: f64 = 50.0;
/// Janela: o traço fechado preenche pelo menos esta fração da caixa da parede. Um retângulo dá perto
/// de 0,75 com o tremor até o zoom de 60 mm (a caixa cresce com o tremor); um triângulo ou um losango
/// dão 0,5. Por isso 0,6.
const PREENCHIMENTO_DA_JANELA: f64 = 0.6;
/// Porta: a corda (distância entre as duas pontas, mm), que é a largura da folha.
const CORDA_DA_PORTA_MM: (f64, f64) = (450.0, 1600.0);
/// Porta com arco simples: a altura do arco sobre a corda, em fração da corda. O semicírculo é 0,5; um desenho
/// de 20 tolerâncias com tremor soma até 0,1 a essa altura, por isso 0,65. Com 0,7, um nicho de cantos redondos
/// de 500 × 350 (fundo 0,7 da boca) passava por arco. O símbolo do projetista não tem este limite: a altura
/// dele é o raio da folha, igual à largura, ou seja 1,0 da corda por construção.
const ALTURA_DO_ARCO: (f64, f64) = (0.3, 0.65);
/// Pontos de amostra da comparação de forma reta (U e V de lados retos). Acima disso, reamostra-se.
const PONTOS_DA_FORMA_RETA: usize = 200;
/// Porta: o erro quadrático médio do ajuste de círculo, em fração da corda (ou da largura da folha). Acima disso
/// não é arco. Vale o maior entre esta fração e uma tolerância ([`erro_admitido_do_circulo`]): o tremor é erro
/// em pixels, não em porcentagem, e numa corda pequena 6% fica abaixo dele.
const ERRO_DO_CIRCULO: f64 = 0.06;

/// Erro quadrático médio admitido para o círculo, em mm: o maior entre [`ERRO_DO_CIRCULO`] da corda e uma
/// tolerância. Vale para o arco e para o símbolo do projetista.
fn erro_admitido_do_circulo(corda: f64, tolerancia: f64) -> f64 {
    (ERRO_DO_CIRCULO * corda).max(tolerancia)
}
/// Iterações do refinamento geométrico do círculo (Gauss-Newton).
const ITERACOES_DO_CIRCULO: usize = 12;
/// Porta (vão) e janela (ao longo): o tamanho mínimo, em tolerâncias, medido CRU (sem descontar o tremor).
/// O tremor de até a tolerância de cada lado soma até 2 tolerâncias na medida: um desenho de 9 tolerâncias
/// mede no máximo 11 e vira parede, e um de 15 nunca se perde. Com 4 px de tolerância na tela, 12 são 48 px.
const MINIMO_EM_TOLERANCIAS: f64 = 12.0;
/// Folga (mm) na comparação com o mínimo. Um vão de exatamente 12 tolerâncias sai do arredondamento de ponto
/// flutuante às vezes um pouco abaixo; a faixa não pode depender disso.
const FOLGA_DO_MINIMO_MM: f64 = 1e-6;

/// Se a medida crua (vão ou ao longo) é menor que [`MINIMO_EM_TOLERANCIAS`] tolerâncias. Sem desconto do tremor
/// (ver a constante).
fn abaixo_do_minimo(medida: f64, tolerancia: f64) -> bool {
    medida + FOLGA_DO_MINIMO_MM < MINIMO_EM_TOLERANCIAS * tolerancia
}

/// Curva de verdade: o erro do ajuste de círculo tem de ser menor que esta fração do erro da melhor forma de
/// lados retos (U ou V). Só ser menor não basta: a margem separa o arco do nicho raso, que fica quase empatado
/// com o arco. Medido na 3ª rodada (50 sementes, tremor até a tolerância): com 0,80 a porta de 900 com tolerância
/// 60 acerta 90% e o arco achatado 63%; com 0,90, 98% e 86%. 0,92 é o maior fator (de 0,01 em 0,01) que cumpre a
/// meta das portas de 15 tolerâncias. Aceito pelo diretor na 4ª rodada (decisão 2). O nicho de raio 100 com fundo
/// 200 (2 × raio = fundo, sem lado reto) saiu da meta pela decisão 5. O nicho de raio 150 com fundo 200 passa como
/// arco em qualquer fator de 0,77 para cima (sem tremor: erro do círculo 12,2 mm, da melhor forma reta 15,9 mm),
/// e o de raio 150 com fundo 340 a 350 passa em qualquer fator acima de 0,68 (12,5 mm contra 18,4 mm): nenhum
/// fator aceito os separa de um arco. Relatado na rodada 4 (tabela de testes4-pr6a.txt).
const FRACAO_DO_ERRO_DA_FORMA_RETA: f64 = 0.92;

/// O que o traço da caneta vira.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Gesto {
    /// Parede: a regra de sobra, quando nada mais serve.
    Parede,
    /// Porta de giro numa parede. `dobradica`: ponta do vão onde o traço começou (na parede). `lado`:
    /// ápice do arco (o ponto mais longe da corda, para o desenho). `abre_para_mais`: a folha abre para o lado
    /// de `d` positivo (a normal à esquerda da parede). É decidido pela corda, não pelo eixo: um arco desde a
    /// face externa tem o ápice do lado de dentro do eixo, e a folha abre para o lado do arco (S2).
    Porta {
        parede: Id<Parede>,
        centro: PontoPlanta,
        largura: f64,
        dobradica: PontoPlanta,
        lado: PontoPlanta,
        abre_para_mais: bool,
    },
    /// Janela numa parede, com o centro e a largura ao longo dela.
    Janela {
        parede: Id<Parede>,
        centro: PontoPlanta,
        largura: f64,
    },
    /// Apagar o item que o rabisco cruza.
    Apagar { item: Item },
}

/// Distância entre dois pontos.
fn dist(a: PontoPlanta, b: PontoPlanta) -> f64 {
    (a.x - b.x).hypot(a.y - b.y)
}

/// Distância de `p` ao segmento `a`–`b`.
fn dist_ao_segmento(p: PontoPlanta, a: PontoPlanta, b: PontoPlanta) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let c2 = dx * dx + dy * dy;
    let t = if c2 <= 0.0 {
        0.0
    } else {
        (((p.x - a.x) * dx + (p.y - a.y) * dy) / c2).clamp(0.0, 1.0)
    };
    (p.x - (a.x + t * dx)).hypot(p.y - (a.y + t * dy))
}

/// Reamostra `pontos` para no máximo `maximo`, por índices igualmente espaçados (as pontas ficam).
fn reamostrar(pontos: &[PontoPlanta], maximo: usize) -> Vec<PontoPlanta> {
    let n = pontos.len();
    if n <= maximo || maximo < 2 {
        return pontos.to_vec();
    }
    (0..maximo)
        .map(|i| pontos[i * (n - 1) / (maximo - 1)])
        .collect()
}

/// Arredonda `v` ao passo de [`PASSO_DO_TAMANHO_MM`].
fn arredondar(v: f64) -> f64 {
    (v / PASSO_DO_TAMANHO_MM).round() * PASSO_DO_TAMANHO_MM
}

/// Coordenadas de `p` na parede: `s` ao longo do eixo (mm do início) e `d` na normal à esquerda.
fn no_eixo(w: &ParedeDaRede, p: PontoPlanta) -> (f64, f64) {
    let (rx, ry) = (p.x - w.inicio.x, p.y - w.inicio.y);
    let n = w.normal();
    (rx * w.direcao.0 + ry * w.direcao.1, rx * n.0 + ry * n.1)
}

/// Distância de `p` ao corpo da parede (o retângulo `[0, comprimento] × [lo, hi]`); zero dentro.
fn ate_o_corpo(w: &ParedeDaRede, p: PontoPlanta) -> f64 {
    let (s, d) = no_eixo(w, p);
    let (lo, hi) = w.faixa_do_corpo();
    let fs = s - s.clamp(0.0, w.comprimento);
    let fd = d - d.clamp(lo, hi);
    fs.hypot(fd)
}

/// A virada em `b` do caminho `a`–`b`–`c`, em graus, com sinal (0 seguindo reto, ±180 voltando).
fn virada_assinada(a: PontoPlanta, b: PontoPlanta, c: PontoPlanta) -> f64 {
    let (u, v) = ((b.x - a.x, b.y - a.y), (c.x - b.x, c.y - b.y));
    let cruz = u.0 * v.1 - u.1 * v.0;
    let escalar = u.0 * v.0 + u.1 * v.1;
    cruz.atan2(escalar).to_degrees()
}

/// Os `s` das travessias completas do corpo da parede: o traço sai de um lado do corpo inteiro e chega ao
/// lado oposto (de d < lo a d > hi, ou o contrário). É contagem com memória: a travessia seguinte só vale
/// depois de sair do corpo para o lado oposto. Encostar numa face e voltar, ou correr dentro do corpo, ou ao
/// longo dele, não conta. A sequência conta: pontos fora do corpo de lados opostos, com pontos dentro entre
/// eles, também é travessia; o `s` é onde o trecho entre os dois pontos fora cruza o eixo do corpo, e só conta se
/// cai dentro do comprimento da parede.
fn travessias_do_corpo(w: &ParedeDaRede, simp: &[PontoPlanta], tolerancia: f64) -> Vec<f64> {
    let (lo, hi) = w.faixa_do_corpo();
    // Fora do corpo de verdade: passar da face por mais que a tolerância (o tremor de uma passada ao longo
    // da parede chega a ±tolerância e não pode contar como travessia).
    let (abaixo, acima) = (lo - tolerancia, hi + tolerancia);
    // O `s` da travessia é onde o trecho entre os dois pontos de fora cruza o eixo do corpo (interpolado). O meio
    // dos dois pontos espalharia a travessia de um reforço pelo tremor (até ±16 mm com tolerância 5), e a
    // interpolação deixa o cruzamento onde ele está.
    let eixo = (lo + hi) / 2.0;
    let mut saidas = Vec::new();
    let mut ultimo: Option<(i8, f64, f64)> = None;
    for p in simp {
        let (s, d) = no_eixo(w, *p);
        let lado: i8 = if d < abaixo {
            -1
        } else if d > acima {
            1
        } else {
            continue;
        };
        if let Some((anterior, s_anterior, d_anterior)) = ultimo
            && anterior != lado
        {
            let t = (eixo - d_anterior) / (d - d_anterior);
            let cruza = s_anterior + t * (s - s_anterior);
            if (0.0..=w.comprimento).contains(&cruza) {
                saidas.push(cruza);
            }
        }
        ultimo = Some((lado, s, d));
    }
    saidas
}

/// As travessias se espalham o bastante (C1): do menor ao maior `s`, pelo menos
/// [`ESPALHAMENTO_DO_RABISCO_EM_TOLERANCIAS`] tolerâncias, e ocupam pelo menos [`FAIXAS_OCUPADAS_DO_RABISCO`] das
/// [`FAIXAS_DO_RABISCO`] faixas iguais desse intervalo. Sem travessias, não se espalham.
fn espalhadas(cortes: &[f64], tolerancia: f64) -> bool {
    let (menor, maior) = cortes
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), &s| {
            (lo.min(s), hi.max(s))
        });
    if maior - menor < ESPALHAMENTO_DO_RABISCO_EM_TOLERANCIAS * tolerancia {
        return false;
    }
    let faixa = (maior - menor) / FAIXAS_DO_RABISCO as f64;
    let mut ocupadas = [false; FAIXAS_DO_RABISCO];
    for &s in cortes {
        let i = (((s - menor) / faixa).floor() as usize).min(FAIXAS_DO_RABISCO - 1);
        ocupadas[i] = true;
    }
    ocupadas.iter().filter(|&&o| o).count() >= FAIXAS_OCUPADAS_DO_RABISCO
}

/// Os itens que o rabisco atravessa o bastante: a abertura, se metade ou mais das travessias na parede
/// caem no vão dela; senão a parede. `None` se nenhum tem [`TRAVESSIAS_DO_RABISCO`], se dois empatam
/// no topo (sem decisão, é parede), ou se as travessias do vencedor não se espalham ([`espalhadas`]).
fn item_do_rabisco(
    projeto: &Projeto,
    rede: &Rede,
    simp: &[PontoPlanta],
    tolerancia: f64,
) -> Option<Item> {
    // Cada candidato leva as travessias que contam para ele (as do vão, para a abertura).
    let mut candidatos: Vec<(Item, Vec<f64>)> = Vec::new();
    for w in rede.paredes() {
        let cortes: Vec<f64> = travessias_do_corpo(w, simp, tolerancia);
        let n = cortes.len();
        if n == 0 {
            continue;
        }
        let mut algum_vao = false;
        for (aid, ab) in projeto.aberturas().iter() {
            if ab.parede != w.id {
                continue;
            }
            let do_vao: Vec<f64> = cortes
                .iter()
                .copied()
                .filter(|&s| s >= ab.posicao && s <= ab.posicao + ab.largura)
                .collect();
            if !do_vao.is_empty() && 2 * do_vao.len() >= n {
                algum_vao = true;
                candidatos.push((Item::Abertura(aid), do_vao));
            }
        }
        if !algum_vao {
            candidatos.push((Item::Parede(w.id), cortes));
        }
    }
    let maior = candidatos.iter().map(|(_, c)| c.len()).max()?;
    if maior < TRAVESSIAS_DO_RABISCO {
        return None;
    }
    let no_topo: Vec<&(Item, Vec<f64>)> = candidatos
        .iter()
        .filter(|(_, c)| c.len() == maior)
        .collect();
    match no_topo.as_slice() {
        [(item, cortes)] if espalhadas(cortes, tolerancia) => Some(*item),
        _ => None,
    }
}

/// Giro total com sinal do traço, em graus: a soma das viradas em cada vértice interno (ver
/// [`virada_assinada`]). Um vaivém (ida e volta sobre a mesma linha, ou um rabisco de pontas) gira para um
/// lado e para o outro e se anula; uma sala repassada gira 360° por volta e o giro soma.
fn giro_total(simp: &[PontoPlanta]) -> f64 {
    simp.windows(3)
        .map(|t| virada_assinada(t[0], t[1], t[2]))
        .sum()
}

/// Diagonal da caixa do traço, alinhada aos eixos do mundo. Só serve de piso de tamanho (um tremor pequeno
/// não é rabisco): o critério de forma não depende dela.
fn diagonal_da_caixa(pontos: &[PontoPlanta]) -> f64 {
    let (xmin, xmax) = pontos
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| {
            (lo.min(p.x), hi.max(p.x))
        });
    let (ymin, ymax) = pontos
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| {
            (lo.min(p.y), hi.max(p.y))
        });
    (xmax - xmin).hypot(ymax - ymin)
}

/// Rabisco: 5 ou mais travessias completas de um mesmo item (parede ou abertura), que se espalham ao longo da
/// parede ([`espalhadas`]), giro com sinal abaixo de uma volta e diagonal de pelo menos
/// [`DIAGONAL_POR_TOLERANCIA`] tolerâncias. Não é volta: uma sala repassada
/// por cima da parede atravessa a parede 4 a 6 vezes, mas o giro soma 360° por volta, e isso não é rabisco.
/// O giro é medido num traço simplificado a [`GIRO_EM_TOLERANCIAS`] tolerâncias, e não a 1. Com o tremor, cada
/// ponta deixa um gancho de poucos milímetros: a 1 tolerância ele sai como uma virada de quase 180° no sentido
/// errado, e o giro de um rabisco limpo passava de 360°. A 3 tolerâncias o gancho some, e a virada de cada ponta
/// fica inteira (a soma das viradas de um canto arredondado não muda com a simplificação).
fn rabisco(projeto: &Projeto, rede: &Rede, simp: &[PontoPlanta], tolerancia: f64) -> Option<Item> {
    if simp.len() < 3 {
        return None;
    }
    let giro_no_traco = simplificar(simp, GIRO_EM_TOLERANCIAS * tolerancia);
    if giro_total(&giro_no_traco).abs() >= GIRO_MAXIMO_DO_RABISCO_GRAUS {
        return None;
    }
    if diagonal_da_caixa(simp) < DIAGONAL_POR_TOLERANCIA * tolerancia {
        return None;
    }
    item_do_rabisco(projeto, rede, simp, tolerancia)
}

/// Janela: traço fechado sobre uma só parede (ver as constantes e o comentário de cada conferência).
fn janela(rede: &Rede, pontos: &[PontoPlanta], tolerancia: f64, encaixe: f64) -> Option<Gesto> {
    // Condição necessária, barata: a caixa do traço toca a faixa de alguma parede (eixo, espessura, folga
    // e tolerância). Sem isso, `cantos` (mais caro) não precisa rodar.
    let (xmin, xmax) = pontos
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| {
            (lo.min(p.x), hi.max(p.x))
        });
    let (ymin, ymax) = pontos
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| {
            (lo.min(p.y), hi.max(p.y))
        });
    let folga_max = encaixe.max(FOLGA_DA_JANELA_MM) + tolerancia;
    let perto_de_uma_parede = rede.paredes().iter().any(|w| {
        let m = w.espessura + folga_max;
        let (x0, x1) = (w.inicio.x.min(w.fim.x) - m, w.inicio.x.max(w.fim.x) + m);
        let (y0, y1) = (w.inicio.y.min(w.fim.y) - m, w.inicio.y.max(w.fim.y) + m);
        xmin <= x1 && xmax >= x0 && ymin <= y1 && ymax >= y0
    });
    if !perto_de_uma_parede {
        return None;
    }
    let traco = cantos(pontos, tolerancia, false);
    if !traco.fechado || traco.cantos.len() < 3 {
        return None;
    }
    // O fechamento vem de `cantos`; a forma (área e extensões) vem do traço inteiro, porque a
    // simplificação com tolerância grande corta os cantos de um retângulo tremido.
    // Caminho do traço simplificado (o tremor é tirado pela simplificação): um traço repassado tem mais de
    // uma volta da caixa, e a área de cada volta somaria (um triângulo repassado viraria janela).
    let caminho: f64 = simplificar(pontos, tolerancia)
        .windows(2)
        .map(|p| dist(p[0], p[1]))
        .sum();
    let area = modelo::area_poligono(pontos).abs();
    // `encaixe` é finito aqui (conferido na entrada) e o mínimo é menor que o máximo.
    let folga = encaixe.clamp(FOLGA_DA_JANELA_MM, FOLGA_MAXIMA_DA_JANELA_MM);
    let mut achados = Vec::new();
    for w in rede.paredes() {
        let (mut smin, mut smax) = (f64::INFINITY, f64::NEG_INFINITY);
        let (mut dmin, mut dmax) = (f64::INFINITY, f64::NEG_INFINITY);
        for p in pontos {
            let (s, d) = no_eixo(w, *p);
            smin = smin.min(s);
            smax = smax.max(s);
            dmin = dmin.min(d);
            dmax = dmax.max(d);
        }
        let ao_longo = smax - smin;
        if ao_longo < JANELA_AO_LONGO.0
            || ao_longo > JANELA_AO_LONGO.1
            || abaixo_do_minimo(ao_longo, tolerancia)
        {
            continue;
        }
        let transversal = dmax - dmin;
        // Mais de 1,3 volta da caixa (2 × (ao longo + transversal)): traço repassado, não janela.
        if caminho > 1.3 * 2.0 * (ao_longo + transversal) {
            continue;
        }
        // Retângulo: a área do traço fecha a caixa dele nos eixos da parede (não nos do mundo).
        let caixa = ao_longo * transversal;
        if caixa <= 0.0 || area < PREENCHIMENTO_DA_JANELA * caixa {
            continue;
        }
        let (lo, hi) = w.faixa_do_corpo();
        let espessura = w.espessura;
        // Passa das duas faces, ou para a até a menor entre o encaixe e um quarto da espessura, e ainda
        // assim com a tolerância a mais: o tremor de até a tolerância chega a empurrar o traço para dentro.
        // Com o encaixe inteiro, uma ida em −30 e uma volta em +30 (60 mm de largura) passava; com o tremor
        // de 20 mm, o traço de 100 mm passava também, e um shaft que parte do eixo passava com 100 mm.
        let face = encaixe.min(espessura / 4.0);
        let passa_as_faces = dmin <= lo + face - tolerancia && dmax >= hi - face + tolerancia;
        // A transversal vai de uma tolerância a mais de três (a volta fina não é janela) até o maior entre a
        // espessura mais a folga e 24 tolerâncias (teto de 1.200 mm); a janela tem de ser ao longo ≥ 1,2 ×
        // transversal (pilar 400 × 400 não é).
        let teto_da_transversal = (espessura + 2.0 * folga)
            .max((ALTURA_DA_JANELA_EM_TOLERANCIAS * tolerancia).min(ALTURA_MAXIMA_DA_JANELA_MM));
        let cabe_na_transversal = transversal <= teto_da_transversal
            && transversal >= (espessura / 2.0).max(3.0 * tolerancia);
        // Centro a até o maior entre espessura/4, tolerância/2 e DESVIO_DO_CENTRO da transversal, do meio do
        // corpo (R4 do briefing consolidado, com o desvio do dedo; ver a constante).
        let centro_no_meio = ((dmin + dmax) / 2.0 - (lo + hi) / 2.0).abs()
            <= (espessura / 4.0)
                .max(tolerancia / 2.0)
                .max(DESVIO_DO_CENTRO * transversal);
        let longa_o_bastante = ao_longo >= 1.2 * transversal;
        let dentro_da_parede = smin >= -tolerancia && smax <= w.comprimento + tolerancia;
        if passa_as_faces
            && cabe_na_transversal
            && centro_no_meio
            && longa_o_bastante
            && dentro_da_parede
        {
            achados.push((w, smin, smax));
        }
    }
    match achados.as_slice() {
        [(w, smin, smax)] => Some(Gesto::Janela {
            parede: w.id,
            centro: w.ponto_em((smin + smax) / 2.0),
            largura: arredondar(smax - smin),
        }),
        _ => None,
    }
}

/// Ajuste de círculo por mínimos quadrados: `(centro, raio, erro quadrático médio)`. Começa pelo ajuste
/// algébrico de Kasa e refina pelo erro geométrico (Gauss-Newton). `None` se os pontos são colineares,
/// insuficientes ou o resultado não é finito.
fn ajuste_de_circulo(pontos: &[PontoPlanta]) -> Option<(PontoPlanta, f64, f64)> {
    if pontos.len() < 3 {
        return None;
    }
    let n = pontos.len() as f64;
    let mx = pontos.iter().map(|p| p.x).sum::<f64>() / n;
    let my = pontos.iter().map(|p| p.y).sum::<f64>() / n;
    // Kasa: u² + v² = 2a·u + 2b·v + c, por mínimos quadrados, nas coordenadas centradas na média.
    let mut m = [[0.0_f64; 3]; 3];
    let mut r = [0.0_f64; 3];
    for p in pontos {
        let (u, v) = (p.x - mx, p.y - my);
        let linha = [2.0 * u, 2.0 * v, 1.0];
        let z = u * u + v * v;
        for i in 0..3 {
            for j in 0..3 {
                m[i][j] += linha[i] * linha[j];
            }
            r[i] += linha[i] * z;
        }
    }
    let [a, b, c] = resolver_3(m, r)?;
    let mut cx = mx + a;
    let mut cy = my + b;
    let mut raio = (c + a * a + b * b).sqrt();
    if !raio.is_finite() || raio <= 0.0 {
        return None;
    }
    for _ in 0..ITERACOES_DO_CIRCULO {
        // Jacobiano da distância residual r_i = |p_i − c| − R: [−(x−cx)/d, −(y−cy)/d, −1].
        let mut jtj = [[0.0_f64; 3]; 3];
        let mut jtr = [0.0_f64; 3];
        for p in pontos {
            let (dx, dy) = (p.x - cx, p.y - cy);
            let d = dx.hypot(dy);
            if d <= 1e-12 {
                continue;
            }
            let res = d - raio;
            let jac = [-dx / d, -dy / d, -1.0];
            for i in 0..3 {
                for j in 0..3 {
                    jtj[i][j] += jac[i] * jac[j];
                }
                jtr[i] += jac[i] * res;
            }
        }
        let Some(delta) = resolver_3(jtj, [-jtr[0], -jtr[1], -jtr[2]]) else {
            break;
        };
        cx += delta[0];
        cy += delta[1];
        raio += delta[2];
        if !(cx.is_finite() && cy.is_finite() && raio.is_finite()) || raio <= 0.0 {
            return None;
        }
    }
    let soma: f64 = pontos
        .iter()
        .map(|p| {
            let r = (p.x - cx).hypot(p.y - cy) - raio;
            r * r
        })
        .sum();
    let erro = (soma / n).sqrt();
    if !erro.is_finite() {
        return None;
    }
    Some((PontoPlanta::novo(cx, cy), raio, erro))
}

/// Resolve o sistema 3 × 3 por eliminação de Gauss com pivô parcial. `None` se é singular.
fn resolver_3(mut m: [[f64; 3]; 3], mut b: [f64; 3]) -> Option<[f64; 3]> {
    let escala = m.iter().flatten().fold(0.0_f64, |acc, v| acc.max(v.abs()));
    if escala <= 0.0 || !escala.is_finite() {
        return None;
    }
    for col in 0..3 {
        let mut piv = col;
        for linha in (col + 1)..3 {
            if m[linha][col].abs() > m[piv][col].abs() {
                piv = linha;
            }
        }
        if m[piv][col].abs() <= 1e-12 * escala {
            return None;
        }
        m.swap(col, piv);
        b.swap(col, piv);
        for linha in (col + 1)..3 {
            let f = m[linha][col] / m[col][col];
            let pivo = m[col];
            for (alvo, p) in m[linha].iter_mut().zip(pivo).skip(col) {
                *alvo -= f * p;
            }
            b[linha] -= f * b[col];
        }
    }
    let mut x = [0.0_f64; 3];
    for i in (0..3).rev() {
        let mut s = b[i];
        for k in (i + 1)..3 {
            s -= m[i][k] * x[k];
        }
        x[i] = s / m[i][i];
    }
    x.iter().all(|v| v.is_finite()).then_some(x)
}

/// Tira os vértices que caem sobre a reta entre os vizinhos (a menos de `tolerancia`). A simplificação
/// deixa às vezes um vértice a mais num lado reto, por empate de distância no traço; ele não muda a forma.
fn tirar_colineares(mut v: Vec<PontoPlanta>, tolerancia: f64) -> Vec<PontoPlanta> {
    let mut i = 1;
    while i + 1 < v.len() {
        if dist_ao_segmento(v[i], v[i - 1], v[i + 1]) <= tolerancia {
            v.remove(i);
            i = i.saturating_sub(1).max(1);
        } else {
            i += 1;
        }
    }
    v
}

/// Erro quadrático médio dos pontos contra um polígono aberto de `vertices`.
fn erro_contra_poligono(pontos: &[PontoPlanta], vertices: &[PontoPlanta]) -> f64 {
    let soma: f64 = pontos
        .iter()
        .map(|p| {
            let d = vertices
                .windows(2)
                .map(|par| dist_ao_segmento(*p, par[0], par[1]))
                .fold(f64::INFINITY, f64::min);
            if d.is_finite() { d * d } else { 0.0 }
        })
        .sum();
    (soma / pontos.len() as f64).sqrt()
}

/// Mais vértices de `cantos` que isto e o traço não é um U ou V: não se procura a melhor forma.
const VERTICES_MAXIMOS_DA_FORMA_RETA: usize = 40;

/// Erro quadrático médio dos pontos contra a melhor forma em U ou V de lados retos. Os vértices são os
/// cantos do traço (`cantos`, sem os colineares); a forma é o melhor polígono aberto de até 4 desses
/// vértices, com as pontas fixas (V com 2 vértices de canto a mais, U com 3). Se o traço tem mais de
/// [`VERTICES_MAXIMOS_DA_FORMA_RETA`] cantos, não é U nem V: devolve infinito, e só um arco pode ser
/// porta. Assim o arco só ganha da reta se o círculo errar menos que a melhor forma reta.
fn erro_de_forma_reta(pontos: &[PontoPlanta], tolerancia: f64) -> f64 {
    let v = tirar_colineares(cantos(pontos, tolerancia, true).cantos, tolerancia);
    // Fora da faixa de U e V (um traço com um canto só, ou com cantos demais, por tremor ou por desenho
    // solto), o erro é zero: a forma reta ganha e o arco não é porta. Na dúvida, parede.
    if v.len() < 2 || v.len() > VERTICES_MAXIMOS_DA_FORMA_RETA {
        return 0.0;
    }
    let amostra = reamostrar(pontos, PONTOS_DA_FORMA_RETA);
    let n = amostra.len();
    let (p0, pn) = (amostra[0], amostra[n - 1]);
    // Os cortes possíveis são os pontos da amostra mais perto de cada canto; os cantos ficam livres (é a
    // interseção das retas de mínimos quadrados de cada trecho).
    let mut cortes: Vec<usize> = v[1..v.len() - 1]
        .iter()
        .map(|c| indice_mais_perto(&amostra, *c))
        .filter(|&i| i > 0 && i < n - 1)
        .collect();
    cortes.sort_unstable();
    cortes.dedup();
    // Um trecho: a reta entre as pontas.
    let mut melhor = erro_contra_poligono(&amostra, &[p0, pn]);
    for (x, &i) in cortes.iter().enumerate() {
        // Dois trechos (V): retas de mínimos quadrados do início ao corte e do corte ao fim.
        let r1 = reta_de_minimos_quadrados(&amostra[..=i]);
        let r2 = reta_de_minimos_quadrados(&amostra[i..]);
        if let Some(c1) = intersecao_de_retas(r1, r2) {
            melhor = melhor.min(erro_contra_poligono(&amostra, &[p0, c1, pn]));
        }
        // Três trechos (U): dois cortes, i e j.
        for &j in &cortes[x + 1..] {
            let r1 = reta_de_minimos_quadrados(&amostra[..=i]);
            let r2 = reta_de_minimos_quadrados(&amostra[i..=j]);
            let r3 = reta_de_minimos_quadrados(&amostra[j..]);
            if let (Some(c1), Some(c2)) = (intersecao_de_retas(r1, r2), intersecao_de_retas(r2, r3))
            {
                melhor = melhor.min(erro_contra_poligono(&amostra, &[p0, c1, c2, pn]));
            }
        }
    }
    melhor
}

/// Índice do ponto de `pontos` mais perto de `c` (0 se vazio).
fn indice_mais_perto(pontos: &[PontoPlanta], c: PontoPlanta) -> usize {
    pontos
        .iter()
        .enumerate()
        .min_by(|a, b| dist(*a.1, c).total_cmp(&dist(*b.1, c)))
        .map_or(0, |(i, _)| i)
}

/// Reta de mínimos quadrados (ortogonais) dos pontos: o ponto médio e a direção unitária.
fn reta_de_minimos_quadrados(pts: &[PontoPlanta]) -> (PontoPlanta, (f64, f64)) {
    let n = pts.len() as f64;
    let mx = pts.iter().map(|p| p.x).sum::<f64>() / n;
    let my = pts.iter().map(|p| p.y).sum::<f64>() / n;
    let (mut sxx, mut syy, mut sxy) = (0.0_f64, 0.0_f64, 0.0_f64);
    for p in pts {
        let (u, v) = (p.x - mx, p.y - my);
        sxx += u * u;
        syy += v * v;
        sxy += u * v;
    }
    let th = 0.5 * (2.0 * sxy).atan2(sxx - syy);
    (PontoPlanta::novo(mx, my), (th.cos(), th.sin()))
}

/// Interseção de duas retas (ponto, direção). `None` se são paralelas.
fn intersecao_de_retas(
    r1: (PontoPlanta, (f64, f64)),
    r2: (PontoPlanta, (f64, f64)),
) -> Option<PontoPlanta> {
    let ((c1, u1), (c2, u2)) = (r1, r2);
    let den = u1.0 * u2.1 - u1.1 * u2.0;
    if !den.is_finite() || den.abs() < 1e-9 {
        return None;
    }
    let (wx, wy) = (c2.x - c1.x, c2.y - c1.y);
    let t = (wx * u2.1 - wy * u2.0) / den;
    Some(PontoPlanta::novo(c1.x + t * u1.0, c1.y + t * u1.1))
}

/// Porta com o símbolo do projetista: a reta perpendicular à parede (a folha) desde a dobradiça,
/// seguida do quarto de círculo que volta à parede. Testa as duas pontas como dobradiça (o traço pode
/// ter sido feito nos dois sentidos) e fica com a que tem o menor erro.
fn porta_de_simbolo(w: &ParedeDaRede, pontos: &[PontoPlanta], tolerancia: f64) -> Option<Gesto> {
    let n = pontos.len();
    let (a, b) = (pontos[0], pontos[n - 1]);
    // O lado da folha é o lado do arco: o do ponto mais longe da parede.
    let lado = pontos[1..n - 1]
        .iter()
        .copied()
        .max_by(|p, q| no_eixo(w, *p).1.abs().total_cmp(&no_eixo(w, *q).1.abs()))?;
    let sigma = if no_eixo(w, lado).1 >= 0.0 { 1.0 } else { -1.0 };
    let normal = w.normal();
    let mut melhor: Option<(f64, Gesto)> = None;
    for (h, e) in [(a, b), (b, a)] {
        let (sh, dh) = no_eixo(w, h);
        let (se, de) = no_eixo(w, e);
        let largura = (se - sh).abs();
        if !(CORDA_DA_PORTA_MM.0..=CORDA_DA_PORTA_MM.1).contains(&largura)
            || abaixo_do_minimo(largura, tolerancia)
        {
            continue;
        }
        let sentido_do_arco = if se >= sh { 1.0 } else { -1.0 };
        // O modelo fica centrado no `d` médio das duas pontas: no eixo se o traço foi feito no eixo, na
        // face se foi feito desde a face (as duas pontas caem na mesma linha).
        let d_meio = (dh + de) / 2.0;
        let no_meio = |s: f64| {
            let base = w.ponto_em(s);
            PontoPlanta::novo(base.x + normal.0 * d_meio, base.y + normal.1 * d_meio)
        };
        let centro_h = no_meio(sh);
        let ponta = PontoPlanta::novo(
            centro_h.x + normal.0 * sigma * largura,
            centro_h.y + normal.1 * sigma * largura,
        );
        let v1 = (normal.0 * sigma, normal.1 * sigma);
        let v2 = (w.direcao.0 * sentido_do_arco, w.direcao.1 * sentido_do_arco);
        let fim = no_meio(se);
        let erro = pontos
            .iter()
            .map(|p| {
                let leg = dist_ao_segmento(*p, centro_h, ponta);
                let (qx, qy) = (p.x - centro_h.x, p.y - centro_h.y);
                let no_quarto = qx * v1.0 + qy * v1.1 >= 0.0 && qx * v2.0 + qy * v2.1 >= 0.0;
                let arco = if no_quarto {
                    ((qx.hypot(qy)) - largura).abs()
                } else {
                    dist(*p, ponta).min(dist(*p, fim))
                };
                let d = leg.min(arco);
                d * d
            })
            .sum::<f64>();
        let rms = (erro / n as f64).sqrt();
        if rms > erro_admitido_do_circulo(largura, tolerancia) {
            continue;
        }
        let gesto = Gesto::Porta {
            parede: w.id,
            centro: w.ponto_em((sh + se) / 2.0),
            largura: arredondar(largura),
            dobradica: centro_h,
            lado: ponta,
            abre_para_mais: sigma > 0.0,
        };
        if melhor.is_none_or(|(e0, _)| rms < e0) {
            melhor = Some((rms, gesto));
        }
    }
    melhor.map(|(_, g)| g)
}

/// Porta com arco: as duas pontas junto da parede, o arco do lado dela. A dobradiça é onde o traço
/// começou. `e_reta` é o erro da melhor forma de lados retos (ver [`erro_de_forma_reta`]).
fn porta_de_arco(
    w: &ParedeDaRede,
    pontos: &[PontoPlanta],
    e_reta: f64,
    tolerancia: f64,
) -> Option<Gesto> {
    let n = pontos.len();
    let (a, b) = (pontos[0], pontos[n - 1]);
    let corda = dist(a, b);
    if corda <= 0.0 {
        return None;
    }
    // A largura da porta é a diferença das pontas ao longo da parede, não a corda (que é oblíqua se o
    // traço não segue a parede).
    let (sa, _) = no_eixo(w, a);
    let (sb, _) = no_eixo(w, b);
    let largura = (sb - sa).abs();
    if !(CORDA_DA_PORTA_MM.0..=CORDA_DA_PORTA_MM.1).contains(&largura)
        || abaixo_do_minimo(largura, tolerancia)
    {
        return None;
    }
    let meio = &pontos[1..n - 1];
    // Altura do arco: o maior afastamento dos pontos do meio da reta entre as pontas (a corda real).
    let afastamento_da_corda = |p: PontoPlanta| {
        let (ux, uy) = ((b.x - a.x) / corda, (b.y - a.y) / corda);
        (ux * (p.y - a.y) - uy * (p.x - a.x)).abs()
    };
    let altura = meio
        .iter()
        .map(|p| afastamento_da_corda(*p))
        .fold(0.0_f64, f64::max);
    if altura < ALTURA_DO_ARCO.0 * corda || altura > ALTURA_DO_ARCO.1 * corda {
        return None;
    }
    let (_, _, erro) = ajuste_de_circulo(pontos)?;
    let curva = erro <= erro_admitido_do_circulo(corda, tolerancia)
        && erro < FRACAO_DO_ERRO_DA_FORMA_RETA * e_reta;
    if !curva {
        return None;
    }
    // O lado é o ponto do arco mais longe da corda: o arco inteiro abre para ali. Pegar o mais longe do
    // eixo da parede escolheria uma ponta, na face, quando o arco passa do outro lado da parede.
    let lado = meio
        .iter()
        .copied()
        .max_by(|p, q| afastamento_da_corda(*p).total_cmp(&afastamento_da_corda(*q)))?;
    // S2: o lado da folha é o do ápice em relação à corda (o ponto médio das duas pontas), não ao eixo da parede.
    // Um arco desde a face externa tem o ápice do lado de dentro do eixo, e a folha abre para o lado do arco.
    let d_da_corda = (no_eixo(w, a).1 + no_eixo(w, b).1) / 2.0;
    let afastamento = no_eixo(w, lado).1 - d_da_corda;
    let abre_para_mais = if afastamento.abs() <= 1e-6 {
        w.lado != LadoReferencia::Direito
    } else {
        afastamento > 0.0
    };
    Some(Gesto::Porta {
        parede: w.id,
        centro: w.ponto_em((sa + sb) / 2.0),
        largura: arredondar(largura),
        dobradica: w.ponto_em(sa),
        lado,
        abre_para_mais,
    })
}

/// Porta: as duas pontas junto da mesma parede, o meio todo de um lado só dela, e a forma de arco
/// (símbolo do projetista ou arco de verdade). Ver as constantes.
fn porta(rede: &Rede, pontos: &[PontoPlanta], tolerancia: f64, encaixe: f64) -> Option<Gesto> {
    let n = pontos.len();
    if n < 3 {
        return None;
    }
    let (a, b) = (pontos[0], pontos[n - 1]);
    // A corda é pelo menos a largura (que é |sb − sa| ≤ corda): corda menor que o mínimo não cabe. O teto
    // e o mínimo da largura são conferidos em cada parede, em `porta_de_arco` e `porta_de_simbolo`.
    let corda = dist(a, b);
    if corda < CORDA_DA_PORTA_MM.0 {
        return None;
    }
    let meio = &pontos[1..n - 1];
    let mut achados: Vec<Gesto> = Vec::new();
    // Preguiçoso: o erro das formas de lados retos só é calculado se há uma parede candidata.
    let mut e_reta: Option<f64> = None;
    for w in rede.paredes() {
        if ate_o_corpo(w, a) > encaixe || ate_o_corpo(w, b) > encaixe {
            continue;
        }
        // O meio fica todo de um lado do eixo (o encaixe deixa a dobradiça, que está no eixo, valer).
        let todo_de_cima = meio.iter().all(|p| no_eixo(w, *p).1 >= -encaixe);
        let todo_de_baixo = meio.iter().all(|p| no_eixo(w, *p).1 <= encaixe);
        if !(todo_de_cima || todo_de_baixo) {
            continue;
        }
        let reta = *e_reta.get_or_insert_with(|| erro_de_forma_reta(pontos, tolerancia));
        if let Some(g) = porta_de_simbolo(w, pontos, tolerancia)
            .or_else(|| porta_de_arco(w, pontos, reta, tolerancia))
        {
            achados.push(g);
        }
    }
    match achados.as_slice() {
        [unico] => Some(*unico),
        _ => None,
    }
}

/// Classifica o traço da caneta no nível `nivel` do projeto: apagar, janela, porta ou parede. Não
/// muda o projeto. `tolerancia` é a da simplificação e `encaixe` a distância para uma ponta estar junto
/// de uma parede (ambas em mm). Pontos não finitos, menos de 2 ou mais de 20 mil, e tolerância ou
/// encaixe inválidos: parede. Pontos repetidos não são erro: a simplificação os junta, e um traço sem
/// forma cai em parede pelas regras.
pub fn reconhecer(
    projeto: &Projeto,
    nivel: Id<Nivel>,
    pontos: &[PontoPlanta],
    tolerancia: f64,
    encaixe: f64,
) -> Gesto {
    let entrada_ok = pontos.len() >= 2
        && pontos.len() <= MAX_PONTOS_DE_ENTRADA
        && pontos.iter().all(|p| p.e_finito())
        && tolerancia.is_finite()
        && tolerancia > 0.0
        && encaixe.is_finite()
        && encaixe >= 0.0;
    if !entrada_ok {
        return Gesto::Parede;
    }
    let rede = Rede::do_nivel_com_mais_baixo(
        projeto,
        nivel,
        projeto.vista().nivel_mais_baixo().or(Some(nivel)),
    );
    let simp = simplificar(pontos, tolerancia);
    if let Some(item) = rabisco(projeto, &rede, &simp, tolerancia) {
        return Gesto::Apagar { item };
    }
    if let Some(g) = janela(&rede, pontos, tolerancia, encaixe) {
        return g;
    }
    if let Some(g) = porta(&rede, pontos, tolerancia, encaixe) {
        return g;
    }
    Gesto::Parede
}

/// O sentido da porta numa parede, a partir de `s` do centro e da dobradiça (mm do início) e de para que
/// lado (mais ou menos `d`) a folha abre. A dobradiça na ponta de maior `s` é a do lado `Esquerda` quando a
/// referência é `+n`. Igual para o gesto de traço ([`inserir`]) e para o arraste.
fn sentido_da_porta(
    w: &ParedeDaRede,
    s_centro: f64,
    s_dobradica: f64,
    abre_para_mais: bool,
) -> SentidoAbertura {
    let dobradica_no_fim = s_dobradica > s_centro;
    let ref_positiva = w.lado != LadoReferencia::Direito;
    SentidoAbertura {
        dobradica: if dobradica_no_fim == ref_positiva {
            LadoPorta::Esquerda
        } else {
            LadoPorta::Direita
        },
        abre_para_referencia: abre_para_mais == ref_positiva,
    }
}

/// Grava a porta ou a janela do gesto numa transação só. Devolve a abertura, a frase do que foi feito
/// ("Porta de 800 mm." ou "Janela de 1200 mm.") e o registro para desfazer. Recusa em português, sem
/// mudar nada, se não cabe (as regras são as de `itens::inserir_abertura`). Parede e apagar não são
/// abertura: erro.
pub fn inserir(
    projeto: &mut Projeto,
    nivel: Id<Nivel>,
    gesto: &Gesto,
    fase: Fase,
) -> Result<(Id<Abertura>, String, Registro), String> {
    match gesto {
        Gesto::Parede => Err("Parede não é porta nem janela: o traço cria a parede.".to_owned()),
        Gesto::Apagar { .. } => {
            Err("Apagar não é porta nem janela: use a tela para apagar.".to_owned())
        }
        Gesto::Porta {
            parede,
            centro,
            largura,
            dobradica,
            abre_para_mais,
            ..
        } => {
            let rede = Rede::do_nivel_com_mais_baixo(
                projeto,
                nivel,
                projeto.vista().nivel_mais_baixo().or(Some(nivel)),
            );
            let w = rede
                .parede(*parede)
                .ok_or_else(|| "A parede não está no croqui deste nível.".to_owned())?;
            let (s_centro, _) = no_eixo(w, *centro);
            let (s_dobradica, _) = no_eixo(w, *dobradica);
            let sentido = sentido_da_porta(w, s_centro, s_dobradica, *abre_para_mais);
            let modelo = ModeloDeAbertura {
                largura: *largura,
                ..ModeloDeAbertura::porta()
            };
            let (id, registro) = itens::inserir_abertura_na_parede(
                projeto,
                nivel,
                *parede,
                s_centro,
                &modelo,
                Some(sentido),
                fase,
            )?;
            Ok((id, format!("Porta de {} mm.", largura.round()), registro))
        }
        Gesto::Janela {
            parede,
            centro,
            largura,
        } => {
            let rede = Rede::do_nivel_com_mais_baixo(
                projeto,
                nivel,
                projeto.vista().nivel_mais_baixo().or(Some(nivel)),
            );
            let w = rede
                .parede(*parede)
                .ok_or_else(|| "A parede não está no croqui deste nível.".to_owned())?;
            let (s_centro, _) = no_eixo(w, *centro);
            let modelo = ModeloDeAbertura {
                largura: *largura,
                ..ModeloDeAbertura::janela()
            };
            let (id, registro) = itens::inserir_abertura_na_parede(
                projeto, nivel, *parede, s_centro, &modelo, None, fase,
            )?;
            Ok((id, format!("Janela de {} mm.", largura.round()), registro))
        }
    }
}

/// Teto de amostras do traço do arraste. Com mais que isto, o passo entre amostras cresce até caber.
const MAX_AMOSTRAS_DO_ARRASTE: usize = 20_000;
/// Extensão do arraste (mm, ao longo da parede) abaixo da qual a largura é a do modelo: foi quase um toque.
const EXTENSAO_MINIMA_DO_ARRASTE_MM: f64 = 300.0;

/// Amostras do traço do arraste: cada segmento a passos de no máximo `raio / 2`, com as pontas. Se o total
/// passa de [`MAX_AMOSTRAS_DO_ARRASTE`], o passo dobra até caber. Pontos finitos e `raio` > 0 (conferido antes).
fn amostras_do_arraste(pontos: &[PontoPlanta], raio: f64) -> Vec<PontoPlanta> {
    let total = |passo: f64| -> f64 {
        1.0 + pontos
            .windows(2)
            .map(|p| (dist(p[0], p[1]) / passo).ceil().max(1.0))
            .sum::<f64>()
    };
    let mut passo = (raio / 2.0).max(1.0);
    while total(passo) > MAX_AMOSTRAS_DO_ARRASTE as f64 {
        passo *= 2.0;
    }
    let mut amostras = vec![pontos[0]];
    for p in pontos.windows(2) {
        let n = (dist(p[0], p[1]) / passo).ceil().max(1.0) as usize;
        for i in 1..=n {
            let t = i as f64 / n as f64;
            amostras.push(PontoPlanta::novo(
                p[0].x + (p[1].x - p[0].x) * t,
                p[0].y + (p[1].y - p[0].y) * t,
            ));
        }
    }
    amostras
}

/// Uma parede que o arraste encosta (alguma amostra a até `raio`). `ext_perto` e `media` (a extensão e a distância
/// média das amostras perto) só desempatam. `pontas` é a soma das distâncias das duas pontas do traço ao corpo, e
/// `atravessa` diz se as amostras perto passam dos dois lados do corpo. `smin` e `smax` são o traço inteiro
/// projetado na parede, limitado a [0, comprimento].
struct CandidataDoArraste<'a> {
    w: &'a ParedeDaRede,
    ext_perto: f64,
    media: f64,
    pontas: f64,
    atravessa: bool,
    smin: f64,
    smax: f64,
}

/// Entre duas candidatas. Traço fechado: a que o traço atravessa; entre duas atravessadas, a maior extensão e
/// depois a menor distância média; sem atravessar nenhuma, a menor distância média, depois a maior extensão, e
/// depois o menor `Id`. Traço aberto: a menor soma das distâncias das pontas ao
/// corpo, depois a maior extensão, a menor distância média e o menor `Id`. Empate: até 1e-6.
fn melhor_candidata_do_arraste<'a>(
    a: CandidataDoArraste<'a>,
    b: CandidataDoArraste<'a>,
    fechado: bool,
) -> CandidataDoArraste<'a> {
    let media_diferente = (a.media - b.media).abs() > 1e-6;
    let extensao_diferente = (a.ext_perto - b.ext_perto).abs() > 1e-6;
    let vence_b = if fechado && a.atravessa != b.atravessa {
        b.atravessa
    } else if !fechado && (a.pontas - b.pontas).abs() > 1e-6 {
        b.pontas < a.pontas
    } else if fechado && a.atravessa {
        if extensao_diferente {
            b.ext_perto > a.ext_perto
        } else if media_diferente {
            b.media < a.media
        } else {
            b.w.id < a.w.id
        }
    } else if fechado {
        if media_diferente {
            b.media < a.media
        } else if extensao_diferente {
            b.ext_perto > a.ext_perto
        } else {
            b.w.id < a.w.id
        }
    } else if extensao_diferente {
        b.ext_perto > a.ext_perto
    } else if media_diferente {
        b.media < a.media
    } else {
        b.w.id < a.w.id
    };
    if vence_b { b } else { a }
}

/// O traço é fechado se a diagonal D da caixa do traço é ≥ 1,5 × `raio` e a distância entre as pontas é ≤ o maior
/// entre `raio` e D / 3. O comprimento não entra: o tremor do dedo o infla. Senão é aberto.
fn traco_fechado(pontos: &[PontoPlanta], raio: f64) -> bool {
    let diagonal = diagonal_da_caixa(pontos);
    let pontas = dist(pontos[0], pontos[pontos.len() - 1]);
    diagonal >= 1.5 * raio && pontas <= raio.max(diagonal / 3.0)
}

/// As paredes que o traço encosta, com o que `melhor_candidata_do_arraste` precisa.
fn candidatas_do_arraste<'a>(
    rede: &'a Rede,
    amostras: &[PontoPlanta],
    pontos: &[PontoPlanta],
    raio: f64,
) -> Vec<CandidataDoArraste<'a>> {
    let (primeira, ultima) = (pontos[0], pontos[pontos.len() - 1]);
    let mut saida = Vec::new();
    for w in rede.paredes() {
        let (lo, hi) = w.faixa_do_corpo();
        let (mut ext_min, mut ext_max) = (f64::INFINITY, f64::NEG_INFINITY);
        let (mut smin, mut smax) = (f64::INFINITY, f64::NEG_INFINITY);
        let (mut soma, mut n) = (0.0_f64, 0usize);
        let (mut abaixo, mut acima) = (false, false);
        for p in amostras {
            let (s, d) = no_eixo(w, *p);
            let s = s.clamp(0.0, w.comprimento);
            smin = smin.min(s);
            smax = smax.max(s);
            let perto = ate_o_corpo(w, *p);
            if perto > raio {
                continue;
            }
            ext_min = ext_min.min(s);
            ext_max = ext_max.max(s);
            soma += perto;
            n += 1;
            abaixo |= d < lo;
            acima |= d > hi;
        }
        if n == 0 {
            continue;
        }
        saida.push(CandidataDoArraste {
            w,
            ext_perto: ext_max - ext_min,
            media: soma / n as f64,
            pontas: ate_o_corpo(w, primeira) + ate_o_corpo(w, ultima),
            atravessa: abaixo && acima,
            smin,
            smax,
        });
    }
    saida
}

/// Os intervalos livres de `[a, b]` (mm ao longo da parede), sem as aberturas `ocupados`.
fn folgas_livres(a: f64, b: f64, ocupados: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let mut no_trecho: Vec<(f64, f64)> = ocupados
        .iter()
        .copied()
        .filter(|&(o0, o1)| o1 > a && o0 < b)
        .collect();
    no_trecho.sort_by(|x, y| x.0.total_cmp(&y.0));
    let mut folgas = Vec::new();
    let mut cursor = a;
    for (o0, o1) in no_trecho {
        if o0 > cursor {
            folgas.push((cursor, o0));
        }
        cursor = cursor.max(o1);
    }
    if b > cursor {
        folgas.push((cursor, b));
    }
    folgas
}

/// O recorte do traço na parede: a largura e o centro (mm ao longo da parede), e o trecho do espaço livre em que ele
/// cai. `pelo_recorte` é falso quando a largura é a do modelo (traço curto ou sem sobreposição).
struct RecorteDoArraste {
    largura: f64,
    centro: f64,
    pelo_recorte: bool,
    trecho: (f64, f64),
}

/// O recorte. O trecho da parede que mais cobre `[smin, smax]` (empate: o primeiro) dá o espaço; o traço é cortado
/// a ele. Sem sobreposição positiva, o centro é `(smin + smax) / 2` e a largura é a do modelo. Recortado de menos de
/// 300 mm: a largura é a do modelo, no centro do recortado. Senão, se uma folga livre (sem as aberturas) cobre 75%
/// ou mais do recortado, o recorte passa a ser essa folga. A largura é o recortado arredondado ao passo, limitado
/// ao espaço livre (com a folga [`itens::FOLGA_MM`] antes do arredondamento para baixo).
fn recorte_do_arraste(
    rede: &Rede,
    ocupados: &[(f64, f64)],
    w: &ParedeDaRede,
    (smin, smax): (f64, f64),
    largura_do_modelo: f64,
) -> RecorteDoArraste {
    let mut melhor: Option<(f64, f64, f64)> = None;
    for t in rede.trechos().iter().filter(|t| t.parede == w.id) {
        let e = itens::espaco_do_trecho(rede, *t);
        let sobre = smax.min(e.b) - smin.max(e.a);
        let trocar = match melhor {
            None => true,
            Some((s, _, _)) => sobre > s,
        };
        if trocar {
            melhor = Some((sobre, e.a, e.b));
        }
    }
    let (a, b) = melhor.map_or((0.0, 0.0), |(_, a, b)| (a, b));
    let sem_recorte = |centro: f64| RecorteDoArraste {
        largura: largura_do_modelo,
        centro,
        pelo_recorte: false,
        trecho: (a, b),
    };
    let Some(_) = melhor.filter(|(s, _, _)| *s > 0.0) else {
        return sem_recorte((smin + smax) / 2.0);
    };
    let (ra, rb) = (smin.max(a), smax.min(b));
    let recortado = rb - ra;
    if recortado < EXTENSAO_MINIMA_DO_ARRASTE_MM {
        return sem_recorte((ra + rb) / 2.0);
    }
    let maior_folga = folgas_livres(a, b, ocupados)
        .into_iter()
        .map(|(g0, g1)| (g1.min(rb) - g0.max(ra), g0, g1))
        .fold(None, |acc: Option<(f64, f64, f64)>, c| match acc {
            Some(x) if x.0 >= c.0 => Some(x),
            _ => Some(c),
        });
    let (mut ra, mut rb, mut espaco) = (ra, rb, (a, b));
    if let Some((_, g0, g1)) = maior_folga.filter(|(c, _, _)| *c >= 0.75 * recortado) {
        ra = ra.max(g0);
        rb = rb.min(g1);
        espaco = (g0, g1);
    }
    let livre = espaco.1 - espaco.0;
    let mut largura = arredondar(rb - ra);
    if largura > livre + itens::FOLGA_MM {
        largura = ((livre + itens::FOLGA_MM) / PASSO_DO_TAMANHO_MM).floor() * PASSO_DO_TAMANHO_MM;
    }
    RecorteDoArraste {
        largura,
        centro: (ra + rb) / 2.0,
        pelo_recorte: true,
        trecho: (a, b),
    }
}

/// A dobradiça e o lado em que a folha abre (porta). A dobradiça fica do lado em que o traço começou (o s da
/// primeira amostra, limitado). No traço aberto, a exceção: se a amostra mais longe da face passa de `raio` e
/// TODAS as amostras a até 5% dessa distância estão na mesma faixa de ponta de [smin, smax] (35% de cada ponta),
/// a dobradiça é a ponta da folha desenhada. A folha abre para o lado dessa amostra se ela sai da face por mais
/// de `raio / 2`; senão, para o lado de referência. Traço fechado que atravessa a parede: o lado de referência só se os dois lados saem quase igual, senão como no aberto.
fn sentido_do_arraste(
    w: &ParedeDaRede,
    amostras: &[PontoPlanta],
    raio: f64,
    fechado: bool,
    (smin, smax): (f64, f64),
    s_centro: f64,
    atravessa: bool,
) -> SentidoAbertura {
    let (lo, hi) = w.faixa_do_corpo();
    let meio = (lo + hi) / 2.0;
    let lateral = |p: PontoPlanta| (no_eixo(w, p).1 - meio).abs() - w.espessura / 2.0;
    let s_de = |p: PontoPlanta| no_eixo(w, p).0.clamp(0.0, w.comprimento);
    let mais_longe = amostras
        .iter()
        .copied()
        .max_by(|p, q| lateral(*p).total_cmp(&lateral(*q)));
    let faixa_da_ponta = (smax - smin) * 0.35;
    let mut s_dobradica = s_de(amostras[0]);
    if let Some(p) = mais_longe.filter(|p| !fechado && lateral(*p) > raio) {
        let limite = 0.95 * lateral(p);
        let na_ponta: Vec<f64> = amostras
            .iter()
            .filter(|q| lateral(**q) >= limite)
            .map(|q| s_de(*q))
            .collect();
        let no_inicio = na_ponta.iter().all(|s| *s <= smin + faixa_da_ponta);
        let no_fim = na_ponta.iter().all(|s| *s >= smax - faixa_da_ponta);
        if no_inicio || no_fim {
            s_dobradica = s_de(p);
        }
    }
    // Quanto o traço sai de cada face. Fechado que atravessa abre para o lado de referência só se os dois lados
    // saem quase igual (o menor tem pelo menos metade do maior); senão, como no aberto.
    let (sai_de_baixo, sai_de_cima) = amostras.iter().fold((0.0_f64, 0.0_f64), |(b, c), p| {
        let d = no_eixo(w, *p).1;
        (b.max(lo - d), c.max(d - hi))
    });
    let equilibrado = sai_de_baixo.min(sai_de_cima) >= 0.5 * sai_de_baixo.max(sai_de_cima);
    let abre_para_mais = if fechado && atravessa && equilibrado {
        w.lado != LadoReferencia::Direito
    } else {
        match mais_longe {
            Some(p) if lateral(p) > raio / 2.0 => no_eixo(w, p).1 > meio,
            _ => w.lado != LadoReferencia::Direito,
        }
    };
    sentido_da_porta(w, s_centro, s_dobradica, abre_para_mais)
}

/// Porta, janela ou vão pelo arraste do dedo: o traço (reta, arco ou retângulo) junto da parede vira a abertura,
/// com a largura do recorte do traço (ver [`recorte_do_arraste`]). O botão já disse o que é; a forma do traço não
/// importa. `pontos` são o traço em mm, `raio` é a distância (mm) para o traço estar junto da parede. A parede é
/// escolhida pelo traço inteiro (ver [`melhor_candidata_do_arraste`]).
///
/// Recusa com "Toque sobre uma parede." sem mudar o projeto se o traço é inválido (menos de 2 pontos, mais de
/// [`MAX_PONTOS_DE_ENTRADA`], ponto não finito, `raio` não finito ou ≤ 0) ou se nenhuma amostra fica junto de
/// parede nenhuma. Recusa com "Não há espaço livre nesse trecho da parede." se, recortado, o traço não tem espaço
/// livre onde cair (confere antes de gravar). Na porta, a dobradiça e o lado de abrir seguem
/// [`sentido_do_arraste`].
pub fn inserir_pelo_arraste(
    projeto: &mut Projeto,
    nivel: Id<Nivel>,
    pontos: &[PontoPlanta],
    raio: f64,
    modelo: &ModeloDeAbertura,
    fase: Fase,
) -> Result<(Id<Abertura>, Registro), String> {
    let entrada_ok = pontos.len() >= 2
        && pontos.len() <= MAX_PONTOS_DE_ENTRADA
        && pontos.iter().all(|p| p.e_finito())
        && raio.is_finite()
        && raio > 0.0;
    if !entrada_ok {
        return Err("Toque sobre uma parede.".to_owned());
    }
    let amostras = amostras_do_arraste(pontos, raio);
    let fechado = traco_fechado(pontos, raio);
    let rede = Rede::do_nivel_com_mais_baixo(
        projeto,
        nivel,
        projeto.vista().nivel_mais_baixo().or(Some(nivel)),
    );
    let escolhida = candidatas_do_arraste(&rede, &amostras, pontos, raio)
        .into_iter()
        .reduce(|a, b| melhor_candidata_do_arraste(a, b, fechado))
        .ok_or_else(|| "Toque sobre uma parede.".to_owned())?;
    let w = escolhida.w;
    let (smin, smax) = (escolhida.smin, escolhida.smax);
    let ocupados = itens::ocupados_da_parede(projeto, w.id, None);
    let recorte = recorte_do_arraste(&rede, &ocupados, w, (smin, smax), modelo.largura);
    if recorte.pelo_recorte {
        let espaco = itens::Espaco {
            a: recorte.trecho.0,
            b: recorte.trecho.1,
        };
        let posicao = itens::posicao_no_espaco(
            &espaco,
            modelo.tipo,
            recorte.largura,
            recorte.centro,
            &ocupados,
        )?;
        let sobrepoe =
            posicao < smax - itens::FOLGA_MM && posicao + recorte.largura > smin + itens::FOLGA_MM;
        if !sobrepoe {
            return Err("Não há espaço livre nesse trecho da parede.".to_owned());
        }
    }
    let modelo = ModeloDeAbertura {
        largura: recorte.largura,
        ..*modelo
    };
    let sentido = (modelo.tipo == TipoAbertura::Porta).then(|| {
        sentido_do_arraste(
            w,
            &amostras,
            raio,
            fechado,
            (smin, smax),
            recorte.centro,
            escolhida.atravessa,
        )
    });
    itens::inserir_abertura_na_parede(projeto, nivel, w.id, recorte.centro, &modelo, sentido, fase)
}

#[cfg(test)]
mod testes {
    use super::*;

    const RAIO_DO_TESTE: f64 = 312.0;

    /// Tremor do dedo, determinado: cada segmento vira `por_segmento` amostras e cada uma sai de ±19 mm em x e y.
    fn tremido(pontos: &[PontoPlanta], por_segmento: usize) -> Vec<PontoPlanta> {
        let mut estado: u64 = 0x9E37_79B9_7F4A_7C15;
        let mut ruido = move || {
            estado = estado
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (estado >> 11) as f64 / (1_u64 << 53) as f64 * 38.0 - 19.0
        };
        let mut saida = Vec::new();
        for p in pontos.windows(2) {
            for i in 0..por_segmento {
                let t = i as f64 / por_segmento as f64;
                let (x, y) = (
                    p[0].x + (p[1].x - p[0].x) * t,
                    p[0].y + (p[1].y - p[0].y) * t,
                );
                saida.push(PontoPlanta::novo(x + ruido(), y + ruido()));
            }
        }
        let ultimo = pontos[pontos.len() - 1];
        saida.push(PontoPlanta::novo(ultimo.x + ruido(), ultimo.y + ruido()));
        saida
    }

    fn p(x: f64, y: f64) -> PontoPlanta {
        PontoPlanta::novo(x, y)
    }

    /// Meia elipse de 800 por 1080, com 301 amostras e tremor: é traço aberto.
    #[test]
    fn meia_elipse_800_por_1080_com_tremor_e_aberta() {
        let arco: Vec<PontoPlanta> = (0..=60)
            .map(|i| {
                let f = std::f64::consts::PI * i as f64 / 60.0;
                p(400.0 - 400.0 * f.cos(), 1080.0 * f.sin())
            })
            .collect();
        let pontos = tremido(&arco, 5);
        assert_eq!(pontos.len(), 301);
        assert!(!traco_fechado(&pontos, RAIO_DO_TESTE));
    }

    /// Retângulo de 900 por 980 com 350 entre as pontas: é fechado.
    #[test]
    fn retangulo_900_por_980_com_350_entre_pontas_e_fechado() {
        let pontos = [
            p(0.0, 0.0),
            p(900.0, 0.0),
            p(900.0, 980.0),
            p(0.0, 980.0),
            p(0.0, 350.0),
        ];
        assert!(traco_fechado(&pontos, RAIO_DO_TESTE));
    }

    /// Símbolo de 800 por 850 (um L com as pontas a 1167 mm): é aberto.
    #[test]
    fn simbolo_800_por_850_e_aberto() {
        let pontos = [p(800.0, 0.0), p(0.0, 0.0), p(0.0, 850.0)];
        assert!(!traco_fechado(&pontos, RAIO_DO_TESTE));
    }

    /// Reta de 1200 mm: é aberta.
    #[test]
    fn reta_de_1200_e_aberta() {
        let pontos = [p(0.0, 0.0), p(1200.0, 0.0)];
        assert!(!traco_fechado(&pontos, RAIO_DO_TESTE));
    }

    /// Retângulo pequeno, de 200 por 200 (diagonal 283, menos que 1,5 vez o raio): é aberto.
    #[test]
    fn retangulo_pequeno_com_diagonal_menor_que_1_5_raio_e_aberto() {
        let pontos = [
            p(0.0, 0.0),
            p(200.0, 0.0),
            p(200.0, 200.0),
            p(0.0, 200.0),
            p(0.0, 0.0),
        ];
        assert!(!traco_fechado(&pontos, RAIO_DO_TESTE));
    }
}
