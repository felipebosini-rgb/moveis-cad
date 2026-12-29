//! Os comandos de **desenho**: criam entidades na camada atual, com `Id` novo, no espaço do
//! contexto (o modelo, ou uma folha).
//!
//! Cada função recebe pontos e números **já resolvidos** (a captura de pontos e a leitura do
//! teclado são da tela) e devolve um [`ResultadoEdicao`]; as entidades criadas estão em
//! `ids_afetados`. A recusa deixa o documento idêntico.
//!
//! # Camada atual
//!
//! O objeto novo nasce na camada atual do documento. Camada **congelada** ou inexistente recusa;
//! **desligada** ou **travada** cria com aviso (o AutoCAD também desenha nelas; o objeto novo some
//! da vista ou não se seleciona até a camada voltar).
//!
//! # Cota ligada
//!
//! [`cota_linear`] e [`cota_alinhada`] ligam as duas pontas à entidade da captura (`Captura`:
//! `entidade`), e na falta dela à entidade que a regra por posição acha
//! ([`crate::edicao::ligacao_da_posicao`]). **Atenção (herdada da etapa 3C):** uma lista com
//! alguma ligação passa a seguir só as ligações; as cotas dela que seguiam pela posição deixam de
//! seguir. Cota só no modelo.
//!
//! # Hachura
//!
//! Por contorno fechado (polilinha fechada ou círculo, o primeiro é o externo e os outros, ilhas),
//! **sem associação** ao contorno (como a leitura de DXF).

use modelo::{
    Arco, Circulo, Documento2D, Entidade2D, Forma2D, Hachura, Id, Linha, Polilinha, PontoCad,
    Propriedades, Texto, TextoMultilinha, VerticePoli, Vetor3D,
};

use crate::cotas::{nova_cota_alinhada, nova_cota_linear};
use crate::edicao::entidades::pontos_da_entidade;
use crate::edicao::geometria::{arco_por_3_pontos, tolerancia_de_coincidencia};
use crate::edicao::ligacao::{ligacao_da_posicao, ligacao_do_ponto};
use crate::edicao::{Recusa, ResultadoEdicao};
use crate::indice::{IndiceEntidades, ListaRef};

use modelo::Ponto2D;

use super::MotivoDeComando;
use super::base::{Contexto, Plano, efetivar};
use super::geo::{BOJO_MAXIMO, dist, finito, p, tolerancia};
use super::motivo::invalido;

fn recusa(m: MotivoDeComando) -> ResultadoEdicao {
    ResultadoEdicao::recusado(Recusa::Comando(m))
}

/// As propriedades do objeto novo (camada atual) e o aviso, se a camada pede um.
pub(super) fn propriedades_novas(
    documento: &Documento2D,
) -> Result<(Propriedades, Option<String>), Recusa> {
    let nome = documento.nome_da_camada_atual();
    let aviso = match documento.camada(nome) {
        Some(c) if c.congelada => {
            return Err(Recusa::Comando(MotivoDeComando::CamadaAtualNaoServe {
                nome: nome.to_owned(),
            }));
        }
        Some(c) if !c.ligada => Some(format!(
            "A camada atual ({nome}) está desligada: o objeto novo não aparece até ligá-la."
        )),
        Some(c) if c.travada => Some(format!(
            "A camada atual ({nome}) está travada: o objeto novo não se seleciona nem se altera \
             até destravá-la."
        )),
        Some(_) => None,
        None if nome == "0" => None,
        None => {
            return Err(Recusa::Comando(MotivoDeComando::CamadaAtualNaoServe {
                nome: nome.to_owned(),
            }));
        }
    };
    Ok((
        Propriedades {
            camada: nome.to_owned(),
            ..Propriedades::default()
        },
        aviso,
    ))
}

/// Cria uma entidade só com a forma dada, na camada atual, no espaço do contexto.
fn criar(documento: &mut Documento2D, forma: Forma2D, ctx: &Contexto<'_>) -> ResultadoEdicao {
    criar_varias(documento, vec![forma], ctx)
}

