//! A planta: parede cortada (contorno e hachura), aberturas (folha e arco da porta, três linhas
//! da janela), móveis em contorno com a frente marcada, eletrodomésticos gerados por código (o
//! símbolo de planta de cada receita), e o nome do ambiente.

use std::collections::{BTreeMap, HashMap, HashSet};

use modelo::{
    Abertura, Ambiente, Canto, Comodo, ETIQUETA_A_DEFINIR_COTA, Fase, Id, IdQualquer,
    ImpressaoDaParte, Lado, LadoPorta, Movel, Nivel, ObjetoMalha, Papel, Parede, ParteDaMalha,
    Passa, Projeto, Receita, SentidoAbertura, TipoAbertura, TipoDeCanto, TipoDeFolha,
    Transformacao, Usinagem, Uuid,
};

use super::construtor::{Construtor, Padrao, camadas};
use super::geo::{
    P, Poligono, TOL, area_com_sinal, area_dos_lacos_de_fora, caixa_dos_pontos, contorno_da_uniao,
    contorno_da_uniao_retangular, cruz, dist, dot, mul, norma, soma, sub,
};
use super::ids::TipoDeVista;
use super::movel::{
    CaixaDoMovel, caixa_das_chapas, caixa_do_movel, contorno_na_planta, faixa_z, gira_so_em_z,
};
use super::parede::{
    ParedeGeo, Vao, e_de_comprimento_zero, intervalos_dos_vaos, juntar_com, parede_do_nivel,
    paredes_do_nivel, paredes_sem_juncao, pecas_da_parede, vaos_por_parede,
};
use super::rotulos::{
    ALTURA_MINIMA_ETIQUETA_PAPEL_MM, Etiqueta, RotuloCandidato, escrever_etiquetas,
};
use super::{
    AvisoDaVista, CodigoDeAviso, Escopo, EstiloDeHachura, EtiquetasDeComodo, ParametrosVista, Vista,
};

/// Espessura da folha da porta desenhada em planta, em mm.
const ESPESSURA_DA_FOLHA: f64 = 40.0;

/// Meia medida, em mm, da cruz que marca a ponta de uma parede de comprimento zero na planta (S8).
const MEIA_MARCA_DA_PAREDE_SEM_CORPO: f64 = 100.0;

/// O nível e os ambientes desenhados (em ordem de `Id`).
pub(crate) type EscopoResolvido = (Option<Id<Nivel>>, Vec<Id<Ambiente>>);

/// Resolve o escopo: o nível e os ambientes desenhados (em ordem de `Id`).
pub(crate) fn resolver_escopo(
    projeto: &Projeto,
    escopo: Escopo,
) -> Result<EscopoResolvido, AvisoDaVista> {
    match escopo {
        Escopo::Ambiente(id) => match projeto.obter(id) {
            Some(a) => Ok((a.nivel, vec![id])),
            None => Err(AvisoDaVista {
                codigo: CodigoDeAviso::ObjetoInexistente,
                objeto: Some(IdQualquer::de(id)),
                mensagem: "O ambiente pedido não existe no projeto.".to_owned(),
            }),
        },
        Escopo::Predio => Err(AvisoDaVista {
            codigo: CodigoDeAviso::VistaInvalida,
            objeto: None,
            mensagem: "O prédio inteiro só tem corte; a planta pede um nível ou um ambiente."
                .to_owned(),
        }),
        Escopo::Nivel(nivel) => {
            if let Some(n) = nivel
                && projeto.obter(n).is_none()
            {
                return Err(AvisoDaVista {
                    codigo: CodigoDeAviso::ObjetoInexistente,
                    objeto: Some(IdQualquer::de(n)),
                    mensagem: "O nível pedido não existe no projeto.".to_owned(),
                });
            }
            // S3: ambiente sem nível conta como do nível mais baixo (o mesmo do forro e do R4).
            let mais_baixo = nivel_mais_baixo(projeto);
            let ids = projeto
                .ambientes()
                .iter()
                .filter(|(_, a)| {
                    a.nivel == nivel
                        || (a.nivel.is_none() && nivel.is_some() && nivel == mais_baixo)
                })
                .map(|(id, _)| id)
                .collect();
            Ok((nivel, ids))
        }
    }
}

/// O nível mais baixo do projeto (pela cota e pela ordem). É o nível que vale para o escopo sem
/// nível: onde a detecção de cômodos põe os cômodos dos ambientes sem nível (mesmo critério de
/// `niveis_em_ordem_de_cota` no editor). Usado pela planta de forro, pela paginação e pelo corte.
pub(crate) fn nivel_mais_baixo(projeto: &Projeto) -> Option<Id<Nivel>> {
    projeto.vista().nivel_mais_baixo()
}

/// Nível de planta de uma parede (S3): o próprio ou o do ambiente, e, sem nível, o nível mais baixo
/// do projeto (a mesma regra do forro e do R4). Sem níveis no projeto, `None`.
pub(crate) fn nivel_de_planta_da_parede(projeto: &Projeto, p: &Parede) -> Option<Id<Nivel>> {
    projeto
        .vista()
        .nivel_da_parede(p)
        .or_else(|| nivel_mais_baixo(projeto))
}

pub(crate) fn vista_vazia(c: Construtor<'_>) -> Vista {
    Vista {
        documento: c.doc,
        avisos: c.avisos,
        paredes: 0,
        aberturas: 0,
        moveis: 0,
        cotas: 0,
        origens: c.origens,
    }
}

fn camada_da_parede(f: Fase) -> &'static str {
    match f {
        Fase::Existente => camadas::PAREDE,
        Fase::Demolir => camadas::PAREDE_DEMOLIR,
        Fase::Construir => camadas::PAREDE_CONSTRUIR,
    }
}

pub(crate) fn padrao_da_parede(p: &ParametrosVista, f: Fase) -> Option<Padrao> {
    let esp = 2.0 * p.escala_valida();
    match p.hachura {
        EstiloDeHachura::Nenhuma => None,
        EstiloDeHachura::Solida => Some(Padrao::Solido),
        EstiloDeHachura::Diagonal => Some(match f {
            Fase::Existente => Padrao::Diagonal {
                angulo: 45.0,
                espacamento: esp,
            },
            Fase::Demolir => Padrao::Diagonal {
                angulo: 135.0,
                espacamento: esp,
            },
            Fase::Construir => Padrao::Solido,
        }),
    }
}

/// Gera a planta do escopo.
///
/// Desenha as paredes (cortadas), as aberturas delas e os móveis dos ambientes do escopo, mais o
/// nome (e a área, quando há cômodo) de cada ambiente. Objeto com problema fica de fora com um
/// [`AvisoDaVista`]; escopo que não existe dá um documento vazio com aviso.
pub fn gerar_planta(projeto: &Projeto, escopo: Escopo, parametros: &ParametrosVista) -> Vista {
    gerar_planta_com_caixas_p99(projeto, escopo, parametros, &BTreeMap::new())
}

