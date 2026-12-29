//! Conteúdo de marcenaria: ficha de peça (D8, M7a). Uma peça com furos, rasgos, rebaixos e recortes,
//! cotada a partir de um canto só, para a oficina furar e conferir. Sai a face principal sempre; a
//! face oposta e cada borda só quando têm usinagem válida. Cada tipo de usinagem tem uma letra, a
//! mesma na ficha inteira, e a legenda diz o que cada letra é.
//!
//! Unidades: o documento é em mm do modelo. "mm de papel" é o valor do desenho dividido pela escala
//! (`esc`), e cada conta de papel volta para o documento multiplicando por `esc`.

use std::collections::{BTreeMap, BTreeSet};

use modelo::{
    Chapa, Entidade2D, Face, Forma2D, Id, IdQualquer, LigacaoObjeto, Medida, Movel, NomeTabela,
    Projeto, ReferenciaObjeto, Texto, Usinagem, Uuid, Vetor3D, medida_exata, nome_da_peca_no_movel,
    numero_da_peca, peca_numerada,
};

use super::super::avaliador::{Avaliador, Ponto3};
use super::super::construtor::{Construtor, camadas};
use super::super::cotagem::{Classe, Extremo, Referencia, Sentido};
use super::super::geo::{P, Poligono, contorno_da_uniao, juntar_na_mesma_reta};
use super::super::planta::vista_vazia;
use super::super::{CodigoDeAviso, Vista};
use super::A_DEFINIR;
use super::cadeia::cotar_total;
use super::projecao::{CELULA_DA_GRADE, ORCAMENTO_DE_COMPARACOES};
use super::quadro_de_pecas::{fitas_da_peca, nome_da_borda, nome_do_material, texto_do_veio};
use super::tabela::{cortar, cortar_no_meio};
use crate::cotas::largura_do_texto;

/// Passo mínimo entre textos vizinhos de um mesmo eixo (mm de papel).
const PASSO_DO_LEQUE: f64 = 2.8;
/// Altura do texto de cada valor cotado (mm de papel).
const ALTURA_DO_VALOR: f64 = 2.0;
/// Altura da letra de cada usinagem (mm de papel).
const ALTURA_DA_LETRA: f64 = 1.8;
/// Altura do título de cada bloco, dos nomes das bordas e do cabeçalho (mm de papel).
const ALTURA_DO_TITULO: f64 = 2.5;
/// Altura do texto da legenda (mm de papel).
const ALTURA_DA_LEGENDA: f64 = 2.2;
/// Folga que a caixa da letra ganha em volta do texto (mm de papel).
const FOLGA_DA_LETRA: f64 = 0.2;
/// Distância do contorno até o começo do texto de um valor (mm de papel).
const RECUO_DO_VALOR: f64 = 7.5;
/// Teto de valores por eixo e por bloco; o resto sai com aviso.
const TETO_DE_VALORES: usize = 150;
/// Teto de letras por bloco; as usinagens além dele ficam sem letra, com aviso.
const TETO_DE_LETRAS: usize = 600;
/// Largura mínima, em mm de papel, em que o cabeçalho é cortado.
const LARGURA_MINIMA_DO_CABECALHO: f64 = 130.0;
/// Espaço entre um bloco e o seguinte: 4 mm de papel do fim do bloco e 9 mm para o título e o nome
/// da borda de cima do próximo.
const ESPACO_ENTRE_BLOCOS: f64 = 13.0;
/// Espaço entre o último bloco e a legenda (mm de papel).
const ESPACO_DA_LEGENDA: f64 = 4.0;
/// Distância, em mm de papel, do contorno até o centro do nome de uma borda (C2, L2, C1 e L1) nas faixas
/// e na oposta.
const DISTANCIA_DO_NOME: f64 = 3.0;
/// Altura do nome de uma borda: o centro fica a 3 mm do fim da faixa de valores (mm de papel).
const DESCIDA_DO_NOME_C1: f64 = DISTANCIA_DO_NOME + ALTURA_DO_TITULO / 2.0;
/// Distância do contorno até o centro do L2 na principal: 11 mm de papel, depois da linha da cota de
/// largura (que fica mais perto e não pode cair sobre o número).
const DISTANCIA_DO_L2_NA_COTA: f64 = 11.0;
/// Distância do contorno até o centro do C2 na principal: 12,5 mm de papel, depois da linha da cota de
/// comprimento e do seu número.
const DISTANCIA_DO_C2_NA_COTA: f64 = 12.5;
/// Distância do contorno até o centro do nome de cada ponta de uma faixa de borda (mm de papel): 4,5,
/// para o nome não encostar no círculo do zero.
const DISTANCIA_DA_PONTA: f64 = 4.5;

/// O desenho da ficha: os blocos de cima para baixo, o cabeçalho, a legenda e as cotas da peça.
pub(super) fn gerar(
    mut c: Construtor<'_>,
    projeto: &Projeto,
    movel: Id<Movel>,
    chapa_id: Id<Chapa>,
) -> Vista {
    let Some(chapa) = projeto.obter(chapa_id) else {
        return vista_vazia(c);
    };
    if chapa.comprimento.um() <= 0 || chapa.largura.um() <= 0 || chapa.espessura.um() <= 0 {
        c.aviso(
            CodigoDeAviso::PecaNaoDesenhada,
            Some(IdQualquer::de(chapa_id)),
            "A peça não tem corpo: confira as medidas dela.",
        );
        return vista_vazia(c);
    }
    let e = c.p.escala_valida();
    let base = chapa_id.uuid();
    let (comprimento, largura) = (mm(chapa.comprimento), mm(chapa.largura));
    // O contorno da união e se ela coube no orçamento de cálculo: calculado uma vez, para a principal
    // e a oposta. O recorte que a união ignora também é conferido uma vez, fora dos laços.
    let (contorno, completo) = contorno_da_peca(chapa, ORCAMENTO_DE_COMPARACOES);
    let recorte_ignorado = chapa.tem_recorte_ignorado();

    // Usinagens válidas, por face (o recorte é da principal). As inválidas saem com aviso.
    let mut invalidas = 0;
    let validas: Vec<(usize, &Usinagem)> = chapa
        .usinagens
        .iter()
        .enumerate()
        .filter(|(_, u)| {
            let ok = valida(u);
            invalidas += usize::from(!ok);
            ok
        })
        .collect();
    // Profundidade fora da espessura: furo, rasgo ou rebaixo que não passa, com profundidade ≤ 0 ou ≥
    // a espessura que a face atravessa. A usinagem continua desenhada e na legenda; só sai o aviso.
    let dimensoes = chapa.dimensoes();
    let fora_da_espessura = validas
        .iter()
        .filter(|(_, u)| {
            let (prof, face, passante) = match u {
                Usinagem::Furo {
                    profundidade,
                    face,
                    passante,
                    ..
                } => (profundidade.um(), *face, *passante),
                Usinagem::Rasgo {
                    profundidade, face, ..
                }
                | Usinagem::Rebaixo {
                    profundidade, face, ..
                } => (profundidade.um(), *face, false),
                Usinagem::Recorte { .. } => return false,
            };
            !passante && (prof <= 0 || prof >= face.espessura_atravessada(dimensoes).um())
        })
        .count();
    let mut planos: Vec<Plano<'_>> = Vec::new();
    let mut teto_de_valores = false;
    let mut passam_da_borda = 0;
    for face in Face::TODAS {
        let da_face: Vec<(usize, &Usinagem)> = validas
            .iter()
            .copied()
            .filter(|(_, u)| u.face().unwrap_or(Face::Principal) == face)
            .collect();
        if face != Face::Principal && da_face.is_empty() {
            continue;
        }
        let plano = planejar(chapa, face, da_face, e);
        teto_de_valores |= plano.teto;
        passam_da_borda += plano.passam;
        planos.push(plano);
    }

    // Layout: o bloco de cima começa no topo da principal (y = largura, zero em y = 0); cada bloco
    // seguinte fica abaixo do anterior, depois do que ele desenhou (valores e nomes de borda).
    let mut topo = largura;
    let mut baixos: Vec<f64> = Vec::with_capacity(planos.len());
    for plano in &mut planos {
        let tamanho_y = plano.bloco.ty;
        plano.bloco.oy = topo - tamanho_y;
        let nomes = if plano.bloco.face == Face::Principal || plano.bloco.face == Face::Verso {
            DESCIDA_DO_NOME_C1 * e
        } else {
            0.0
        };
        let baixo = plano.bloco.oy - plano.banda_x - nomes;
        baixos.push(baixo);
        topo = baixo - ESPACO_ENTRE_BLOCOS * e;
    }
    let fim_dos_blocos = baixos.last().copied().unwrap_or(0.0);

    // Letra por tipo, a mesma na ficha inteira: as faces em ordem, e em cada face os tipos ordenados.
    let mut letras: BTreeMap<Tipo, String> = BTreeMap::new();
    for plano in &planos {
        let tipos: BTreeSet<Tipo> = plano.usinagens.iter().map(|(_, u)| tipo_de(u)).collect();
        for tipo in tipos {
            let n = letras.len();
            letras.entry(tipo).or_insert_with(|| letra(n));
        }
    }

    // Desenho dos blocos.
    let mut sobrepostas = 0;
    let mut teto_de_letras = false;
    for plano in &planos {
        let fundo = Fundo {
            base,
            chapa,
            e,
            letras: &letras,
            contorno: &contorno,
            recorte_ignorado,
        };
        let (s, t) = desenhar_bloco(&mut c, &fundo, plano);
        sobrepostas += s;
        teto_de_letras |= t;
    }

    // Cabeçalho acima da principal.
    let cortou_cabecalho = cabecalho(&mut c, projeto, movel, chapa, chapa_id, largura, e);

    // Legenda abaixo do último bloco.
    let topo_da_legenda = fim_dos_blocos - ESPACO_DA_LEGENDA * e;
    legenda(&mut c, &planos, &letras, base, topo_da_legenda, e);

    // Cotas totais, só na principal, ligadas ao canto da chapa. Com cotas desligadas somem só essas
    // duas; os valores dos furos ficam, porque sem eles a ficha não serve para a oficina.
    if c.p.cotas {
        cotas_totais(&mut c, chapa_id, comprimento, largura);
    }

    // Avisos, cada um uma vez.
    if invalidas > 0 {
        c.aviso(
            CodigoDeAviso::PecaNaoDesenhada,
            Some(IdQualquer::de(chapa_id)),
            format!("{invalidas} usinagem(ns) com medida inválida ficaram fora da ficha."),
        );
    }
    if !completo {
        c.aviso(
            CodigoDeAviso::LimiteDeTrabalho,
            Some(IdQualquer::de(chapa_id)),
            "O contorno da peça passou do limite de cálculo: confira a forma dela no programa.",
        );
    }
    if contorno.is_empty() {
        c.aviso(
            CodigoDeAviso::PecaNaoDesenhada,
            Some(IdQualquer::de(chapa_id)),
            "O contorno da peça não pôde ser desenhado: confira as medidas dela.",
        );
    }
    if fora_da_espessura > 0 {
        c.aviso(
            CodigoDeAviso::CotasIncompletas,
            Some(IdQualquer::de(chapa_id)),
            format!(
                "{fora_da_espessura} usinagem(ns) com profundidade fora da espessura da peça: confira a furação."
            ),
        );
    }
    if passam_da_borda > 0 {
        c.aviso(
            CodigoDeAviso::CotasIncompletas,
            Some(IdQualquer::de(chapa_id)),
            format!("{passam_da_borda} usinagem(ns) passam da borda da peça: confira a furação."),
        );
    }
    if teto_de_valores || teto_de_letras {
        c.aviso(
            CodigoDeAviso::CotasIncompletas,
            Some(IdQualquer::de(chapa_id)),
            "Nem todas as medidas couberam na ficha: confira a furação no programa.",
        );
    }
    if sobrepostas > 0 {
        c.aviso(
            CodigoDeAviso::EtiquetaSemLugar,
            Some(IdQualquer::de(chapa_id)),
            format!("{sobrepostas} letra(s) de furo ficaram sobre outro desenho."),
        );
    }
    let (numero_rotulo, numerada, material_falta, fita_falta) =
        dados_da_peca(projeto, movel, chapa);
    if !numerada || material_falta || fita_falta {
        c.aviso(
            CodigoDeAviso::DadoADefinir,
            Some(IdQualquer::de(chapa_id)),
            format!("Ficha da peça {numero_rotulo}: há dado A DEFINIR (número, material ou fita)."),
        );
    }
    if cortou_cabecalho {
        c.aviso(
            CodigoDeAviso::TextoCortado,
            Some(IdQualquer::de(chapa_id)),
            "O cabeçalho da ficha não coube e saiu cortado.",
        );
    }

    let cotas = c.fechar_cotas();
    // A ficha não tem balão: as origens saem vazias, como nas outras vistas de marcenaria sem balão
    // (`Vista::origens`). O clique numa peça desenhada não seleciona nada.
    Vista {
        documento: c.doc,
        avisos: c.avisos,
        paredes: 0,
        aberturas: 0,
        moveis: 1,
        cotas,
        origens: BTreeMap::new(),
    }
}