fn criar_varias(
    documento: &mut Documento2D,
    formas: Vec<Forma2D>,
    ctx: &Contexto<'_>,
) -> ResultadoEdicao {
    let (comuns, aviso) = match propriedades_novas(documento) {
        Ok(x) => x,
        Err(r) => return ResultadoEdicao::recusado(r),
    };
    if ctx.espaco.em(documento).is_none() || matches!(ctx.espaco, ListaRef::Bloco(_)) {
        return ResultadoEdicao::recusado(Recusa::EntidadeForaDoDocumento);
    }
    let mut plano = Plano::default();
    for f in formas {
        plano.acrescentar(ctx.espaco, Entidade2D::com_propriedades(f, comuns.clone()));
    }
    if let Some(a) = aviso {
        plano.avisar(a);
    }
    efetivar(documento, plano, ctx, false)
}

fn v3(q: Ponto2D) -> Vetor3D {
    Vetor3D::novo(q.x, q.y, 0.0)
}

fn nao_finito(pontos: &[Ponto2D]) -> bool {
    pontos.iter().any(|q| !finito(*q))
}

/// Linha entre dois pontos (`L`, `LINE`).
pub fn linha(
    documento: &mut Documento2D,
    a: Ponto2D,
    b: Ponto2D,
    ctx: &Contexto<'_>,
) -> ResultadoEdicao {
    if nao_finito(&[a, b]) {
        return ResultadoEdicao::recusado(Recusa::NumeroNaoFinito);
    }
    if dist(a, b) <= tolerancia(a) {
        return recusa(MotivoDeComando::GeometriaDegenerada);
    }
    criar(
        documento,
        Forma2D::Linha(Linha {
            inicio: v3(a),
            fim: v3(b),
        }),
        ctx,
    )
}

/// Polilinha (`PL`, `PLINE`): vértices com o bojo do trecho que sai deles (0 reto; `tan(θ/4)`,
/// positivo anti-horário), aberta ou fechada.
pub fn polilinha(
    documento: &mut Documento2D,
    vertices: &[(Ponto2D, f64)],
    fechada: bool,
    ctx: &Contexto<'_>,
) -> ResultadoEdicao {
    if vertices.len() < 2 {
        return recusa(invalido("A polilinha precisa de pelo menos 2 vértices."));
    }
    if vertices.iter().any(|(q, b)| !finito(*q) || !b.is_finite()) {
        return ResultadoEdicao::recusado(Recusa::NumeroNaoFinito);
    }
    if vertices.iter().any(|(_, b)| b.abs() > BOJO_MAXIMO) {
        return recusa(MotivoDeComando::GeometriaDegenerada);
    }
    let todos_iguais = vertices
        .iter()
        .all(|(q, _)| dist(*q, vertices[0].0) <= tolerancia(*q));
    if todos_iguais {
        return recusa(MotivoDeComando::GeometriaDegenerada);
    }
    let mut pl = Polilinha {
        fechada,
        ..Polilinha::default()
    };
    for (q, b) in vertices {
        pl.acrescentar(q.x, q.y, *b);
    }
    criar(documento, Forma2D::Polilinha(pl), ctx)
}

/// Círculo por centro e raio (`C`).
pub fn circulo_centro_raio(
    documento: &mut Documento2D,
    centro: Ponto2D,
    raio: f64,
    ctx: &Contexto<'_>,
) -> ResultadoEdicao {
    if !finito(centro) || !raio.is_finite() {
        return ResultadoEdicao::recusado(Recusa::NumeroNaoFinito);
    }
    if raio <= 0.0 {
        return recusa(invalido("O raio do círculo tem de ser maior que zero."));
    }
    criar(
        documento,
        Forma2D::Circulo(Circulo {
            centro: v3(centro),
            raio,
        }),
        ctx,
    )
}

/// Círculo por dois pontos (o diâmetro).
pub fn circulo_2p(
    documento: &mut Documento2D,
    a: Ponto2D,
    b: Ponto2D,
    ctx: &Contexto<'_>,
) -> ResultadoEdicao {
    if nao_finito(&[a, b]) {
        return ResultadoEdicao::recusado(Recusa::NumeroNaoFinito);
    }
    circulo_centro_raio(
        documento,
        p((a.x + b.x) / 2.0, (a.y + b.y) / 2.0),
        dist(a, b) / 2.0,
        ctx,
    )
}

