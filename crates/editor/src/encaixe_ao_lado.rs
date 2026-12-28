//! Encostar um móvel ao lado de outro, no mesmo ambiente (contrato W3). Função **pura**, sem
//! `Projeto`: quem chama põe as paredes, as aberturas e os móveis do ambiente em números, e aqui se
//! acha o encosto de cada lado de cada vizinho, com a posição nova, a parede e os avisos. A sessão
//! ([`crate::Sessao`]) só junta os dados e grava o resultado.
//!
//! # Posição
//!
//! A rotação do móvel é a do vizinho. No sistema do vizinho, o fundo do móvel vai ao fundo dele, e
//! a borda encosta na do vizinho com a folga dos dois arremates na junção. A altura (Z) do móvel
//! não muda: a altura do piso é a mesma.
//!
//! # Avisos e livre
//!
//! Um encosto é `livre` quando não passa do fim da parede em que o vizinho está, não atravessa
//! outra parede e não fica sobre outro móvel. Porta e janela só avisam. Os avisos saem nesta
//! ordem: o fim da parede, a parede atravessada, os móveis em cima (por número), as portas e janelas.
//!
//! # Limites conhecidos
//!
//! O arremate do lado de fora conta contra paredes (fim e atravessa), não contra outro móvel.
//!
//! - a parede cadastrada só no cômodo vizinho não entra na conta: atravessá-la não avisa;
//! - ambiente sem parede própria usa as paredes do projeto inteiro, inclusive as de outro pavimento;
//! - parede a demolir não conta em "atravessa", mas o canto dela ainda limita o fim da parede, como
//!   em "Encaixar no canto";
//! - na quina para fora com a parede medida pelo eixo do centro, o aviso pode dizer "passa" pela
//!   meia espessura (75 mm numa parede de 150) para um móvel rente à face.

use modelo::{Abertura, Fase, Id, Movel, Parede, Transformacao};

use crate::encaixe::{
    CaixaDoMovel, CantoDeParede, Eixo, TOLERANCIA_DE_AVISO_MM, TrechoDoMovel, Vizinhanca,
    arredondado, avisos_das_aberturas, cantos_de_parede, distancia, eixo, limite_de_perpendicular,
    produto,
};

/// Um móvel do ambiente que ocupa lugar. `candidato` = tem um trecho só, está de pé, e dá para
/// encostar nele. Os que não são candidatos (L, U, móvel livre) só contam como obstáculo.
#[derive(Clone, Debug, PartialEq)]
pub struct OutroMovel {
    pub movel: Id<Movel>,
    pub numero: u32,
    pub rotulo: String,
    pub caixa: CaixaDoMovel,
    pub posicao: Transformacao,
    pub encostado_em: Option<Id<Parede>>,
    pub candidato: bool,
}

/// O lado do vizinho, visto de frente: `Esquerda` é o `xmin` dele; `Direita`, o `xmax`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LadoDoVizinho {
    Esquerda,
    Direita,
}

/// Um encosto possível: o móvel do lado de um vizinho, com a posição, a parede e os avisos.
#[derive(Clone, Debug, PartialEq)]
pub struct Encosto {
    pub vizinho: Id<Movel>,
    pub rotulo: String,
    pub lado: LadoDoVizinho,
    pub posicao: Transformacao,
    /// A parede em que o vizinho está encostado (com a profundidade dele perpendicular a ela). É
    /// esse valor que a gravação põe em `encostado_em`, inclusive o vazio.
    pub parede: Option<Id<Parede>>,
    pub livre: bool,
    /// Do centro atual do móvel ao centro do vizinho, em planta, em mm.
    pub distancia_ao_vizinho: f64,
    /// Do centro atual do móvel ao centro dele na posição nova, em planta, em mm.
    pub distancia: f64,
    pub avisos: Vec<String>,
}

/// O móvel que vai encostar.
pub struct MovelQueEncosta<'a> {
    pub caixa: &'a CaixaDoMovel,
    pub posicao: &'a Transformacao,
}