/// A projeção de uma ligação de cota neste conteúdo: a cota total liga ao canto da chapa, na face
/// principal (z de cima), e o ponto é o canto em mm do documento. Outra ligação não vale aqui.
pub(super) fn projetar(
    av: &mut Avaliador<'_>,
    chapa: Id<Chapa>,
    l: &LigacaoObjeto,
    _p: &Ponto3,
) -> Option<P> {
    if l.vista != 0 || l.objeto.tabela != NomeTabela::Chapas || l.objeto.id != chapa.uuid() {
        return None;
    }
    let ReferenciaObjeto::Chapa {
        x_max,
        y_max,
        z_max: _,
    } = l.referencia
    else {
        return None;
    };
    let ch = av.projeto.obter(chapa)?;
    Some((
        if x_max { mm(ch.comprimento) } else { 0.0 },
        if y_max { mm(ch.largura) } else { 0.0 },
    ))
}

/// Medida em mm do modelo (o documento é em mm do modelo).
fn mm(m: Medida) -> f64 {
    f64::from(m.um()) / 1000.0
}

/// Uma usinagem vale para a ficha se a medida dela faz sentido: diâmetro e largura maiores que zero,
/// rasgo com comprimento, e contorno com pelo menos 3 pontos.
fn valida(u: &Usinagem) -> bool {
    match u {
        Usinagem::Furo { diametro, .. } => diametro.um() > 0,
        Usinagem::Rasgo {
            de, ate, largura, ..
        } => largura.um() > 0 && (de.x != ate.x || de.y != ate.y),
        Usinagem::Rebaixo { contorno, .. } | Usinagem::Recorte { contorno, .. } => {
            contorno.len() >= 3
        }
    }
}

/// O tipo de uma usinagem: a letra é por tipo. Furo: diâmetro, profundidade (zero se passante),
/// passante e escareado. Rasgo: largura e profundidade. Rebaixo: profundidade. Recorte: só ele.
/// A ordem é a de `Ord`: furo < rasgo < rebaixo < recorte, e depois as medidas.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Tipo {
    Furo {
        diametro: i32,
        profundidade: i32,
        passante: bool,
        escareado: bool,
    },
    Rasgo {
        largura: i32,
        profundidade: i32,
    },
    Rebaixo {
        profundidade: i32,
    },
    Recorte,
}

fn tipo_de(u: &Usinagem) -> Tipo {
    match u {
        Usinagem::Furo {
            diametro,
            profundidade,
            passante,
            escareado,
            ..
        } => Tipo::Furo {
            diametro: diametro.um(),
            profundidade: if *passante { 0 } else { profundidade.um() },
            passante: *passante,
            escareado: *escareado,
        },
        Usinagem::Rasgo {
            largura,
            profundidade,
            ..
        } => Tipo::Rasgo {
            largura: largura.um(),
            profundidade: profundidade.um(),
        },
        Usinagem::Rebaixo { profundidade, .. } => Tipo::Rebaixo {
            profundidade: profundidade.um(),
        },
        Usinagem::Recorte { .. } => Tipo::Recorte,
    }
}

/// A descrição de um tipo na legenda, com a altura (só nas bordas) quando ela existe: um número, ou a
/// faixa (menor e maior y) quando os dois diferem.
fn descricao(tipo: Tipo, altura: Option<(i32, i32)>) -> String {
    let mut texto = match tipo {
        Tipo::Furo {
            diametro,
            profundidade,
            passante,
            escareado,
        } => {
            let base = if passante {
                format!("Furo Ø{} passante", medida_de(diametro))
            } else {
                format!(
                    "Furo Ø{} prof. {}",
                    medida_de(diametro),
                    medida_de(profundidade)
                )
            };
            if escareado {
                format!("{base}, escareado")
            } else {
                base
            }
        }
        Tipo::Rasgo {
            largura,
            profundidade,
        } => format!(
            "Rasgo larg. {} prof. {}",
            medida_de(largura),
            medida_de(profundidade)
        ),
        Tipo::Rebaixo { profundidade } => format!("Rebaixo prof. {}", medida_de(profundidade)),
        Tipo::Recorte => "Recorte na peça toda".to_owned(),
    };
    if let Some((menor, maior)) = altura {
        if menor == maior {
            texto.push_str(&format!(
                ", altura {} a partir da face oposta",
                medida_de(menor)
            ));
        } else {
            texto.push_str(&format!(
                ", altura {} a {} a partir da face oposta",
                medida_de(menor),
                medida_de(maior)
            ));
        }
    }
    texto
}

/// Medida exata de um valor em micrômetros (nunca arredonda).
fn medida_de(um: i32) -> String {
    medida_exata(Medida::de_um(um))
}

/// A letra de índice `n` (0 = A, 25 = Z, 26 = AA, 27 = AB...).
fn letra(n: usize) -> String {
    let mut n = n;
    let mut saida = Vec::new();
    loop {
        saida.push(b'A' + (n % 26) as u8);
        if n < 26 {
            break;
        }
        n = n / 26 - 1;
    }
    saida.reverse();
    String::from_utf8(saida).unwrap_or_default()
}

/// Um valor cotado num eixo de um bloco: o valor em mm do modelo e em µm, o texto que sai dele e a
/// posição do texto, em mm de papel medidos do zero (sem espelho).
struct Valor {
    um: i64,
    mm: f64,
    texto: String,
    posicao: f64,
}

/// Um bloco da ficha: uma face (ou borda) com o zero dela. `ox` e `oy` são a origem do contorno no
/// documento (canto de baixo à esquerda da face); `tx` e `ty` a extensão da face em mm do modelo.
#[derive(Clone, Copy)]
struct Bloco {
    face: Face,
    tx: f64,
    ty: f64,
    ox: f64,
    oy: f64,
}

impl Bloco {
    /// O x do desenho é espelhado (x de desenho = tamanho − x) na face oposta, que vê a peça virada, e
    /// nas bordas C2 e L1. Conta: olhando uma borda de fora, com a face oposta embaixo, o +x vai para
    /// a direita em C1 (olhada de −y) e em L2 (olhada de +x, o +y vai para a direita). Em C2 (olhada
    /// de +y) e em L1 (olhada de −x) o +x vai para a esquerda: então o zero fica à direita e o x
    /// espelha. O y não muda.
    fn espelhado(&self) -> bool {
        matches!(self.face, Face::Verso | Face::C2 | Face::L1)
    }

    /// O ponto do documento de `(x, y)` da face, em mm do modelo.
    fn ponto(&self, x: f64, y: f64) -> P {
        let xx = if self.espelhado() { self.tx - x } else { x };
        (self.ox + xx, self.oy + y)
    }

