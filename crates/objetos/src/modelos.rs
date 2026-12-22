//! O desenho de cada tipo. Partes de tamanho fixo (puxador, pés, botões, bocas e grelhas) não
//! esticam com a medida: mudam de lugar, e se a medida for pequena reduzem para caber. Todas as
//! saliências são de pelo menos 1 mm (nada fica no mesmo plano que outra face, para não haver
//! z-fighting), e cada peça se apoia em outra por uma face de contato (teste de apoio em
//! `tests/geometria.rs`).

use modelo::{AberturaDaLavadora, ObjetoParametrico, PortasDaGeladeira, TipoParametrico};

use crate::desenho::{Desenho, Faixa, Mat};
use crate::loucas::{SEG_CANTO, retangulo_arredondado};

/// Altura dos pés (geladeira, fogão e lava-louças não têm: o rodapé recuado faz o papel).
const PE: f64 = 30.0;
/// Saliência do puxador vertical da geladeira (a frente da porta fica atrás da frente do objeto).
const SAL_PUXADOR: f64 = 25.0;
/// Espessura da porta da geladeira.
const ESP_PORTA: f64 = 40.0;
/// Comprimento do puxador vertical da geladeira (se a porta for baixa, ele encurta).
const PUXADOR_LONGO: f64 = 500.0;
/// Lados dos cilindros (bocas, botões).
const LADOS: usize = 16;
/// Recuo da porta (e do painel) em relação à frente do objeto: é o que sobra para o puxador em
/// barra, de 30 mm de saliência, caber dentro da caixa.
const RECUO_PUXADOR: f64 = 30.0;
/// Espessura da barra do puxador em barra (mm, na direção da frente).
const ESP_BARRA: f64 = 12.0;
/// Tamanho de cada apoio do puxador em barra, nas pontas (mm).
const APOIO: f64 = 14.0;
/// Lado máximo da grelha de uma boca (mm); encolhe para caber na célula da boca.
const GRELHA_MAX: f64 = 230.0;
/// Folga entre a grelha e a borda da célula da boca (mm).
const GRELHA_FOLGA: f64 = 12.0;
/// Espessura da barra da grelha (mm).
const BARRA_GRELHA: f64 = 9.0;
/// Altura do queimador (mm).
const QUEIMADOR_ALT: f64 = 6.0;
/// Faixa da frente do cooktop, em mm a partir da frente: os botões (gás) ou o toque (indução)
/// ficam nela, e as bocas, atrás.
const FAIXA_FRENTE: f64 = 60.0;

/// Desenha a receita inteira no `desenho`.
pub(crate) fn desenhar(d: &mut Desenho, r: &ObjetoParametrico) {
    match r.tipo {
        TipoParametrico::Geladeira { portas } => geladeira(d, r, portas),
        TipoParametrico::Fogao { bocas } => fogao(d, r, bocas),
        TipoParametrico::Cooktop { bocas, inducao } => cooktop(d, r, bocas, inducao),
        TipoParametrico::Forno => forno(d, r),
        TipoParametrico::MicroOndas => micro_ondas(d, r),
        TipoParametrico::Coifa { ilha } => coifa(d, r, ilha),
        TipoParametrico::LavaLoucas => lava_loucas(d, r),
        TipoParametrico::Lavadora { abertura } => match abertura {
            AberturaDaLavadora::Frontal => lavadora_frontal(d, r),
            AberturaDaLavadora::Superior => lavadora_superior(d, r),
        },
        TipoParametrico::Secadora => secadora(d, r),
        TipoParametrico::Tanque { com_coluna } => tanque(d, r, com_coluna),
        TipoParametrico::Televisor { com_pe } => televisor(d, r, com_pe),
        TipoParametrico::ArCondicionado => ar_condicionado(d, r),
        TipoParametrico::Bacia { .. }
        | TipoParametrico::CubaDeBanheiro { .. }
        | TipoParametrico::Lavatorio { .. }
        | TipoParametrico::PiaDeCozinha { .. }
        | TipoParametrico::Torneira { .. }
        | TipoParametrico::Chuveiro { .. }
        | TipoParametrico::BoxDeVidro { .. }
        | TipoParametrico::Banheira { .. } => crate::loucas::desenhar(d, r),
    }
}

/// Faixa (mm, a partir da base do objeto) da parte de baixo e de cima do vidro do cooktop, para
/// a altura `a`. Gás: de baixo do vidro até o topo das grelhas vão 45 mm, em qualquer altura; a
/// sobra da altura fica embaixo do vidro, no corpo (com no mínimo 10 mm de vidro até a base).
/// Indução: vidro de 6 mm no topo, com as zonas finas por cima. Só o cooktop tem vidro.
pub(crate) fn vidro_do_cooktop(a: f64, inducao: bool) -> Faixa {
    if inducao {
        (a - 8.0, a - 2.0)
    } else {
        let baixo = (a - 45.0).max(10.0);
        (baixo, baixo + 6.0)
    }
}