/// Círculo por três pontos (os três em cima dele); pontos alinhados recusam.
pub fn circulo_3p(
    documento: &mut Documento2D,
    a: Ponto2D,
    b: Ponto2D,
    c: Ponto2D,
    ctx: &Contexto<'_>,
) -> ResultadoEdicao {
    if nao_finito(&[a, b, c]) {
        return ResultadoEdicao::recusado(Recusa::NumeroNaoFinito);
    }
    let Some(arco) = arco_por_3_pontos(a, b, c) else {
        return ResultadoEdicao::recusado(Recusa::ArcoPorPontosAlinhados);
    };
    circulo_centro_raio(documento, arco.centro, arco.raio, ctx)
}

/// Arco por três pontos (início, um ponto do meio, fim), como o `ARC` do AutoCAD; o arco sai
/// anti-horário (se os pontos estão no sentido horário, início e fim se trocam).
pub fn arco_3p(
    documento: &mut Documento2D,
    a: Ponto2D,
    m: Ponto2D,
    b: Ponto2D,
    ctx: &Contexto<'_>,
) -> ResultadoEdicao {
    if nao_finito(&[a, m, b]) {
        return ResultadoEdicao::recusado(Recusa::NumeroNaoFinito);
    }
    let Some(arco) = arco_por_3_pontos(a, m, b) else {
        return ResultadoEdicao::recusado(Recusa::ArcoPorPontosAlinhados);
    };
    criar(
        documento,
        Forma2D::Arco(Arco {
            centro: v3(arco.centro),
            raio: arco.raio,
            angulo_inicio: arco.angulo_inicio,
            angulo_fim: arco.angulo_fim,
        }),
        ctx,
    )
}

/// Arco por centro, início e fim (`ARC C`): o início dá o raio, o fim só a direção; vai do início
/// ao fim no sentido anti-horário.
pub fn arco_centro_inicio_fim(
    documento: &mut Documento2D,
    centro: Ponto2D,
    inicio: Ponto2D,
    fim: Ponto2D,
    ctx: &Contexto<'_>,
) -> ResultadoEdicao {
    if nao_finito(&[centro, inicio, fim]) {
        return ResultadoEdicao::recusado(Recusa::NumeroNaoFinito);
    }
    let raio = dist(centro, inicio);
    if raio <= tolerancia(centro) || dist(centro, fim) <= tolerancia(centro) {
        return recusa(invalido(
            "O início e o fim do arco não podem estar em cima do centro.",
        ));
    }
    let a0 = (inicio.y - centro.y)
        .atan2(inicio.x - centro.x)
        .to_degrees();
    let a1 = (fim.y - centro.y).atan2(fim.x - centro.x).to_degrees();
    if (a0 - a1).rem_euclid(360.0) < 1e-9 || (a1 - a0).rem_euclid(360.0) < 1e-9 {
        return recusa(invalido(
            "O fim está na mesma direção do início: o arco não existe.",
        ));
    }
    criar(
        documento,
        Forma2D::Arco(Arco {
            centro: v3(centro),
            raio,
            angulo_inicio: a0.rem_euclid(360.0),
            angulo_fim: a1.rem_euclid(360.0),
        }),
        ctx,
    )
}