    /// A parte do id que diz a face: única por bloco.
    fn tag(&self) -> &'static str {
        match self.face {
            Face::Principal => "principal",
            Face::Verso => "verso",
            Face::C1 => "c1",
            Face::C2 => "c2",
            Face::L1 => "l1",
            Face::L2 => "l2",
        }
    }

    /// Principal e oposta: as faces largas (com os nomes C1, C2, L1 e L2 em volta).
    fn e_face_larga(&self) -> bool {
        matches!(self.face, Face::Principal | Face::Verso)
    }
}

/// Um bloco já calculado (antes do desenho): as usinagens dele, os valores de cada eixo, a altura da
/// faixa de valores de x e a largura da de y, e o que ele tem de teto e de passagem da borda.
struct Plano<'a> {
    bloco: Bloco,
    /// As usinagens válidas do bloco, com o índice delas em `chapa.usinagens`.
    usinagens: Vec<(usize, &'a Usinagem)>,
    vx: Vec<Valor>,
    vy: Vec<Valor>,
    /// Altura, em mm do modelo, da faixa de valores de x (sob o contorno).
    banda_x: f64,
    /// Largura, em mm do modelo, da faixa de valores de y (do lado do zero).
    banda_y: f64,
    /// Quantas usinagens têm ponto cotado fora da face.
    passam: usize,
    /// Algum eixo passou do teto de valores.
    teto: bool,
}

/// Monta o bloco de uma face: os valores de cada eixo, com o leque, e as faixas.
fn planejar<'a>(
    chapa: &Chapa,
    face: Face,
    usinagens: Vec<(usize, &'a Usinagem)>,
    e: f64,
) -> Plano<'a> {
    let (tamanho_x, tamanho_y) = face.tamanho(chapa.dimensoes());
    let (tx_um, ty_um) = (i64::from(tamanho_x.um()), i64::from(tamanho_y.um()));
    let borda = !matches!(face, Face::Principal | Face::Verso);
    let mut cand_x: Vec<i64> = Vec::new();
    let mut cand_y: Vec<i64> = Vec::new();
    let mut passam = 0;
    for (_, u) in &usinagens {
        let (xs, ys) = cotas_da_usinagem(u);
        let fora_x = xs.iter().any(|&v| v < 0 || v > tx_um);
        let fora_y = ys.iter().any(|&v| v < 0 || v > ty_um);
        passam += usize::from(fora_x || fora_y);
        cand_x.extend(xs);
        if !borda {
            cand_y.extend(ys);
        }
    }
    let (vx, teto_x) = valores(&cand_x, tx_um, borda, e);
    let (vy, teto_y) = if borda {
        (Vec::new(), false)
    } else {
        valores(&cand_y, ty_um, false, e)
    };
    let banda_x = faixa(&vx, e);
    let banda_y = faixa(&vy, e);
    Plano {
        bloco: Bloco {
            face,
            tx: mm_de_um(tx_um),
            ty: mm_de_um(ty_um),
            ox: 0.0,
            oy: 0.0,
        },
        usinagens,
        vx,
        vy,
        banda_x,
        banda_y,
        passam,
        teto: teto_x || teto_y,
    }
}

fn mm_de_um(um: i64) -> f64 {
    um as f64 / 1000.0
}

/// Os valores cotados, em µm: 0 sempre, os candidatos entre 0 e o tamanho (fora dele, já está na
/// cota total; numa borda, o tamanho entra como último valor). Iguais viram um. Passa do teto:
/// corta, e devolve `true`. A posição de cada texto é o leque.
fn valores(candidatos: &[i64], tamanho: i64, com_tamanho: bool, e: f64) -> (Vec<Valor>, bool) {
    let mut todos: BTreeSet<i64> = BTreeSet::new();
    todos.insert(0);
    todos.extend(candidatos.iter().copied().filter(|&v| v > 0 && v < tamanho));
    if com_tamanho {
        todos.insert(tamanho);
    }
    let teto = todos.len() > TETO_DE_VALORES;
    let escolhidos: Vec<i64> = todos.into_iter().take(TETO_DE_VALORES).collect();
    let desejadas: Vec<f64> = escolhidos.iter().map(|&v| mm_de_um(v) / e).collect();
    let posicoes = leque(&desejadas, PASSO_DO_LEQUE);
    let valores = escolhidos
        .iter()
        .zip(posicoes)
        .filter_map(|(&um, posicao)| {
            let medida = Medida::de_um(i32::try_from(um).ok()?);
            Some(Valor {
                um,
                mm: mm_de_um(um),
                texto: medida_exata(medida),
                posicao,
            })
        })
        .collect();
    (valores, teto)
}

/// A altura (ou a largura) de uma faixa de valores, em mm do modelo: 7,5 mm de papel, o maior texto e
/// 1 mm. Faixa sem texto é só o recuo.
fn faixa(valores: &[Valor], e: f64) -> f64 {
    let maior = valores
        .iter()
        .map(|v| largura_do_texto(&v.texto, ALTURA_DO_VALOR * e))
        .fold(0.0_f64, f64::max);
    (RECUO_DO_VALOR + 1.0) * e + maior
}

/// As posições dos textos de um eixo, sem sobrepor: o leque. Entrada: as posições desejadas em mm de
/// papel do zero, em ordem crescente; passo: o mínimo entre vizinhos. Saída: a posição final de cada
/// texto. Mínimos quadrados com o passo (pool adjacent violators: blocos que se juntam, cada um
/// centrado na média de `desejada_i - i * passo`), depois uma passada para a frente que põe a
/// primeira em 0 ou depois e cada uma a `passo` da anterior.
fn leque(desejadas: &[f64], passo: f64) -> Vec<f64> {
    let mut blocos: Vec<(f64, usize)> = Vec::with_capacity(desejadas.len());
    for (i, d) in desejadas.iter().enumerate() {
        let mut atual = (d - i as f64 * passo, 1_usize);
        while let Some(&(soma, n)) = blocos.last() {
            if soma / n as f64 <= atual.0 / atual.1 as f64 {
                break;
            }
            blocos.pop();
            atual = (soma + atual.0, n + atual.1);
        }
        blocos.push(atual);
    }
    let mut posicoes: Vec<f64> = Vec::with_capacity(desejadas.len());
    for (soma, n) in blocos {
        let media = soma / n as f64;
        for _ in 0..n {
            let i = posicoes.len();
            posicoes.push(media + i as f64 * passo);
        }
    }
    let mut anterior = 0.0_f64;
    for (i, x) in posicoes.iter_mut().enumerate() {
        let minimo = if i == 0 { 0.0 } else { anterior + passo };
        if *x < minimo {
            *x = minimo;
        }
        anterior = *x;
    }
    posicoes
}

/// Os valores cotados de uma usinagem, em µm, por eixo: o furo, o centro; o rasgo paralelo a um eixo,
/// os dois limites em x e os dois em y do retângulo (a largura centrada no eixo; a metade por divisão
/// inteira); o rasgo inclinado, `de` e `ate`; o rebaixo e o recorte, os vértices.
fn cotas_da_usinagem(u: &Usinagem) -> (Vec<i64>, Vec<i64>) {
    match u {
        Usinagem::Furo { x, y, .. } => (vec![i64::from(x.um())], vec![i64::from(y.um())]),
        Usinagem::Rasgo {
            de, ate, largura, ..
        } => {
            let (dx, dy) = (i64::from(de.x.um()), i64::from(de.y.um()));
            let (ax, ay) = (i64::from(ate.x.um()), i64::from(ate.y.um()));
            let w = i64::from(largura.um());
            let meia = w / 2;
            if dy == ay {
                (vec![dx.min(ax), dx.max(ax)], vec![dy - meia, dy - meia + w])
            } else if dx == ax {
                (vec![dx - meia, dx - meia + w], vec![dy.min(ay), dy.max(ay)])
            } else {
                (vec![dx, ax], vec![dy, ay])
            }
        }
        Usinagem::Rebaixo { contorno, .. } | Usinagem::Recorte { contorno, .. } => (
            contorno.iter().map(|p| i64::from(p.x.um())).collect(),
            contorno.iter().map(|p| i64::from(p.y.um())).collect(),
        ),
    }
}

/// Os contornos da peça (a união das partes, com recorte de canto e chanfro), em mm da chapa, e se a
/// união coube no `orcamento` de comparações (`completo`). Sem ele, o desenho sai com o que a união
/// achou. O orçamento é parâmetro para o teste de unidade forçar um valor pequeno.
fn contorno_da_peca(chapa: &Chapa, orcamento: u64) -> (Vec<(P, P)>, bool) {
    let polis: Vec<Poligono> = chapa
        .partes_poligonais()
        .into_iter()
        .filter_map(|pts| {
            Poligono::novo(pts.iter().map(|p| (mm(p.x), mm(p.y))).collect::<Vec<P>>())
        })
        .collect();
    let mut trabalho = orcamento;
    // O orçamento estourado deixa a união sem o acabamento; o desenho sai com o que ela achou.
    let (pedacos, completo) = contorno_da_uniao(&polis, &mut trabalho, CELULA_DA_GRADE);
    let lados: Vec<(P, P)> = pedacos.iter().map(|p| (p.a, p.b)).collect();
    // Peça de contorno livre: as arestas de cada reta viram uma (o arredondamento do µm as parte).
    if chapa.tem_contorno_livre() {
        return (juntar_na_mesma_reta(lados), completo);
    }
    (lados, completo)
}

/// O título de um bloco: "FACE PRINCIPAL", "FACE OPOSTA (peça virada)" ou "BORDA {nome} (vista de
/// frente, face oposta embaixo)" nas bordas.
fn titulo_do_bloco(face: Face) -> String {
    match face {
        Face::Principal => "FACE PRINCIPAL".to_owned(),
        Face::Verso => "FACE OPOSTA (peça virada)".to_owned(),
        outra => match outra.borda() {
            Some(borda) => format!(
                "BORDA {} (vista de frente, face oposta embaixo)",
                nome_da_borda(borda)
            ),
            None => String::new(),
        },
    }
}