/// Os encostos do móvel, dois por candidato, na ordem fixa: número do vizinho (empate: o id), e
/// depois `Esquerda` e `Direita`. Vazio se não há candidato. Os móveis de `outros` que não são
/// candidatos entram só como obstáculo.
pub fn encostos_ao_lado(
    paredes: &[(Id<Parede>, &Parede)],
    aberturas: &[&Abertura],
    outros: &[OutroMovel],
    movel: &MovelQueEncosta,
) -> Vec<Encosto> {
    let mut candidatos: Vec<&OutroMovel> = outros.iter().filter(|o| o.candidato).collect();
    candidatos.sort_by_key(|o| (o.numero, o.movel));
    if candidatos.is_empty() {
        return Vec::new();
    }
    let eixos: Vec<Option<Eixo>> = paredes.iter().map(|(_, p)| eixo(p)).collect();
    let cantos: Vec<CantoDeParede> = cantos_de_parede(paredes);
    let v = Vizinhanca {
        paredes,
        eixos: &eixos,
        cantos: &cantos,
        aberturas,
    };
    let centro_atual = centro_no_mundo(movel.caixa, movel.posicao);
    let mut saida = Vec::new();
    for viz in candidatos {
        let parede = parede_do_vizinho(viz, paredes);
        let distancia_ao_vizinho =
            distancia(centro_atual, centro_no_mundo(&viz.caixa, &viz.posicao));
        let fundo = fundo_no_mundo(&viz.posicao);
        let frente = [-fundo[0], -fundo[1]];
        for lado in [LadoDoVizinho::Esquerda, LadoDoVizinho::Direita] {
            let posicao = posicao_ao_lado(viz, movel, lado);
            // O arremate do lado de fora (oposto à junção) faz parte do que o móvel ocupa.
            let x_fora = faixa_de_x_com_arremate_de_fora(movel.caixa, lado);
            let fim =
                parede.and_then(|p| passa_do_fim(&v, p, frente, x_fora, movel.caixa.y, &posicao));
            let (total_do_fim, paredes_do_canto) = match fim {
                Some((total, do_canto)) => (Some(total), do_canto),
                None => (None, Vec::new()),
            };
            // Não contam: a parede em que o vizinho está, e a do canto que já deu "passa N".
            let excluidas: Vec<Id<Parede>> = viz
                .encostado_em
                .into_iter()
                .chain(paredes_do_canto)
                .collect();
            let base = posicao.translacao[2] + movel.caixa.z.0;
            let atravessa = atravessa_parede(&v, x_fora, movel.caixa.y, &posicao, base, &excluidas);
            let mut sobre: Vec<&OutroMovel> = outros
                .iter()
                .filter(|o| o.movel != viz.movel && invade(movel.caixa, &posicao, o))
                .collect();
            sobre.sort_by_key(|o| (o.numero, o.movel));
            let mut avisos = Vec::new();
            if let Some(total) = total_do_fim {
                avisos.push(format!("passa {} mm do fim da parede", arredondado(total)));
            }
            if atravessa {
                avisos.push("atravessa uma parede".to_string());
            }
            avisos.extend(sobre.iter().map(|o| format!("fica sobre {}", o.rotulo)));
            let encostes: Vec<(&TrechoDoMovel, f64, Id<Parede>)> = match parede {
                Some(p) => movel.caixa.trechos.iter().map(|t| (t, 0.0, p)).collect(),
                None => Vec::new(),
            };
            avisos.extend(avisos_das_aberturas(&v, movel.caixa, &encostes, &posicao));
            let distancia_nova = distancia(centro_atual, centro_no_mundo(movel.caixa, &posicao));
            saida.push(Encosto {
                vizinho: viz.movel,
                rotulo: viz.rotulo.clone(),
                lado,
                posicao,
                parede,
                livre: total_do_fim.is_none() && !atravessa && sobre.is_empty(),
                distancia_ao_vizinho,
                distancia: distancia_nova,
                avisos,
            });
        }
    }
    saida
}

