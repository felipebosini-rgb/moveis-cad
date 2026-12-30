//! Divisória e prateleira fixa pelo traço, dentro de um móvel simples da parede. Sem tela.
//!
//! [`por_peca`] lê o traço da caneta: em pé vira divisória vertical, deitado vira prateleira fixa,
//! no vão que contém o meio do traço. [`pecas_do_movel`] lista as divisórias e as prateleiras
//! como quem olha a parede as vê; [`corrigir_peca`] troca a medida (vão livre à esquerda da
//! divisória ou embaixo da prateleira) e [`tirar_peca`] tira a peça. Só móvel simples: os outros
//! recusam com a frase do Windows. Cada operação é uma transação com um passo de desfazer.

use chapas::geometria::caixa_envolvente;
use chapas::insercao::{FOLGA_MINIMA, FerramentaDaElevacao, ItensDoVao, VaoNaElevacao, vao_sob};
use chapas::limites::MEDIDA_MINIMA;
use chapas::vaos::{
    ErroDeVao, achar_vao_na_receita, dividir_vao_em, itens_do_vao, juntar_vao, por_prateleira_fixa,
    remover_item, vao_na_receita,
};
use chapas::{FonteIds, GeometriaDoVao, Pendencia, geometria_dos_vaos};
use croqui::elevacao::Face;
use modelo::{
    Chapa, Chave, Conteudo, Id, Item, Movel, Papel, Projeto, Receita, Registro, Sentido, Tamanho,
    TipoFrente, Vao,
};

use crate::avisos::mm;
use crate::na_face::{MovelDaFace, Visto, Volume, refazer, simples, vistos};
use crate::{LIMITE_MODULO_MM, medida_de_mm, recalcular_no_registro};

/// Frase do traço que não serve (poucos pontos, número inválido ou grande demais).
pub(crate) const MSG_RISCO: &str = "Esse risco não é válido. Risque de novo.";
/// Frase do traço com menos de 20 mm nos dois eixos.
const MSG_CURTO: &str = "O risco ficou curto demais. Risque de novo.";
/// Frase do traço que não é nem bem em pé nem bem deitado (menos de 2 para 1).
const MSG_PE_OU_DEITADO: &str = "Risque mais em pé ou mais deitado.";
/// Frase do traço cujo meio não cai em móvel nenhum da parede.
pub const MSG_DENTRO: &str = "Contorne o lugar do móvel num traço só. Um risco reto põe divisória ou prateleira dentro de um móvel.";
/// Frase da prateleira fixa num vão que tem prateleiras reguláveis: quem mexe nelas é o Windows.
const MSG_REGULAVEIS: &str = "Este vão tem prateleiras reguláveis. Mude no Axiordos do Windows.";
/// Frase do traço cujo meio cai numa chapa, nos pés ou fora de um vão livre.
const MSG_VAO: &str = "Risque dentro de um vão livre do móvel.";
/// Frase do móvel que não é simples (ou sem receita de um trecho): a tela do Windows cuida dele.
const MSG_WINDOWS: &str = "Mude este móvel no Axiordos do Windows.";
/// Frase do móvel que não está nesta parede.
const MSG_FORA: &str = "Esse móvel não está nesta parede.";
/// Frase da medida digitada que não é número.
const MSG_DIGITE: &str = "Digite uma medida.";
/// Frase da peça que já não está no móvel.
const MSG_SEM_PECA: &str = "Essa peça não está mais no móvel.";
/// Frase da medida digitada igual à atual.
const MSG_JA_E: &str = "Essa medida já é essa.";
/// Frase de falha da transação de mudar o móvel.
const MSG_MUDANCA: &str = "Não foi possível mudar o móvel";
/// Frase da divisória que faria sumir um vão de dentro.
const MSG_NAO_CABEM: &str = "Com essa medida as divisões de dentro não cabem.";
/// Passo do traço: o vão livre é arredondado a 10 mm.
const PASSO_MM: f64 = 10.0;
/// Menor extensão do traço, em mm, nos dois eixos (o maior deles).
const TRACO_MINIMO_MM: f64 = 20.0;
/// Diferença a partir da qual a medida digitada é outra (menos que isso é a mesma).
const TOLERANCIA_MM: f64 = 0.05;
/// Folga, em mm, do retângulo do móvel na face: a borda da chapa que passa dela por até isso conta como dentro.
const FOLGA_DO_MOVEL: f64 = 0.5;

/// Qual peça de dentro do móvel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum IdDaPeca {
    /// A divisória em pé que divide em duas partes o vão de nó `vao`.
    Divisoria { vao: u32 },
    /// A prateleira fixa de nó `no`.
    Prateleira { no: u32 },
}

/// Uma divisória ou prateleira do móvel, como quem olha a parede a vê. Tudo em mm, na face
/// (`x` do canto esquerdo, `z` do piso acabado do nível).
#[derive(Clone, Debug, PartialEq)]
pub struct PecaDoMovel {
    pub peca: IdDaPeca,
    pub x0: f64,
    pub x1: f64,
    pub z0: f64,
    pub z1: f64,
    /// O vão livre à esquerda da divisória ou embaixo da prateleira: a cota que se corrige.
    pub livre: f64,
    /// O que sai junto se ela for tirada (zero na prateleira).
    pub leva: LevaJunto,
    /// Se existe no móvel a chapa que o motor fez para ela. Divisória ou prateleira que não cabe
    /// fica na lista sem chapa (`false`).
    pub cabe: bool,
}