/// Um texto girado (ou não) na camada de cota. `rotacao` em graus, como o DXF (grupo 50).
fn texto_na_cota(
    c: &mut Construtor<'_>,
    id: Id<Entidade2D>,
    ponto: P,
    altura: f64,
    valor: &str,
    rotacao: f64,
    alinhamento: (i32, i32),
) {
    let p = Vetor3D::novo(ponto.0, ponto.1, 0.0);
    c.empurrar(
        id,
        camadas::COTA,
        Forma2D::Texto(Texto {
            posicao: p,
            ponto_alinhamento: p,
            altura,
            rotacao,
            valor: valor.to_owned(),
            alinhamento_h: alinhamento.0,
            alinhamento_v: alinhamento.1,
            ..Texto::default()
        }),
    );
}

/// A caixa de uma letra: o texto de 1,8 mm de papel mais a folga, centrada no ponto.
fn caixa_da_letra(centro: P, texto: &str, e: f64) -> [f64; 4] {
    let altura = ALTURA_DA_LETRA * e;
    let folga = FOLGA_DA_LETRA * e;
    let w = largura_do_texto(texto, altura) + folga;
    let h = altura + folga;
    [
        centro.0 - w / 2.0,
        centro.1 - h / 2.0,
        centro.0 + w / 2.0,
        centro.1 + h / 2.0,
    ]
}

/// Se duas caixas se tocam (encostar não conta).
fn toca(a: [f64; 4], b: [f64; 4]) -> bool {
    a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3]
}

/// A caixa de um furo: o círculo (ou o escareado, que é o dobro) e a cruz, o maior dos dois.
fn caixa_do_furo(centro: P, raio: f64, escareado: bool, e: f64) -> [f64; 4] {
    let braco = braco_da_cruz(raio, e);
    let r = if escareado { raio * 2.0 } else { raio };
    let m = r.max(braco);
    [centro.0 - m, centro.1 - m, centro.0 + m, centro.1 + m]
}

/// O braço da cruz do centro do furo: o raio mais 0,8 mm de papel, e no mínimo 1,2 mm de papel.
fn braco_da_cruz(raio: f64, e: f64) -> f64 {
    (raio + 0.8 * e).max(1.2 * e)
}

/// Onde a letra de um furo pode caber: na face larga, inteira dentro do retângulo da face (a folga já
/// descontada); na faixa de borda, inteira dentro dela (0,2 mm de papel de folga) ou inteira acima do
/// contorno, com o topo a no máximo 4,8 mm de papel acima dele (o título começa em 5,5).
#[derive(Clone, Copy)]
enum Zona {
    Face([f64; 4]),
    Faixa {
        dentro: [f64; 4],
        contorno: f64,
        e: f64,
    },
}

impl Zona {
    /// (c): a caixa da letra cabe na zona.
    fn cabe(&self, caixa: [f64; 4]) -> bool {
        match *self {
            Zona::Face(r) => cabe_em(caixa, r),
            Zona::Faixa {
                dentro,
                contorno,
                e,
            } => {
                cabe_em(caixa, dentro)
                    || (caixa[1] >= contorno + 0.2 * e && caixa[3] <= contorno + 4.8 * e)
            }
        }
    }
}

/// O que a busca do lugar da letra precisa. Tudo vem por parâmetro, então a busca é uma função pura.
struct Busca<'a> {
    /// O centro do furo, o raio dele e o texto da letra, em mm de documento; `e` é a escala.
    centro: P,
    raio: f64,
    texto: &'a str,
    e: f64,
    /// (a): as letras já postas, as caixas de todos os furos do bloco e a do círculo do zero.
    obstaculos: &'a [[f64; 4]],
    /// (b): os retângulos dos rasgos paralelos a um eixo.
    rasgos: &'a [[f64; 4]],
    /// (c): onde a letra tem de caber.
    zona: Zona,
    /// A ordem das oito direções (a face larga e a faixa de borda têm ordens diferentes).
    direcoes: [(f64, f64); 8],
    /// (d): os centros dos furos de outro tipo do mesmo bloco.
    outros_tipos: &'a [P],
    /// (e): as caixas que a linha fina não pode cruzar (letras já postas e os outros furos).
    cruzar: &'a [[f64; 4]],
}

/// O lugar achado para a letra: o ponto, a direção a partir do centro, o passo extra `k` (em mm de
/// papel) e se ele saiu de uma das buscas (`livre`), mesmo com exigência largada. Sem `livre`, a letra
/// conta como sobreposta.
#[derive(Clone, Copy)]
struct Lugar {
    ponto: P,
    dir: (f64, f64),
    k: f64,
    livre: bool,
}

/// O ponto da letra no passo `k` (mm de papel depois de raio + 1,6) e na direção `dir`.
fn ponto_no_passo(b: &Busca<'_>, k: f64, dir: (f64, f64)) -> P {
    let distancia = b.raio + (1.6 + k) * b.e;
    (
        b.centro.0 + dir.0 * distancia,
        b.centro.1 + dir.1 * distancia,
    )
}

/// (d) leitura certa: o centro da letra está mais perto do próprio furo do que de qualquer furo de outro
/// tipo do bloco, com pelo menos 0,3 mm de papel de sobra.
fn leitura_certa(b: &Busca<'_>, p: P) -> bool {
    let distancia = |a: P, c: P| (a.0 - c.0).hypot(a.1 - c.1);
    let meu = distancia(p, b.centro);
    b.outros_tipos
        .iter()
        .all(|o| distancia(p, *o) - meu >= 0.3 * b.e)
}

/// (e): a linha fina do centro até 1,2 mm de papel antes da letra cruza alguma caixa a evitar.
fn linha_fina_cruza(b: &Busca<'_>, k: f64, dir: (f64, f64)) -> bool {
    let fim = (
        b.centro.0 + dir.0 * (b.raio + (0.4 + k) * b.e),
        b.centro.1 + dir.1 * (b.raio + (0.4 + k) * b.e),
    );
    b.cruzar.iter().any(|c| segmento_toca(b.centro, fim, *c))
}

/// Onde sai a letra de um furo. Para cada passo k = 0, 1, 2, 3 e 4 mm de papel (depois de raio + 1,6),
/// as oito direções na ordem da zona; fica o primeiro lugar que cumpre (a) a (e). A busca cai as
/// exigências em ordem, (b), depois (b, e) e (b, e, c), e (a) e (d) nunca caem. Sem lugar nenhum: no
/// primeiro passo que tem alguma direção com (d), a de menos toques; e `livre` falso (vira aviso).
fn lugar_da_letra(b: &Busca<'_>) -> Lugar {
    let rodadas = [
        (true, true, true),
        (false, true, true),
        (false, false, true),
        (false, false, false),
    ];
    for (com_b, com_e, com_c) in rodadas {
        for k in 0..=4 {
            let k = f64::from(k);
            for dir in b.direcoes {
                let p = ponto_no_passo(b, k, dir);
                let caixa = caixa_da_letra(p, b.texto, b.e);
                if b.obstaculos.iter().any(|o| toca(caixa, *o)) || !leitura_certa(b, p) {
                    continue;
                }
                if com_b && b.rasgos.iter().any(|r| toca(caixa, *r)) {
                    continue;
                }
                if com_c && !b.zona.cabe(caixa) {
                    continue;
                }
                if com_e && k > 0.0 && linha_fina_cruza(b, k, dir) {
                    continue;
                }
                return Lugar {
                    ponto: p,
                    dir,
                    k,
                    livre: true,
                };
            }
        }
    }
    for k in 0..=4 {
        let k = f64::from(k);
        let mut melhor: Option<(usize, Lugar)> = None;
        for dir in b.direcoes {
            let p = ponto_no_passo(b, k, dir);
            if !leitura_certa(b, p) {
                continue;
            }
            let caixa = caixa_da_letra(p, b.texto, b.e);
            let toques = b
                .obstaculos
                .iter()
                .chain(b.rasgos.iter())
                .filter(|o| toca(caixa, **o))
                .count();
            if melhor.is_none_or(|(n, _)| toques < n) {
                melhor = Some((
                    toques,
                    Lugar {
                        ponto: p,
                        dir,
                        k,
                        livre: false,
                    },
                ));
            }
        }
        if let Some((_, lugar)) = melhor {
            return lugar;
        }
    }
    let dir = b.direcoes[0];
    Lugar {
        ponto: ponto_no_passo(b, 0.0, dir),
        dir,
        k: 0.0,
        livre: false,
    }
}

/// As oito direções da letra numa face larga, a partir do centro do furo (NE primeiro).
fn direcoes_da_face() -> [(f64, f64); 8] {
    let s = std::f64::consts::FRAC_1_SQRT_2;
    [
        (s, s),
        (-s, s),
        (s, -s),
        (-s, -s),
        (1.0, 0.0),
        (-1.0, 0.0),
        (0.0, 1.0),
        (0.0, -1.0),
    ]
}

/// As oito direções da letra numa faixa de borda (N primeiro, depois NE, NO, L, O, SE, SO, S).
fn direcoes_da_borda() -> [(f64, f64); 8] {
    let s = std::f64::consts::FRAC_1_SQRT_2;
    [
        (0.0, 1.0),
        (s, s),
        (-s, s),
        (1.0, 0.0),
        (-1.0, 0.0),
        (s, -s),
        (-s, -s),
        (0.0, -1.0),
    ]
}

/// Se o segmento de `a` a `b` toca a caixa `r` (fechada: encostar conta). Liang-Barsky.
fn segmento_toca(a: P, b: P, r: [f64; 4]) -> bool {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let (mut t0, mut t1) = (0.0_f64, 1.0_f64);
    for (p, q) in [
        (-dx, a.0 - r[0]),
        (dx, r[2] - a.0),
        (-dy, a.1 - r[1]),
        (dy, r[3] - a.1),
    ] {
        if p == 0.0 {
            if q < 0.0 {
                return false;
            }
        } else {
            let t = q / p;
            if p < 0.0 {
                if t > t1 {
                    return false;
                }
                t0 = t0.max(t);
            } else {
                if t < t0 {
                    return false;
                }
                t1 = t1.min(t);
            }
        }
    }
    t0 <= t1
}