/// O encosto que "Encostar no móvel ao lado" usa, pela menor chave: (1) vizinho com algum lado livre
/// antes de vizinho sem nenhum; (2) só se o móvel ainda não está numa parede, vizinho com `parede`
/// antes de vizinho sem; (3) a distância ao vizinho, em nm inteiros; (4) a ordem da lista (número e
/// id). No vizinho escolhido, o lado livre; com os dois livres ou nenhum, a menor `distancia`, e
/// empate vai para `Esquerda`.
pub fn preferido(encostos: &[Encosto], movel_ja_na_parede: bool) -> Option<&Encosto> {
    // Os encostos de cada vizinho, pela ordem da lista (cada vizinho aparece uma vez por lado).
    let mut ids: Vec<Id<Movel>> = Vec::new();
    let mut grupos: Vec<Vec<usize>> = Vec::new();
    for (i, e) in encostos.iter().enumerate() {
        match ids.iter().position(|id| *id == e.vizinho) {
            Some(g) => grupos[g].push(i),
            None => {
                ids.push(e.vizinho);
                grupos.push(vec![i]);
            }
        }
    }
    let mut melhor: Option<((u8, u8, i64, usize), usize)> = None;
    for (g, idx) in grupos.iter().enumerate() {
        let primeiro = &encostos[idx[0]];
        let k1 = u8::from(!idx.iter().any(|&i| encostos[i].livre));
        let k2 = if movel_ja_na_parede {
            0
        } else {
            u8::from(primeiro.parede.is_none())
        };
        let k3 = nm(primeiro.distancia_ao_vizinho);
        let chave = (k1, k2, k3, idx[0]);
        if melhor.is_none_or(|(c, _)| chave < c) {
            melhor = Some((chave, g));
        }
    }
    let (_, g) = melhor?;
    let idx = &grupos[g];
    let livres: Vec<usize> = idx.iter().copied().filter(|&i| encostos[i].livre).collect();
    if let [unico] = livres.as_slice() {
        return Some(&encostos[*unico]);
    }
    idx.iter()
        .copied()
        .min_by_key(|&i| (nm(encostos[i].distancia), i))
        .map(|i| &encostos[i])
}

/// Milímetros como nanômetros inteiros, para comparar distâncias sem ruído de ponto flutuante.
fn nm(mm: f64) -> i64 {
    (mm * 1e6).round() as i64
}

/// O centro da caixa do móvel em planta, no mundo, com a posição dada.
fn centro_no_mundo(caixa: &CaixaDoMovel, posicao: &Transformacao) -> [f64; 2] {
    let p = posicao.aplicar([
        (caixa.x.0 + caixa.x.1) / 2.0,
        (caixa.y.0 + caixa.y.1) / 2.0,
        0.0,
    ]);
    [p[0], p[1]]
}

/// A direção do fundo do móvel no mundo: o Y dele, da frente para o fundo.
fn fundo_no_mundo(posicao: &Transformacao) -> [f64; 2] {
    [posicao.rotacao[0][1], posicao.rotacao[1][1]]
}

/// A posição nova do móvel ao lado do vizinho. A rotação é a dele; a translação sai do sistema do
/// vizinho, com as folgas dos arremates na junção e o fundo alinhado; o Z é o do móvel.
fn posicao_ao_lado(
    viz: &OutroMovel,
    movel: &MovelQueEncosta,
    lado: LadoDoVizinho,
) -> Transformacao {
    let vc = &viz.caixa;
    let mc = movel.caixa;
    let x = match lado {
        LadoDoVizinho::Direita => vc.x.1 + vc.folga_lateral.1 + mc.folga_lateral.0 - mc.x.0,
        LadoDoVizinho::Esquerda => vc.x.0 - vc.folga_lateral.0 - mc.folga_lateral.1 - mc.x.1,
    };
    let y = vc.y.1 - mc.y.1;
    let t = viz.posicao.aplicar([x, y, 0.0]);
    Transformacao {
        translacao: [t[0], t[1], movel.posicao.translacao[2]],
        rotacao: viz.posicao.rotacao,
    }
}