/// Retângulo por dois cantos (`REC`): uma polilinha fechada anti-horária. `raio_concordancia > 0`
/// arredonda os cantos (tem de caber na metade do menor lado).
pub fn retangulo(
    documento: &mut Documento2D,
    c1: Ponto2D,
    c2: Ponto2D,
    raio_concordancia: f64,
    ctx: &Contexto<'_>,
) -> ResultadoEdicao {
    if nao_finito(&[c1, c2]) || !raio_concordancia.is_finite() {
        return ResultadoEdicao::recusado(Recusa::NumeroNaoFinito);
    }
    let (x0, x1) = (c1.x.min(c2.x), c1.x.max(c2.x));
    let (y0, y1) = (c1.y.min(c2.y), c1.y.max(c2.y));
    let (w, h) = (x1 - x0, y1 - y0);
    if w <= tolerancia(c1) || h <= tolerancia(c1) {
        return recusa(MotivoDeComando::GeometriaDegenerada);
    }
    if raio_concordancia < 0.0 {
        return recusa(invalido("O raio de concordância não pode ser negativo."));
    }
    let r = raio_concordancia;
    let mut pl = Polilinha {
        fechada: true,
        ..Polilinha::default()
    };
    if r == 0.0 {
        pl.acrescentar(x0, y0, 0.0);
        pl.acrescentar(x1, y0, 0.0);
        pl.acrescentar(x1, y1, 0.0);
        pl.acrescentar(x0, y1, 0.0);
    } else {
        if 2.0 * r > w.min(h) * (1.0 + 1e-12) {
            return recusa(MotivoDeComando::NaoCabe);
        }
        let b = (std::f64::consts::FRAC_PI_2 / 4.0).tan();
        let pontos = [
            (x0 + r, y0, 0.0),
            (x1 - r, y0, b),
            (x1, y0 + r, 0.0),
            (x1, y1 - r, b),
            (x1 - r, y1, 0.0),
            (x0 + r, y1, b),
            (x0, y1 - r, 0.0),
            (x0, y0 + r, b),
        ];
        let n = pontos.len();
        for (i, &(x, y, bojo)) in pontos.iter().enumerate() {
            let prox = pontos[(i + 1) % n];
            // O trecho reto de comprimento zero (raio = metade do lado) some.
            if bojo == 0.0 && (prox.0 - x).hypot(prox.1 - y) <= 1e-12 * w.max(h) {
                continue;
            }
            pl.vertices.push(VerticePoli::novo(x, y, bojo));
        }
    }
    criar(documento, Forma2D::Polilinha(pl), ctx)
}

fn estilo_de_texto(documento: &Documento2D) -> String {
    if documento.estilo_texto("Standard").is_some() {
        "Standard".into()
    } else {
        documento
            .estilos_texto
            .first()
            .map_or_else(|| "Standard".into(), |e| e.nome.clone())
    }
}

/// Texto de uma linha (`TEXT`): posição (canto esquerdo da base), altura, rotação em graus e o
/// valor (não vazio; quebra de linha vira espaço).
pub fn texto(
    documento: &mut Documento2D,
    posicao: Ponto2D,
    altura: f64,
    rotacao: f64,
    valor: &str,
    ctx: &Contexto<'_>,
) -> ResultadoEdicao {
    if !finito(posicao) || !altura.is_finite() || !rotacao.is_finite() {
        return ResultadoEdicao::recusado(Recusa::NumeroNaoFinito);
    }
    if altura <= 0.0 {
        return recusa(invalido("A altura do texto tem de ser maior que zero."));
    }
    let valor = valor.replace(['\r', '\n'], " ");
    if valor.trim().is_empty() {
        return recusa(invalido("O texto está vazio."));
    }
    let estilo = estilo_de_texto(documento);
    criar(
        documento,
        Forma2D::Texto(Texto {
            posicao: v3(posicao),
            altura,
            rotacao: rotacao.rem_euclid(360.0),
            valor,
            estilo,
            ..Texto::default()
        }),
        ctx,
    )
}

/// Texto de vários parágrafos simples (`MTEXT`): `largura_caixa` 0 não quebra sozinho; as quebras
/// de linha do `valor` viram `\P` do MTEXT.
pub fn texto_multilinha(
    documento: &mut Documento2D,
    posicao: Ponto2D,
    altura: f64,
    largura_caixa: f64,
    valor: &str,
    ctx: &Contexto<'_>,
) -> ResultadoEdicao {
    if !finito(posicao) || !altura.is_finite() || !largura_caixa.is_finite() {
        return ResultadoEdicao::recusado(Recusa::NumeroNaoFinito);
    }
    if altura <= 0.0 || largura_caixa < 0.0 {
        return recusa(invalido(
            "A altura do texto tem de ser maior que zero e a largura da caixa não pode ser negativa.",
        ));
    }
    if valor.trim().is_empty() {
        return recusa(invalido("O texto está vazio."));
    }
    let valor = valor.replace("\r\n", "\n").replace(['\r', '\n'], "\\P");
    let estilo = estilo_de_texto(documento);
    criar(
        documento,
        Forma2D::TextoMultilinha(TextoMultilinha {
            posicao: v3(posicao),
            altura,
            largura_caixa,
            valor,
            estilo,
            ..TextoMultilinha::default()
        }),
        ctx,
    )
}