/// Quatro pés de borracha nos cantos de uma base de `l` por `p`, com 40 mm cada.
fn pes(d: &mut Desenho, l: f64, p: f64) {
    let (hl, hp) = (l / 2.0, p / 2.0);
    let meio = 20.0;
    for sx in [-1.0, 1.0] {
        for y in [-hp + 60.0, hp - 60.0] {
            let cx = sx * (hl - 60.0);
            let peca = d.peca("Pé", Mat::Borracha);
            d.caixa(
                peca,
                (cx - meio, cx + meio),
                (y - meio, y + meio),
                (0.0, PE),
            );
        }
    }
}

/// Uma boca no tampo: o centro e a célula (X e Y, em mm) em que ela cabe.
pub(crate) struct Boca {
    pub cx: f64,
    pub cy: f64,
    pub celula: (f64, f64),
}

/// Fileiras de bocas por número de bocas, da frente (Y menor) para trás.
fn fileiras(bocas: u8) -> &'static [usize] {
    match bocas {
        2 => &[1, 1],
        5 => &[2, 3],
        6 => &[3, 3],
        _ => &[2, 2],
    }
}

/// As bocas em fileiras, da frente para trás, distribuídas igualmente na área `x` por `y`.
fn bocas_em_fileiras(fileiras: &[usize], x: Faixa, y: Faixa) -> Vec<Boca> {
    let passo_y = (y.1 - y.0) / fileiras.len() as f64;
    let mut bocas = Vec::new();
    for (r, &n) in fileiras.iter().enumerate() {
        let passo_x = (x.1 - x.0) / n as f64;
        for i in 0..n {
            bocas.push(Boca {
                cx: x.0 + passo_x * (i as f64 + 0.5),
                cy: y.0 + passo_y * (r as f64 + 0.5),
                celula: (passo_x, passo_y),
            });
        }
    }
    bocas
}

/// As bocas do fogão (ou do cooktop, se `frente` é `None`), nas mesmas posições em planta e no 3D.
pub(crate) fn bocas_do_fogao(r: &ObjetoParametrico, bocas: u8) -> Vec<Boca> {
    let (hl, hp) = (r.medida_mm[0] / 2.0, r.medida_mm[1] / 2.0);
    bocas_em_fileiras(
        fileiras(bocas),
        (-hl + 10.0, hl - 10.0),
        (-hp + 10.0, hp - 10.0),
    )
}

/// As bocas (ou zonas) do cooktop: a parte da frente (`FAIXA_FRENTE`) fica para os botões.
pub(crate) fn bocas_do_cooktop(r: &ObjetoParametrico, bocas: u8) -> Vec<Boca> {
    let (hl, hp) = (r.medida_mm[0] / 2.0, r.medida_mm[1] / 2.0);
    bocas_em_fileiras(
        fileiras(bocas),
        (-hl + 10.0, hl - 10.0),
        (-hp + FAIXA_FRENTE, hp - 10.0),
    )
}

/// Uma fileira de `n` botões ou comandos, espalhados entre `x0` e `x1`, centrados.
fn espalhados(n: usize, x0: f64, x1: f64) -> Vec<f64> {
    let passo = (x1 - x0) / (n as f64 + 1.0);
    (0..n).map(|i| x0 + passo * (i as f64 + 1.0)).collect()
}

/// Lado da grelha de uma boca: o máximo, ou menos para caber na célula sem tocar a vizinha.
pub(crate) fn lado_grelha(celula: (f64, f64)) -> f64 {
    GRELHA_MAX
        .min(celula.0 - GRELHA_FOLGA)
        .min(celula.1 - GRELHA_FOLGA)
}

/// Queimador de uma boca: cilindro de `raio` a partir de `base`, com `altura`.
fn queimador(d: &mut Desenho, cx: f64, cy: f64, base: f64, raio: f64, altura: f64) {
    let peca = d.peca("Boca", Mat::Ferro);
    d.cilindro(peca, 2, [cx, cy, base], raio, altura, LADOS);
}

/// Altura da moldura e da cruz da grelha (mm), no topo dela.
const ALTURA_MOLDURA: f64 = 12.0;