/// O que sai junto com uma divisória se ela for tirada: as prateleiras e as divisões de dentro
/// (como o Windows), e as portas e frentes fixas que cobriam as partes (duas portas, uma por
/// parte, viram uma só: a regra do Windows). Aberto não conta.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LevaJunto {
    pub prateleiras: u32,
    pub divisorias: u32,
    pub portas: u32,
    pub frentes_fixas: u32,
}

impl LevaJunto {
    /// Se nada sai junto.
    pub fn nada(&self) -> bool {
        self.prateleiras == 0 && self.divisorias == 0 && self.portas == 0 && self.frentes_fixas == 0
    }
}

/// Uma chapa do móvel que não é a de nenhuma peça de `pecas` (divisória ou prateleira que sobra,
/// como a de um balcão com reguláveis ou a de um vão dividido em três partes), em mm na face.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ContornoDeDentro {
    pub x0: f64,
    pub x1: f64,
    pub z0: f64,
    pub z1: f64,
}

/// Uma chapa da caixa do móvel (lateral, base, tampo, travessa, rodapé...), em mm na face.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChapaDaCaixa {
    pub contorno: ContornoDeDentro,
    /// `true` quando a chapa é vista de frente (o menor lado passa da espessura + 0,5 mm): o rodapé e o
    /// reforço de canto, que aparecem mais claros. `false` quando é vista de topo (lateral, base...).
    pub de_frente: bool,
}

/// O que `por_peca` fez: o móvel, a peça nova e as pendências do motor.
#[derive(Clone, Debug)]
pub struct PecaPosta {
    pub movel: Id<Movel>,
    pub peca: IdDaPeca,
    pub pendencias: Vec<Pendencia>,
}

/// As divisórias e as prateleiras fixas do móvel `movel`. Móvel que não é simples devolve lista
/// vazia (quem mexe nele é o Windows).
pub fn pecas_do_movel(
    projeto: &Projeto,
    face: &Face,
    movel: Id<Movel>,
) -> Result<Vec<PecaDoMovel>, String> {
    let m = movel_na_face(projeto, face, movel)?;
    let Some(receita) = receita_de_simples(projeto, movel) else {
        return Ok(Vec::new());
    };
    pecas_na_receita(projeto, &receita, &m)
}

/// Um móvel da face com as suas divisórias e prateleiras fixas (ver `pecas_do_movel`). Móvel que não é simples, ou
/// com erro de geometria, tem `pecas` vazia.
#[derive(Clone, Debug, PartialEq)]
pub struct PecasNaFace {
    pub movel: MovelDaFace,
    pub pecas: Vec<PecaDoMovel>,
    /// Chapas de divisória ou prateleira do móvel que não são de nenhuma peça de `pecas`.
    pub outras: Vec<ContornoDeDentro>,
    /// As chapas da caixa do móvel (ver `ChapaDaCaixa`), também para móvel que não é simples.
    pub caixa: Vec<ChapaDaCaixa>,
}

/// As peças de todos os móveis da face, na ordem de `moveis_da_face`. A face é refeita do projeto uma vez, e a
/// lista de móveis (`vistos`) sai uma vez: a vista da parede não refaz nada a cada móvel.
pub fn pecas_da_face(projeto: &Projeto, face: &Face) -> Result<Vec<PecasNaFace>, String> {
    let face = refazer(projeto, face)?;
    Ok(vistos(projeto, &face)?
        .into_iter()
        .map(|v| {
            let com_chave = receita_de_simples(projeto, v.m.movel)
                .and_then(|receita| pecas_e_chaves(projeto, &receita, &v.m).ok())
                .unwrap_or_default();
            let chaves: Vec<Chave> = com_chave.iter().map(|(_, k)| k.clone()).collect();
            let outras = contornos_de_dentro(projeto, &v, &chaves);
            let caixa = chapas_da_caixa(projeto, &v);
            let pecas = com_chave.into_iter().map(|(p, _)| p).collect();
            PecasNaFace {
                movel: v.m,
                pecas,
                outras,
                caixa,
            }
        })
        .collect())
}

/// As chapas de divisória e de prateleira do móvel (fixa ou regulável) que não são as de `chaves`
/// (as das peças), levadas à face pela origem do móvel (`v.ox`, `v.oz`). Só as que cabem no
/// retângulo do móvel (folga de 0,5 mm); chapa que a geometria recusa é pulada.
fn contornos_de_dentro(projeto: &Projeto, v: &Visto, chaves: &[Chave]) -> Vec<ContornoDeDentro> {
    let mut saida: Vec<ContornoDeDentro> = projeto
        .chapas_do_movel(v.m.movel)
        .filter(|(_, c)| {
            matches!(
                c.papel,
                Papel::Divisoria | Papel::PrateleiraFixa | Papel::PrateleiraRegulavel
            )
        })
        .filter(|(_, c)| !c.chave().is_some_and(|k| chaves.contains(k)))
        .filter_map(|(_, c)| contorno_na_face(v, c))
        .filter(|k| dentro_do_movel(v, k))
        .collect();
    saida.sort_by(|a, b| a.x0.total_cmp(&b.x0).then(a.z0.total_cmp(&b.z0)));
    saida
}