/// Como [`gerar_planta`], recebendo opcionalmente as caixas P99 (em mm, no espaço local do bloco)
/// vindas dos laudos dos blocos em quarentena para projetar o contorno tracejado laranja.
pub fn gerar_planta_com_caixas_p99(
    projeto: &Projeto,
    escopo: Escopo,
    parametros: &ParametrosVista,
    caixas_p99: &BTreeMap<Id<ObjetoMalha>, [f64; 6]>,
) -> Vista {
    let mut c = Construtor::novo(parametros, TipoDeVista::Planta);
    let (nivel, ambientes) = match resolver_escopo(projeto, escopo) {
        Ok(r) => r,
        Err(a) => {
            c.avisos.push(a);
            return vista_vazia(c);
        }
    };
    let todas = paredes_do_nivel(
        projeto,
        nivel,
        Some(&ambientes),
        &parametros.limites,
        &mut c.avisos,
    );
    let conjunto: HashSet<Id<Ambiente>> = ambientes.iter().copied().collect();
    // As fatias de nó das paredes de outro ambiente vão para a desenhada de menor índice do nó.
    let desenhadas_donas =
        super::no_de_paredes::so_as_desenhadas(&todas, |g| conjunto.contains(&g.ambiente));
    let desenhadas: Vec<&ParedeGeo> = desenhadas_donas.iter().collect();
    let vaos = vaos_por_parede(projeto, &desenhadas, &mut c.avisos);
    let mut n_aberturas = 0usize;

    // As peças de cada parede e a união delas.
    let mut polis: Vec<Poligono> = Vec::new();
    let mut dono: Vec<(usize, usize)> = Vec::new(); // (parede, peça)
    for (i, g) in desenhadas.iter().enumerate() {
        let lista = vaos.get(&g.id).map(Vec::as_slice).unwrap_or(&[]);
        let intervalos = intervalos_dos_vaos(lista);
        for (k, pts) in pecas_da_parede(g, &intervalos).into_iter().enumerate() {
            if let Some(p) = Poligono::novo(pts) {
                polis.push(p);
                dono.push((i, k));
            }
        }
    }
    let mut trabalho = parametros.limites.max_trabalho;
    let (pedacos, completo) = contorno_da_uniao(&polis, &mut trabalho, 2000.0);
    if !completo {
        c.aviso(
            CodigoDeAviso::LimiteDeTrabalho,
            None,
            "O contorno das paredes passou do teto de trabalho: parte dele saiu sem o corte \
             das junções.",
        );
    }
    for pd in &pedacos {
        let (i, k) = dono[pd.poligono];
        let g = desenhadas[i];
        let id = c.id(
            g.id.uuid(),
            &format!("contorno.{k}.{}", pd.aresta),
            u32::try_from(pd.parte).unwrap_or(u32::MAX),
        );
        c.linha(id, camada_da_parede(g.fase), pd.a, pd.b);
    }
    // Hachura: uma por parede, com um contorno por peça.
    for (i, g) in desenhadas.iter().enumerate() {
        let Some(padrao) = padrao_da_parede(parametros, g.fase) else {
            continue;
        };
        let contornos: Vec<Vec<P>> = polis
            .iter()
            .zip(&dono)
            .filter(|(_, d)| d.0 == i)
            .map(|(p, _)| p.pts.clone())
            .collect();
        let id = c.id(g.id.uuid(), "hachura", 0);
        c.hachura(id, camadas::HACHURA, &contornos, padrao);
    }
    if parametros.eixos {
        for g in &desenhadas {
            let id = c.id(g.id.uuid(), "eixo", 0);
            c.linha(id, camadas::EIXO, g.inicio, g.ponto(g.comprimento, 0.0));
        }
    }
    // S8: a parede de comprimento zero (arquivo antigo) não tem corpo, mas a planta marca a ponta dela
    // com uma cruz, com o uuid da parede, para ela ser selecionada e apagada. A cruz vai na camada de
    // quarentena: é marca de revisão, que a tela mostra e a prancha não leva.
    for (id, p) in projeto.paredes().iter() {
        if !conjunto.contains(&p.ambiente)
            || !parede_do_nivel(projeto, p, nivel)
            || !e_de_comprimento_zero(p)
        {
            continue;
        }
        let (x, y) = (p.inicio.x, p.inicio.y);
        let r = MEIA_MARCA_DA_PAREDE_SEM_CORPO;
        let horizontal = c.id(id.uuid(), "parede.sem_corpo", 0);
        c.linha(horizontal, camadas::QUARENTENA, (x - r, y), (x + r, y));
        let vertical = c.id(id.uuid(), "parede.sem_corpo", 1);
        c.linha(vertical, camadas::QUARENTENA, (x, y - r), (x, y + r));
    }
    // Aberturas.
    for g in &desenhadas {
        if let Some(lista) = vaos.get(&g.id) {
            for vao in lista {
                n_aberturas += 1;
                desenhar_abertura(&mut c, g, vao);
            }
        }
    }
    // Objetos estruturais (pilares, vigas e lajes).
    desenhar_estruturais(&mut c, projeto, nivel);
    // Etiquetas da vista (D7): escritas por último, para desviar de textos e cotas já desenhados.
    let mut etiquetas: Vec<Etiqueta> = Vec::new();
    // Escadas e rampas.
    super::obra::desenhar_escadas_na_planta(&mut c, projeto, nivel, &mut etiquetas);
    // Pontos de instalação (NBR 5444).
    // Os símbolos dos pontos saem já; as etiquetas dos pontos vão para o fim (ver abaixo).
    super::pontos::desenhar_pontos_na_planta(&mut c, projeto, nivel, &desenhadas, &mut etiquetas);
    // Móveis.
    let n_moveis = if parametros.moveis {
        desenhar_moveis(&mut c, projeto, &conjunto)
    } else {
        0
    };
    // Eletrodomésticos gerados por código: o símbolo da receita (fora da quarentena, que segue com o
    // desenho dela). Como os móveis: a Planta Baixa do caderno sai sem eles (D7).
    if parametros.moveis {
        desenhar_eletros(&mut c, projeto, &conjunto);
    }
    // Blocos e partes em quarentena: contorno tracejado laranja da projeção da caixa.
    desenhar_quarentena(&mut c, projeto, &conjunto, caixas_p99);
    let n_paredes = desenhadas.len();
    let cotas = super::cotagem::cotas_da_planta(&mut c, projeto, &desenhadas, &vaos, &conjunto);
    // Etiquetas (D7): só as do caderno (nome do cômodo, área, nível e piso), e o código de cada
    // abertura. São as últimas, para desviar dos textos e das cotas que já estão no desenho.
    let esc = c.p.escala_valida();
    // Padrão da tela e da marcenaria: o nome (e a área) do ambiente, com anticolisão como as demais
    // etiquetas, para não cair sobre o texto das cotas (S6). R6: sem piso "A DEFINIR" e sem o nome do
    // cômodo gerado.
    if parametros.etiquetas == EtiquetasDeComodo::Ambiente {
        for &a in &ambientes {
            etiqueta_do_ambiente(projeto, a, &desenhadas, esc, &mut etiquetas);
        }
    }
    // Só o caderno escreve as etiquetas de cômodo (nome, área, nível e piso). O modo novo
    // (`SoAmbienteSemComodo`) não entra aqui: ele só nomeia ambiente sem cômodo, logo abaixo.
    let do_caderno = matches!(
        parametros.etiquetas,
        EtiquetasDeComodo::Caderno | EtiquetasDeComodo::PisoDoCaderno
    );
    if do_caderno {
        let nivel_txt = texto_do_nivel(projeto, nivel);
        for (cid, comodo) in projeto.comodos().iter() {
            // R5: sem nível (planta de ambiente sem nível), vale o cômodo de qualquer nível dos
            // ambientes do conjunto. Com nível, só o desse nível.
            let do_nivel = nivel.is_none_or(|n| comodo.nivel == n);
            if !do_nivel {
                continue;
            }
            if comodo.ambiente.is_some_and(|a| !conjunto.contains(&a)) {
                continue;
            }
            etiquetas_do_comodo(
                projeto,
                cid,
                comodo,
                esc,
                &nivel_txt,
                parametros.etiquetas,
                &mut etiquetas,
            );
        }
        // Ambiente sem cômodo: o nome dele (quando há cômodo, o nome é o do cômodo).
        for &a in &ambientes {
            let tem_comodo = projeto
                .comodos()
                .iter()
                .any(|(_, k)| k.ambiente == Some(a) && k.contorno.iter().all(|p| p.e_finito()));
            if !tem_comodo {
                etiqueta_do_ambiente_sem_comodo(projeto, a, &desenhadas, esc, &mut etiquetas);
            }
        }
    }
    // Modo da tela do croqui: nome só dos ambientes sem cômodo no nível (os cômodos são
    // nomeados pela tela, com área). Nível `None` conta cômodo de qualquer nível, como R5.
    if parametros.etiquetas == EtiquetasDeComodo::SoAmbienteSemComodo {
        for &a in &ambientes {
            let tem_comodo_no_nivel = projeto.comodos().iter().any(|(_, k)| {
                k.ambiente == Some(a)
                    && nivel.is_none_or(|n| k.nivel == n)
                    && k.contorno.iter().all(|p| p.e_finito())
            });
            if !tem_comodo_no_nivel {
                etiqueta_do_ambiente_sem_comodo(projeto, a, &desenhadas, esc, &mut etiquetas);
            }
        }
    }
    // Código de cada abertura (J1, P1): só nas plantas do caderno. A planta da tela e a da
    // marcenaria não o levam, como antes do PR (S6).
    if do_caderno {
        etiquetas_das_aberturas(projeto, &desenhadas, &vaos, esc, &mut etiquetas);
    }
    escrever_etiquetas(&mut c, &etiquetas);
    if let Some(conteudo) = parametros.legenda {
        desenhar_legenda_da_planta(&mut c, projeto, nivel, conteudo);
    }
    Vista {
        documento: c.doc,
        avisos: c.avisos,
        paredes: n_paredes,
        aberturas: n_aberturas,
        moveis: n_moveis,
        cotas,
        origens: c.origens,
    }
}

/// A planta do caderno (D7): a planta do escopo sem os móveis. Demolir e construir e pontos levam a
/// legenda da fase e dos tipos de ponto (`legenda`), e as cores das fases são as da planta.
pub fn gerar_planta_do_caderno(
    projeto: &Projeto,
    escopo: Escopo,
    conteudo: modelo::ConteudoDaPlanta,
    parametros: &ParametrosVista,
) -> Vista {
    let do_caderno = ParametrosVista {
        moveis: false,
        legenda: match conteudo {
            modelo::ConteudoDaPlanta::SemMoveis => None,
            outro => Some(outro),
        },
        ..parametros.clone()
    };
    gerar_planta(projeto, escopo, &do_caderno)
}

/// Os pontos do nível (`None` = o implícito), como a planta os desenha: os apoiados numa parede do
/// nível, e os de forro ou de piso de um cômodo do nível.
pub(crate) fn pontos_do_nivel(
    projeto: &Projeto,
    nivel: Option<Id<modelo::Nivel>>,
) -> Vec<&modelo::Ponto> {
    projeto
        .pontos()
        .iter()
        .filter(|(_, pt)| match pt.apoio {
            modelo::ApoioDoPonto::Parede { parede, .. } => projeto
                .obter(parede)
                .is_some_and(|p| nivel_de_planta_da_parede(projeto, p) == nivel),
            modelo::ApoioDoPonto::Forro { comodo, .. }
            | modelo::ApoioDoPonto::Piso { comodo, .. } => projeto
                .obter(comodo)
                .is_some_and(|c| nivel.is_none_or(|n| c.nivel == n)),
        })
        .map(|(_, pt)| pt)
        .collect()
}

/// Por que a projeção das paredes de um nível não serve de área (S5 da 2ª revisão do PR 144). Quem chama usa a
/// soma dos cômodos do nível, com aviso.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FalhaDaProjecao {
    /// O nível tem mais paredes que o teto da vista: algumas ficariam de fora da conta.
    Corte,
    /// O contorno externo não fecha (uma folga entre paredes): um laço ficou de fora.
    ContornoAberto,
    /// A área das paredes sai menor que a soma dos cômodos do nível, que cabem dentro do contorno: a união
    /// saiu errada (uma folga entre paredes, que o fechamento dos laços não pega).
    MenorQueOsComodos,
    /// A união passou do orçamento de trabalho: o contorno não foi fechado.
    LimiteDeTrabalho,
}

/// A área, em mm², da projeção das paredes de um nível no piso (R6 da revisão do PR 144): a união das
/// peças de cada parede, sem os vãos e sem as de fase Demolir, com as junções cortadas como na planta; a soma
/// dos laços de fora (o contorno externo, sem os cômodos). `Ok(None)` se o nível não tem parede (que conta).
/// `Err` com o motivo se a área não sairia certa: corte de paredes, contorno aberto ou orçamento estourado.
pub(crate) fn area_da_projecao_das_paredes(
    projeto: &Projeto,
    nivel: Option<Id<Nivel>>,
    limites: &super::LimitesDaVista,
) -> Result<Option<f64>, FalhaDaProjecao> {
    let mut avisos = Vec::new();
    // A área do carimbo fica com a regra de antes (sem a conta de nó): a correção do nó não a muda.
    let mut paredes = paredes_sem_juncao(projeto, nivel, None, limites, &mut avisos);
    juntar_com(&mut paredes, &mut avisos, false);
    if avisos
        .iter()
        .any(|a| matches!(a.codigo, CodigoDeAviso::LimiteDeObjetos))
    {
        return Err(FalhaDaProjecao::Corte);
    }
    let polis: Vec<Poligono> = paredes
        .iter()
        .filter(|g| g.fase != Fase::Demolir)
        .flat_map(|g| pecas_da_parede(g, &[]))
        .filter_map(Poligono::novo)
        .collect();
    if polis.is_empty() {
        return Ok(None);
    }
    let mut trabalho = limites.max_trabalho;
    let (pedacos, completo) = contorno_da_uniao(&polis, &mut trabalho, 2000.0);
    if !completo {
        return Err(FalhaDaProjecao::LimiteDeTrabalho);
    }
    let (area, abertos) = area_dos_lacos_de_fora(&pedacos);
    if abertos > 0 {
        return Err(FalhaDaProjecao::ContornoAberto);
    }
    Ok(Some(area))
}