/// Ponto (`POINT`).
pub fn ponto(documento: &mut Documento2D, q: Ponto2D, ctx: &Contexto<'_>) -> ResultadoEdicao {
    if !finito(q) {
        return ResultadoEdicao::recusado(Recusa::NumeroNaoFinito);
    }
    criar(documento, Forma2D::Ponto(PontoCad { posicao: v3(q) }), ctx)
}

/// Um ponto da cota: onde é, e a entidade da captura (a ponta, o centro...), se houve.
#[derive(Clone, Copy, Debug)]
pub struct PontoDaCota {
    pub ponto: Ponto2D,
    /// `Captura::entidade` do ponto clicado.
    pub entidade: Option<Id<Entidade2D>>,
    /// Ponto de um objeto do projeto (parede, abertura, móvel) capturado na planta: a ponta da
    /// cota segue esse objeto (ver `ligacao_do_ponto_na_planta`). `None` se não houve.
    pub objeto: Option<modelo::LigacaoObjeto>,
}

impl PontoDaCota {
    pub fn solto(ponto: Ponto2D) -> Self {
        PontoDaCota {
            ponto,
            entidade: None,
            objeto: None,
        }
    }
}

/// Cota linear (`DLI`, horizontal por padrão; `rotacao` em graus: 90 vertical) entre dois pontos,
/// com a linha de cota passando por `linha`. Ligada às entidades da captura (ver o módulo).
pub fn cota_linear(
    documento: &mut Documento2D,
    a: PontoDaCota,
    b: PontoDaCota,
    linha: Ponto2D,
    rotacao: f64,
    estilo: &str,
    ctx: &Contexto<'_>,
) -> ResultadoEdicao {
    cota(documento, a, b, linha, Some(rotacao), estilo, ctx)
}

/// Cota alinhada (`DAL`) entre dois pontos.
pub fn cota_alinhada(
    documento: &mut Documento2D,
    a: PontoDaCota,
    b: PontoDaCota,
    linha: Ponto2D,
    estilo: &str,
    ctx: &Contexto<'_>,
) -> ResultadoEdicao {
    cota(documento, a, b, linha, None, estilo, ctx)
}

fn cota(
    documento: &mut Documento2D,
    a: PontoDaCota,
    b: PontoDaCota,
    linha: Ponto2D,
    rotacao: Option<f64>,
    estilo: &str,
    ctx: &Contexto<'_>,
) -> ResultadoEdicao {
    // Na vista o documento é preparado (estilo e escala da vista) antes de criar a cota; uma
    // recusa deixa o documento como estava, preparo incluído.
    let salvo = match ctx.escala_da_vista {
        Some(e) => {
            (!crate::vistas::desenho_da_vista_preparado(documento, e)).then(|| documento.clone())
        }
        // Só copia quando o estilo livre ainda não existe: é o único preparo que o documento sofre.
        None => (ctx.cota_livre
            && documento
                .estilo_cota(crate::vistas::ESTILO_DE_COTA_LIVRE)
                .is_none())
        .then(|| documento.clone()),
    };
    let r = cota_no_documento(documento, a, b, linha, rotacao, estilo, ctx);
    if !r.mudou
        && let Some(s) = salvo
    {
        *documento = s;
    }
    r
}