/// A parede do vizinho: a em que ele está encostado, se está na lista e se a profundidade dele é
/// perpendicular a ela (a tolerância é a de `limite_de_perpendicular`). Senão, `None`.
fn parede_do_vizinho(viz: &OutroMovel, paredes: &[(Id<Parede>, &Parede)]) -> Option<Id<Parede>> {
    let id = viz.encostado_em?;
    let (_, parede) = paredes.iter().find(|(pid, _)| *pid == id)?;
    let e = eixo(parede)?;
    let fundo = fundo_no_mundo(&viz.posicao);
    (produto(fundo, e.d).abs() <= limite_de_perpendicular()).then_some(id)
}

/// A faixa de X, em planta, que o móvel ocupa com o arremate do lado de fora (o que fica do lado
/// oposto à junção). À Direita é `xmax + folga`; à Esquerda, `xmin − folga`.
fn faixa_de_x_com_arremate_de_fora(caixa: &CaixaDoMovel, lado: LadoDoVizinho) -> (f64, f64) {
    match lado {
        LadoDoVizinho::Direita => (caixa.x.0, caixa.x.1 + caixa.folga_lateral.1),
        LadoDoVizinho::Esquerda => (caixa.x.0 - caixa.folga_lateral.0, caixa.x.1),
    }
}

/// Quanto o móvel passa do fim da parede, em mm (a soma dos dois lados que passam), e as paredes
/// dos cantos que deram esse aviso (a outra parede de cada canto, que não conta de novo), ou `None`
/// se ele cabe. O intervalo útil começa em `[0, comprimento]` ao longo do eixo. Cada canto da
/// parede com a normal para dentro do lado em que o vizinho está (`n · frente > 0`) troca a ponta
/// dele: com `u` na direção do eixo, a do início; senão, a do fim. O móvel passa quando a faixa
/// dele sai do intervalo em mais de `TOLERANCIA_DE_AVISO_MM`.
fn passa_do_fim(
    v: &Vizinhanca,
    parede: Id<Parede>,
    frente: [f64; 2],
    x: (f64, f64),
    y: (f64, f64),
    posicao: &Transformacao,
) -> Option<(f64, Vec<Id<Parede>>)> {
    let indice = v.paredes.iter().position(|(id, _)| *id == parede)?;
    let e = v.eixos[indice].as_ref()?;
    let (mut inicio, mut fim) = (0.0, e.comprimento);
    let (mut do_canto_do_inicio, mut do_canto_do_fim) = (None, None);
    for canto in v.cantos {
        let Some(lado) = canto.lados.iter().find(|l| l.parede == parede) else {
            continue;
        };
        if produto(lado.n, frente) <= 0.0 {
            continue;
        }
        let outra = canto
            .lados
            .iter()
            .find(|l| l.parede != parede)
            .map(|l| l.parede);
        let s = produto(
            [canto.ponto[0] - e.inicio[0], canto.ponto[1] - e.inicio[1]],
            e.d,
        );
        if produto(lado.u, e.d) > 0.0 {
            inicio = s;
            do_canto_do_inicio = outra;
        } else {
            fim = s;
            do_canto_do_fim = outra;
        }
    }
    let (faixa_inicio, faixa_fim) = faixa_no_eixo(e, x, y, posicao);
    let passa_no_inicio = (inicio - faixa_inicio).max(0.0);
    let passa_no_fim = (faixa_fim - fim).max(0.0);
    if passa_no_inicio <= TOLERANCIA_DE_AVISO_MM && passa_no_fim <= TOLERANCIA_DE_AVISO_MM {
        return None;
    }
    let mut do_canto = Vec::new();
    if passa_no_inicio > TOLERANCIA_DE_AVISO_MM {
        do_canto.extend(do_canto_do_inicio);
    }
    if passa_no_fim > TOLERANCIA_DE_AVISO_MM {
        do_canto.extend(do_canto_do_fim);
    }
    Some((passa_no_inicio + passa_no_fim, do_canto))
}

/// A faixa que o retângulo `(x, y)` do móvel ocupa ao longo do eixo da parede, pelos cantos dele
/// levados pela posição dada.
fn faixa_no_eixo(e: &Eixo, x: (f64, f64), y: (f64, f64), posicao: &Transformacao) -> (f64, f64) {
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for px in [x.0, x.1] {
        for py in [y.0, y.1] {
            let w = posicao.aplicar([px, py, 0.0]);
            let s = produto([w[0] - e.inicio[0], w[1] - e.inicio[1]], e.d);
            lo = lo.min(s);
            hi = hi.max(s);
        }
    }
    (lo, hi)
}