/// Grelha quadrada de lado `g`, centrada em (`cx`, `cy`), de `zb` até `zt`: moldura de quatro
/// barras e uma cruz no topo (12 mm), apoiada no fogão por quatro pés nos cantos. Cada barra é uma
/// peça (um sólido fechado, que se encosta nas outras pela face). A cruz em X vai até o topo e a em Y
/// 1 mm mais baixa: nenhuma face do mesmo plano se sobrepõe. O queimador aparece entre os pés.
fn grelha(d: &mut Desenho, cx: f64, cy: f64, g: f64, zb: f64, zt: f64) {
    let m = g / 2.0;
    let w = BARRA_GRELHA;
    let topo = zt - ALTURA_MOLDURA;
    barra_da_grelha(d, (cx - m, cx + m), (cy + m - w, cy + m), (topo, zt));
    barra_da_grelha(d, (cx - m, cx + m), (cy - m, cy - m + w), (topo, zt));
    barra_da_grelha(
        d,
        (cx - m, cx - m + w),
        (cy - m + w, cy + m - w),
        (topo, zt),
    );
    barra_da_grelha(
        d,
        (cx + m - w, cx + m),
        (cy - m + w, cy + m - w),
        (topo, zt),
    );
    barra_da_grelha(
        d,
        (cx - m + w, cx + m - w),
        (cy - w / 2.0, cy + w / 2.0),
        (topo, zt),
    );
    barra_da_grelha(
        d,
        (cx - w / 2.0, cx + w / 2.0),
        (cy - m + w, cy + m - w),
        (topo + 1.0, zt - 1.0),
    );
    // Quatro pés nos cantos, do vidro (ou do tampo) até a moldura.
    for (x0, x1) in [(cx - m, cx - m + w), (cx + m - w, cx + m)] {
        for (y0, y1) in [(cy - m, cy - m + w), (cy + m - w, cy + m)] {
            barra_da_grelha(d, (x0, x1), (y0, y1), (zb, topo));
        }
    }
}

fn barra_da_grelha(d: &mut Desenho, x: Faixa, y: Faixa, z: Faixa) {
    let peca = d.peca("Grelha", Mat::Ferro);
    d.caixa(peca, x, y, z);
}

/// Puxador em barra: a barra fica na frente (de `-hp` a `-hp + ESP_BARRA`) e dois apoios, um em
/// cada ponta, a ligam à porta, na face `face` (em Y). Barra vertical (`vertical`) tem os apoios
/// nas pontas de Z; horizontal, nas pontas de X.
fn puxador_de_barra(
    d: &mut Desenho,
    nome: &'static str,
    x: Faixa,
    z: Faixa,
    hp: f64,
    face: f64,
    vertical: bool,
) {
    let barra = d.peca(nome, Mat::Inox);
    d.caixa(barra, x, (-hp, -hp + ESP_BARRA), z);
    let apoio = d.peca("Apoio do puxador", Mat::Inox);
    let y = (-hp + ESP_BARRA, face);
    if vertical {
        d.caixa(apoio, x, y, (z.0, z.0 + APOIO));
        d.caixa(apoio, x, y, (z.1 - APOIO, z.1));
    } else {
        d.caixa(apoio, (x.0, x.0 + APOIO), y, z);
        d.caixa(apoio, (x.1 - APOIO, x.1), y, z);
    }
}

fn geladeira(d: &mut Desenho, r: &ObjetoParametrico, portas: PortasDaGeladeira) {
    let [l, p, a] = r.medida_mm;
    let (hl, hp) = (l / 2.0, p / 2.0);
    let yf = -hp + SAL_PUXADOR; // face das portas
    let yc = yf + ESP_PORTA; // frente do corpo, atrás das portas
    let corpo = d.peca("Corpo", Mat::Acabamento);
    d.caixa(corpo, (-hl, hl), (yc, hp - 6.0), (PE, a));
    let fundo = d.peca("Painel traseiro", Mat::Acabamento);
    d.caixa(
        fundo,
        (-hl + 4.0, hl - 4.0),
        (hp - 6.0, hp),
        (PE + 4.0, a - 4.0),
    );
    pes(d, l, p);

    let base = PE + 2.0;
    let topo = a - 2.0;
    match portas {
        PortasDaGeladeira::Uma => {
            porta(d, "Porta", (-hl + 2.0, hl - 2.0), yf, yc, (base, topo));
            puxador_vertical(d, hl - 70.0, hl - 50.0, yf, (base, topo));
        }
        PortasDaGeladeira::Duplex | PortasDaGeladeira::Inversa => {
            // A fresta entre as duas portas: o freezer fica com cerca de um terço da altura, em cima
            // (duplex) ou embaixo (inversa).
            let fracao_do_freezer = if portas == PortasDaGeladeira::Duplex {
                0.64
            } else {
                0.36
            };
            let zs = PE + (a - PE) * fracao_do_freezer; // a linha da fresta
            let (cima, baixo) = if portas == PortasDaGeladeira::Duplex {
                ("Porta do freezer", "Porta da geladeira")
            } else {
                ("Porta da geladeira", "Porta do freezer")
            };
            porta(d, cima, (-hl + 2.0, hl - 2.0), yf, yc, (zs + 2.0, topo));
            porta(d, baixo, (-hl + 2.0, hl - 2.0), yf, yc, (base, zs - 2.0));
            puxador_vertical(d, hl - 70.0, hl - 50.0, yf, (zs + 2.0, topo));
            puxador_vertical(d, hl - 70.0, hl - 50.0, yf, (base, zs - 2.0));
        }
        PortasDaGeladeira::LadoALado => {
            porta(d, "Porta esquerda", (-hl + 2.0, -2.0), yf, yc, (base, topo));
            porta(d, "Porta direita", (2.0, hl - 2.0), yf, yc, (base, topo));
            puxador_vertical(d, -28.0, -10.0, yf, (base, topo));
            puxador_vertical(d, 10.0, 28.0, yf, (base, topo));
        }
    }
}