fn cota_no_documento(
    documento: &mut Documento2D,
    a: PontoDaCota,
    b: PontoDaCota,
    linha: Ponto2D,
    rotacao: Option<f64>,
    estilo: &str,
    ctx: &Contexto<'_>,
) -> ResultadoEdicao {
    if nao_finito(&[a.ponto, b.ponto, linha]) || !rotacao.is_none_or(f64::is_finite) {
        return ResultadoEdicao::recusado(Recusa::NumeroNaoFinito);
    }
    if ctx.espaco != ListaRef::Modelo {
        return recusa(invalido("A cota só se cria no espaço do modelo."));
    }
    if dist(a.ponto, b.ponto) <= tolerancia(a.ponto) {
        return recusa(invalido("Os dois pontos da cota são o mesmo."));
    }
    let (comuns, aviso) = match propriedades_novas(documento) {
        Ok(x) => x,
        Err(r) => return ResultadoEdicao::recusado(r),
    };
    // Desenho livre de uma vista: o estilo é o da vista, na escala dela (a menos que o pedido
    // nomeie outro estilo de propósito).
    let estilo = match ctx.escala_da_vista {
        Some(escala) => {
            crate::vistas::preparar_desenho_da_vista(documento, escala);
            // "Standard" sem diferenciar maiúsculas, como `estilo_cota` o acha.
            if estilo.is_empty() || estilo.eq_ignore_ascii_case("Standard") {
                crate::vistas::ESTILO_DE_COTA
            } else {
                estilo
            }
        }
        // Cota à mão na planta: `AX-COTA-LIVRE`, com a letra das automáticas (em mm do modelo).
        None if ctx.cota_livre
            && (crate::exibicao::mm_por_unidade(documento.unidade) - 1.0).abs() <= 1e-9 =>
        {
            if estilo.is_empty() || estilo.eq_ignore_ascii_case("Standard") {
                crate::vistas::preparar_cota_livre(documento);
                crate::vistas::ESTILO_DE_COTA_LIVRE
            } else {
                estilo
            }
        }
        None => estilo,
    };
    if estilo.is_empty() || documento.estilo_cota(estilo).is_none() && estilo != "Standard" {
        return recusa(invalido(format!(
            "O estilo de cota {estilo} não existe neste desenho."
        )));
    }
    let (pa, pb, pl) = (
        (a.ponto.x, a.ponto.y),
        (b.ponto.x, b.ponto.y),
        (linha.x, linha.y),
    );
    let criada = match rotacao {
        Some(g) => nova_cota_linear(documento, pa, pb, pl, g, estilo),
        None => nova_cota_alinhada(documento, pa, pb, pl, estilo),
    };
    let nova = match criada {
        Ok(n) => n,
        Err(e) => return recusa(invalido(e.to_string())),
    };
    // A cota entra no fim do modelo; ela ganha a camada atual e as ligações.
    let lista_len = documento.modelo.len();
    let ligacoes = {
        let indice = IndiceEntidades::novo(documento);
        let Some(Forma2D::Cota(c)) = indice.entidade(documento, nova.id).map(|e| &e.forma) else {
            return ResultadoEdicao::recusado(Recusa::EntidadeForaDoDocumento);
        };
        let lista = &documento.modelo[..lista_len - 1];
        let mut l = [None, None];
        for (k, ponta) in [a, b].into_iter().enumerate() {
            l[k] = ligar(documento, &indice, lista, c, k, ponta);
        }
        l
    };
    if let Some(Entidade2D {
        forma: Forma2D::Cota(c),
        comuns: cs,
        ..
    }) = documento.modelo.last_mut()
    {
        *cs = comuns;
        for (k, l) in ligacoes.into_iter().enumerate() {
            if let Some(l) = l {
                c.ligacoes[k] = l;
            }
        }
    }
    let mut r = ResultadoEdicao::feito();
    r.ids_afetados.push(nova.id);
    r.cotas_a_redesenhar.clear();
    if let Some(a) = aviso {
        r.avisar(a);
    }
    r
}

/// A ligação da ponta: pela entidade da captura (o ponto da entidade que está em cima do ponto
/// clicado) e, na falta dela, pela regra por posição.
fn ligar(
    documento: &Documento2D,
    indice: &IndiceEntidades,
    lista: &[Entidade2D],
    cota: &modelo::Cota,
    ponta: usize,
    ponto: PontoDaCota,
) -> Option<modelo::LigacaoCota> {
    if let Some(id) = ponto.entidade
        && let Some(e) = indice.entidade(documento, id)
        && let Some(l) = ligacao_na_entidade(e, ponto.ponto)
    {
        return Some(l);
    }
    if let Some(objeto) = ponto.objeto {
        return Some(modelo::LigacaoCota {
            objeto: Some(objeto),
            ponto: v3(ponto.ponto),
            ..modelo::LigacaoCota::default()
        });
    }
    ligacao_da_posicao(lista, cota, ponta)
}

/// A ligação de uma cota ao `ponto` de uma entidade do desenho. Cota e janela não ligam. Só liga se
/// o ponto é um dos pontos da entidade, a até `tolerancia_de_coincidencia`; no meio de uma linha,
/// `None`.
pub fn ligacao_na_entidade(entidade: &Entidade2D, ponto: Ponto2D) -> Option<modelo::LigacaoCota> {
    if matches!(entidade.forma, Forma2D::Cota(_) | Forma2D::Janela(_)) {
        return None;
    }
    let tol = tolerancia_de_coincidencia(ponto);
    let i = pontos_da_entidade(&entidade.forma)
        .iter()
        .position(|q| dist(*q, ponto) <= tol)?;
    ligacao_do_ponto(entidade, i)
}