/// Legenda da planta do caderno (D7, itens 4 e 5): uma linha por item, com um trecho na camada do
/// item e o texto ao lado. Fica à direita das paredes do nível, de cima para baixo, em mm de papel
/// (o tamanho do texto é o mínimo de 2,5 mm de papel).
fn desenhar_legenda_da_planta(
    c: &mut Construtor<'_>,
    projeto: &Projeto,
    nivel: Option<Id<modelo::Nivel>>,
    conteudo: modelo::ConteudoDaPlanta,
) {
    let itens: Vec<(&str, String)> = match conteudo {
        modelo::ConteudoDaPlanta::SemMoveis => return,
        modelo::ConteudoDaPlanta::DemolirEConstruir => vec![
            (camadas::PAREDE, "Existente".to_owned()),
            (camadas::PAREDE_DEMOLIR, "Demolir".to_owned()),
            (camadas::PAREDE_CONSTRUIR, "Construir".to_owned()),
        ],
        modelo::ConteudoDaPlanta::Pontos
        | modelo::ConteudoDaPlanta::Luz
        | modelo::ConteudoDaPlanta::Forca
        | modelo::ConteudoDaPlanta::DadosETv
        | modelo::ConteudoDaPlanta::Hidraulica => {
            let dados_em_folha = projeto.meta().dados_e_tv_em_folha_propria;
            let mut tipos: Vec<(&str, &str)> = pontos_do_nivel(projeto, nivel)
                .iter()
                .filter(|pt| conteudo.mostra_ponto(pt.tipo, dados_em_folha))
                .map(|pt| (pt.tipo.sigla(), pt.tipo.nome()))
                .collect();
            // Ordem fixa (a da sigla): a tabela de pontos não tem ordem estável entre execuções.
            tipos.sort_unstable();
            tipos.dedup();
            tipos
                .into_iter()
                .map(|(sigla, nome)| (camadas::PONTOS, format!("{sigla} - {nome}")))
                .collect()
        }
    };
    if itens.is_empty() {
        return;
    }
    let esc = c.p.escala_valida();
    let altura = super::rotulos::ALTURA_MINIMA_ETIQUETA_PAPEL_MM * esc;
    let passo = altura * 2.0;
    let comprimento = altura * 6.0;
    let mut x_max = f64::NEG_INFINITY;
    let mut y_max = f64::NEG_INFINITY;
    for (_, p) in projeto.paredes().iter() {
        if nivel_de_planta_da_parede(projeto, p) != nivel {
            continue;
        }
        for q in [p.inicio, p.fim] {
            x_max = x_max.max(q.x);
            y_max = y_max.max(q.y);
        }
    }
    if !x_max.is_finite() || !y_max.is_finite() {
        (x_max, y_max) = (0.0, 0.0);
    }
    let x0 = x_max + 30.0 * esc;
    let base = nivel.map_or_else(modelo::Uuid::nil, |n| n.uuid());
    for (k, (camada, texto)) in itens.iter().enumerate() {
        let y = y_max - (k as f64) * passo;
        let amostra = c.id(base, "legenda.amostra", k as u32);
        c.linha(amostra, camada, (x0, y), (x0 + comprimento, y));
        let rotulo = c.id(base, "legenda.texto", k as u32);
        c.texto(
            rotulo,
            (x0 + comprimento + altura, y),
            altura,
            texto,
            0.0,
            (0, 2),
        );
    }
}

/// Desenha pilares, vigas e lajes do nível em planta.
fn desenhar_estruturais(
    c: &mut Construtor<'_>,
    projeto: &Projeto,
    nivel: Option<Id<modelo::Nivel>>,
) {
    for (id, pilar) in projeto.pilares().iter() {
        if !nivel.is_none_or(|n| n == pilar.nivel) {
            continue;
        }
        let camada = camada_da_parede(pilar.fase);
        let ident = c.id(id.uuid(), "pilar", 0);
        if let Some(cantos) = pilar.cantos_retangulo() {
            let pts: Vec<P> = cantos.iter().map(|pt| (pt.x, pt.y)).collect();
            c.polilinha(ident, camada, &pts, true);
        } else if let modelo::PerfilPilar::Circular { centro, raio } = pilar.perfil {
            let segmentos = 24usize;
            let pts: Vec<P> = (0..segmentos)
                .map(|i| {
                    let a = (i as f64) * std::f64::consts::TAU / (segmentos as f64);
                    (centro.x + raio * a.cos(), centro.y + raio * a.sin())
                })
                .collect();
            c.polilinha(ident, camada, &pts, true);
        }
    }
    for (id, viga) in projeto.vigas().iter() {
        if !nivel.is_none_or(|n| n == viga.nivel) {
            continue;
        }
        if let Some(cantos) = viga.cantos_planta() {
            let pts: Vec<P> = cantos.iter().map(|pt| (pt.x, pt.y)).collect();
            let ident = c.id(id.uuid(), "viga", 0);
            c.polilinha(ident, camada_da_estrutura_acima(viga.fase), &pts, true);
        }
    }
    for (id, laje) in projeto.lajes().iter() {
        if !nivel.is_none_or(|n| n == laje.nivel) {
            continue;
        }
        let camada = camada_da_estrutura_acima(laje.fase);
        if laje.contorno.len() >= 3 {
            let pts: Vec<P> = laje.contorno.iter().map(|pt| (pt.x, pt.y)).collect();
            let ident = c.id(id.uuid(), "laje", 0);
            c.polilinha(ident, camada, &pts, true);
        }
        for (i, ab) in laje.aberturas.iter().enumerate() {
            if ab.len() >= 3 {
                let pts: Vec<P> = ab.iter().map(|pt| (pt.x, pt.y)).collect();
                let ident = c.id(id.uuid(), "laje_abertura", i as u32);
                c.polilinha(ident, camada, &pts, true);
            }
        }
    }
}

fn camada_da_estrutura_acima(f: Fase) -> &'static str {
    match f {
        Fase::Existente => camadas::LAJE,
        Fase::Demolir => camadas::PAREDE_DEMOLIR,
        Fase::Construir => camadas::PAREDE_CONSTRUIR,
    }
}

/// Porta (folha aberta e arco de giro), janela (três linhas) ou vão (nada além do corte). A porta com
/// `detalhe` de correr tem folhas paralelas à parede, sem arco; com duas folhas de giro (dupla), uma em
/// cada batente.
fn desenhar_abertura(c: &mut Construtor<'_>, g: &ParedeGeo, v: &Vao<'_>) {
    let base = v.id.uuid();
    let ab: &Abertura = v.abertura;
    match ab.tipo {
        TipoAbertura::Vao => {}
        TipoAbertura::Janela => {
            let meio = (g.f[0] + g.f[1]) / 2.0;
            for (k, f) in [g.f[0], meio, g.f[1]].into_iter().enumerate() {
                let id = c.id(base, "janela", k as u32);
                c.linha(id, camadas::ABERTURA, g.ponto(v.s0, f), g.ponto(v.s1, f));
            }
        }
        TipoAbertura::Porta => match &ab.detalhe {
            Some(d) if d.folha == TipoDeFolha::Correr => {
                desenhar_porta_de_correr(c, g, base, v, d.folhas);
            }
            Some(d) if d.folhas >= 2 => desenhar_porta_dupla(c, g, base, v, ab.sentido),
            _ => desenhar_porta_de_giro(c, g, base, v, ab.sentido),
        },
    }
}

/// Porta de giro: uma folha com dobradiça de um lado e o arco do fechado ao aberto. Sem sentido
/// definido, a porta abre para o lado de referência, dobradiça à esquerda.
fn desenhar_porta_de_giro(
    c: &mut Construtor<'_>,
    g: &ParedeGeo,
    base: Uuid,
    v: &Vao<'_>,
    sentido: Option<SentidoAbertura>,
) {
    let (dobradica, para_referencia) = sentido.map_or((LadoPorta::Esquerda, true), |s| {
        (s.dobradica, s.abre_para_referencia)
    });
    let ref_pos = g.referencia_positiva();
    // Quem olha do lado de referência vê o fim do eixo à sua esquerda quando esse lado é
    // `+n` (ver a convenção em `docs/cad2d-rastreio.md`).
    let dobradica_no_fim = (dobradica == LadoPorta::Esquerda) == ref_pos;
    let abre_para_mais_n = para_referencia == ref_pos;
    let sw = if abre_para_mais_n { 1.0 } else { -1.0 };
    let (s_h, para_livre) = if dobradica_no_fim {
        (v.s1, -1.0)
    } else {
        (v.s0, 1.0)
    };
    let largura = v.s1 - v.s0;
    // A dobradiça fica na face do lado para onde a folha gira.
    let f_h = if abre_para_mais_n { g.f[1] } else { g.f[0] };
    let h = g.ponto(s_h, f_h);
    let a = mul(g.u, para_livre); // sentido da folha fechada
    let b = mul(g.n, sw); // sentido da folha aberta
    folha_de_giro(c, base, 0, h, a, b, largura, true);
}

/// Porta de correr: as folhas correm paralelas à parede, sem arco. Uma folha cobre o vão; com duas, cada
/// uma cobre a sua metade, em trilhos diferentes da espessura da parede.
fn desenhar_porta_de_correr(
    c: &mut Construtor<'_>,
    g: &ParedeGeo,
    base: Uuid,
    v: &Vao<'_>,
    folhas: u8,
) {
    let n = u32::from(folhas.clamp(1, 2));
    let espessura_da_parede = g.f[1] - g.f[0];
    let meio = (v.s0 + v.s1) / 2.0;
    for k in 0..n {
        let (s_a, s_b) = match (n, k) {
            (1, _) => (v.s0, v.s1),
            (_, 0) => (v.s0, meio),
            _ => (meio, v.s1),
        };
        let f_a = g.f[0] + espessura_da_parede * (f64::from(k) + 0.5) / f64::from(n)
            - ESPESSURA_DA_FOLHA / 2.0;
        folha_na_parede(c, base, k, g, s_a, s_b, f_a);
    }
}