/// Uma porta: caixa de `x` por `[yf, yc]` por `z`.
fn porta(d: &mut Desenho, nome: &'static str, x: Faixa, yf: f64, yc: f64, z: Faixa) {
    let peca = d.peca(nome, Mat::Acabamento);
    d.caixa(peca, x, (yf, yc), z);
}

/// Puxador vertical de geladeira: faixa de `x` (centro de `x0..x1`), saindo da face `yf` até a
/// frente do objeto, com o comprimento fixo que cabe na altura da porta.
fn puxador_vertical(d: &mut Desenho, x0: f64, x1: f64, yf: f64, z: Faixa) {
    let altura = z.1 - z.0;
    let comprimento = PUXADOR_LONGO
        .min(altura - 120.0)
        .max(80.0)
        .min(altura - 20.0);
    let meio = (z.0 + z.1) / 2.0;
    let peca = d.peca("Puxador", Mat::Inox);
    let frente = yf - SAL_PUXADOR;
    d.caixa(
        peca,
        (x0, x1),
        (frente, yf),
        (meio - comprimento / 2.0, meio + comprimento / 2.0),
    );
}

/// Espessura da porta do fogão e do forno de embutir (mm).
const ESP_PORTA_FORNO: f64 = 16.0;

fn fogao(d: &mut Desenho, r: &ObjetoParametrico, bocas: u8) {
    let [l, p, a] = r.medida_mm;
    let (hl, hp) = (l / 2.0, p / 2.0);
    let f = -hp + RECUO_PUXADOR; // face da porta e do painel
    let yc = f + ESP_PORTA_FORNO; // frente do corpo, atrás da porta
    let corpo = d.peca("Corpo", Mat::Acabamento);
    d.caixa(corpo, (-hl, hl), (yc, hp), (PE, a - 30.0));
    pes(d, l, p);
    let mesa = d.peca("Mesa", Mat::Inox);
    d.caixa(mesa, (-hl, hl), (-hp, hp), (a - 30.0, a - 22.0));

    // Painel frontal com um botão por boca e mais um para o forno.
    let painel = d.peca("Painel", Mat::Acabamento);
    d.caixa(painel, (-hl, hl), (f, yc), (a - 100.0, a - 30.0));
    for x in espalhados(bocas as usize + 1, -hl, hl) {
        let botao = d.peca("Botão", Mat::Painel);
        d.cilindro(botao, 1, [x, f - 8.0, a - 60.0], 11.0, 8.0, LADOS);
    }

    // Porta do forno com vidro e puxador em barra (30 mm na frente da porta).
    let porta_forno = d.peca("Porta do forno", Mat::Acabamento);
    d.caixa(
        porta_forno,
        (-hl + 30.0, hl - 30.0),
        (f, yc),
        (PE + 20.0, a - 110.0),
    );
    let vidro = d.peca("Vidro do forno", Mat::Vidro);
    d.caixa(
        vidro,
        (-hl + 70.0, hl - 70.0),
        (f - 2.0, f),
        (PE + 80.0, a - 150.0),
    );
    let meia = (l - 120.0).min(300.0) / 2.0;
    puxador_de_barra(
        d,
        "Puxador do forno",
        (-meia, meia),
        (a - 140.0, a - 126.0),
        hp,
        f,
        false,
    );

    let centros = bocas_do_fogao(r, bocas);
    for b in &centros {
        let g = lado_grelha(b.celula);
        queimador(d, b.cx, b.cy, a - 22.0, (g / 4.0).min(35.0), QUEIMADOR_ALT);
        grelha(d, b.cx, b.cy, g, a - 22.0, a);
    }
}

fn cooktop(d: &mut Desenho, r: &ObjetoParametrico, bocas: u8, inducao: bool) {
    let [l, p, a] = r.medida_mm;
    let (hl, hp) = (l / 2.0, p / 2.0);
    let (vz0, vz1) = vidro_do_cooktop(a, inducao);
    // Corpo embutido: menor que o vidro, de 0 até a parte de baixo dele.
    let corpo = d.peca("Corpo embutido", Mat::Acabamento);
    d.caixa(
        corpo,
        (-hl + 25.0, hl - 25.0),
        (-hp + 25.0, hp - 25.0),
        (0.0, vz0),
    );
    let vid = d.peca("Vidro", Mat::Vidro);
    d.caixa(vid, (-hl, hl), (-hp, hp), (vz0, vz1));

    let centros = bocas_do_cooktop(r, bocas);
    if inducao {
        // Faixa de toque fina (1 mm) sobre o vidro, na frente. Nada de botão no corpo embutido.
        let toque = d.peca("Faixa de toque", Mat::Painel);
        d.caixa(
            toque,
            (-hl + 20.0, hl - 20.0),
            (-hp + 10.0, -hp + FAIXA_FRENTE - 10.0),
            (a - 2.0, a - 1.0),
        );
        for b in &centros {
            let raio = zona_raio(b.celula);
            let zona = d.peca("Zona de indução", Mat::Painel);
            d.cilindro(zona, 2, [b.cx, b.cy, a - 2.0], raio, 2.0, LADOS);
        }
    } else {
        // Botões em cima do vidro, na faixa da frente: um por boca.
        for x in espalhados(bocas as usize, -hl + 25.0, hl - 25.0) {
            let botao = d.peca("Botão", Mat::Painel);
            d.cilindro(botao, 2, [x, -hp + 30.0, vz1], 10.0, 8.0, LADOS);
        }
        for b in &centros {
            let g = lado_grelha(b.celula);
            queimador(d, b.cx, b.cy, vz1, (g / 4.0).min(35.0), QUEIMADOR_ALT);
            grelha(d, b.cx, b.cy, g, vz1, a);
        }
    }
}