/// A chapa `c` levada à face pela origem do móvel (`v.ox`, `v.oz`). `None` só se a geometria recusa a chapa.
fn contorno_na_face(v: &Visto, c: &Chapa) -> Option<ContornoDeDentro> {
    let b = caixa_envolvente(c).ok()?;
    Some(ContornoDeDentro {
        x0: v.ox + b.min[0].mm(),
        x1: v.ox + b.max[0].mm(),
        z0: v.oz + b.min[2].mm(),
        z1: v.oz + b.max[2].mm(),
    })
}

/// Se o retângulo `k` cai no retângulo do móvel, com a folga de `FOLGA_DO_MOVEL`.
fn dentro_do_movel(v: &Visto, k: &ContornoDeDentro) -> bool {
    let m = &v.m;
    k.x0 >= m.distancia - FOLGA_DO_MOVEL
        && k.x1 <= m.distancia + m.largura + FOLGA_DO_MOVEL
        && k.z0 >= m.base - FOLGA_DO_MOVEL
        && k.z1 <= m.base + m.altura + FOLGA_DO_MOVEL
}

/// Se o retângulo `k` cruza o do móvel, ou encosta nele, com a folga de `FOLGA_DO_MOVEL`: a chapa
/// que passa do móvel (tampo ajustado, lateral mais comprida) entra inteira.
fn cruza_o_movel(v: &Visto, k: &ContornoDeDentro) -> bool {
    let m = &v.m;
    k.x0 <= m.distancia + m.largura + FOLGA_DO_MOVEL
        && k.x1 >= m.distancia - FOLGA_DO_MOVEL
        && k.z0 <= m.base + m.altura + FOLGA_DO_MOVEL
        && k.z1 >= m.base - FOLGA_DO_MOVEL
}

/// As chapas da caixa do móvel `v` (ver `ChapaDaCaixa`), na face. Ordem: as de frente primeiro, depois
/// `x0`, depois `z0`. Retângulos iguais (as bordas a 0,01 mm, e o mesmo `de_frente`) viram um só. Rodapé e
/// reforço de canto entram sempre; as outras chapas só se são vistas de topo (o menor lado do retângulo tem
/// até a espessura da chapa mais 0,5 mm). A chapa que cruza o retângulo do móvel (ou encosta nele) entra
/// inteira, mesmo que passe dele (tampo ajustado).
fn chapas_da_caixa(projeto: &Projeto, v: &Visto) -> Vec<ChapaDaCaixa> {
    let mut todas: Vec<ChapaDaCaixa> = Vec::new();
    for (_, c) in projeto.chapas_do_movel(v.m.movel) {
        let sempre = match c.papel {
            Papel::Rodape | Papel::ReforcoDeCanto => true,
            Papel::LateralEsquerda
            | Papel::LateralDireita
            | Papel::Base
            | Papel::Tampo
            | Papel::TravessaFrontal
            | Papel::TravessaTraseira
            | Papel::Tamponamento => false,
            _ => continue,
        };
        let Some(contorno) = contorno_na_face(v, c) else {
            continue;
        };
        if !cruza_o_movel(v, &contorno) {
            continue;
        }
        let menor = (contorno.x1 - contorno.x0).min(contorno.z1 - contorno.z0);
        let de_frente = menor > c.espessura.mm() + FOLGA_DO_MOVEL;
        if !sempre && de_frente {
            continue;
        }
        todas.push(ChapaDaCaixa {
            contorno,
            de_frente,
        });
    }
    todas.sort_by(|a, b| {
        b.de_frente
            .cmp(&a.de_frente)
            .then(a.contorno.x0.total_cmp(&b.contorno.x0))
            .then(a.contorno.z0.total_cmp(&b.contorno.z0))
    });
    let mut unicas: Vec<ChapaDaCaixa> = Vec::new();
    for k in todas {
        let repetida = unicas
            .iter()
            .any(|u| u.de_frente == k.de_frente && mesmo_retangulo(&u.contorno, &k.contorno));
        if !repetida {
            unicas.push(k);
        }
    }
    unicas
}

/// Se os dois retângulos da face têm as quatro bordas a até 0,01 mm uma da outra.
fn mesmo_retangulo(a: &ContornoDeDentro, b: &ContornoDeDentro) -> bool {
    let perto = |x: f64, y: f64| (x - y).abs() <= 0.01;
    perto(a.x0, b.x0) && perto(a.x1, b.x1) && perto(a.z0, b.z0) && perto(a.z1, b.z1)
}