/// Porta dupla: uma folha em cada batente. Com sentido, cada folha gira com o arco para o lado dado.
/// Sem sentido (o lado de abertura não está no arquivo), as folhas ficam fechadas na parede, sem arco.
fn desenhar_porta_dupla(
    c: &mut Construtor<'_>,
    g: &ParedeGeo,
    base: Uuid,
    v: &Vao<'_>,
    sentido: Option<SentidoAbertura>,
) {
    let meio = (v.s0 + v.s1) / 2.0;
    match sentido {
        None => {
            let f_a = (g.f[0] + g.f[1]) / 2.0 - ESPESSURA_DA_FOLHA / 2.0;
            folha_na_parede(c, base, 0, g, v.s0, meio, f_a);
            folha_na_parede(c, base, 1, g, meio, v.s1, f_a);
        }
        Some(s) => {
            let abre_para_mais_n = s.abre_para_referencia == g.referencia_positiva();
            let sw = if abre_para_mais_n { 1.0 } else { -1.0 };
            let f_h = if abre_para_mais_n { g.f[1] } else { g.f[0] };
            let comprimento = (v.s1 - v.s0) / 2.0;
            let b = mul(g.n, sw);
            folha_de_giro(c, base, 0, g.ponto(v.s0, f_h), g.u, b, comprimento, true);
            folha_de_giro(
                c,
                base,
                1,
                g.ponto(v.s1, f_h),
                mul(g.u, -1.0),
                b,
                comprimento,
                true,
            );
        }
    }
}

/// Uma folha de giro: a dobradiça em `h`, a folha fechada na direção `a` (ao longo da parede) e aberta
/// na direção `b` (normal à parede), de `comprimento`. Com `com_arco`, o arco do fechado ao aberto.
#[allow(clippy::too_many_arguments)]
fn folha_de_giro(
    c: &mut Construtor<'_>,
    base: Uuid,
    k: u32,
    h: P,
    a: P,
    b: P,
    comprimento: f64,
    com_arco: bool,
) {
    let aberta = soma(h, mul(b, comprimento));
    // A folha aberta: um retângulo fino do lado do vão.
    let folha = vec![
        h,
        aberta,
        soma(aberta, mul(a, ESPESSURA_DA_FOLHA)),
        soma(h, mul(a, ESPESSURA_DA_FOLHA)),
    ];
    let id = c.id(base, "folha", k);
    c.polilinha(id, camadas::ABERTURA, &folha, true);
    if com_arco {
        // O arco do fechado ao aberto (anti-horário).
        let ang = |d: P| d.1.atan2(d.0).to_degrees().rem_euclid(360.0);
        let (ini, fim) = if cruz(a, b) > 0.0 {
            (ang(a), ang(b))
        } else {
            (ang(b), ang(a))
        };
        let id = c.id(base, "arco", k);
        c.arco(id, camadas::ABERTURA, h, comprimento, ini, fim);
    }
}

/// Um retângulo fino de folha na parede: de `s_a` a `s_b` ao longo do eixo, e de `f_a` por uma espessura
/// de folha no sentido da normal.
fn folha_na_parede(
    c: &mut Construtor<'_>,
    base: Uuid,
    k: u32,
    g: &ParedeGeo,
    s_a: f64,
    s_b: f64,
    f_a: f64,
) {
    let folha = vec![
        g.ponto(s_a, f_a),
        g.ponto(s_b, f_a),
        g.ponto(s_b, f_a + ESPESSURA_DA_FOLHA),
        g.ponto(s_a, f_a + ESPESSURA_DA_FOLHA),
    ];
    let id = c.id(base, "folha", k);
    c.polilinha(id, camadas::ABERTURA, &folha, true);
}

/// Os móveis dos ambientes: contorno, marca da frente e nome. Devolve quantos entraram.
fn desenhar_moveis(
    c: &mut Construtor<'_>,
    projeto: &Projeto,
    ambientes: &HashSet<Id<Ambiente>>,
) -> usize {
    let p = c.p;
    let mut feitos = 0usize;
    let mut cortados = 0usize;
    for (id, m) in projeto.moveis().iter() {
        if !ambientes.contains(&m.ambiente) {
            continue;
        }
        if feitos >= p.limites.max_moveis {
            cortados += 1;
            continue;
        }
        let Some((cantos, exato, z)) = movel_na_planta(c, projeto, id, m) else {
            continue;
        };
        feitos += 1;
        let acima = z.0 >= p.altura_de_corte;
        let camada = if acima {
            camadas::MOVEL_ACIMA
        } else {
            camadas::MOVEL
        };
        let base = id.uuid();
        // Móvel de L ou U (F2b): o contorno da união das caixas dos trechos, no lugar da caixa
        // envolvente. Móvel de um trecho, sem receita ou inclinado: a caixa de sempre.
        let em_trechos = exato
            && m.receita.as_ref().is_some_and(|r| r.trechos.len() > 1)
            && desenhar_trechos(c, projeto, id, m, camada);
        if !em_trechos {
            desenhar_caixa(c, id, camada, &cantos, exato);
        }
        if p.nomes_dos_moveis && !m.nome.is_empty() {
            let centro = mul(soma(cantos[0], cantos[2]), 0.5);
            let d = sub(cantos[1], cantos[0]);
            let mut rot = d.1.atan2(d.0).to_degrees();
            if !exato {
                rot = 0.0;
            }
            // Texto de cabeça para baixo não se lê: vira meia volta.
            let rot = {
                let r = rot.rem_euclid(360.0);
                if r > 90.0 + 1e-6 && r <= 270.0 + 1e-6 {
                    r - 180.0
                } else {
                    r
                }
            };
            let ident = c.id(base, "nome", 0);
            let altura = 2.0 * p.escala_valida();
            c.texto_centrado(ident, centro, altura, &m.nome, rot);
        }
    }
    if cortados > 0 {
        c.aviso(
            CodigoDeAviso::LimiteDeObjetos,
            None,
            format!(
                "Há mais de {} móveis; {cortados} ficaram de fora da vista.",
                p.limites.max_moveis
            ),
        );
    }
    feitos
}

/// O giro do objeto em torno de Z, em radianos (o ângulo do eixo X dele no plano): desempata a ordem da
/// planta quando o nome, o lugar e a receita são os mesmos.
fn giro_em_z(obj: &ObjetoMalha) -> f64 {
    let v = obj.posicao.aplicar_vetor([1.0, 0.0, 0.0]);
    v[1].atan2(v[0])
}