/// Raio da zona de indução: fixo (75 mm no máximo), encolhido para caber na célula da boca.
pub(crate) fn zona_raio(celula: (f64, f64)) -> f64 {
    (0.42 * celula.0.min(celula.1)).clamp(10.0, 75.0)
}

fn forno(d: &mut Desenho, r: &ObjetoParametrico) {
    let [l, p, a] = r.medida_mm;
    let (hl, hp) = (l / 2.0, p / 2.0);
    let f = -hp + RECUO_PUXADOR; // face da moldura da frente, 30 mm atrás da frente do puxador
    // Moldura da frente: maior que o corpo (passa da largura e da altura dele).
    let moldura = d.peca("Painel", Mat::Acabamento);
    d.caixa(moldura, (-hl, hl), (f, f + 12.0), (0.0, a));
    let corpo = d.peca("Corpo", Mat::Acabamento);
    d.caixa(
        corpo,
        (-hl + 25.0, hl - 25.0),
        (f + 12.0, hp),
        (20.0, a - 20.0),
    );
    // A porta sai 2 mm da moldura e entra nela: as faces não ficam no mesmo plano.
    let porta_forno = d.peca("Porta do forno", Mat::Acabamento);
    d.caixa(
        porta_forno,
        (-hl + 20.0, hl - 20.0),
        (f - 2.0, f + 10.0),
        (30.0, a - 90.0),
    );
    let vidro = d.peca("Vidro", Mat::Vidro);
    d.caixa(
        vidro,
        (-hl + 60.0, hl - 60.0),
        (f - 4.0, f - 2.0),
        (120.0, a - 150.0),
    );
    let meia = (l - 120.0).min(300.0) / 2.0;
    puxador_de_barra(
        d,
        "Puxador",
        (-meia, meia),
        (a - 105.0, a - 95.0),
        hp,
        f - 2.0,
        false,
    );
    // Visor com os dois botões na frente dele, cada um tocando o visor.
    let visor = d.peca("Painel de controle", Mat::Painel);
    d.caixa(
        visor,
        (-hl + 30.0, hl - 30.0),
        (f - 3.0, f),
        (a - 80.0, a - 20.0),
    );
    for x in [-hl + 80.0, hl - 80.0] {
        let botao = d.peca("Botão", Mat::Painel);
        d.cilindro(botao, 1, [x, f - 7.0, a - 50.0], 14.0, 4.0, LADOS);
    }
}

fn micro_ondas(d: &mut Desenho, r: &ObjetoParametrico) {
    let [l, p, a] = r.medida_mm;
    let (hl, hp) = (l / 2.0, p / 2.0);
    let f = -hp + RECUO_PUXADOR; // face da porta e do painel
    let corpo = d.peca("Corpo", Mat::Acabamento);
    d.caixa(corpo, (-hl, hl), (f + 8.0, hp), (0.0, a));
    let porta = d.peca("Porta", Mat::Acabamento);
    d.caixa(
        porta,
        (-hl + 8.0, hl - 110.0),
        (f, f + 8.0),
        (10.0, a - 10.0),
    );
    let vidro = d.peca("Vidro da porta", Mat::Vidro);
    d.caixa(
        vidro,
        (-hl + 40.0, hl - 150.0),
        (f - 2.0, f),
        (40.0, a - 40.0),
    );
    puxador_de_barra(
        d,
        "Puxador",
        (hl - 140.0, hl - 126.0),
        (a * 0.25, a * 0.75),
        hp,
        f,
        true,
    );
    let painel = d.peca("Painel de comando", Mat::Acabamento);
    d.caixa(painel, (hl - 100.0, hl - 8.0), (f, f + 8.0), (8.0, a - 8.0));
    let visor = d.peca("Visor", Mat::Painel);
    d.caixa(
        visor,
        (hl - 90.0, hl - 18.0),
        (f - 1.0, f),
        (a - 70.0, a - 30.0),
    );
    // Três botões de raio 9 mm, com 24 mm entre eixos, todos dentro do painel (o de baixo começa
    // 9 mm acima da borda dele) e encostados na frente dele.
    for i in 0..3 {
        let z = 22.0 + 24.0 * i as f64;
        let botao = d.peca("Botão", Mat::Painel);
        d.cilindro(botao, 1, [hl - 54.0, f - 4.0, z], 9.0, 4.0, LADOS);
    }
}