/// Põe uma divisória (risco em pé) ou uma prateleira fixa (risco deitado) no vão livre que contém o
/// meio do `traco` (pontos da caneta, em mm na face, na ordem). Um traço, uma peça, um desfazer.
pub fn por_peca(
    projeto: &mut Projeto,
    face: &Face,
    traco: &[[f64; 2]],
    ids: &mut dyn FonteIds,
) -> Result<(PecaPosta, Registro), String> {
    // 1. O traço tem pontos finitos, de módulo aceito, e pelo menos dois.
    if traco.len() < 2
        || !traco
            .iter()
            .flatten()
            .all(|v| v.is_finite() && v.abs() <= LIMITE_MODULO_MM)
    {
        return Err(MSG_RISCO.into());
    }
    // 2. Extensão nos dois eixos: o traço precisa ter pelo menos 20 mm em algum deles.
    let (x_min, x_max) = traco
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), p| {
            (a.min(p[0]), b.max(p[0]))
        });
    let (z_min, z_max) = traco
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), p| {
            (a.min(p[1]), b.max(p[1]))
        });
    let (lx, lz) = (x_max - x_min, z_max - z_min);
    if lx.max(lz) < TRACO_MINIMO_MM {
        return Err(MSG_CURTO.into());
    }
    // 3. Em pé (divisória) ou deitado (prateleira); ambíguo, recusa.
    let em_pe = lz >= 2.0 * lx;
    let deitado = lx >= 2.0 * lz;
    if !em_pe && !deitado {
        return Err(MSG_PE_OU_DEITADO.into());
    }
    // 4. Meio do traço: a média dos meios dos segmentos, pesada pelo comprimento de cada um.
    let (mut peso, mut soma_x, mut soma_z) = (0.0, 0.0, 0.0);
    for par in traco.windows(2) {
        let (a, b) = (par[0], par[1]);
        let c = (b[0] - a[0]).hypot(b[1] - a[1]);
        peso += c;
        soma_x += c * (a[0] + b[0]) / 2.0;
        soma_z += c * (a[1] + b[1]) / 2.0;
    }
    let meio = (soma_x / peso, soma_z / peso);

    // 5. O móvel: o que tem um volume que contém o meio, e o volume mais perto de quem olha (o
    // maior `d[1]` dos que contêm: `d` é o afastamento da parede); empate, o de menor número.
    let face = refazer(projeto, face)?;
    let escolhido = vistos(projeto, &face)?
        .into_iter()
        .filter_map(|v| {
            let profundidade = v
                .volumes
                .iter()
                .filter(|vol| contem_xz(vol, meio))
                .map(|vol| vol.d[1])
                .max_by(f64::total_cmp)?;
            Some((v.m, profundidade))
        })
        .max_by(|(a, da), (b, db)| da.total_cmp(db).then_with(|| b.movel.cmp(&a.movel)))
        .map(|(m, _)| m)
        .ok_or_else(|| MSG_DENTRO.to_string())?;
    let receita = receita_simples(projeto, escolhido.movel)?;

    // 6. O vão livre que contém o meio.
    let geos = geometria(projeto, &receita)?;
    let vaos = VaoNaElevacao::do_trecho(
        &geos,
        0,
        (-escolhido.distancia, -escolhido.base),
        |no, e| ItensDoVao::dos_itens(itens_do_vao(&receita, no), e),
    );
    let vao = vao_sob(&vaos, meio, 0.0)
        .ok_or_else(|| MSG_VAO.to_string())?
        .clone();

    // 7. Ferramenta e posição: o vão livre à esquerda (ou embaixo) fica com o meio do traço no
    // meio da chapa, arredondado a 10 mm e limitado às folgas.
    let (ferramenta, eixo, inicio) = if em_pe {
        (FerramentaDaElevacao::Vertical, meio.0, vao.min.0)
    } else {
        (FerramentaDaElevacao::Prateleira, meio.1, vao.min.1)
    };
    let espessura = vao.espessura.mm();
    let minimo = FOLGA_MINIMA.mm();
    let maximo = vao.extensao(ferramenta).mm() - espessura - minimo;
    let bruto = ((eixo - inicio - espessura / 2.0) / PASSO_MM).round() * PASSO_MM;
    let livre = if maximo >= minimo {
        bruto.clamp(minimo, maximo)
    } else {
        bruto
    };
    let medida = medida_de_mm(livre);

    // 7b. Prateleira fixa num vão com prateleiras reguláveis: a recusa vem antes do conferir do chapas.
    if !em_pe && tem_regulaveis(&receita, vao.no) {
        return Err(MSG_REGULAVEIS.into());
    }

    // 8. O vão conferido pelo chapas: a frase de recusa é a mesma do editor.
    vao.conferir(ferramenta, medida).map_err(|e| frase(&e))?;

    // 9 e 10. Na cópia da receita, a peça nova; o passo leva o nome do móvel.
    let nome = nome_do_movel(projeto, escolhido.movel);
    let mut nova = receita.clone();
    let (peca, passo) = if em_pe {
        dividir_vao_em(&mut nova, vao.no, Sentido::Vertical, medida, vao.espessura)
            .map_err(|e| frase(&e))?;
        (
            IdDaPeca::Divisoria { vao: vao.no },
            format!("Pôr divisória em {nome}"),
        )
    } else {
        let no =
            por_prateleira_fixa(&mut nova, vao.no, medida, vao.espessura).map_err(|e| frase(&e))?;
        (
            IdDaPeca::Prateleira { no },
            format!("Pôr prateleira em {nome}"),
        )
    };
    let (pendencias, registro) = mudar_receita(projeto, escolhido.movel, nova, &passo, ids)?;
    Ok((
        PecaPosta {
            movel: escolhido.movel,
            peca,
            pendencias,
        },
        registro,
    ))
}