/// Os padrões de hachura que o desenho oferece.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PadraoDeHachura {
    /// `SOLID`: preenchimento.
    Solido,
    /// Padrão do usuário (`_USER`): linhas paralelas no ângulo (graus) e com o espaçamento dado;
    /// `dupla` cruza a 90 graus.
    Usuario {
        angulo: f64,
        espacamento: f64,
        dupla: bool,
    },
    /// `ANSI31`: linhas a 45 graus a cada `3,175 * escala` (ferro/alvenaria no corte).
    Ansi31 { escala: f64 },
    /// `ANSI37`: quadriculado em diagonal a cada `3,175 * escala`.
    Ansi37 { escala: f64 },
}

/// Hachura (`H`) dos contornos fechados `contornos` (polilinha fechada ou círculo; o primeiro é o
/// externo, os outros são ilhas), sem associação.
pub fn hachura(
    documento: &mut Documento2D,
    contornos: &[Id<Entidade2D>],
    padrao: PadraoDeHachura,
    ctx: &Contexto<'_>,
) -> ResultadoEdicao {
    if contornos.is_empty() {
        return ResultadoEdicao::recusado(Recusa::NadaSelecionado);
    }
    let parametros_ok = match padrao {
        PadraoDeHachura::Solido => true,
        PadraoDeHachura::Usuario {
            angulo,
            espacamento,
            ..
        } => angulo.is_finite() && espacamento.is_finite() && espacamento > 0.0,
        PadraoDeHachura::Ansi31 { escala } | PadraoDeHachura::Ansi37 { escala } => {
            escala.is_finite() && escala > 0.0
        }
    };
    if !parametros_ok {
        return recusa(invalido(
            "O padrão da hachura pede ângulo finito e espaçamento ou escala maiores que zero.",
        ));
    }
    let mut h = Hachura::default();
    let indice = IndiceEntidades::novo(documento);
    for (k, id) in contornos.iter().enumerate() {
        let Some(e) = indice.entidade(documento, *id) else {
            return ResultadoEdicao::recusado(Recusa::EntidadeForaDoDocumento);
        };
        match &e.forma {
            Forma2D::Polilinha(pl) => {
                if !pl.fechada || pl.vertices.len() < 3 {
                    return recusa(MotivoDeComando::ContornoInvalido {
                        texto: "a polilinha tem de ser fechada e ter 3 vértices ou mais.".into(),
                    });
                }
                if pl.vertices.iter().any(|v| v.bojo.abs() > BOJO_MAXIMO) {
                    return recusa(MotivoDeComando::GeometriaDegenerada);
                }
                h.acrescentar_polilinha(pl, k == 0);
                h.elevacao = pl.elevacao;
            }
            Forma2D::Circulo(c) => {
                if !(c.raio.is_finite() && c.raio > 0.0) {
                    return recusa(MotivoDeComando::GeometriaDegenerada);
                }
                h.acrescentar_circulo(p(c.centro.x, c.centro.y), c.raio, k == 0);
            }
            outro => {
                return recusa(MotivoDeComando::ContornoInvalido {
                    texto: format!("{} não é polilinha nem círculo.", outro.nome_dxf()),
                });
            }
        }
    }
    drop(indice);
    match padrao {
        PadraoDeHachura::Solido => h.definir_solida(),
        PadraoDeHachura::Usuario {
            angulo,
            espacamento,
            dupla,
        } => h.definir_usuario(angulo, espacamento, dupla),
        PadraoDeHachura::Ansi31 { escala } => {
            h.definir_usuario(45.0, 3.175 * escala, false);
            h.nome_padrao = "ANSI31".into();
            h.tipo_padrao = 1;
        }
        PadraoDeHachura::Ansi37 { escala } => {
            h.definir_usuario(45.0, 3.175 * escala, true);
            h.nome_padrao = "ANSI37".into();
            h.tipo_padrao = 1;
        }
    }
    criar(documento, Forma2D::Hachura(h), ctx)
}