fn coifa(d: &mut Desenho, r: &ObjetoParametrico, ilha: bool) {
    let [l, p, a] = r.medida_mm;
    let (hl, hp) = (l / 2.0, p / 2.0);
    let h_saia = a * 0.25;
    if ilha {
        // Chaminé centrada: a saia é um tronco de pirâmide que cerca a chaminé por igual, e a
        // chaminé encolhe para caber no topo da saia.
        let saia = d.peca("Saia", Mat::Acabamento);
        d.tronco(
            saia,
            ((-hl, hl), (-hp, hp)),
            ((-(hl - 100.0), hl - 100.0), (-(hp - 100.0), hp - 100.0)),
            (0.0, h_saia),
        );
        let cw = 150.0_f64.min(hl - 100.0);
        let cd = 100.0_f64.min(hp - 100.0);
        let chamine = d.peca("Chaminé", Mat::Acabamento);
        d.caixa(chamine, (-cw, cw), (-cd, cd), (h_saia, a));
    } else {
        // Saia até a parede (a traseira fica em Y = hp), com a chaminé em cima do topo dela,
        // encostada atrás. A chaminé encolhe para caber no topo.
        let recuo = 60.0;
        let saia = d.peca("Saia", Mat::Acabamento);
        d.tronco(
            saia,
            ((-hl, hl), (-hp, hp)),
            ((-(hl - 80.0), hl - 80.0), (-hp + recuo, hp)),
            (0.0, h_saia),
        );
        let cw = 180.0_f64.min(hl - 80.0);
        let cd = 120.0_f64.min(p - recuo);
        let chamine = d.peca("Chaminé", Mat::Acabamento);
        d.caixa(chamine, (-cw, cw), (hp - cd, hp), (h_saia, a));
    }
}

fn lava_loucas(d: &mut Desenho, r: &ObjetoParametrico) {
    let [l, p, a] = r.medida_mm;
    let (hl, hp) = (l / 2.0, p / 2.0);
    let f = -hp + RECUO_PUXADOR; // face da porta e do painel de controle
    let yc = f + ESP_PORTA_FORNO; // frente do corpo, atrás da porta
    // Rodapé recuado: a parte de baixo fica 36 mm atrás da face da porta.
    let rodape = d.peca("Rodapé", Mat::Painel);
    d.caixa(
        rodape,
        (-hl + 10.0, hl - 10.0),
        (f + 36.0, hp - 20.0),
        (0.0, 100.0),
    );
    let corpo = d.peca("Corpo", Mat::Acabamento);
    d.caixa(corpo, (-hl, hl), (yc, hp), (100.0, a));
    let porta = d.peca("Porta", Mat::Acabamento);
    d.caixa(porta, (-hl + 2.0, hl - 2.0), (f, yc), (102.0, a - 70.0));
    // O painel de controle vai da face da porta até o corpo: sem vão por trás.
    let painel = d.peca("Painel de controle", Mat::Painel);
    d.caixa(painel, (-hl + 2.0, hl - 2.0), (f, yc), (a - 70.0, a - 2.0));
    let meia = (l - 100.0).min(500.0) / 2.0;
    puxador_de_barra(
        d,
        "Puxador",
        (-meia, meia),
        (a - 160.0, a - 145.0),
        hp,
        f,
        false,
    );
}

/// Lado da porta redonda da lavadora e da secadora, em mm: 36% da largura, sem passar da altura do
/// corpo (a porta fica entre o painel de cima e os pés).
fn raio_da_porta(l: f64, a: f64) -> f64 {
    (0.36 * l).min((a - 90.0 - PE) / 2.0 - 10.0).max(60.0)
}

/// Lavadora e secadora de carga frontal: corpo com pés, painel de comando no alto (a gaveta de sabão
/// sai dele 6 mm) e porta redonda. A lavadora tem vidro na porta e gaveta de sabão; a secadora, a
/// porta cega.
fn frontal(d: &mut Desenho, r: &ObjetoParametrico, lavadora: bool) {
    let [l, p, a] = r.medida_mm;
    let (hl, hp) = (l / 2.0, p / 2.0);
    let yc = -hp + 60.0; // frente do corpo: a porta e o painel ficam à frente dele
    let corpo = d.peca("Corpo", Mat::Acabamento);
    d.caixa(corpo, (-hl, hl), (yc, hp), (PE, a));
    pes(d, l, p);
    // O painel de comando avança sobre a porta. Na lavadora ele fica 6 mm atrás da frente, e a gaveta
    // de sabão sai dele até a frente do conjunto; na secadora ele é a frente do conjunto.
    let frente_do_painel = if lavadora { -hp + 6.0 } else { -hp };
    let painel = d.peca("Painel de comando", Mat::Acabamento);
    d.caixa(painel, (-hl, hl), (frente_do_painel, yc), (a - 90.0, a));
    if lavadora {
        let gaveta = d.peca("Gaveta de sabão", Mat::Painel);
        d.caixa(
            gaveta,
            (-hl + 40.0, -hl + 200.0),
            (-hp, -hp + 46.0),
            (a - 75.0, a - 25.0),
        );
        // Dois botões no painel, do lado direito (saem 5 mm da face do painel).
        for x in [hl - 110.0, hl - 60.0] {
            let botao = d.peca("Botão", Mat::Painel);
            d.cilindro(botao, 1, [x, -hp + 1.0, a - 45.0], 12.0, 5.0, LADOS);
        }
    }
    // Porta redonda: anel de 30 mm e, na frente dele, o vidro (lavadora) ou a tampa cega (secadora).
    let zc = (PE + (a - 90.0)) / 2.0;
    let raio = raio_da_porta(l, a);
    let porta = d.peca("Porta", Mat::Acabamento);
    d.cilindro(porta, 1, [0.0, -hp + 30.0, zc], raio, 30.0, LADOS);
    if lavadora {
        let vidro = d.peca("Vidro da porta", Mat::Vidro);
        d.cilindro(vidro, 1, [0.0, -hp + 22.0, zc], raio - 30.0, 8.0, LADOS);
    } else {
        let tampa = d.peca("Tampa da porta", Mat::Acabamento);
        d.cilindro(tampa, 1, [0.0, -hp + 22.0, zc], raio - 30.0, 8.0, LADOS);
    }
}