/// Corrige a medida da peça `peca`: o vão livre à esquerda da divisória ou embaixo da prateleira
/// passa a ser `livre` (mm). Uma transação `Corrigir {nome}`; em erro o projeto fica como estava.
pub fn corrigir_peca(
    projeto: &mut Projeto,
    face: &Face,
    movel: Id<Movel>,
    peca: IdDaPeca,
    livre: f64,
    ids: &mut dyn FonteIds,
) -> Result<(Vec<Pendencia>, Registro), String> {
    // 1. Número finito, sem passar do limite; arredondado a 0,1 mm.
    if !(livre.is_finite() && livre.abs() <= LIMITE_MODULO_MM) {
        return Err(MSG_DIGITE.into());
    }
    let livre = decimo(livre);

    // 2. A peça tem de estar no móvel de agora.
    let m = movel_na_face(projeto, face, movel)?;
    let receita = receita_simples(projeto, movel)?;
    let pecas = pecas_na_receita(projeto, &receita, &m)?;
    let atual = pecas
        .iter()
        .find(|p| p.peca == peca)
        .ok_or_else(|| MSG_SEM_PECA.to_string())?;

    // 3. Medida igual à atual: nada a fazer.
    if (livre - atual.livre).abs() < TOLERANCIA_MM {
        return Err(MSG_JA_E.into());
    }

    let geos = geometria(projeto, &receita)?;
    let nome = nome_do_movel(projeto, movel);
    let passo = format!("Corrigir {nome}");
    match peca {
        IdDaPeca::Prateleira { no } => {
            // 4. Prateleira: confere o vão sem ela, e a altura do item vira `livre + espessura`.
            let vao_no = vao_com_item(&receita, no).ok_or_else(|| MSG_SEM_PECA.to_string())?;
            let g = geo_de(&geos, vao_no).ok_or_else(|| MSG_SEM_PECA.to_string())?;
            let sem_ela: Vec<Item> = itens_do_vao(&receita, vao_no)
                .iter()
                .filter(|i| i.no() != no)
                .cloned()
                .collect();
            let vao = na_face(g, &m, ItensDoVao::dos_itens(&sem_ela, g.espessura))
                .ok_or_else(|| MSG_SEM_PECA.to_string())?;
            vao.conferir(FerramentaDaElevacao::Prateleira, medida_de_mm(livre))
                .map_err(|e| frase(&e))?;
            let altura = Tamanho::Fixo(medida_de_mm(livre + g.espessura.mm()));
            let mut nova = receita.clone();
            if !trocar_altura(&mut nova, vao_no, no, altura) {
                return Err(MSG_SEM_PECA.into());
            }
            mudar_receita(projeto, movel, nova, &passo, ids)
        }
        IdDaPeca::Divisoria { vao: d_no } => {
            // 5. Divisória: confere o vão dividido com a parte da esquerda (vazia se dividida).
            let d_vao = vao_na_receita(&receita, d_no).ok_or_else(|| MSG_SEM_PECA.to_string())?;
            let Conteudo::Dividido { partes, .. } = &d_vao.conteudo else {
                return Err(MSG_SEM_PECA.into());
            };
            let [esquerda, _] = partes.as_slice() else {
                return Err(MSG_SEM_PECA.into());
            };
            let g_d = geo_de(&geos, d_no).ok_or_else(|| MSG_SEM_PECA.to_string())?;
            let itens_da_esquerda =
                ItensDoVao::dos_itens(itens_do_vao(&receita, esquerda.vao.no), g_d.espessura);
            let vao =
                na_face(g_d, &m, itens_da_esquerda).ok_or_else(|| MSG_SEM_PECA.to_string())?;
            vao.conferir(FerramentaDaElevacao::Vertical, medida_de_mm(livre))
                .map_err(|e| frase(&e))?;
            let mut nova = receita.clone();
            if !fixar_esquerda(&mut nova, d_no, medida_de_mm(livre)) {
                return Err(MSG_SEM_PECA.into());
            }
            // Depois da mudança: vão que existia e sumiu recusa; depois, cada vão de depois que
            // encolheu ou que não tinha geometria antes não pode ficar abaixo do mínimo. Dividido
            // na vertical não tem mínimo próprio (os filhos já são conferidos).
            let depois = geometria(projeto, &nova)?;
            for g_antes in &geos {
                if geo_de(&depois, g_antes.no).is_none() {
                    return Err(MSG_NAO_CABEM.to_string());
                }
            }
            for g_depois in &depois {
                let Some(vao_depois) = vao_na_receita(&nova, g_depois.no) else {
                    continue;
                };
                let dividido = match &vao_depois.conteudo {
                    Conteudo::Dividido {
                        sentido: Sentido::Vertical,
                        ..
                    } => continue,
                    Conteudo::Dividido { .. } => true,
                    Conteudo::Livre(_) => false,
                };
                let largura_depois = g_depois.x.1.mm() - g_depois.x.0.mm();
                let encolheu = geo_de(&geos, g_depois.no)
                    .is_some_and(|g| largura_depois < g.x.1.mm() - g.x.0.mm());
                if geo_de(&geos, g_depois.no).is_some() && !encolheu {
                    continue;
                }
                let tem_itens =
                    ItensDoVao::dos_itens(itens_do_vao(&nova, g_depois.no), g_depois.espessura)
                        .tem_itens();
                let minimo = if dividido || tem_itens {
                    MEDIDA_MINIMA.mm()
                } else {
                    FOLGA_MINIMA.mm()
                };
                if largura_depois < minimo {
                    return Err(format!(
                        "Com essa medida um vão ficaria com {} mm de largura. O mínimo é {} mm.",
                        mm(largura_depois),
                        mm(minimo)
                    ));
                }
            }
            mudar_receita(projeto, movel, nova, &passo, ids)
        }
    }
}