/// A caixa (retângulo envolvente) de uma lista de pontos.
fn caixa_de_pontos(pts: &[P]) -> [f64; 4] {
    let (mut x0, mut y0, mut x1, mut y1) = (
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    );
    for &(x, y) in pts {
        x0 = x0.min(x);
        y0 = y0.min(y);
        x1 = x1.max(x);
        y1 = y1.max(y);
    }
    [x0, y0, x1, y1]
}

/// Se a caixa cabe inteira no retângulo `r` (`[x0, y0, x1, y1]`): encostar na borda conta como caber.
fn cabe_em(caixa: [f64; 4], r: [f64; 4]) -> bool {
    caixa[0] >= r[0] && caixa[1] >= r[1] && caixa[2] <= r[2] && caixa[3] <= r[3]
}

/// Estado de desenho que todos os blocos dividem.
struct Fundo<'a> {
    base: Uuid,
    chapa: &'a Chapa,
    e: f64,
    letras: &'a BTreeMap<Tipo, String>,
    /// O contorno da união das partes (em mm da chapa), igual na principal e na oposta.
    contorno: &'a [(P, P)],
    /// Se a chapa tem recorte que a união ignora: o recorte sai como polilinha na principal e, espelhado
    /// e sem letra, na oposta.
    recorte_ignorado: bool,
}

/// Desenha um bloco inteiro: o título, o contorno, a marca do zero, as usinagens com as letras, as
/// faixas de valores e os nomes das bordas. Devolve quantas letras ficaram sobre outro desenho e se
/// passou do teto de letras.
fn desenhar_bloco(c: &mut Construtor<'_>, fundo: &Fundo<'_>, plano: &Plano<'_>) -> (usize, bool) {
    let b = plano.bloco;
    let e = fundo.e;
    let base = fundo.base;
    let tag = b.tag();
    let mut sobrepostas = 0;
    let mut teto = false;

    // Título, acima do contorno: 11 mm na principal (a cota de comprimento fica entre os dois), 5,5 mm
    // nos outros blocos.
    let titulo = titulo_do_bloco(b.face);
    let recuo_titulo = if b.face == Face::Principal { 11.0 } else { 5.5 };
    let id = c.id(base, &format!("ficha.{tag}.titulo"), 0);
    c.texto_na_camada(
        id,
        camadas::TEXTO,
        (b.ox, b.oy + b.ty + recuo_titulo * e),
        ALTURA_DO_TITULO * e,
        &titulo,
        (0, 0),
    );

    // Contorno: a união das partes na face larga (espelhada na oposta); o retângulo numa borda.
    if b.e_face_larga() {
        for (k, (a, p)) in fundo.contorno.iter().copied().enumerate() {
            let (pa, pb) = (b.ponto(a.0, a.1), b.ponto(p.0, p.1));
            let id = c.id(base, &format!("ficha.{tag}.contorno"), k as u32);
            c.linha(id, camadas::MOVEL, pa, pb);
        }
    } else {
        let canto = [
            b.ponto(0.0, 0.0),
            b.ponto(b.tx, 0.0),
            b.ponto(b.tx, b.ty),
            b.ponto(0.0, b.ty),
        ];
        let id = c.id(base, &format!("ficha.{tag}.borda"), 0);
        c.polilinha(id, camadas::MOVEL, &canto, true);
    }

    // Marca do zero: círculo de 1 mm de papel no canto zero do bloco.
    let id = c.id(base, &format!("ficha.{tag}.zero"), 0);
    c.circulo(id, camadas::TEXTO, b.ponto(0.0, 0.0), e);

    // Furos do bloco, na ordem: centro, tipo e caixa (círculo e cruz). As letras de furo não caem sobre
    // eles, e a letra de cada um tem de ficar mais perto dele que dos de outro tipo.
    let furos: Vec<(P, Tipo, [f64; 4])> = plano
        .usinagens
        .iter()
        .filter_map(|(_, u)| match u {
            Usinagem::Furo {
                x,
                y,
                diametro,
                escareado,
                ..
            } => {
                let centro = b.ponto(mm(*x), mm(*y));
                let caixa = caixa_do_furo(centro, mm(*diametro) / 2.0, *escareado, e);
                Some((centro, tipo_de(u), caixa))
            }
            _ => None,
        })
        .collect();
    // O zero: o círculo de 1 mm de papel no canto zero do bloco também é obstáculo da letra.
    let zero = b.ponto(0.0, 0.0);
    let caixa_do_zero = [zero.0 - e, zero.1 - e, zero.0 + e, zero.1 + e];

    // Rasgo, rebaixo e recorte primeiro: a letra vai no centro da caixa, e fica registrada antes dos
    // furos. Depois, os furos com o símbolo e a letra no primeiro lugar livre.
    let mut postos: Vec<[f64; 4]> = Vec::new();
    // Caixas dos rasgos paralelos a um eixo (o retângulo inteiro): a letra de furo não cai sobre eles.
    let mut rasgos: Vec<[f64; 4]> = Vec::new();
    for (k, (indice, u)) in plano.usinagens.iter().enumerate() {
        let letra_do_tipo = fundo.letras.get(&tipo_de(u)).cloned().unwrap_or_default();
        let letra_ok = k < TETO_DE_LETRAS;
        teto |= !letra_ok;
        let centro = match u {
            Usinagem::Rasgo {
                de, ate, largura, ..
            } => {
                let (p1, p2) = (b.ponto(mm(de.x), mm(de.y)), b.ponto(mm(ate.x), mm(ate.y)));
                let w = mm(*largura);
                let (dx, dy) = (p2.0 - p1.0, p2.1 - p1.1);
                let comp = (dx * dx + dy * dy).sqrt();
                let (nx, ny) = (-dy / comp * w / 2.0, dx / comp * w / 2.0);
                let canto = [
                    (p1.0 + nx, p1.1 + ny),
                    (p2.0 + nx, p2.1 + ny),
                    (p2.0 - nx, p2.1 - ny),
                    (p1.0 - nx, p1.1 - ny),
                ];
                if de.x.um() == ate.x.um() || de.y.um() == ate.y.um() {
                    rasgos.push(caixa_de_pontos(&canto));
                }
                let id = c.id(base, &format!("ficha.{tag}.rasgo"), *indice as u32);
                c.polilinha(id, camadas::CHAPA, &canto, true);
                let meio = ((p1.0 + p2.0) / 2.0, (p1.1 + p2.1) / 2.0);
                // Rasgo com menos de 2,6 mm de papel de largura: a letra não cabe em cima dele. Ela sai na
                // perpendicular, a meia largura mais 1,8 mm de papel do eixo, do lado do centro da face.
                if w < 2.6 * e {
                    let (ux, uy) = (-dy / comp, dx / comp);
                    let centro_da_face = (b.ox + b.tx / 2.0, b.oy + b.ty / 2.0);
                    let lado = (centro_da_face.0 - meio.0) * ux + (centro_da_face.1 - meio.1) * uy;
                    let sinal = if lado < 0.0 { -1.0 } else { 1.0 };
                    let distancia = w / 2.0 + 1.8 * e;
                    (
                        meio.0 + sinal * ux * distancia,
                        meio.1 + sinal * uy * distancia,
                    )
                } else {
                    meio
                }
            }
            Usinagem::Rebaixo { contorno, .. } => {
                let pts: Vec<P> = contorno.iter().map(|p| b.ponto(mm(p.x), mm(p.y))).collect();
                let id = c.id(base, &format!("ficha.{tag}.rebaixo"), *indice as u32);
                c.polilinha(id, camadas::CHAPA, &pts, true);
                centro_da_caixa(&pts)
            }
            Usinagem::Recorte { contorno, .. } => {
                // A união já mostra o chanfro; o recorte que ela não mostra sai como polilinha.
                let pts: Vec<P> = contorno.iter().map(|p| b.ponto(mm(p.x), mm(p.y))).collect();
                if fundo.recorte_ignorado {
                    let id = c.id(base, &format!("ficha.{tag}.recorte"), *indice as u32);
                    c.polilinha(id, camadas::CHAPA, &pts, true);
                }
                centro_da_caixa(&pts)
            }
            Usinagem::Furo { .. } => continue,
        };
        if letra_ok {
            letra_no_centro(
                c,
                base,
                tag,
                *indice,
                centro,
                &letra_do_tipo,
                e,
                &mut postos,
            );
        }
    }

    // Onde a letra de furo pode caber: na face larga, inteira no retângulo da face (0,3 mm de papel de
    // folga); na faixa de borda, inteira dentro dela (0,2) ou acima do contorno (ver `Zona`).
    let zona = if b.e_face_larga() {
        let folga = 0.3 * e;
        Zona::Face([
            b.ox + folga,
            b.oy + folga,
            b.ox + b.tx - folga,
            b.oy + b.ty - folga,
        ])
    } else {
        let folga = 0.2 * e;
        Zona::Faixa {
            dentro: [
                b.ox + folga,
                b.oy + folga,
                b.ox + b.tx - folga,
                b.oy + b.ty - folga,
            ],
            contorno: b.oy + b.ty,
            e,
        }
    };
    let direcoes = if b.e_face_larga() {
        direcoes_da_face()
    } else {
        direcoes_da_borda()
    };
    // Índice do furo entre os furos do bloco (o mesmo da lista `furos`).
    let mut indice_do_furo = 0;
    for (k, (indice, u)) in plano.usinagens.iter().enumerate() {
        let Usinagem::Furo {
            x,
            y,
            diametro,
            escareado,
            ..
        } = u
        else {
            continue;
        };
        let proprio = indice_do_furo;
        indice_do_furo += 1;
        let centro = b.ponto(mm(*x), mm(*y));
        let raio = mm(*diametro) / 2.0;
        let id = c.id(base, &format!("ficha.{tag}.furo"), *indice as u32);
        c.circulo(id, camadas::CHAPA, centro, raio);
        let braco = braco_da_cruz(raio, e);
        let id = c.id(base, &format!("ficha.{tag}.furo.cruz"), *indice as u32 * 2);
        c.linha(
            id,
            camadas::CHAPA,
            (centro.0 - braco, centro.1),
            (centro.0 + braco, centro.1),
        );
        let id = c.id(
            base,
            &format!("ficha.{tag}.furo.cruz"),
            *indice as u32 * 2 + 1,
        );
        c.linha(
            id,
            camadas::CHAPA,
            (centro.0, centro.1 - braco),
            (centro.0, centro.1 + braco),
        );
        if *escareado {
            let id = c.id(base, &format!("ficha.{tag}.furo.escareado"), *indice as u32);
            c.circulo(id, camadas::CHAPA, centro, raio * 2.0);
        }
        if k >= TETO_DE_LETRAS {
            continue;
        }
        let tipo = tipo_de(u);
        let letra_do_tipo = fundo.letras.get(&tipo).cloned().unwrap_or_default();
        let outros_tipos: Vec<P> = furos
            .iter()
            .enumerate()
            .filter(|(j, f)| *j != proprio && f.1 != tipo)
            .map(|(_, f)| f.0)
            .collect();
        let cruzar: Vec<[f64; 4]> = postos
            .iter()
            .copied()
            .chain(
                furos
                    .iter()
                    .enumerate()
                    .filter(|(j, _)| *j != proprio)
                    .map(|(_, f)| f.2),
            )
            .collect();
        let obstaculos: Vec<[f64; 4]> = postos
            .iter()
            .copied()
            .chain(furos.iter().map(|f| f.2))
            .chain(std::iter::once(caixa_do_zero))
            .collect();
        let lugar = lugar_da_letra(&Busca {
            centro,
            raio,
            texto: &letra_do_tipo,
            e,
            obstaculos: &obstaculos,
            rasgos: &rasgos,
            zona,
            direcoes,
            outros_tipos: &outros_tipos,
            cruzar: &cruzar,
        });
        if lugar.k > 0.0 {
            // Linha fina do centro até 1,2 mm de papel antes da letra.
            let d = raio + (1.6 + lugar.k) * e - 1.2 * e;
            let ponta = (centro.0 + lugar.dir.0 * d, centro.1 + lugar.dir.1 * d);
            let id = c.id(base, &format!("ficha.{tag}.furo.linha"), *indice as u32);
            c.linha(id, camadas::CHAPA, centro, ponta);
        }
        if !lugar.livre {
            sobrepostas += 1;
        }
        postos.push(caixa_da_letra(lugar.ponto, &letra_do_tipo, e));
        let id = c.id(base, &format!("ficha.{tag}.letra"), *indice as u32);
        c.texto_centrado(id, lugar.ponto, ALTURA_DA_LETRA * e, &letra_do_tipo, 0.0);
    }

    // Recorte que a união ignora sai também na oposta, espelhado e sem letra (o recorte é da principal).
    if b.face == Face::Verso && fundo.recorte_ignorado {
        for (indice, u) in fundo.chapa.usinagens.iter().enumerate() {
            if let Usinagem::Recorte { contorno, .. } = u
                && valida(u)
            {
                let pts: Vec<P> = contorno.iter().map(|p| b.ponto(mm(p.x), mm(p.y))).collect();
                let id = c.id(base, "ficha.verso.recorte", indice as u32);
                c.polilinha(id, camadas::CHAPA, &pts, true);
            }
        }
    }

    // Faixas de valores: x sob o contorno; y do lado do zero (à esquerda na principal, à direita na
    // oposta).
    desenhar_valores_x(c, plano, base, e);
    desenhar_valores_y(c, plano, base, e);

    // Nomes das bordas em volta das faces largas; nas faixas, o nome da borda vizinha em cada ponta.
    if b.e_face_larga() {
        nomes_das_bordas(c, plano, base, e);
    } else {
        nomes_das_pontas(c, plano, base, e);
    }
    (sobrepostas, teto)
}