fn lavadora_frontal(d: &mut Desenho, r: &ObjetoParametrico) {
    frontal(d, r, true);
}

fn secadora(d: &mut Desenho, r: &ObjetoParametrico) {
    frontal(d, r, false);
}

/// Lavadora de tampa: corpo com pés, tampa de vidro (a tampa fica 20 mm abaixo do topo) e painel de
/// comando atrás dela, em peça escura. A tampa tem 2 mm a menos de cada lado e para 30 mm antes do
/// painel.
fn lavadora_superior(d: &mut Desenho, r: &ObjetoParametrico) {
    let [l, p, a] = r.medida_mm;
    let (hl, hp) = (l / 2.0, p / 2.0);
    let topo_corpo = a - 50.0;
    let corpo = d.peca("Corpo", Mat::Acabamento);
    d.caixa(corpo, (-hl, hl), (-hp, hp), (PE, topo_corpo));
    pes(d, l, p);
    let tampa = d.peca("Tampa", Mat::Acabamento);
    d.caixa(
        tampa,
        (-hl + 2.0, hl - 2.0),
        (-hp + 8.0, hp - 30.0),
        (topo_corpo, a - 20.0),
    );
    // Janela redonda na tampa: 2 mm acima dela, sem passar do topo da lavadora.
    let raio = ((p - 38.0) / 2.0 - 40.0).min(hl - 60.0).max(60.0);
    let janela = d.peca("Vidro da tampa", Mat::Vidro);
    d.cilindro(janela, 2, [0.0, -11.0, a - 20.0], raio, 2.0, LADOS);
    let painel = d.peca("Painel de comando", Mat::Painel);
    d.caixa(
        painel,
        (-hl + 2.0, hl - 2.0),
        (hp - 30.0, hp),
        (topo_corpo, a),
    );
}

/// Tanque de lavanderia: cuba funda de paredes de 40 mm e fundo de 40 mm, com rampa de esfregar e
/// ralo. Com coluna, a cuba fica no alto (até 300 mm) sobre a coluna; sem coluna, assenta no fundo
/// (a base do tipo é 500 mm).
fn tanque(d: &mut Desenho, r: &ObjetoParametrico, com_coluna: bool) {
    let [l, p, a] = r.medida_mm;
    let (hl, hp) = (l / 2.0, p / 2.0);
    let altura_da_cuba = if com_coluna { (0.36 * a).min(300.0) } else { a };
    let base = a - altura_da_cuba;
    let parede = 40.0;
    let fundo_alto = base + 40.0;
    if com_coluna {
        // A coluna afina para baixo: 80 mm de meia largura no piso e 110 na cuba (I, segunda rodada).
        let coluna = d.peca("Coluna", Mat::Acabamento);
        d.tronco(
            coluna,
            ((-80.0, 80.0), (-80.0, 80.0)),
            ((-110.0, 110.0), (-110.0, 110.0)),
            (0.0, base),
        );
    }
    // As paredes da cuba com cantos internos arredondados (raio 30; por fora, 70), como as outras cubas.
    let externo = retangulo_arredondado(hl, hp, 70.0, SEG_CANTO);
    let interno = retangulo_arredondado(hl - parede, hp - parede, 30.0, SEG_CANTO);
    // O fundo é o bloco de fora até a altura do fundo; as paredes sobem dali até a borda. Assim as faces
    // de fora não se sobrepõem às de dentro, e a cuba é oca acima do fundo.
    let fundo = d.peca("Fundo da cuba", Mat::Acabamento);
    d.prisma(fundo, &externo, (base, fundo_alto));
    let paredes = d.peca("Parede da cuba", Mat::Acabamento);
    d.anel(paredes, &externo, &interno, (fundo_alto, a));
    // Rampa de esfregar: uma cunha que sai da frente da cuba, alta ali, e desce até o piso no meio
    // dela, em direção ao ralo (a água corre para o ralo). A face da frente fica 5 mm atrás da parede,
    // para não ficar no mesmo plano dela.
    let rampa = d.peca("Rampa de esfregar", Mat::Acabamento);
    let y_frente = -hp + parede + 5.0;
    let y_fim = -hp + parede + 0.35 * p;
    let z_alto = fundo_alto + 0.45 * (a - fundo_alto);
    d.prisma_x(
        rampa,
        (-hl + 60.0, hl - 60.0),
        &[
            (y_frente, fundo_alto),
            (y_fim, fundo_alto),
            (y_frente, z_alto),
        ],
    );
    // Ralo no fundo, atrás da rampa (que vai até o meio da cuba).
    let ralo = d.peca("Ralo", Mat::Inox);
    d.cilindro(ralo, 2, [0.0, hp - 70.0, fundo_alto], 20.0, 6.0, LADOS);
}