/// Se o móvel atravessa alguma parede da lista: o retângulo dele, em planta, cruza a de uma parede
/// (do início ao fim do eixo, entre as duas faces), e a parede chega acima da base do móvel. Não
/// contam as paredes em `excluidas`, as demolidas, e as que terminam abaixo da base (com a
/// tolerância de aviso). Usada pelo encosto ao lado e pelo encaixe no canto (cada trecho, com os
/// próprios `x` e `y`).
pub(crate) fn atravessa_parede(
    v: &Vizinhanca,
    x: (f64, f64),
    y: (f64, f64),
    posicao: &Transformacao,
    base: f64,
    excluidas: &[Id<Parede>],
) -> bool {
    let do_movel = cantos_no_mundo(x, y, posicao);
    v.paredes.iter().enumerate().any(|(i, (id, p))| {
        if excluidas.contains(id)
            || matches!(p.fase, Fase::Demolir)
            || p.altura <= base + TOLERANCIA_DE_AVISO_MM
        {
            return false;
        }
        let Some(e) = v.eixos[i].as_ref() else {
            return false;
        };
        let canto = |ao_longo: [f64; 2], face: f64| {
            [ao_longo[0] + e.n[0] * face, ao_longo[1] + e.n[1] * face]
        };
        let parede_no_mundo = [
            canto(e.inicio, e.faces[0]),
            canto(e.fim, e.faces[0]),
            canto(e.fim, e.faces[1]),
            canto(e.inicio, e.faces[1]),
        ];
        sobrepoe_em_planta(&do_movel, &parede_no_mundo)
    })
}

/// O móvel em cima de `outro`: alturas que se cruzam (mais que a tolerância) e, em planta, cada
/// trecho do outro sobreposto à caixa do móvel nos quatro eixos dos dois retângulos.
fn invade(caixa: &CaixaDoMovel, posicao: &Transformacao, outro: &OutroMovel) -> bool {
    let alto_do_movel = faixa_de_altura(caixa, posicao);
    let alto_do_outro = faixa_de_altura(&outro.caixa, &outro.posicao);
    if alto_do_movel.1.min(alto_do_outro.1) - alto_do_movel.0.max(alto_do_outro.0)
        <= TOLERANCIA_DE_AVISO_MM
    {
        return false;
    }
    let do_movel = cantos_no_mundo(caixa.x, caixa.y, posicao);
    outro.caixa.trechos.iter().any(|t| {
        let do_trecho = cantos_no_mundo(t.x, t.y, &outro.posicao);
        sobrepoe_em_planta(&do_movel, &do_trecho)
    })
}

/// A faixa de altura da caixa com a posição: a base e o topo, no mundo.
fn faixa_de_altura(caixa: &CaixaDoMovel, posicao: &Transformacao) -> (f64, f64) {
    (
        posicao.translacao[2] + caixa.z.0,
        posicao.translacao[2] + caixa.z.1,
    )
}

/// Os quatro cantos de um retângulo `(x, y)` do sistema do móvel, no mundo, em ordem de contorno.
fn cantos_no_mundo(x: (f64, f64), y: (f64, f64), posicao: &Transformacao) -> [[f64; 2]; 4] {
    [(x.0, y.0), (x.1, y.0), (x.1, y.1), (x.0, y.1)].map(|(px, py)| {
        let p = posicao.aplicar([px, py, 0.0]);
        [p[0], p[1]]
    })
}

/// Se dois retângulos em planta se sobrepõem, mais que a tolerância, nos quatro eixos (os dos dois
/// retângulos): um eixo que separa é o bastante para não se sobrepor.
fn sobrepoe_em_planta(a: &[[f64; 2]; 4], b: &[[f64; 2]; 4]) -> bool {
    let eixos = [
        direcao(a[0], a[1]),
        direcao(a[1], a[2]),
        direcao(b[0], b[1]),
        direcao(b[1], b[2]),
    ];
    eixos.iter().all(|&e| {
        let (alo, ahi) = projecao(a, e);
        let (blo, bhi) = projecao(b, e);
        ahi.min(bhi) - alo.max(blo) > TOLERANCIA_DE_AVISO_MM
    })
}