/// Tira a peça `peca` do móvel. Prateleira: só ela. Divisória: junta o vão e tira o que há dentro
/// (como o Windows). Uma transação; em erro o projeto fica como estava.
pub fn tirar_peca(
    projeto: &mut Projeto,
    face: &Face,
    movel: Id<Movel>,
    peca: IdDaPeca,
    ids: &mut dyn FonteIds,
) -> Result<(Vec<Pendencia>, Registro), String> {
    let m = movel_na_face(projeto, face, movel)?;
    let receita = receita_simples(projeto, movel)?;
    let pecas = pecas_na_receita(projeto, &receita, &m)?;
    if !pecas.iter().any(|p| p.peca == peca) {
        return Err(MSG_SEM_PECA.into());
    }
    let nome = nome_do_movel(projeto, movel);
    let mut nova = receita.clone();
    let passo = match peca {
        IdDaPeca::Prateleira { no } => {
            remover_item(&mut nova, no).map_err(|e| frase(&e))?;
            format!("Tirar prateleira de {nome}")
        }
        IdDaPeca::Divisoria { vao } => {
            juntar_vao(&mut nova, vao).map_err(|e| frase(&e))?;
            format!("Tirar divisória de {nome}")
        }
    };
    mudar_receita(projeto, movel, nova, &passo, ids)
}

/// A frase da tela para um erro de vão: a mesma de `chapas`, com a primeira letra maiúscula e
/// ponto no fim (se ainda não tem).
fn frase(erro: &ErroDeVao) -> String {
    let texto = erro.to_string();
    let mut chars = texto.chars();
    let mut saida = match chars.next() {
        Some(c) => c.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    };
    if !saida.ends_with('.') {
        saida.push('.');
    }
    saida
}

/// Arredonda a 0,1 mm (como `corrigir.rs`, que não é visível daqui).
fn decimo(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

/// Se o meio `(x, z)` cai no volume, em `x` e `z` (bordas incluídas).
fn contem_xz(vol: &Volume, (x, z): (f64, f64)) -> bool {
    x >= vol.x[0] && x <= vol.x[1] && z >= vol.z[0] && z <= vol.z[1]
}

/// O nome do móvel para o passo de desfazer.
pub(crate) fn nome_do_movel(projeto: &Projeto, movel: Id<Movel>) -> String {
    projeto
        .obter(movel)
        .map(|mv| mv.nome.clone())
        .unwrap_or_default()
}

/// A base comum: a face refeita do projeto e a linha do móvel nela. Móvel fora da parede recusa.
pub(crate) fn movel_na_face(
    projeto: &Projeto,
    face: &Face,
    movel: Id<Movel>,
) -> Result<MovelDaFace, String> {
    let face = refazer(projeto, face)?;
    vistos(projeto, &face)?
        .into_iter()
        .map(|v| v.m)
        .find(|m| m.movel == movel)
        .ok_or_else(|| MSG_FORA.to_string())
}

/// A receita do móvel, se ele é simples (e tem um trecho só). `None` se não é.
fn receita_de_simples(projeto: &Projeto, movel: Id<Movel>) -> Option<Receita> {
    projeto
        .obter(movel)
        .filter(|mv| simples(mv))
        .and_then(|mv| mv.receita.clone())
}

/// A receita do móvel simples; móvel que não é simples recusa com a frase do Windows.
fn receita_simples(projeto: &Projeto, movel: Id<Movel>) -> Result<Receita, String> {
    receita_de_simples(projeto, movel).ok_or_else(|| MSG_WINDOWS.to_string())
}

/// Os vãos do móvel como o motor os calcula (`chapas::geometria_dos_vaos`).
fn geometria(projeto: &Projeto, receita: &Receita) -> Result<Vec<GeometriaDoVao>, String> {
    geometria_dos_vaos(receita, projeto)
        .map_err(|e| format!("Não foi possível ler este móvel: {e}"))
}

/// O vão de geometria `g`, levado à face pela origem do móvel (`x` = distância + x do móvel,
/// `z` = base + z do móvel). `None` se não tem extensão.
fn na_face(g: &GeometriaDoVao, m: &MovelDaFace, itens: ItensDoVao) -> Option<VaoNaElevacao> {
    VaoNaElevacao::da_geometria(g, (-m.distancia, -m.base), itens)
}

/// A geometria do vão `no`, se o motor a deu.
fn geo_de(geos: &[GeometriaDoVao], no: u32) -> Option<&GeometriaDoVao> {
    geos.iter().find(|g| g.no == no)
}

/// Todo vão da receita (de todos os trechos), em qualquer profundidade.
fn todos_os_vaos(receita: &Receita) -> Vec<&Vao> {
    fn visitar<'a>(vao: &'a Vao, saida: &mut Vec<&'a Vao>) {
        saida.push(vao);
        if let Conteudo::Dividido { partes, .. } = &vao.conteudo {
            for p in partes {
                visitar(&p.vao, saida);
            }
        }
    }
    let mut saida = Vec::new();
    for t in &receita.trechos {
        visitar(&t.interior, &mut saida);
    }
    saida
}