/// Televisor. Com pé: painel preto de 60 mm no alto, com a tela na frente dele, sobre uma base em dois
/// pés (cada um, uma placa de 20 mm e uma coluna até o painel). Na parede: painel de 60 mm (pelo
/// menos 3 mm de moldura) com a tela na frente.
fn televisor(d: &mut Desenho, r: &ObjetoParametrico, com_pe: bool) {
    let [l, p, a] = r.medida_mm;
    let (hl, hp) = (l / 2.0, p / 2.0);
    if com_pe {
        let altura_do_pe = (a * 0.26).min(200.0);
        // Painel de 60 mm de fundo (menos, se a televisão for rasa); a tela fica 3 mm na frente dele.
        let fundo = (p * 0.5).min(60.0);
        let painel = d.peca("Painel", Mat::Acabamento);
        d.caixa(painel, (-hl, hl), (hp - fundo, hp), (altura_do_pe, a));
        let tela = d.peca("Tela", Mat::Vidro);
        d.caixa(
            tela,
            (-hl + 8.0, hl - 8.0),
            (hp - fundo - 3.0, hp - fundo),
            (altura_do_pe + 8.0, a - 8.0),
        );
        // Os pés ficam a 60% da meia largura, e a placa de cada um tem no máximo 260 mm (menos, se a
        // televisão for estreita), para não se encostarem.
        let meia_placa = 130.0_f64.min(hl * 0.4);
        for sinal in [-1.0, 1.0] {
            let xc = sinal * hl * 0.6;
            let base_do_pe = d.peca("Pé", Mat::Acabamento);
            d.caixa(
                base_do_pe,
                (xc - meia_placa, xc + meia_placa),
                (-hp, hp),
                (0.0, 20.0),
            );
            let coluna = d.peca("Coluna do pé", Mat::Acabamento);
            d.caixa(
                coluna,
                (xc - 30.0, xc + 30.0),
                (hp - 0.8 * fundo, hp - 0.15 * fundo),
                (20.0, altura_do_pe),
            );
        }
    } else {
        let painel = d.peca("Painel", Mat::Acabamento);
        d.caixa(painel, (-hl, hl), (-hp + 3.0, hp), (0.0, a));
        let tela = d.peca("Tela", Mat::Vidro);
        d.caixa(
            tela,
            (-hl + 8.0, hl - 8.0),
            (-hp, -hp + 3.0),
            (8.0, a - 8.0),
        );
    }
}

/// Ar-condicionado de parede: corpo com a frente levemente curva (perfil extrudado em X), uma aleta
/// na parte de baixo da frente e um visor pequeno do lado direito.
fn ar_condicionado(d: &mut Desenho, r: &ObjetoParametrico) {
    let [l, p, a] = r.medida_mm;
    let (hl, hp) = (l / 2.0, p / 2.0);
    let recuo = 25.0;
    // A frente: a face de −Y, mais avançada no meio da altura e recuada 25 mm em cima e embaixo.
    let frente = |z: f64| -hp + recuo * (2.0 * z / a - 1.0).powi(2);
    let perfil = [
        (hp, 0.0),
        (frente(0.0), 0.0),
        (frente(a / 4.0), a / 4.0),
        (frente(a / 2.0), a / 2.0),
        (frente(3.0 * a / 4.0), 3.0 * a / 4.0),
        (frente(a), a),
        (hp, a),
    ];
    let corpo = d.peca("Corpo", Mat::Acabamento);
    d.prisma_x(corpo, (-hl, hl), &perfil);
    let aleta = d.peca("Aleta", Mat::Painel);
    d.caixa(
        aleta,
        (-hl + 40.0, hl - 40.0),
        (-hp + 8.0, -hp + 60.0),
        (12.0, 24.0),
    );
    let visor = d.peca("Visor", Mat::Painel);
    d.caixa(
        visor,
        (hl - 130.0, hl - 90.0),
        (-hp + 4.0, -hp + 20.0),
        (a - 60.0, a - 50.0),
    );
}