/// A direção unitária de `p` para `q` (a da aresta do retângulo).
fn direcao(p: [f64; 2], q: [f64; 2]) -> [f64; 2] {
    let d = [q[0] - p[0], q[1] - p[1]];
    let c = (d[0] * d[0] + d[1] * d[1]).sqrt();
    if c <= 1e-9 {
        return [1.0, 0.0];
    }
    [d[0] / c, d[1] / c]
}

/// O intervalo que os cantos ocupam ao longo de uma direção unitária.
fn projecao(cantos: &[[f64; 2]; 4], eixo: [f64; 2]) -> (f64, f64) {
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for c in cantos {
        let s = produto(*c, eixo);
        lo = lo.min(s);
        hi = hi.max(s);
    }
    (lo, hi)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn nm_arredonda_para_inteiro_em_nanometros() {
        assert_eq!(nm(1.5), 1_500_000);
        assert_eq!(nm(0.0000004), 0);
    }

    #[test]
    fn direcao_degenerada_vira_eixo_x() {
        assert_eq!(direcao([3.0, 3.0], [3.0, 3.0]), [1.0, 0.0]);
    }

    fn trecho(letra: &str, x: (f64, f64), y: (f64, f64), para: bool) -> TrechoDoMovel {
        TrechoDoMovel {
            letra: letra.into(),
            x,
            y,
            para_no_canto: para,
        }
    }

    fn caixa_de(trechos: Vec<TrechoDoMovel>, x: (f64, f64), y: (f64, f64)) -> CaixaDoMovel {
        CaixaDoMovel {
            x,
            y,
            trechos,
            virada_do_l: None,
            z: (0.0, 720.0),
            folga_lateral: (0.0, 0.0),
        }
    }

    /// Um móvel no vão vazio de um L: o retângulo cabe dentro da parte interna do L, sem tocar nos
    /// trechos. A conta é por trecho, então não há "fica sobre" (a união do L cobriria o vão).
    #[test]
    fn movel_no_vao_vazio_de_um_l_nao_fica_sobre_ele() {
        let l = OutroMovel {
            movel: Id::novo(),
            numero: 2,
            rotulo: "Balcão em L (A-02)".into(),
            caixa: caixa_de(
                vec![
                    trecho("A", (0.0, 1500.0), (0.0, 560.0), false),
                    trecho("B", (940.0, 1500.0), (560.0, 1560.0), true),
                ],
                (0.0, 1500.0),
                (0.0, 1560.0),
            ),
            posicao: Transformacao::identidade(),
            encostado_em: None,
            candidato: false,
        };
        // O vizinho acaba em x 100 e o fundo em y 1400: o lado direito vai a x 100..900, y 840..1400.
        let vizinho = OutroMovel {
            movel: Id::novo(),
            numero: 1,
            rotulo: "Balcão (A-01)".into(),
            caixa: caixa_de(
                vec![trecho("A", (0.0, 800.0), (0.0, 560.0), false)],
                (0.0, 800.0),
                (0.0, 560.0),
            ),
            posicao: Transformacao::translacao(-700.0, 840.0, 0.0),
            encostado_em: None,
            candidato: true,
        };
        let movel_caixa = caixa_de(
            vec![trecho("A", (0.0, 800.0), (0.0, 560.0), false)],
            (0.0, 800.0),
            (0.0, 560.0),
        );
        let posicao = Transformacao::identidade();
        let movel = MovelQueEncosta {
            caixa: &movel_caixa,
            posicao: &posicao,
        };
        let lista = encostos_ao_lado(&[], &[], &[vizinho, l], &movel);
        let direita = lista
            .iter()
            .find(|e| e.lado == LadoDoVizinho::Direita)
            .expect("o lado direito do vizinho");
        assert!(direita.livre, "{:?}", direita.avisos);
        assert!(direita.avisos.is_empty(), "{:?}", direita.avisos);
    }
}