/// O vão livre que tem o item de nó `no` dentro.
fn vao_com_item(receita: &Receita, no: u32) -> Option<u32> {
    todos_os_vaos(receita)
        .into_iter()
        .find_map(|v| match &v.conteudo {
            Conteudo::Livre(itens) if itens.iter().any(|i| i.no() == no) => Some(v.no),
            _ => None,
        })
}

/// Se o vão de nó `no` é livre e tem prateleiras reguláveis (o Windows cuida delas).
fn tem_regulaveis(receita: &Receita, no: u32) -> bool {
    todos_os_vaos(receita).into_iter().any(|v| {
        v.no == no
            && matches!(&v.conteudo, Conteudo::Livre(itens) if itens
                .iter()
                .any(|i| matches!(i, Item::PrateleirasRegulaveis { .. })))
    })
}

/// Quantas prateleiras saem junto com um vão: a fixa conta 1, a regulável a quantidade.
fn prateleiras_de_dentro(vao: &Vao) -> u32 {
    match &vao.conteudo {
        Conteudo::Livre(itens) => itens
            .iter()
            .map(|i| match i {
                Item::PrateleiraFixa { .. } => 1,
                Item::PrateleirasRegulaveis { quantidade, .. } => u32::from(*quantidade),
                _ => 0,
            })
            .sum(),
        Conteudo::Dividido { partes, .. } => {
            partes.iter().map(|p| prateleiras_de_dentro(&p.vao)).sum()
        }
    }
}

/// Quantas divisões saem junto com um vão: cada vão dividido conta `partes − 1`, e as de dentro.
fn divisorias_de_dentro(vao: &Vao) -> u32 {
    match &vao.conteudo {
        Conteudo::Livre(_) => 0,
        Conteudo::Dividido { partes, .. } => {
            u32::try_from(partes.len())
                .unwrap_or(u32::MAX)
                .saturating_sub(1)
                + partes
                    .iter()
                    .map(|p| divisorias_de_dentro(&p.vao))
                    .sum::<u32>()
        }
    }
}

/// As divisórias (vãos divididos em duas partes na vertical) e as prateleiras fixas (dos vãos
/// livres), na face, na ordem de `x0` e depois `z0`.
fn pecas_na_receita(
    projeto: &Projeto,
    receita: &Receita,
    m: &MovelDaFace,
) -> Result<Vec<PecaDoMovel>, String> {
    Ok(pecas_e_chaves(projeto, receita, m)?
        .into_iter()
        .map(|(p, _)| p)
        .collect())
}

/// As peças da receita, cada uma com a chave da chapa que o motor faz para ela (trecho 0, índice 0):
/// a divisória leva o nó da primeira parte; a prateleira fixa, o nó do item.
fn pecas_e_chaves(
    projeto: &Projeto,
    receita: &Receita,
    m: &MovelDaFace,
) -> Result<Vec<(PecaDoMovel, Chave)>, String> {
    let geos = geometria(projeto, receita)?;
    let vaos = todos_os_vaos(receita);
    let chapas: Vec<Chave> = projeto
        .chapas_do_movel(m.movel)
        .filter_map(|(_, c)| c.chave().cloned())
        .collect();
    let mut pecas = Vec::new();

    for vao in &vaos {
        let Conteudo::Dividido {
            sentido: Sentido::Vertical,
            partes,
        } = &vao.conteudo
        else {
            continue;
        };
        let [esquerda, _] = partes.as_slice() else {
            continue;
        };
        let Some(g_d) = geo_de(&geos, vao.no) else {
            continue;
        };
        let Some(d) = na_face(g_d, m, ItensDoVao::default()) else {
            continue;
        };
        // A parte da esquerda sem geometria (não cabe no vão) continua na lista: com medida fixa,
        // a cota é essa; proporcional, o vão livre é 0. Assim a divisória pode ser corrigida e
        // tirada.
        let livre = match geo_de(&geos, esquerda.vao.no) {
            Some(g_e) => {
                let itens = ItensDoVao::dos_itens(itens_do_vao(receita, g_e.no), g_e.espessura);
                let Some(e) = na_face(g_e, m, itens) else {
                    continue;
                };
                e.largura.mm()
            }
            None => match esquerda.tamanho {
                Tamanho::Fixo(l) => l.mm(),
                _ => 0.0,
            },
        };
        let x0 = d.min.0 + livre;
        let chave = Chave::no_trecho(0, esquerda.vao.no, Papel::Divisoria, 0);
        let (portas, frentes_fixas) = frentes_que_saem(receita, vao.no);
        let peca = PecaDoMovel {
            peca: IdDaPeca::Divisoria { vao: vao.no },
            x0,
            x1: x0 + d.espessura.mm(),
            z0: d.min.1,
            z1: d.max.1,
            livre,
            leva: LevaJunto {
                prateleiras: partes.iter().map(|p| prateleiras_de_dentro(&p.vao)).sum(),
                divisorias: partes.iter().map(|p| divisorias_de_dentro(&p.vao)).sum(),
                portas,
                frentes_fixas,
            },
            cabe: chapas.contains(&chave),
        };
        pecas.push((peca, chave));
    }

    for vao in &vaos {
        let Conteudo::Livre(itens) = &vao.conteudo else {
            continue;
        };
        let Some(g) = geo_de(&geos, vao.no) else {
            continue;
        };
        let lidos = ItensDoVao::dos_itens(itens, g.espessura);
        let Some(v) = na_face(g, m, lidos.clone()) else {
            continue;
        };
        for p in &lidos.prateleiras_fixas {
            let chave = Chave::no_trecho(0, p.no, Papel::PrateleiraFixa, 0);
            let peca = PecaDoMovel {
                peca: IdDaPeca::Prateleira { no: p.no },
                x0: v.min.0,
                x1: v.max.0,
                z0: v.min.1 + p.base.mm(),
                z1: v.min.1 + p.topo.mm(),
                livre: p.base.mm(),
                leva: LevaJunto::default(),
                cabe: chapas.contains(&chave),
            };
            pecas.push((peca, chave));
        }
    }

    pecas.sort_by(|(a, _), (b, _)| a.x0.total_cmp(&b.x0).then(a.z0.total_cmp(&b.z0)));
    Ok(pecas)
}