/// Desenha a letra de uma usinagem que não é furo, no centro dela, e registra a caixa para que as
/// letras de furo não caiam sobre ela.
#[allow(clippy::too_many_arguments)] // o que a letra precisa: o id, o centro, o texto e a lista de caixas
fn letra_no_centro(
    c: &mut Construtor<'_>,
    base: Uuid,
    tag: &str,
    indice: usize,
    centro: P,
    letra: &str,
    e: f64,
    postos: &mut Vec<[f64; 4]>,
) {
    postos.push(caixa_da_letra(centro, letra, e));
    let id = c.id(base, &format!("ficha.{tag}.letra"), indice as u32);
    c.texto_centrado(id, centro, ALTURA_DA_LETRA * e, letra, 0.0);
}

/// O centro da caixa (o retângulo envolvente) de uma lista de pontos.
fn centro_da_caixa(pts: &[P]) -> P {
    let (mut x0, mut y0, mut x1, mut y1) = (
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    );
    for &(x, y) in pts {
        x0 = x0.min(x);
        y0 = y0.min(y);
        x1 = x1.max(x);
        y1 = y1.max(y);
    }
    ((x0 + x1) / 2.0, (y0 + y1) / 2.0)
}

/// Os valores de x, sob o contorno. A posição do texto é o leque; na oposta ele é espelhado.
fn desenhar_valores_x(c: &mut Construtor<'_>, plano: &Plano<'_>, base: Uuid, e: f64) {
    let b = plano.bloco;
    let tag = b.tag();
    for v in &plano.vx {
        let a = b.ponto(v.mm, 0.0);
        let f = if b.espelhado() {
            b.ox + b.tx - v.posicao * e
        } else {
            b.ox + v.posicao * e
        };
        let delta = f - a.0;
        let papel = format!("ficha.{tag}.x.{}", v.um);
        let id = c.id(base, &papel, 0);
        texto_na_cota(
            c,
            id,
            (f, a.1 - RECUO_DO_VALOR * e),
            ALTURA_DO_VALOR * e,
            &v.texto,
            90.0,
            (2, 2),
        );
        linhas_de_chamada(c, base, &papel, a, (0.0, -1.0), delta, e);
    }
}

/// Os valores de y, do lado do zero: à esquerda na principal, à direita na oposta. Sem giro.
fn desenhar_valores_y(c: &mut Construtor<'_>, plano: &Plano<'_>, base: Uuid, e: f64) {
    let b = plano.bloco;
    let tag = b.tag();
    let (normal, alinhamento) = if b.espelhado() {
        ((1.0, 0.0), 0)
    } else {
        ((-1.0, 0.0), 2)
    };
    for v in &plano.vy {
        let a = b.ponto(0.0, v.mm);
        let f = b.oy + v.posicao * e;
        let delta = f - a.1;
        let papel = format!("ficha.{tag}.y.{}", v.um);
        let id = c.id(base, &papel, 0);
        texto_na_cota(
            c,
            id,
            (a.0 + normal.0 * RECUO_DO_VALOR * e, f),
            ALTURA_DO_VALOR * e,
            &v.texto,
            0.0,
            (alinhamento, 2),
        );
        linhas_de_chamada(c, base, &papel, a, normal, delta, e);
    }
}

/// A linha de chamada de um valor: do contorno para fora (de 1 a 3 mm de papel na posição do valor),
/// inclinada de 3 a 7 mm até a posição do texto. Sem deslocamento, uma linha só de 1 a 7 mm.
/// `delta` é o deslocamento do texto ao longo do eixo (perpendicular à normal).
fn linhas_de_chamada(
    c: &mut Construtor<'_>,
    base: Uuid,
    papel: &str,
    a: P,
    normal: (f64, f64),
    delta: f64,
    e: f64,
) {
    // `em(d, t)`: o ponto a `d` mm de papel do contorno, na direção da normal, e deslocado `t` mm
    // (do documento) ao longo do eixo do valor.
    let eixo = if normal.0 == 0.0 {
        (1.0, 0.0)
    } else {
        (0.0, 1.0)
    };
    let em = |d: f64, t: f64| {
        (
            a.0 + normal.0 * d * e + eixo.0 * t,
            a.1 + normal.1 * d * e + eixo.1 * t,
        )
    };
    if delta.abs() < 1e-9 {
        let id = c.id(base, &format!("{papel}.linha"), 0);
        c.linha(id, camadas::COTA, em(1.0, 0.0), em(7.0, 0.0));
    } else {
        let id = c.id(base, &format!("{papel}.linha"), 0);
        c.linha(id, camadas::COTA, em(1.0, 0.0), em(3.0, 0.0));
        let id = c.id(base, &format!("{papel}.linha"), 1);
        c.linha(id, camadas::COTA, em(3.0, 0.0), em(7.0, delta));
    }
}

/// O nome de cada borda, em volta da principal e da oposta: C2 em cima, C1 embaixo da faixa de x, e
/// L2 e L1 nas laterais (na oposta, L1 fica à direita, com os valores de y). Na principal, o C2 fica a
/// 12,5 mm de papel do contorno e o L2 a 11 mm, cada um depois da cota dele (a de comprimento e a de
/// largura); e o C2 vai para o lado do título se a peça for estreita demais para ele no meio.
fn nomes_das_bordas(c: &mut Construtor<'_>, plano: &Plano<'_>, base: Uuid, e: f64) {
    let b = plano.bloco;
    let tag = b.tag();
    let altura = ALTURA_DO_TITULO * e;
    let principal = b.face == Face::Principal;
    let meio_x = b.ox + b.tx / 2.0;
    let meio_y = b.oy + b.ty / 2.0;
    let (x_c2, y_c2) = if principal {
        (
            x_do_c2_na_principal(b, e),
            b.oy + b.ty + DISTANCIA_DO_C2_NA_COTA * e,
        )
    } else {
        (meio_x, b.oy + b.ty + 2.5 * e)
    };
    let (lado_l2, lado_l1) = if b.espelhado() {
        (
            b.ox - DISTANCIA_DO_NOME * e,
            b.ox + b.tx + plano.banda_y + DISTANCIA_DO_NOME * e,
        )
    } else {
        let distancia = if principal {
            DISTANCIA_DO_L2_NA_COTA
        } else {
            DISTANCIA_DO_NOME
        };
        (
            b.ox + b.tx + distancia * e,
            b.ox - plano.banda_y - DISTANCIA_DO_NOME * e,
        )
    };
    let nomes = [
        ("C2", (x_c2, y_c2)),
        (
            "C1",
            (meio_x, b.oy - plano.banda_x - DESCIDA_DO_NOME_C1 * e),
        ),
        ("L2", (lado_l2, meio_y)),
        ("L1", (lado_l1, meio_y)),
    ];
    for (rotulo, ponto) in nomes {
        let id = c.id(base, &format!("ficha.{tag}.nome.{rotulo}"), 0);
        c.texto_na_camada(id, camadas::TEXTO, ponto, altura, rotulo, (1, 2));
    }
}