/// Os eletrodomésticos gerados por código (PR 6): o símbolo de planta da receita, na posição e no giro
/// do objeto. Vale o mesmo filtro de ambiente dos móveis. Quem está em quarentena não tem símbolo (segue
/// com o desenho de quarentena). Tracejado quando a base está no plano de corte ou acima dele, como nos
/// móveis de cima. O símbolo é uma função pura da receita, e a vista inteira já é guardada em cache pela
/// versão do modelo: uma planta com 50 eletrodomésticos não refaz nada a cada quadro.
fn desenhar_eletros(c: &mut Construtor<'_>, projeto: &Projeto, ambientes: &HashSet<Id<Ambiente>>) {
    let altura_de_corte = c.p.altura_de_corte;
    // A ordem é a do nome e da posição, e não a do identificador: os identificadores são sorteados a cada
    // projeto. O PDF junta traços seguidos do mesmo estilo, então a ordem mudava a contagem de desenhos
    // (12 ou 13 na planta do banheiro entre execuções).
    let mut eletros: Vec<(Id<ObjetoMalha>, &ObjetoMalha, [f64; 3])> = projeto
        .malhas()
        .iter()
        .filter(|(_, obj)| ambientes.contains(&obj.ambiente) && !obj.tem_quarentena())
        .map(|(id, obj)| (id, obj, obj.posicao.aplicar([0.0, 0.0, 0.0])))
        .collect();
    eletros.sort_by(|a, b| {
        a.1.nome
            .cmp(&b.1.nome)
            .then_with(|| {
                a.2.iter()
                    .zip(b.2.iter())
                    .map(|(x, y)| x.total_cmp(y))
                    .find(|o| o.is_ne())
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            // Empate (mesmo nome e mesmo lugar): a receita e depois o giro decidem, de modo que a ordem nunca
            // depende do sorteio (menor 4 da terceira rodada).
            .then_with(|| format!("{:?}", a.1.parametrico).cmp(&format!("{:?}", b.1.parametrico)))
            .then_with(|| giro_em_z(a.1).total_cmp(&giro_em_z(b.1)))
    });
    for (id, obj, origem) in eletros {
        let Some(receita) = obj.parametrico else {
            continue;
        };
        let pos = &obj.posicao;
        // A mesma guarda dos móveis: posição que não é finita ou passa de 1.000 km fica de fora, com
        // aviso; inclinado avisa (o símbolo sai no plano, sem a inclinação).
        let limite = modelo::COORDENADA_MAXIMA;
        // O aviso diz o nome da família: "Eletrodoméstico" para os eletros e o da louça para as louças
        // (menor 6 da terceira rodada).
        let nome = if objetos::grupo(&receita.tipo) == objetos::Grupo::Loucas {
            objetos::nome(&receita)
        } else {
            "Eletrodoméstico".to_owned()
        };
        if !pos.e_finita() || origem.iter().any(|v| v.abs() > limite) {
            c.aviso(
                CodigoDeAviso::NumeroNaoFinito,
                Some(IdQualquer::de(id)),
                format!(
                    "{nome} com posição que não é finita ou fora do limite de 1.000 km; ficou de fora da vista."
                ),
            );
            continue;
        }
        if !super::movel::gira_so_em_z(pos) {
            c.aviso(
                CodigoDeAviso::MovelInclinado,
                Some(IdQualquer::de(id)),
                format!(
                    "{nome} inclinado (não gira só em torno de Z): o símbolo sai na planta sem a inclinação."
                ),
            );
        }
        let acima = origem[2] >= altura_de_corte;
        let v = pos.aplicar_vetor([1.0, 0.0, 0.0]);
        let giro = v[1].atan2(v[0]).to_degrees();
        let no_mundo = |p: [f64; 2]| {
            let q = pos.aplicar([p[0], p[1], 0.0]);
            (q[0], q[1])
        };
        for (k, traco) in objetos::simbolo_planta(&receita).iter().enumerate() {
            let indice = u32::try_from(k).unwrap_or(u32::MAX);
            let ident = c.id(id.uuid(), "eletro", indice);
            match traco {
                objetos::Traco::Polilinha {
                    pontos,
                    fechada,
                    classe,
                } => {
                    let camada = camada_do_eletro(acima, *classe);
                    let pts: Vec<(f64, f64)> = pontos.iter().map(|&p| no_mundo(p)).collect();
                    c.polilinha(ident, camada, &pts, *fechada);
                }
                objetos::Traco::Circulo {
                    centro,
                    raio,
                    classe,
                } => {
                    let camada = camada_do_eletro(acima, *classe);
                    c.circulo(ident, camada, no_mundo(*centro), *raio);
                }
                objetos::Traco::Arco {
                    centro,
                    raio,
                    inicio_graus,
                    fim_graus,
                    classe,
                } => {
                    let camada = camada_do_eletro(acima, *classe);
                    c.arco(
                        ident,
                        camada,
                        no_mundo(*centro),
                        *raio,
                        inicio_graus + giro,
                        fim_graus + giro,
                    );
                }
            }
        }
    }
}

/// A camada de um traço de eletrodoméstico: contorno ou detalhe, e tracejada se está acima do corte.
fn camada_do_eletro(acima: bool, classe: objetos::ClasseDoTraco) -> &'static str {
    match (acima, classe) {
        (false, objetos::ClasseDoTraco::Contorno) => camadas::ELETRO,
        (false, objetos::ClasseDoTraco::Detalhe) => camadas::ELETRO_DETALHE,
        (true, objetos::ClasseDoTraco::Contorno) => camadas::ELETRO_ACIMA,
        (true, objetos::ClasseDoTraco::Detalhe) => camadas::ELETRO_DETALHE_ACIMA,
    }
}

/// O contorno (4 cantos), se é exato e a faixa de `z` do móvel, ou `None` (com aviso).
pub(crate) fn movel_na_planta(
    c: &mut Construtor<'_>,
    projeto: &Projeto,
    id: Id<Movel>,
    m: &Movel,
) -> Option<([P; 4], bool, (f64, f64))> {
    if !m.posicao.e_finita() {
        c.aviso(
            CodigoDeAviso::NumeroNaoFinito,
            Some(IdQualquer::de(id)),
            "Móvel com posição que não é finita (NaN ou infinito); ficou de fora da vista.",
        );
        return None;
    }
    let Some(caixa) = caixa_do_movel(projeto, id) else {
        c.aviso(
            CodigoDeAviso::MovelSemChapas,
            Some(IdQualquer::de(id)),
            "Móvel sem chapas com corpo (ou com número que não é finito); ficou de fora da vista.",
        );
        return None;
    };
    let (cantos, exato) = contorno_na_planta(&m.posicao, &caixa);
    let limite = modelo::COORDENADA_MAXIMA;
    if !cantos
        .iter()
        .all(|&p| super::geo::finito(p) && p.0.abs() <= limite && p.1.abs() <= limite)
    {
        c.aviso(
            CodigoDeAviso::NumeroNaoFinito,
            Some(IdQualquer::de(id)),
            "Móvel com posição fora do limite de 1.000 km (ou que estoura os números); ficou de fora \
da vista.",
        );
        return None;
    }
    if !exato {
        c.aviso(
            CodigoDeAviso::MovelInclinado,
            Some(IdQualquer::de(id)),
            "Móvel inclinado (não gira só em torno de Z): desenhado pela caixa envolvente.",
        );
    }
    let z = faixa_z(&m.posicao, &caixa);
    debug_assert!(gira_so_em_z(&m.posicao) == exato);
    Some((cantos, exato, z))
}

/// A caixa do móvel (um trecho, sem receita ou inclinado): o contorno de quatro cantos e, se é
/// exato, a marca da frente (uma linha paralela ao lado de `y` mínimo, um pouco para dentro).
fn desenhar_caixa(
    c: &mut Construtor<'_>,
    id: Id<Movel>,
    camada: &str,
    cantos: &[P; 4],
    exato: bool,
) {
    let base = id.uuid();
    let ident = c.id(base, "contorno", 0);
    c.polilinha(ident, camada, cantos, true);
    let largura = dist(cantos[0], cantos[1]);
    let profundidade = dist(cantos[0], cantos[3]);
    if exato && profundidade > TOL && largura > TOL {
        // A frente é o lado de `y` mínimo: uma linha paralela a ele, um pouco para dentro.
        let recuo = (profundidade * 0.08)
            .clamp(10.0, 60.0)
            .min(profundidade / 2.0);
        let para_dentro = mul(sub(cantos[3], cantos[0]), recuo / profundidade);
        let ident = c.id(base, "frente", 0);
        c.linha(
            ident,
            camada,
            soma(cantos[0], para_dentro),
            soma(cantos[1], para_dentro),
        );
    }
}

/// Um móvel de L ou U (F2b): o contorno da união das caixas de cada trecho (as chapas com
/// `chave.trecho == i`, na posição final, levadas pela posição do móvel) e uma marca de frente
/// por trecho. A frente de cada trecho é a aresta da caixa do lado oposto ao fundo (o `+Y` do
/// trecho, levado pela transformação dele). `false` se algum trecho não tem caixa: o chamador
/// desenha a caixa envolvente.
///
/// No canto diagonal gerado pelo motor (onda 3, ver [`diagonal_gerado`]) a figura é outra: as
/// peças girada fora de 90° ficam de fora das caixas, a união recorta-se pela reta Pp–Ps
/// ([`recortar_pelo_semiplano`]), e a frente é uma marca só, paralela a Pp–Ps
/// ([`CortePlanta::marca`]). Sem o diagonal, a planta é a de sempre.
fn desenhar_trechos(
    c: &mut Construtor<'_>,
    projeto: &Projeto,
    id: Id<Movel>,
    m: &Movel,
    camada: &str,
) -> bool {
    let Some(receita) = m.receita.as_ref() else {
        return false;
    };
    let base = id.uuid();
    let corte = if diagonal_gerado(projeto, id, receita) {
        corte_do_canto_diagonal(receita)
    } else {
        None
    };
    let mut retangulos = Vec::new();
    let mut marcas = Vec::new();
    for i in 0..receita.trechos.len() {
        // As prateleiras não entram na caixa do trecho: a prateleira de canto é peça do trecho
        // que passa, mas fica dentro do vão do que para (F2c-1, seção 5). O arremate também fica
        // de fora: o contorno da planta é o do móvel sem a sobra. No diagonal, as peças girada
        // fora de 90° (a porta, o rodapé e a base em trapézio) também não entram: a figura vem do
        // recorte.
        let Some(caixa) = caixa_das_chapas(projeto, id, |ch| {
            ch.chave().is_some_and(|k| usize::from(k.trecho) == i)
                && !ch.e_prateleira()
                && ch.conta_na_caixa_do_movel()
                && !(corte.is_some() && gira_fora_de_90(&ch.posicao))
        }) else {
            return false;
        };
        let fundo = receita
            .transformacao_do_trecho(i)
            .aplicar_vetor([0.0, 1.0, 0.0]);
        retangulos.push([caixa.min[0], caixa.min[1], caixa.max[0], caixa.max[1]]);
        marcas.push((i, marca_da_frente(&caixa, fundo)));
    }
    let mut laços = contorno_da_uniao_retangular(&retangulos);
    if laços.is_empty() {
        return false;
    }
    if let Some(corte) = corte {
        laços = laços
            .iter()
            .map(|l| limpar_laco(recortar_pelo_semiplano(l, corte.pp, corte.ps, corte.dentro)))
            .filter(|l| l.len() >= 3)
            .collect();
        if laços.is_empty() {
            return false;
        }
        marcas = vec![(0, corte.marca())];
    }
    let no_mundo = |p: P| {
        let q = m.posicao.aplicar([p.0, p.1, 0.0]);
        (q[0], q[1])
    };
    for (k, laco) in laços.iter().enumerate() {
        let pontos: Vec<P> = laco.iter().map(|&p| no_mundo(p)).collect();
        let ident = c.id(base, "contorno", u32::try_from(k).unwrap_or(u32::MAX));
        c.polilinha(ident, camada, &pontos, true);
    }
    for (i, (a, b)) in marcas {
        let ident = c.id(base, "frente", u32::try_from(i).unwrap_or(u32::MAX));
        c.linha(ident, camada, no_mundo(a), no_mundo(b));
    }
    true
}

/// Tolerância dos vértices do recorte do canto diagonal, em mm (1e-6 mm, como pede o briefing da
/// onda 3; mais fina que `TOL`, que é a da vista).
const TOL_VERTICE_DIAGONAL: f64 = 1e-6;

/// Se uma peça gira fora dos eixos da planta: alguma direção horizontal dela (um eixo local com
/// componente no plano XY) não é paralela a X nem a Y. A porta do canto diagonal, o rodapé girado
/// e a base em trapézio do trecho que para giram assim; as peças retas não.
fn gira_fora_de_90(t: &Transformacao) -> bool {
    (0..3).any(|j| {
        let (c, s) = (t.rotacao[0][j], t.rotacao[1][j]);
        let n = c.hypot(s);
        n > 1e-9 && c.abs().min(s.abs()) > 1e-9 * n
    })
}

/// Os índices do trecho que passa (P) e do que para (S) no canto `k` da receita.
fn trechos_do_canto(canto: &Canto, k: usize) -> (usize, usize) {
    match canto.passa {
        Passa::Primeiro => (k, k + 1),
        Passa::Segundo => (k + 1, k),
    }
}

/// Se o móvel tem o canto diagonal que o motor gerou: a receita tem um canto `Diagonal` e uma
/// destas marcas do motor. Alguma peça gira fora de 90° (a porta, o rodapé, a base de trapézio),
/// ou a base ou o tampo do trecho que para vêm com `Recorte` (o triângulo de fora da diagonal).
/// Só o motor do diagonal põe as duas coisas, então a segunda vale também sem porta (o balcão e
/// o aéreo com a frente tirada). Se o motor caiu no aberto (o diagonal recusado), não há nada
/// disso, e a planta é a de sempre.
fn diagonal_gerado(projeto: &Projeto, id: Id<Movel>, receita: &Receita) -> bool {
    let Some(k) = receita
        .cantos
        .iter()
        .position(|c| c.tipo == TipoDeCanto::Diagonal)
    else {
        return false;
    };
    let (_, para) = trechos_do_canto(&receita.cantos[k], k);
    projeto.chapas_do_movel(id).any(|(_, ch)| {
        gira_fora_de_90(&ch.posicao)
            || (matches!(ch.papel, Papel::Base | Papel::Tampo)
                && ch.chave().is_some_and(|c| usize::from(c.trecho) == para)
                && ch
                    .usinagens
                    .iter()
                    .any(|u| matches!(u, Usinagem::Recorte { .. })))
    })
}

/// O recorte do canto diagonal na planta, no sistema do móvel: a reta Pp–Ps, um ponto do lado de
/// dentro (o fundo de P) e o recuo da marca da frente.
#[derive(Clone, Copy, Debug, PartialEq)]
struct CortePlanta {
    pp: P,
    ps: P,
    dentro: P,
    recuo: f64,
}

impl CortePlanta {
    /// A marca da frente: uma reta paralela a Pp–Ps, deslocada para dentro com o recuo, de um pé
    /// ao outro (Pp e Ps deslocados).
    fn marca(&self) -> (P, P) {
        let d = sub(self.ps, self.pp);
        let len = norma(d);
        let perp = (-d.1 / len, d.0 / len);
        let perp = if dot(perp, sub(self.dentro, self.pp)) >= 0.0 {
            perp
        } else {
            mul(perp, -1.0)
        };
        let deslocado = mul(perp, self.recuo);
        (soma(self.pp, deslocado), soma(self.ps, deslocado))
    }
}

/// Pp, Ps e o ponto de dentro do canto diagonal (seção 0 do briefing da onda 3), no sistema de P.
/// `w_p` e `d_p` são a largura e a profundidade de P; `d_s` e `w_s` as de S; `t = wP − dS`.
/// Virada Direita: Pp = (0, 0), Ps = (t, −wS). Esquerda: Pp = (wP, 0), Ps = (dS, −wS). O lado de
/// dentro é o do fundo de P: `Pp + (0, dP)` nas duas viradas.
fn pontos_do_canto_diagonal(w_p: f64, d_p: f64, d_s: f64, w_s: f64, virada: Lado) -> (P, P, P) {
    let t = w_p - d_s;
    let (pp, ps) = match virada {
        Lado::Direita => ((0.0, 0.0), (t, -w_s)),
        Lado::Esquerda => ((w_p, 0.0), (d_s, -w_s)),
    };
    (pp, ps, (pp.0, pp.1 + d_p))
}

/// O recorte do canto diagonal da receita, no sistema do móvel: o primeiro canto `Diagonal` com
/// as medidas dos dois trechos (a de P é a do trecho que passa). `None` sem canto diagonal ou com
/// `t` ou `wS` não positivos (aí a planta cai no desenho de sempre).
fn corte_do_canto_diagonal(receita: &Receita) -> Option<CortePlanta> {
    let k = receita
        .cantos
        .iter()
        .position(|c| c.tipo == TipoDeCanto::Diagonal)?;
    let canto = &receita.cantos[k];
    let (passa, para) = trechos_do_canto(canto, k);
    let p = receita.trechos.get(passa)?;
    let s = receita.trechos.get(para)?;
    // Ao décimo de mm, como o motor (`geometria_do_diagonal`): a planta e as chapas batem.
    // Ao décimo de mm, como o motor (`geometria_do_diagonal`): a planta e as chapas batem.
    let (w_p, d_p) = (
        p.caixa.largura.arredondar_decimo().mm(),
        p.caixa.profundidade.arredondar_decimo().mm(),
    );
    let (d_s, w_s) = (
        s.caixa.profundidade.arredondar_decimo().mm(),
        s.caixa.largura.arredondar_decimo().mm(),
    );
    if w_p - d_s <= TOL_VERTICE_DIAGONAL || w_s <= TOL_VERTICE_DIAGONAL {
        return None;
    }
    let (pp, ps, dentro) = pontos_do_canto_diagonal(w_p, d_p, d_s, w_s, canto.virada);
    // P é o trecho âncora (transformação identidade); a transformação fica por generalidade.
    let tr = receita.transformacao_do_trecho(passa);
    let leva = |q: P| {
        let v = tr.aplicar([q.0, q.1, 0.0]);
        (v[0], v[1])
    };
    Some(CortePlanta {
        pp: leva(pp),
        ps: leva(ps),
        dentro: leva(dentro),
        recuo: (d_s * 0.08).clamp(10.0, 60.0).min(d_s / 2.0),
    })
}

/// Recorta um laço pelo semiplano que contém `dentro`, do lado da reta `a → b` (Sutherland–
/// Hodgman com um só semiplano). Os vértices de fora somem, e cada aresta que cruza a reta ganha
/// o ponto de cruzamento. Um laço inteiro de dentro sai igual.
fn recortar_pelo_semiplano(laco: &[P], a: P, b: P, dentro: P) -> Vec<P> {
    let reta = sub(b, a);
    let comprimento = norma(reta);
    // Distância com sinal à reta, em mm, com o sinal de `dentro` (positivo do lado de dentro).
    let sinal = if cruz(reta, sub(dentro, a)) >= 0.0 {
        1.0
    } else {
        -1.0
    };
    let s = |q: P| sinal * cruz(reta, sub(q, a)) / comprimento;
    let n = laco.len();
    let mut saida = Vec::with_capacity(n + 2);
    for i in 0..n {
        let (atual, prox) = (laco[i], laco[(i + 1) % n]);
        let (sa, sp) = (s(atual), s(prox));
        let (dentro_a, dentro_p) = (sa >= -TOL_VERTICE_DIAGONAL, sp >= -TOL_VERTICE_DIAGONAL);
        if dentro_a {
            saida.push(atual);
        }
        if dentro_a != dentro_p {
            let f = (sa / (sa - sp)).clamp(0.0, 1.0);
            saida.push(soma(atual, mul(sub(prox, atual), f)));
        }
    }
    saida
}

/// Limpa um laço: tira os vértices repetidos (a menos de 1e-6 mm) e os colineares (o vértice que
/// segue em linha reta entre os vizinhos), até não sobrar nenhum.
fn limpar_laco(pontos: Vec<P>) -> Vec<P> {
    let mut laco: Vec<P> = Vec::with_capacity(pontos.len());
    for p in pontos {
        if laco
            .last()
            .is_none_or(|q| dist(*q, p) > TOL_VERTICE_DIAGONAL)
        {
            laco.push(p);
        }
    }
    while laco.len() > 1 && dist(laco[0], laco[laco.len() - 1]) <= TOL_VERTICE_DIAGONAL {
        laco.pop();
    }
    loop {
        let n = laco.len();
        if n < 3 {
            break;
        }
        let colinear = (0..n).find(|&i| {
            let (a, b, c) = (laco[(i + n - 1) % n], laco[i], laco[(i + 1) % n]);
            let (u, v) = (sub(b, a), sub(c, b));
            dot(u, v) > 0.0 && cruz(u, v).abs() <= TOL_VERTICE_DIAGONAL * norma(u) * norma(v)
        });
        match colinear {
            Some(i) => {
                laco.remove(i);
            }
            None => break,
        }
    }
    laco
}

/// A marca da frente de um trecho, no sistema do móvel: a aresta da caixa do lado da frente (o
/// oposto de `fundo`, que aponta do trecho para o fundo), deslocada para dentro da caixa com o
/// mesmo recuo da caixa de um trecho só.
fn marca_da_frente(caixa: &CaixaDoMovel, fundo: [f64; 3]) -> (P, P) {
    let (x0, y0, x1, y1) = (caixa.min[0], caixa.min[1], caixa.max[0], caixa.max[1]);
    if fundo[0].abs() > fundo[1].abs() {
        let profundidade = x1 - x0;
        let recuo = (profundidade * 0.08)
            .clamp(10.0, 60.0)
            .min(profundidade / 2.0);
        let (frente, dentro) = if fundo[0] > 0.0 {
            (x0, recuo)
        } else {
            (x1, -recuo)
        };
        ((frente + dentro, y0), (frente + dentro, y1))
    } else {
        let profundidade = y1 - y0;
        let recuo = (profundidade * 0.08)
            .clamp(10.0, 60.0)
            .min(profundidade / 2.0);
        let (frente, dentro) = if fundo[1] > 0.0 {
            (y0, recuo)
        } else {
            (y1, -recuo)
        };
        ((x0, frente + dentro), (x1, frente + dentro))
    }
}

/// O cômodo que dá o ponto do rótulo e a área do ambiente: o de maior área; num empate, o de nome
/// menor; e, depois, o de ponto interno menor (x, depois y). A ordem dos Ids não entra: ela muda a
/// cada projeto, e com ela a etiqueta mudava de cômodo de uma execução para outra (S8 da 2ª revisão,
/// intermitente). Devolve o ponto interno (IMP-2: dentro do contorno, também num L) e a área em mm².
fn comodo_principal_do_ambiente(
    projeto: &Projeto,
    id: Id<Ambiente>,
    folga_minima: f64,
) -> Option<(P, f64)> {
    projeto
        .comodos()
        .iter()
        .filter(|(_, k)| k.ambiente == Some(id) && k.contorno.iter().all(|p| p.e_finito()))
        .map(|(_, k)| {
            let pts: Vec<P> = k.contorno.iter().map(|p| (p.x, p.y)).collect();
            (
                k,
                super::arquitetura::ponto_interno(&k.contorno, folga_minima),
                area_com_sinal(&pts).abs(),
            )
        })
        .min_by(|a, b| {
            b.2.total_cmp(&a.2)
                .then_with(|| a.0.nome.cmp(&b.0.nome))
                .then_with(|| a.1.0.total_cmp(&b.1.0))
                .then_with(|| a.1.1.total_cmp(&b.1.1))
        })
        .map(|(_, centro, area)| (centro, area))
}

/// Nome (e área, se há cômodo) do ambiente, como etiquetas: passam pela anticolisão de `escrever_etiquetas`.
fn etiqueta_do_ambiente(
    projeto: &Projeto,
    id: Id<Ambiente>,
    paredes: &[&ParedeGeo],
    esc: f64,
    saida: &mut Vec<Etiqueta>,
) {
    let Some(a) = projeto.obter(id) else { return };
    let (centro, area) = match comodo_principal_do_ambiente(projeto, id, 3.5 * esc) {
        Some((centro, area_mm2)) => (centro, Some(area_mm2 / 1_000_000.0)),
        None => {
            let pts: Vec<P> = paredes
                .iter()
                .filter(|g| g.ambiente == id)
                .flat_map(|g| [g.inicio, g.ponto(g.comprimento, 0.0)])
                .collect();
            if pts.is_empty() {
                return;
            }
            let cx = caixa_dos_pontos(&pts);
            (((cx[0] + cx[2]) / 2.0, (cx[1] + cx[3]) / 2.0), None)
        }
    };
    let altura = 3.5 * esc;
    saida.push(Etiqueta {
        base: id.uuid(),
        papel: "nome",
        indice: 0,
        cand: RotuloCandidato {
            ancora: centro,
            texto: a.nome.clone(),
            altura_modelo: altura,
            rotacao: 0.0,
            reduzido: None,
            quebra: Vec::new(),
        },
        vermelha: false,
    });
    if let Some(m2) = area {
        saida.push(Etiqueta {
            base: id.uuid(),
            papel: "area",
            indice: 0,
            cand: RotuloCandidato {
                ancora: (centro.0, centro.1 - 1.8 * altura),
                texto: format!("{} m²", formatar_area(m2)),
                altura_modelo: 2.5 * esc,
                rotacao: 0.0,
                reduzido: None,
                quebra: Vec::new(),
            },
            vermelha: false,
        });
    }
}

/// Nível de um cômodo ou ambiente como a planta escreve: "±0,00", "+2,80" ou "A DEFINIR".
fn texto_do_nivel(projeto: &Projeto, nivel: Option<Id<Nivel>>) -> (String, bool) {
    let Some(n) = nivel.and_then(|id| projeto.obter(id)) else {
        return ("±0,00".to_owned(), false);
    };
    if projeto.campo_a_definir(&n.etiquetas, ETIQUETA_A_DEFINIR_COTA) {
        return ("A DEFINIR".to_owned(), true);
    }
    let m = n.elevacao / 1000.0;
    if m.abs() < 0.0005 {
        ("±0,00".to_owned(), false)
    } else {
        (format!("{m:+.2}").replace('.', ","), false)
    }
}

/// As etiquetas de um cômodo (D7): o nome (3,5 mm de papel, no centro) e a linha de área, nível e
/// piso (2,5 mm, embaixo do nome). Piso sem cadastro é "A DEFINIR", e a linha sai em vermelho.
fn etiquetas_do_comodo(
    projeto: &Projeto,
    cid: Id<Comodo>,
    comodo: &Comodo,
    esc: f64,
    nivel: &(String, bool),
    modo: EtiquetasDeComodo,
    saida: &mut Vec<Etiqueta>,
) {
    if comodo.contorno.len() < 3 || !comodo.contorno.iter().all(|p| p.e_finito()) {
        return;
    }
    // IMP-2: o nome vai ao ponto interno do contorno (o centro de área cai fora num L).
    // MEN-3: com folga de pelo menos a altura do nome.
    let altura_nome = 3.5 * esc;
    let centro = super::arquitetura::ponto_interno(&comodo.contorno, altura_nome);
    let piso = projeto
        .pisos()
        .iter()
        .find(|(_, p)| p.comodo == cid)
        .map(|(_, p)| p.acabamento.trim().to_owned())
        .filter(|s| !s.is_empty());
    let (piso_txt, piso_a_definir) = match piso {
        Some(t) => (t, false),
        None => ("A DEFINIR".to_owned(), true),
    };
    saida.push(Etiqueta {
        base: cid.uuid(),
        papel: "nome",
        indice: 0,
        cand: RotuloCandidato {
            ancora: centro,
            texto: comodo.nome.clone(),
            altura_modelo: altura_nome,
            rotacao: 0.0,
            reduzido: None,
            quebra: Vec::new(),
        },
        vermelha: false,
    });
    if modo == EtiquetasDeComodo::PisoDoCaderno {
        // Planta de piso: o acabamento embaixo do nome, sem área nem nível.
        saida.push(Etiqueta {
            base: cid.uuid(),
            papel: "piso",
            indice: 0,
            cand: RotuloCandidato {
                ancora: (centro.0, centro.1 - 1.8 * altura_nome),
                texto: piso_txt,
                altura_modelo: ALTURA_MINIMA_ETIQUETA_PAPEL_MM * esc,
                rotacao: 0.0,
                reduzido: None,
                quebra: Vec::new(),
            },
            vermelha: piso_a_definir,
        });
        return;
    }
    // T2 da 3ª revisão: se o texto cheio não cabe, quebra em linhas (área, N.A., piso). Só se reduz
    // depois disso, e a versão reduzida leva o "A DEFINIR" (nunca some do papel, e sai com aviso).
    let area = format!("{} m²", formatar_area(comodo.area_m2()));
    let mut reduzido = vec![area.clone()];
    if nivel.1 {
        reduzido.push(format!("N.A. {}", nivel.0));
    }
    if piso_a_definir {
        reduzido.push(piso_txt.clone());
    }
    saida.push(Etiqueta {
        base: cid.uuid(),
        papel: "area",
        indice: 0,
        cand: RotuloCandidato {
            ancora: (centro.0, centro.1 - 1.8 * altura_nome),
            texto: format!("{area} | N.A. {} | {piso_txt}", nivel.0),
            altura_modelo: ALTURA_MINIMA_ETIQUETA_PAPEL_MM * esc,
            rotacao: 0.0,
            reduzido: Some(reduzido.join(" | ")),
            quebra: vec![
                (area.clone(), false),
                (format!("N.A. {}", nivel.0), nivel.1),
                (piso_txt.clone(), piso_a_definir),
            ],
        },
        vermelha: piso_a_definir || nivel.1,
    });
}

/// O nome de um ambiente que não tem cômodo (o nome da parede, no centro das paredes dele).
fn etiqueta_do_ambiente_sem_comodo(
    projeto: &Projeto,
    id: Id<Ambiente>,
    paredes: &[&ParedeGeo],
    esc: f64,
    saida: &mut Vec<Etiqueta>,
) {
    let Some(a) = projeto.obter(id) else { return };
    let pts: Vec<P> = paredes
        .iter()
        .filter(|g| g.ambiente == id)
        .flat_map(|g| [g.inicio, g.ponto(g.comprimento, 0.0)])
        .collect();
    if pts.is_empty() {
        return;
    }
    let cx = caixa_dos_pontos(&pts);
    saida.push(Etiqueta {
        base: id.uuid(),
        papel: "nome",
        indice: 0,
        cand: RotuloCandidato {
            ancora: ((cx[0] + cx[2]) / 2.0, (cx[1] + cx[3]) / 2.0),
            texto: a.nome.clone(),
            altura_modelo: 3.5 * esc,
            rotacao: 0.0,
            reduzido: None,
            quebra: Vec::new(),
        },
        vermelha: false,
    });
}

/// O código de cada abertura desenhada (o do quantitativos), do lado de fora da parede.
fn etiquetas_das_aberturas(
    projeto: &Projeto,
    paredes: &[&ParedeGeo],
    vaos: &HashMap<Id<Parede>, Vec<Vao<'_>>>,
    esc: f64,
    saida: &mut Vec<Etiqueta>,
) {
    let codigos = quantitativos::perfis_de_fabrica()
        .into_iter()
        .next()
        .map(|perfil| quantitativos::codigos_das_aberturas(projeto, &perfil))
        .unwrap_or_default();
    for g in paredes {
        let Some(lista) = vaos.get(&g.id) else {
            continue;
        };
        for vao in lista {
            let Some(codigo) = codigos.get(&vao.id) else {
                continue;
            };
            let meio_s = (vao.s0 + vao.s1) / 2.0;
            let meio_f = (g.f[0] + g.f[1]) / 2.0;
            let p = g.ponto(meio_s, meio_f);
            saida.push(Etiqueta {
                base: vao.id.uuid(),
                papel: "codigo",
                indice: 0,
                cand: RotuloCandidato {
                    rotacao: 0.0,
                    ancora: (p.0 + g.n.0 * 3.0 * esc, p.1 + g.n.1 * 3.0 * esc),
                    texto: codigo.clone(),
                    altura_modelo: ALTURA_MINIMA_ETIQUETA_PAPEL_MM * esc,
                    reduzido: None,
                    quebra: Vec::new(),
                },
                vermelha: false,
            });
        }
    }
}

/// Duas casas, vírgula decimal.
fn formatar_area(m2: f64) -> String {
    format!("{m2:.2}").replace('.', ",")
}

/// Centroide de área do polígono (média dos vértices se a área é nula).
pub(super) fn centroide(pts: &[P]) -> P {
    let a = area_com_sinal(pts);
    let n = pts.len();
    if n == 0 {
        return (0.0, 0.0);
    }
    if a.abs() <= TOL {
        let s = pts.iter().fold((0.0, 0.0), |s, &p| soma(s, p));
        return mul(s, 1.0 / n as f64);
    }
    let o = pts[0];
    let (mut cx, mut cy) = (0.0, 0.0);
    for i in 0..n {
        let (p, q) = (sub(pts[i], o), sub(pts[(i + 1) % n], o));
        let k = cruz(p, q);
        cx += (p.0 + q.0) * k;
        cy += (p.1 + q.1) * k;
    }
    (o.0 + cx / (6.0 * a), o.1 + cy / (6.0 * a))
}

const LADO_QUARENTENA_PADRAO_MM: f64 = 300.0;
const LADO_QUARENTENA_MINIMO_MM: f64 = 10.0;

/// Desenha na planta o contorno tracejado laranja (`AX-QUARENTENA`) da projeção XY da caixa de
/// cada bloco inteiro em quarentena e de cada parte em quarentena com impressão gravada.
fn desenhar_quarentena(
    c: &mut Construtor<'_>,
    projeto: &Projeto,
    ambientes: &HashSet<Id<Ambiente>>,
    caixas_p99: &BTreeMap<Id<ObjetoMalha>, [f64; 6]>,
) {
    for (id_malha, obj) in projeto.malhas().iter() {
        if !ambientes.contains(&obj.ambiente) {
            continue;
        }
        if obj.em_quarentena() {
            let local = caixa_local_quarentena(obj, caixas_p99.get(&id_malha).copied());
            let cont = projecao_xy_caixa(local, &obj.posicao);
            let id = c.id(id_malha.uuid(), "quarentena", 0);
            c.garantir_camada_quarentena();
            c.polilinha(id, camadas::QUARENTENA, &cont, true);
        } else if !obj.partes_em_quarentena.is_empty() {
            let impressoes: HashMap<ParteDaMalha, &ImpressaoDaParte> = obj
                .impressoes_das_partes_em_quarentena
                .iter()
                .map(|i| (i.parte, i))
                .collect();
            for (k, &parte) in obj.partes_em_quarentena.iter().enumerate() {
                if let Some(local) = impressoes
                    .get(&parte)
                    .and_then(|imp| imp.caixa)
                    .and_then(caixa_de_decimos)
                {
                    let cont = projecao_xy_caixa(local, &obj.posicao);
                    let id = c.id(
                        id_malha.uuid(),
                        "quarentena_parte",
                        u32::try_from(k).unwrap_or(u32::MAX),
                    );
                    c.garantir_camada_quarentena();
                    c.polilinha(id, camadas::QUARENTENA, &cont, true);
                }
            }
        }
    }
}

fn caixa_local_quarentena(obj: &ObjetoMalha, p99: Option<[f64; 6]>) -> ([f64; 3], [f64; 3]) {
    if let Some(c) = p99.and_then(validar_caixa_q) {
        return garantir_lado_minimo_q(c);
    }
    if let Some(c) = uniao_impressoes_q(&obj.impressoes_das_partes_em_quarentena)
        .or_else(|| uniao_impressoes_q(&obj.impressoes_das_partes))
    {
        return garantir_lado_minimo_q(c);
    }
    let m = LADO_QUARENTENA_PADRAO_MM * 0.5;
    ([-m, -m, 0.0], [m, m, LADO_QUARENTENA_PADRAO_MM])
}

fn validar_caixa_q(c: [f64; 6]) -> Option<([f64; 3], [f64; 3])> {
    if !c.iter().all(|v| v.is_finite()) || c[3] < c[0] || c[4] < c[1] || c[5] < c[2] {
        return None;
    }
    Some(([c[0], c[1], c[2]], [c[3], c[4], c[5]]))
}

fn caixa_de_decimos(c: [i64; 6]) -> Option<([f64; 3], [f64; 3])> {
    validar_caixa_q([
        c[0] as f64 * 0.1,
        c[1] as f64 * 0.1,
        c[2] as f64 * 0.1,
        c[3] as f64 * 0.1,
        c[4] as f64 * 0.1,
        c[5] as f64 * 0.1,
    ])
}

fn uniao_impressoes_q(impressoes: &[ImpressaoDaParte]) -> Option<([f64; 3], [f64; 3])> {
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    let mut achou = false;
    for imp in impressoes {
        if let Some((cmin, cmax)) = imp.caixa.and_then(caixa_de_decimos) {
            achou = true;
            for k in 0..3 {
                min[k] = min[k].min(cmin[k]);
                max[k] = max[k].max(cmax[k]);
            }
        }
    }
    achou.then_some((min, max))
}

fn garantir_lado_minimo_q((mut min, mut max): ([f64; 3], [f64; 3])) -> ([f64; 3], [f64; 3]) {
    for k in 0..3 {
        if max[k] - min[k] < LADO_QUARENTENA_MINIMO_MM {
            let centro = 0.5 * (min[k] + max[k]);
            min[k] = centro - LADO_QUARENTENA_MINIMO_MM * 0.5;
            max[k] = centro + LADO_QUARENTENA_MINIMO_MM * 0.5;
        }
    }
    (min, max)
}

fn projecao_xy_caixa((min, max): ([f64; 3], [f64; 3]), pos: &Transformacao) -> [(f64, f64); 4] {
    if gira_so_em_z(pos) {
        let base = [
            pos.aplicar([min[0], min[1], min[2]]),
            pos.aplicar([max[0], min[1], min[2]]),
            pos.aplicar([max[0], max[1], min[2]]),
            pos.aplicar([min[0], max[1], min[2]]),
        ];
        [
            (base[0][0], base[0][1]),
            (base[1][0], base[1][1]),
            (base[2][0], base[2][1]),
            (base[3][0], base[3][1]),
        ]
    } else {
        let mut xmin = f64::INFINITY;
        let mut ymin = f64::INFINITY;
        let mut xmax = f64::NEG_INFINITY;
        let mut ymax = f64::NEG_INFINITY;
        for idx in 0..8 {
            let p = pos.aplicar([
                if idx & 1 == 0 { min[0] } else { max[0] },
                if idx & 2 == 0 { min[1] } else { max[1] },
                if idx & 4 == 0 { min[2] } else { max[2] },
            ]);
            xmin = xmin.min(p[0]);
            ymin = ymin.min(p[1]);
            xmax = xmax.max(p[0]);
            ymax = ymax.max(p[1]);
        }
        [(xmin, ymin), (xmax, ymin), (xmax, ymax), (xmin, ymax)]
    }
}

#[cfg(test)]
mod testes_do_canto_diagonal {
    use super::*;

    fn quadrado(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<P> {
        vec![(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
    }

    #[test]
    fn quadrado_cortado_pela_diagonal_do_canto_e_pentagono() {
        // Medidas de fábrica: wP 900, dP 560, dS 560, wS 340, t 340. A união dos retângulos vira o
        // quadrado [0, 900] × [−340, 560]; a reta Pp–Ps corta o canto de baixo à esquerda.
        let (pp, ps, dentro) = pontos_do_canto_diagonal(900.0, 560.0, 560.0, 340.0, Lado::Direita);
        assert_eq!(pp, (0.0, 0.0));
        assert_eq!(ps, (340.0, -340.0));
        assert_eq!(dentro, (0.0, 560.0));
        let recortado = limpar_laco(recortar_pelo_semiplano(
            &quadrado(0.0, -340.0, 900.0, 560.0),
            pp,
            ps,
            dentro,
        ));
        assert_eq!(recortado.len(), 5, "{recortado:?}");
        for esperado in [
            (0.0, 560.0),
            (900.0, 560.0),
            (900.0, -340.0),
            (340.0, -340.0),
            (0.0, 0.0),
        ] {
            assert!(
                recortado.iter().any(|p| dist(*p, esperado) < 1e-6),
                "falta {esperado:?} em {recortado:?}"
            );
        }
        assert!(!recortado.iter().any(|p| dist(*p, (340.0, 0.0)) < 1e-6));
    }

    #[test]
    fn laco_todo_de_dentro_sai_igual() {
        let laco = quadrado(0.0, 0.0, 10.0, 10.0);
        // A reta fica longe, do lado de fora do quadrado: tudo é de dentro.
        let saida = recortar_pelo_semiplano(&laco, (-100.0, 0.0), (-100.0, 1.0), (0.0, 5.0));
        assert_eq!(saida, laco);
    }

    #[test]
    fn laco_todo_de_fora_some() {
        let laco = quadrado(0.0, 0.0, 10.0, 10.0);
        let saida = recortar_pelo_semiplano(&laco, (-100.0, 0.0), (-100.0, 1.0), (-200.0, 5.0));
        assert!(saida.is_empty(), "{saida:?}");
    }

    #[test]
    fn colineares_e_repetidos_saem() {
        let laco = vec![
            (0.0, 0.0),
            (0.0, 0.0),
            (5.0, 0.0),
            (10.0, 0.0),
            (10.0, 10.0),
            (0.0, 10.0),
        ];
        assert_eq!(limpar_laco(laco), quadrado(0.0, 0.0, 10.0, 10.0));
    }

    #[test]
    fn virada_esquerda_espelha_a_direita() {
        let (pp_d, ps_d, dentro_d) =
            pontos_do_canto_diagonal(900.0, 560.0, 560.0, 340.0, Lado::Direita);
        let (pp_e, ps_e, dentro_e) =
            pontos_do_canto_diagonal(900.0, 560.0, 560.0, 340.0, Lado::Esquerda);
        assert_eq!(pp_e, (900.0, 0.0));
        assert_eq!(ps_e, (560.0, -340.0));
        assert_eq!(dentro_e, (900.0, 560.0));
        assert!((pp_d.0 - (900.0 - pp_e.0)).abs() < 1e-9);
        assert!((ps_d.0 - (900.0 - ps_e.0)).abs() < 1e-9);
        assert!((dentro_d.0 - (900.0 - dentro_e.0)).abs() < 1e-9);
    }

    #[test]
    fn marca_fica_paralela_e_para_dentro_do_recuo() {
        let corte = CortePlanta {
            pp: (0.0, 0.0),
            ps: (340.0, -340.0),
            dentro: (0.0, 560.0),
            recuo: 20.0,
        };
        let (a, b) = corte.marca();
        // Paralela a Pp–Ps (mesma direção) e do lado de dentro, a 20 mm da reta.
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        assert!((dx * 340.0 + dy * 340.0).abs() < 1e-6, "{a:?} {b:?}");
        assert!(cruz((340.0, -340.0), sub(a, (0.0, 0.0))) > 0.0);
        assert!((dist(a, corte.pp) - 20.0).abs() < 1e-6);
    }

    #[test]
    fn so_gira_fora_de_90_as_pecas_em_diagonal() {
        assert!(!gira_fora_de_90(&Transformacao::identidade()));
        assert!(!gira_fora_de_90(&Transformacao::rotacao_z(90.0)));
        assert!(!gira_fora_de_90(&Transformacao::rotacao_z(-90.0)));
        assert!(!gira_fora_de_90(&Transformacao::rotacao_z(180.0)));
        assert!(gira_fora_de_90(&Transformacao::rotacao_z(45.0)));
        assert!(gira_fora_de_90(&Transformacao::rotacao_z(-45.0)));
    }

    #[test]
    fn planta_desenha_pilar_viga_e_laje() {
        let mut p = Projeto::novo("Estrutural");
        let (n, _) = p
            .transacao("add", |tx| {
                let n = tx.inserir(modelo::Nivel {
                    nome: "Térreo".to_owned(),
                    elevacao: 0.0,
                    pe_direito: 3000.0,
                    ordem: 0,
                    etiquetas: Vec::new(),
                });
                tx.inserir(modelo::Pilar {
                    nome: "P1".to_owned(),
                    nivel: n,
                    ambiente: None,
                    material: None,
                    perfil: modelo::PerfilPilar::Circular {
                        centro: modelo::PontoPlanta::novo(500.0, 500.0),
                        raio: 150.0,
                    },
                    altura: 3000.0,
                    elevacao_base: 0.0,
                    fase: Fase::Existente,
                    etiquetas: Vec::new(),
                });
                tx.inserir(modelo::Viga {
                    nome: "V1".to_owned(),
                    nivel: n,
                    ambiente: None,
                    material: None,
                    inicio: modelo::PontoPlanta::novo(0.0, 500.0),
                    fim: modelo::PontoPlanta::novo(3000.0, 500.0),
                    largura: 200.0,
                    altura: 400.0,
                    elevacao_base: 2600.0,
                    fase: Fase::Construir,
                    etiquetas: Vec::new(),
                });
                tx.inserir(modelo::Laje {
                    nome: "L1".to_owned(),
                    nivel: n,
                    ambiente: None,
                    material: None,
                    contorno: vec![
                        modelo::PontoPlanta::novo(0.0, 0.0),
                        modelo::PontoPlanta::novo(3000.0, 0.0),
                        modelo::PontoPlanta::novo(3000.0, 2000.0),
                        modelo::PontoPlanta::novo(0.0, 2000.0),
                    ],
                    aberturas: vec![vec![
                        modelo::PontoPlanta::novo(1000.0, 500.0),
                        modelo::PontoPlanta::novo(1500.0, 500.0),
                        modelo::PontoPlanta::novo(1500.0, 1000.0),
                        modelo::PontoPlanta::novo(1000.0, 1000.0),
                    ]],
                    elevacao_topo: 3000.0,
                    espessura: 120.0,
                    fase: Fase::Existente,
                    etiquetas: Vec::new(),
                });
                Ok(n)
            })
            .unwrap();
        let vista = gerar_planta(&p, Escopo::Nivel(Some(n)), &ParametrosVista::default());
        assert!(vista.documento.modelo.len() >= 4);
    }
}