/// Quantas portas e frentes fixas saem junto se a divisória `vao_no` for tirada: as frentes cujo
/// `no` some com `juntar_vao` (numa cópia da receita). Porta conta 1, par de portas 2, frente fixa
/// 1; aberto não conta. `(portas, frentes_fixas)`.
fn frentes_que_saem(receita: &Receita, vao_no: u32) -> (u32, u32) {
    let mut nova = receita.clone();
    if juntar_vao(&mut nova, vao_no).is_err() {
        return (0, 0);
    }
    let depois: Vec<u32> = nova
        .trechos
        .iter()
        .flat_map(|t| t.frentes.iter().map(|f| f.no))
        .collect();
    let (mut portas, mut frentes_fixas) = (0, 0);
    for f in receita.trechos.iter().flat_map(|t| t.frentes.iter()) {
        if depois.contains(&f.no) {
            continue;
        }
        match f.tipo {
            TipoFrente::Porta { .. } => portas += 1,
            TipoFrente::ParDePortas => portas += 2,
            TipoFrente::Fixa => frentes_fixas += 1,
            _ => {}
        }
    }
    (portas, frentes_fixas)
}

/// Na cópia, a altura da prateleira fixa `no` do vão livre `vao_no` vira `altura`. `false` se não
/// achou.
fn trocar_altura(receita: &mut Receita, vao_no: u32, no: u32, altura: Tamanho) -> bool {
    let Some(vao) = achar_vao_na_receita(receita, vao_no) else {
        return false;
    };
    let Conteudo::Livre(itens) = &mut vao.conteudo else {
        return false;
    };
    for item in itens.iter_mut() {
        if let Item::PrateleiraFixa { no: n, altura: a } = item
            && *n == no
        {
            *a = altura;
            return true;
        }
    }
    false
}

/// Na cópia, a parte da esquerda do vão `d_no` vira `Fixo(livre)` e a da direita `Proporcao(1)`.
/// `false` se o vão não está dividido em duas partes.
fn fixar_esquerda(receita: &mut Receita, d_no: u32, livre: modelo::Medida) -> bool {
    let Some(vao) = achar_vao_na_receita(receita, d_no) else {
        return false;
    };
    let Conteudo::Dividido { partes, .. } = &mut vao.conteudo else {
        return false;
    };
    let [esquerda, direita] = partes.as_mut_slice() else {
        return false;
    };
    esquerda.tamanho = Tamanho::Fixo(livre);
    direita.tamanho = Tamanho::Proporcao(1);
    true
}

/// Grava a receita nova numa transação, com as chapas recalculadas no mesmo registro. Em erro o
/// projeto fica como estava.
fn mudar_receita(
    projeto: &mut Projeto,
    movel: Id<Movel>,
    nova: Receita,
    passo: &str,
    ids: &mut dyn FonteIds,
) -> Result<(Vec<Pendencia>, Registro), String> {
    let ((), mut registro) = projeto
        .transacao(passo, |tx| {
            tx.alterar(movel, |mv: &mut Movel| mv.receita = Some(nova))?;
            Ok(())
        })
        .map_err(|e| format!("{MSG_MUDANCA}: {e}"))?;
    let pendencias = recalcular_no_registro(projeto, movel, &mut registro, ids, MSG_MUDANCA)?;
    Ok((pendencias, registro))
}