/// O x do centro do C2 na principal: o maior entre o meio da peça e o fim do título ("FACE PRINCIPAL")
/// mais 4 mm de papel. Regra única: na peça estreita o C2 sai depois do título, mesmo que passe da
/// metade; na peça larga, fica no meio.
fn x_do_c2_na_principal(b: Bloco, e: f64) -> f64 {
    let altura = ALTURA_DO_TITULO * e;
    let fim_do_titulo = b.ox + largura_do_texto(&titulo_do_bloco(Face::Principal), altura);
    let meio = b.ox + b.tx / 2.0;
    meio.max(fim_do_titulo + 4.0 * e)
}

/// Os nomes das duas pontas de uma faixa de borda, fora do contorno, a 4,5 mm de papel e na meia altura:
/// o nome da borda vizinha. A ponta com o zero é a de L1 (em C1 e C2) ou a de C1 (em L1 e L2).
fn nomes_das_pontas(c: &mut Construtor<'_>, plano: &Plano<'_>, base: Uuid, e: f64) {
    let b = plano.bloco;
    let tag = b.tag();
    let (esquerda, direita) = match b.face {
        Face::C1 => ("L1", "L2"),
        Face::C2 => ("L2", "L1"),
        Face::L1 => ("C2", "C1"),
        Face::L2 => ("C1", "C2"),
        Face::Principal | Face::Verso => return,
    };
    let meio = b.oy + b.ty / 2.0;
    let pontas = [
        (esquerda, b.ox - DISTANCIA_DA_PONTA * e),
        (direita, b.ox + b.tx + DISTANCIA_DA_PONTA * e),
    ];
    for (rotulo, x) in pontas {
        let id = c.id(base, &format!("ficha.{tag}.ponta.{rotulo}"), 0);
        c.texto_na_camada(
            id,
            camadas::TEXTO,
            (x, meio),
            ALTURA_DO_TITULO * e,
            rotulo,
            (1, 2),
        );
    }
}

/// A legenda: uma linha por (face, letra, altura), com letra, face, quantidade e descrição, em quatro
/// colunas (0, 8, 38 e 50 mm de papel). Sem usinagem válida, o texto "Sem furo, rasgo ou recorte.".
fn legenda(
    c: &mut Construtor<'_>,
    planos: &[Plano<'_>],
    letras: &BTreeMap<Tipo, String>,
    base: Uuid,
    topo: f64,
    e: f64,
) {
    let altura = ALTURA_DA_LEGENDA * e;
    let titulo_y = topo - ALTURA_DO_TITULO * e;
    let id = c.id(base, "ficha.legenda.titulo", 0);
    c.texto_na_camada(
        id,
        camadas::TEXTO,
        (0.0, titulo_y),
        ALTURA_DO_TITULO * e,
        "LEGENDA",
        (0, 0),
    );
    let mut linhas: Vec<[String; 4]> = Vec::new();
    for plano in planos {
        let borda = !plano.bloco.e_face_larga();
        let mut grupos: BTreeMap<(Tipo, Option<(i32, i32)>), usize> = BTreeMap::new();
        for (_, u) in &plano.usinagens {
            let altura = if borda { Some(altura_da(u)) } else { None };
            *grupos.entry((tipo_de(u), altura)).or_insert(0) += 1;
        }
        for ((tipo, altura), n) in grupos {
            linhas.push([
                letras.get(&tipo).cloned().unwrap_or_default(),
                nome_da_face(plano.bloco.face),
                format!("{n}x"),
                descricao(tipo, altura),
            ]);
        }
    }
    if linhas.is_empty() {
        let id = c.id(base, "ficha.legenda.vazia", 0);
        c.texto_na_camada(
            id,
            camadas::TEXTO,
            (0.0, titulo_y - 4.0 * e),
            altura,
            "Sem furo, rasgo ou recorte.",
            (0, 0),
        );
        return;
    }
    let colunas = [0.0, 8.0, 38.0, 50.0];
    for (i, linha) in linhas.iter().enumerate() {
        let y = titulo_y - 4.0 * e * (i as f64 + 1.0);
        for (col, (x, texto)) in colunas.iter().zip(linha.iter()).enumerate() {
            let id = c.id(base, &format!("ficha.legenda.{i}"), col as u32);
            c.texto_na_camada(id, camadas::TEXTO, (x * e, y), altura, texto, (0, 0));
        }
    }
}

/// A altura de uma usinagem de borda, em µm do eixo y, como (menor, maior): o furo tem um y só; o
/// rasgo, o y dos dois extremos (um número quando corre ao longo da borda); o rebaixo, o menor e o
/// maior y do contorno.
fn altura_da(u: &Usinagem) -> (i32, i32) {
    let ys: Vec<i32> = match u {
        Usinagem::Furo { y, .. } => vec![y.um()],
        Usinagem::Rasgo { de, ate, .. } => vec![de.y.um(), ate.y.um()],
        Usinagem::Rebaixo { contorno, .. } | Usinagem::Recorte { contorno, .. } => {
            contorno.iter().map(|p| p.y.um()).collect()
        }
    };
    (
        ys.iter().copied().min().unwrap_or(0),
        ys.iter().copied().max().unwrap_or(0),
    )
}

/// O nome de uma face na legenda.
fn nome_da_face(face: Face) -> String {
    match face.borda() {
        Some(borda) => format!("Borda {}", nome_da_borda(borda)),
        None if face == Face::Principal => "Face principal".to_owned(),
        None => "Face oposta".to_owned(),
    }
}

/// As três linhas do cabeçalho acima da principal, cortadas na largura da peça no papel ou em 130 mm de
/// papel. Corta só o nome da peça (linha 1) e o nome do móvel (linha 2); o resto da linha fica inteiro.
/// Devolve se alguma saiu cortada.
fn cabecalho(
    c: &mut Construtor<'_>,
    projeto: &Projeto,
    movel: Id<Movel>,
    chapa: &Chapa,
    chapa_id: Id<Chapa>,
    largura: f64,
    e: f64,
) -> bool {
    let base = chapa_id.uuid();
    let linhas = linhas_do_cabecalho(projeto, movel, chapa);
    let largura_papel = (mm(chapa.comprimento) / e).max(LARGURA_MINIMA_DO_CABECALHO);
    let mut cortou = false;
    let alturas_em_papel = [26.0, 21.5, 17.0];
    for (i, (linha, altura_papel)) in linhas.iter().zip(alturas_em_papel).enumerate() {
        // Caractere de controle no nome vira espaço.
        let limpo = |s: &str| -> String {
            s.chars()
                .map(|ch| if ch.is_control() { ' ' } else { ch })
                .collect()
        };
        let (antes, meio, depois) = (limpo(&linha.0), limpo(&linha.1), limpo(&linha.2));
        let (mut cortado, mut saiu) =
            cortar_no_meio(&antes, &meio, &depois, ALTURA_DO_TITULO, largura_papel);
        // O que não pode cortar (a medida final, o material) já passa da coluna: a linha inteira corta
        // pelo fim, para não sair sem texto nenhum (linhas 1 e 2).
        if cortado.is_empty() && i < 2 {
            (cortado, saiu) = cortar(
                &format!("{antes}{meio}{depois}"),
                ALTURA_DO_TITULO,
                largura_papel,
            );
        }
        cortou |= saiu;
        let id = c.id(base, "ficha.cabecalho", i as u32);
        c.texto_na_camada(
            id,
            camadas::TEXTO,
            (0.0, largura + altura_papel * e),
            ALTURA_DO_TITULO * e,
            &cortado,
            (0, 0),
        );
    }
    cortou
}

/// Os dados da peça no cabeçalho e no aviso: o rótulo (número ou "A DEFINIR (nome)"), se tem número,
/// e se faltam material e fita.
fn dados_da_peca(projeto: &Projeto, movel: Id<Movel>, chapa: &Chapa) -> (String, bool, bool, bool) {
    let (codigo, numero_movel, varios) = info_do_movel(projeto, movel);
    let numerada = peca_numerada(codigo, numero_movel, chapa.numero);
    let nome = nome_da_peca_no_movel(chapa, varios);
    let rotulo = if numerada {
        numero_da_peca(codigo, numero_movel, chapa.numero)
    } else {
        format!("{A_DEFINIR} ({nome})")
    };
    let (_, material_falta) = nome_do_material(projeto, chapa.material);
    let (_, fita_falta) = fitas_da_peca(projeto, chapa);
    (rotulo, numerada, material_falta, fita_falta)
}

/// O código do ambiente, o número do móvel e se o móvel tem mais de um trecho (o nome da peça sai com
/// a letra do trecho).
fn info_do_movel(projeto: &Projeto, movel: Id<Movel>) -> (u32, u32, bool) {
    let Some(m) = projeto.moveis().obter(movel) else {
        return (0, 0, false);
    };
    let codigo = projeto
        .ambientes()
        .obter(m.ambiente)
        .map_or(0, |a| a.codigo);
    let varios = m.receita.as_ref().is_some_and(|r| r.trechos.len() > 1);
    (codigo, m.numero, varios)
}

/// As três linhas do cabeçalho, em (antes, parte que corta, depois): número e nome da peça (o nome corta);
/// medidas finais, material e nome do móvel (o nome do móvel corta); fita e veio (a linha corta no fim).
fn linhas_do_cabecalho(
    projeto: &Projeto,
    movel: Id<Movel>,
    chapa: &Chapa,
) -> [(String, String, String); 3] {
    let (codigo, numero_movel, varios) = info_do_movel(projeto, movel);
    let numerada = peca_numerada(codigo, numero_movel, chapa.numero);
    let numero = if numerada {
        numero_da_peca(codigo, numero_movel, chapa.numero)
    } else {
        A_DEFINIR.to_owned()
    };
    let nome = nome_da_peca_no_movel(chapa, varios);
    let nome_do_movel = projeto
        .moveis()
        .obter(movel)
        .map_or(String::new(), |m| m.nome.clone());
    let (material, _) = nome_do_material(projeto, chapa.material);
    let (fita, _) = fitas_da_peca(projeto, chapa);
    [
        (format!("{numero}  "), nome, String::new()),
        (
            format!(
                "{} x {} x {} mm (medida final) · {material} · ",
                medida_exata(chapa.comprimento),
                medida_exata(chapa.largura),
                medida_exata(chapa.espessura),
            ),
            nome_do_movel,
            String::new(),
        ),
        (
            String::new(),
            format!("Fita: {fita} · Veio: {}", texto_do_veio(chapa.veio)),
            String::new(),
        ),
    ]
}

/// As cotas totais da principal: o comprimento em cima (de C2) e a largura à direita (de L2), ligadas
/// ao canto da chapa. Sai só com cotas ligadas no desenho.
fn cotas_totais(c: &mut Construtor<'_>, chapa_id: Id<Chapa>, comprimento: f64, largura: f64) {
    let base = chapa_id.uuid();
    let lig = |x_max: bool, y_max: bool| LigacaoObjeto {
        objeto: IdQualquer::de(chapa_id),
        referencia: ReferenciaObjeto::Chapa {
            x_max,
            y_max,
            z_max: true,
        },
        vista: 0,
    };
    let referencia_c = Referencia {
        origem: (0.0, largura),
        dir: (1.0, 0.0),
        normal: (0.0, 1.0),
    };
    let pontos_c = [
        Extremo {
            p: (0.0, largura),
            lig: Some(lig(false, true)),
        },
        Extremo {
            p: (comprimento, largura),
            lig: Some(lig(true, true)),
        },
    ];
    cotar_total(
        c,
        &referencia_c,
        &pontos_c,
        Sentido::Horizontal,
        "ficha.comprimento",
        base,
        0,
        Classe::Total,
    );
    let referencia_l = Referencia {
        origem: (comprimento, 0.0),
        dir: (0.0, 1.0),
        normal: (1.0, 0.0),
    };
    let pontos_l = [
        Extremo {
            p: (comprimento, 0.0),
            lig: Some(lig(true, false)),
        },
        Extremo {
            p: (comprimento, largura),
            lig: Some(lig(true, true)),
        },
    ];
    cotar_total(
        c,
        &referencia_l,
        &pontos_l,
        Sentido::Vertical,
        "ficha.largura",
        base,
        0,
        Classe::Total,
    );
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Rodada 4 (7a4), (e): a linha fina passa, encosta (conta) ou fica longe da caixa.
    #[test]
    fn segmento_passa_encosta_ou_fica_longe_da_caixa() {
        let r = [0.0, 0.0, 10.0, 10.0];
        assert!(segmento_toca((-5.0, 5.0), (15.0, 5.0), r), "atravessa");
        assert!(
            !segmento_toca((-5.0, 11.0), (15.0, 11.0), r),
            "passa por cima"
        );
        assert!(
            segmento_toca((-5.0, 0.0), (5.0, 0.0), r),
            "encosta na borda"
        );
        assert!(!segmento_toca((11.0, 0.0), (20.0, -5.0), r), "fora");
    }

    #[test]
    fn ainda_nao_disponivel_da_vista_vazia_com_o_aviso_e_o_movel() {
        let parametros = crate::vistas::ParametrosVista::default();
        let c = Construtor::novo(
            &parametros,
            crate::vistas::ids::TipoDeVista::MarcenariaFicha,
        );
        let movel = Id::<Movel>::novo();
        let v = super::super::ainda_nao_disponivel(c, movel, "Conteúdo de teste.");
        assert!(v.documento.modelo.is_empty());
        assert_eq!(v.avisos.len(), 1, "{:?}", v.avisos);
        assert_eq!(v.avisos[0].codigo, CodigoDeAviso::AindaNaoDisponivel);
        assert_eq!(v.avisos[0].objeto, Some(IdQualquer::de(movel)));
        assert_eq!(v.avisos[0].mensagem, "Conteúdo de teste.");
    }

    #[test]
    fn leque_vazio_e_um_so() {
        assert!(leque(&[], 2.8).is_empty());
        assert_eq!(leque(&[5.0], 2.8), vec![5.0]);
        // Um valor abaixo do zero vai para o zero: a primeira posição não sai do papel.
        assert_eq!(leque(&[-1.0], 2.8), vec![0.0]);
    }

    #[test]
    fn leque_sem_conflito_fica_na_posicao_do_valor() {
        let d = [0.0, 5.0, 10.0, 20.0];
        assert_eq!(leque(&d, 2.8), d.to_vec());
    }

    #[test]
    fn leque_conflito_no_comeco_respeita_o_passo_e_o_zero() {
        // O exemplo do contrato: 0; 1,8; 7,4 vira 0; 2,8; 7,4.
        let f = leque(&[0.0, 1.8, 7.4], 2.8);
        assert!((f[0] - 0.0).abs() < 1e-9, "{f:?}");
        assert!((f[1] - 2.8).abs() < 1e-9, "{f:?}");
        assert!((f[2] - 7.4).abs() < 1e-9, "{f:?}");
    }

    #[test]
    fn leque_cinquenta_iguais_sai_em_passo_e_ordem() {
        let f = leque(&[0.0; 50], 2.8);
        assert_eq!(f.len(), 50);
        assert!(f[0].abs() < 1e-9);
        for par in f.windows(2) {
            assert!(par[1] - par[0] >= 2.8 - 1e-9, "{par:?}");
        }
    }

    #[test]
    fn leque_qualquer_entrada_crescente_respeita_passo_e_zero() {
        let casos: [&[f64]; 3] = [
            &[0.0, 0.1, 0.2, 0.3, 9.0],
            &[3.0, 3.1, 3.2],
            &[0.0, 0.0, 0.0, 40.0, 40.5],
        ];
        for d in casos {
            let f = leque(d, 2.8);
            assert!(f[0] >= -1e-9, "{f:?}");
            for par in f.windows(2) {
                assert!(par[1] - par[0] >= 2.8 - 1e-9, "{f:?}");
            }
        }
    }

    #[test]
    fn letras_seguem_a_ordem_de_planilha() {
        assert_eq!(letra(0), "A");
        assert_eq!(letra(25), "Z");
        assert_eq!(letra(26), "AA");
        assert_eq!(letra(27), "AB");
    }

    #[test]
    fn rasgo_de_ponta_a_ponta_nao_passa_da_borda() {
        let r = Usinagem::Rasgo {
            face: Face::Principal,
            de: modelo::Ponto2::novo(Medida::de_mm(0.0).unwrap(), Medida::de_mm(580.0).unwrap()),
            ate: modelo::Ponto2::novo(Medida::de_mm(720.0).unwrap(), Medida::de_mm(580.0).unwrap()),
            largura: Medida::de_mm(6.0).unwrap(),
            profundidade: Medida::de_mm(8.0).unwrap(),
            origem: modelo::OrigemUsinagem::Receita,
        };
        let (xs, ys) = cotas_da_usinagem(&r);
        assert_eq!(xs, vec![0, 720_000]);
        assert_eq!(ys, vec![577_000, 583_000]);
    }

    /// Uma chapa de `medidas` (mm) num projeto com um móvel: o `apoio_de_teste` monta tudo.
    fn chapa_de(medidas: (f64, f64, f64)) -> (Projeto, Id<Movel>, Id<Chapa>) {
        use super::super::apoio_de_teste::{DEITADA, chapa, inserir, movel_vazio};
        let (mut p, m, material) = movel_vazio();
        let id = inserir(
            &mut p,
            chapa(m, material, modelo::Papel::Base, medidas, DEITADA, [0.0; 3]),
        );
        (p, m, id)
    }

    #[test]
    fn contorno_com_orcamento_zero_nao_fica_completo_e_com_o_inteiro_fica() {
        // Item 6 (7a1): sem orçamento a união não termina, e a função devolve `completo == false`.
        let (p, _, id) = chapa_de((720.0, 560.0, 18.0));
        let chapa = p.obter(id).expect("chapa");
        let (_, completo) = contorno_da_peca(chapa, 0);
        assert!(
            !completo,
            "sem orçamento, a união não pode dizer que terminou"
        );
        let (contorno, completo) = contorno_da_peca(chapa, ORCAMENTO_DE_COMPARACOES);
        assert!(
            completo,
            "com o orçamento inteiro, uma peça comum fica completa"
        );
        assert!(!contorno.is_empty(), "a peça tem contorno");
    }

    #[test]
    fn peca_de_um_micrometro_de_lado_da_aviso_de_contorno_vazio() {
        // Item 6 (7a1): 1 µm de lado passa da checagem de corpo e não tem contorno desenhável: o aviso sai.
        let (p, m, id) = chapa_de((0.001, 0.001, 18.0));
        let parametros = crate::vistas::ParametrosVista::default();
        let c = Construtor::novo(
            &parametros,
            crate::vistas::ids::TipoDeVista::MarcenariaFicha,
        );
        let v = gerar(c, &p, m, id);
        assert!(
            v.avisos
                .iter()
                .any(|a| a.codigo == CodigoDeAviso::PecaNaoDesenhada
                    && a.mensagem
                        == "O contorno da peça não pôde ser desenhado: confira as medidas dela."),
            "{:?}",
            v.avisos
        );
    }
}
