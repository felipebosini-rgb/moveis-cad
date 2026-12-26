//! Puxar no modo de edição do modelo livre (2C, parte C): a ferramenta Puxar (P). O primeiro clique pega a face sob o
//! cursor e guarda o ponto do clique; o segundo grava a distância. A distância vem do cursor (`distancia_do_cursor`:
//! exata numa ponta, meio ou aresta de fora do contorno da face, ou numa face paralela; senão, o ponto da normal mais
//! perto do raio do cursor, em mm), ou da medida digitada (positiva no sentido em que o cursor está, negativa no
//! contrário; sem movimento, para fora).
//!
//! **Limite.** Os dois sentidos são calculados uma vez, no primeiro clique (`limite_do_puxar`). Passando do limite, a
//! distância do cursor para nele e o rodapé diz "No limite". A medida digitada além do limite é recusada pela porta
//! (`puxar`), com a frase de B4, e a caixa continua com o número.
//!
//! **Números iguais.** A prévia (o prisma: base, topo e verticais), o rodapé e a gravação saem da mesma distância
//! (`Distancia`). A prévia não passa pela porta: só o cálculo de `modelo_livre::puxar` muda o modelo.
//!
//! A conta do puxar (o limite, o prisma, a soma de bordas) é do `modelo_livre`; aqui fica a escolha da face, a
//! distância e a tela.

use std::sync::Arc;

use modelo_livre::puxar::{self, ErroPuxar, Limite};
use modelo_livre::{AlvoRef, AlvosLivres, DVec3};
use vista3d::matematica::{V3, cruz, dot, escalar, normalizar, somar, subtrair};

use super::Sessao;
use super::desenho_livre::{PRAZO_DA_ACAO, e_arrasto};
use super::edicao_livre::Pecas;
use crate::Ferramenta;
use crate::fita::FOLGA_DA_BARRA;
use crate::inferencia::{self, AlvoDaCaptura, Captura, TipoCaptura};
use crate::medida::formatar_mm;

/// O nome do passo de desfazer de um puxar gravado.
pub(crate) const NOME_DO_PASSO: &str = "Puxar";

/// A cor da prévia do puxar: a mesma das linhas do desenho (2B).
pub(crate) const COR_DA_PREVIA: [u8; 4] = [20, 90, 220, 255];

/// Zona morta do clique (B1), em pixels: até o cursor andar isto desde o clique, a distância é zero e não há lado
/// escolhido (a medida digitada vai para fora). Vezes a escala da tela, como o limiar do arrasto.
pub(crate) const ZONA_MORTA_PX: f64 = 4.0;

/// Abaixo deste ângulo (graus) entre o raio e a normal, o raio não mede a distância (C3, D2). Antes era 2°; a vista de
/// topo amplifica o movimento por 1/seno do ângulo, e 15° limita essa amplificação a cerca de 4 vezes.
const ANGULO_MINIMO_DO_RAIO_GRAUS: f64 = 15.0;

/// O aviso de uma vista em que o cursor não mede a distância (D2): o raio é quase paralelo à normal.
pub(crate) const MENSAGEM_NAO_MEDE: &str =
    "Nesta vista o cursor não mede: digite a distância ou gire a câmera.";

/// Folga (m) do encosto exato (B2): a distância até a face encostada só conta como encosto acima dela. Vale também
/// para a porta do `modelo_livre` (`CHEGADA_M`): o digitado até essa folga além do limite encosta e é aceito.
const FOLGA_DO_ENCOSTO_M: f64 = 1e-5;

/// Uma face pega pelo primeiro clique, com o que o cálculo do puxar precisa. Metros do objeto, exceto onde se diz.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Pegada {
    /// O id da face no núcleo.
    pub(crate) face: u32,
    /// A normal da face (unitária, para fora): a "normal mostrada", no sentido da qual a distância positiva vai.
    pub(crate) normal: DVec3,
    /// O ponto do clique: o que o raio do clique acertou no plano da face (B1). A distância exata sai dele.
    pub(crate) clique: DVec3,
    /// O pixel do clique: a zona morta (`ZONA_MORTA_PX`) se mede a partir dele.
    pub(crate) pixel_do_clique: (f64, f64),
    /// Até onde a face vai no sentido da normal (`None`: caminho livre). Calculado no primeiro clique.
    pub(crate) limite_frente: Option<Limite>,
    /// Até onde a face vai contra a normal (`None`: caminho livre).
    pub(crate) limite_tras: Option<Limite>,
    /// A última distância que o cursor deu, com sinal. Vale quando o raio não decide (quase paralelo à normal).
    pub(crate) ultima_do_cursor: f64,
}

/// O estado do puxar no modo de edição, guardado junto do modo.
#[derive(Debug, Default)]
pub(crate) struct EstadoDoPuxar {
    /// A face pega, se o primeiro clique já foi dado.
    pub(crate) pegada: Option<Pegada>,
    /// A face sob o cursor antes do clique (destacada), fora de uma pegada.
    pub(crate) sob_cursor: Option<u32>,
    /// Os alvos da geometria em que a pegada (ou a face sob o cursor) foi feita. Se a geometria muda (desfazer,
    /// refazer, outra gravação), a malha nova tem outro `Arc`, e o estado do puxar se larga.
    pub(crate) alvos: Option<Arc<AlvosLivres>>,
    /// A última gravação foi recusada por uma distância que ainda serve: `ErroPuxar::Limite` com 0,05 mm ou mais (uma
    /// menor cabe) ou `ErroPuxar::Sumiria` (uma menor não apaga a peça). Aí o rodapé convida a escolher uma distância
    /// menor, até o próximo movimento ou tecla. As outras recusas (limite zero ou menor que 0,05 mm, pequena demais,
    /// grupo bloqueado, parede interna, enterrada...) têm a própria frase e não convidam.
    pub(crate) cabe_menor: bool,
    /// A última gravação deu certo: a mensagem "Puxado ..." fica na faixa até uma tecla ou uma face pega. Um movimento
    /// do cursor que não pega face não a tira (o programa manda movimento até sem o mouse mexer, ao redesenhar).
    pub(crate) gravado: bool,
}

/// A distância corrente do puxar: o que a prévia, o rodapé e a gravação usam. `no_limite` diz que o número foi
/// levado ao limite do sentido.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Distancia {
    /// Metros do objeto, com sinal (positiva no sentido da normal, isto é, para fora).
    pub(crate) metros: f64,
    pub(crate) no_limite: bool,
}

/// A folga com que um limite aceita a medida além dele: só o encosto (a porta do `modelo_livre` aceita até
/// `CHEGADA_M` além dele). Sem encosto, o limite é exato.
fn folga_do_limite(l: Limite) -> f64 {
    if l.encosta { FOLGA_DO_ENCOSTO_M } else { 0.0 }
}

/// Leva uma distância ao limite do seu sentido (C3): passou, para nele e diz que está nele. A folga do encosto (B2)
/// vale como no limite da porta: dentro dela, a medida é aceita e não está "no limite".
pub(crate) fn limitar(pegada: &Pegada, metros: f64) -> Distancia {
    let limite = if metros < 0.0 {
        pegada.limite_tras
    } else {
        pegada.limite_frente
    };
    match limite {
        Some(l) if metros.abs() > l.distancia + folga_do_limite(l) => Distancia {
            metros: l.distancia.copysign(metros),
            no_limite: true,
        },
        Some(l) if metros.abs() > l.distancia => Distancia {
            metros: l.distancia.copysign(metros),
            no_limite: false,
        },
        _ => Distancia {
            metros,
            no_limite: false,
        },
    }
}

/// O sentido em que a medida digitada vai: o do cursor (`+1` sem movimento, ou para fora).
pub(crate) fn sentido_do_cursor(pegada: &Pegada) -> f64 {
    if pegada.ultima_do_cursor < 0.0 {
        -1.0
    } else {
        1.0
    }
}

/// O lado de uma distância: para fora (no sentido da normal) ou para dentro. Zero não tem lado.
fn lado_da_distancia(metros: f64) -> &'static str {
    if metros > 0.0 {
        "para fora"
    } else {
        "para dentro"
    }
}

/// O limite em milímetros como a porta o diz: o mesmo arredondamento de `ErroPuxar::Limite` (milésimo de mm, truncado, e
/// até 2 casas na mensagem). Sem unidade. `modelo_livre` não exporta essa conta, então ela é copiada aqui e a prova é o
/// teste `o_limite_da_tela_e_o_da_porta_sao_o_mesmo_texto`.
pub(crate) fn numero_do_limite_mm(metros: f64) -> String {
    numero_da_distancia_mm(mm_do_limite_da_porta(metros) / 1000.0)
}

/// A distância do rodapé e do "Puxado ...": até 2 casas, truncada, sem sinal nem unidade. É a mesma precisão do limite,
/// para a mesma medida não aparecer com dois números. A folga de 1e-6 mm é contra o erro de ponto flutuante (2,03 mm não
/// vira 2,02).
pub(crate) fn numero_da_distancia_mm(metros: f64) -> String {
    let centesimos = (metros.abs() * 1e5 + 1e-4).floor() as i64;
    let (inteiro, frac) = (centesimos / 100, centesimos % 100);
    match frac {
        0 => inteiro.to_string(),
        f if f % 10 == 0 => format!("{inteiro},{}", f / 10),
        f => format!("{inteiro},{f:02}"),
    }
}

/// O texto da distância no rodapé: a medida com o lado ("100 mm para fora"), ou "No limite" com o máximo quando ela foi
/// levada ao limite (D1, D4). Sem sinal: o lado diz o sentido.
pub(crate) fn texto_da_distancia(d: Distancia) -> String {
    // Zero negativo sai como zero ("-0 mm" não diz nada ao usuário).
    let mm = if d.metros.abs() < 1e-12 {
        0.0
    } else {
        d.metros.abs() * 1000.0
    };
    if !d.no_limite {
        if mm == 0.0 {
            format!("Distância: {}", formatar_mm(0.0))
        } else {
            format!(
                "Distância: {} mm {}",
                numero_da_distancia_mm(d.metros),
                lado_da_distancia(d.metros)
            )
        }
    } else if mm == 0.0 {
        "Esta face não pode ir para esse lado: os lados se atravessam.".to_owned()
    } else {
        format!(
            "No limite: {} mm {}",
            numero_do_limite_mm(d.metros.abs()),
            lado_da_distancia(d.metros)
        )
    }
}

/// O rodapé quando a medida digitada passa do limite: a mesma frase de B4 que a porta devolve no Enter, com o mesmo
/// número (`ErroPuxar::Limite`). Com 0 de limite, a frase do lado que se atravessa.
pub(crate) fn texto_da_recusa_do_limite(d: Distancia) -> String {
    let mm = d.metros.abs() * 1000.0;
    if mm < 1e-9 {
        texto_da_distancia(d)
    } else {
        ErroPuxar::Limite {
            mm: mm_do_limite_da_porta(d.metros.abs()),
        }
        .to_string()
    }
}

/// Se a recusa deixa uma distância menor a escolher (o convite do rodapé): o limite de 0,05 mm ou mais (a frase de
/// "no máximo ... mm" diz um número que cabe) e o `Sumiria` (uma distância menor não apaga a peça). O limite zero ou
/// abaixo de 0,05 mm ("os lados se atravessam") não tem distância menor que sirva, e as outras recusas têm a sua frase.
fn cabe_menor_distancia(erro: &ErroPuxar) -> bool {
    match erro {
        ErroPuxar::Limite { mm } => *mm >= 0.05,
        ErroPuxar::Sumiria => true,
        _ => false,
    }
}

/// O limite em mm pelo mesmo arredondamento que a porta usa na mensagem (milésimo truncado).
fn mm_do_limite_da_porta(metros: f64) -> f64 {
    // em nanômetros inteiros: truncar 2,03 mm em ponto flutuante daria 2,029
    ((metros * 1e9).round() / 1e3).floor() / 1e3
}

/// Se a captura do cursor é um encosto exato (C3): uma ponta, um meio ou uma aresta que não é do contorno da própria
/// face, ou uma face paralela à puxada que não é ela, ou um ponto-guia, ou uma linha-guia no plano da puxada. Uma face de
/// outro objeto não tem a normal aqui: vai pelo raio.
fn e_encosto_exato(pecas: &Pecas, pegada: &Pegada, c: &Captura) -> bool {
    match c.tipo {
        TipoCaptura::Ponta | TipoCaptura::Meio | TipoCaptura::Aresta => {
            !do_contorno_da_face(pecas, pegada.face, c.alvo)
        }
        // Puxar até um ponto-guia é encosto exato, como a ponta. Até uma linha-guia, só se ela está no plano da puxada
        // (a direção é perpendicular à normal da face): a reta deitada define a altura. A em pé não define plano, e a
        // face cai na conta do raio, no milímetro.
        TipoCaptura::PontoGuia => true,
        TipoCaptura::Guia => match c.alvo {
            AlvoDaCaptura::Guia(id) => pecas
                .alvos
                .guias
                .iter()
                .find(|g| g.id == id)
                .and_then(|g| g.direcao)
                .is_some_and(|d| d.dot(pegada.normal).abs() < 1e-6),
            _ => false,
        },
        TipoCaptura::Face => match c.alvo {
            AlvoDaCaptura::DoObjeto(AlvoRef::Face(f)) => {
                f != pegada.face
                    && pecas
                        .alvos
                        .face(f)
                        .is_some_and(|g| g.normal.dot(pegada.normal).abs() > 1.0 - 1e-9)
            }
            _ => false,
        },
        _ => false,
    }
}

/// O alvo é do contorno da face (ou dos furos dela): a ponta é um vértice da face, e a aresta tem as duas pontas nela.
pub(crate) fn do_contorno_da_face(pecas: &Pecas, face: u32, alvo: AlvoDaCaptura) -> bool {
    let Some(f) = pecas.alvos.face(face) else {
        return false;
    };
    match alvo {
        AlvoDaCaptura::DoObjeto(AlvoRef::Vertice(v)) => f.vertices.contains(&v),
        AlvoDaCaptura::DoObjeto(AlvoRef::Aresta(a)) => pecas.alvos.aresta(a).is_some_and(|ar| {
            f.vertices.contains(&ar.vertices[0]) && f.vertices.contains(&ar.vertices[1])
        }),
        _ => false,
    }
}

/// A normal de uma face (`normal` em metros do objeto) no mundo (mm), unitária. Serve ao puxar e ao contorno.
pub(crate) fn normal_no_mundo(pecas: &Pecas, normal: DVec3) -> V3 {
    let n = pecas
        .transformacao
        .aplicar_vetor([normal.x, normal.y, normal.z]);
    normalizar(n)
}

/// A distância que o cursor dá (C3), em metros com sinal, sem limite. Dentro da zona morta do clique (B1), zero. Encosto
/// exato (B2: só se a distância passa da folga): a distância do ponto capturado ao plano do clique. Linha-guia em pé ou
/// inclinada: a distância do ponto marcado na guia ao plano do clique, arredondada para 1 mm. Senão, o ponto da
/// normal da face mais perto do raio do cursor, arredondado para 1 mm. `None` se o raio é quase paralelo à normal
/// (menos de `ANGULO_MINIMO_DO_RAIO_GRAUS`) ou não há raio: quem chama mantém a última.
pub(crate) fn distancia_do_cursor(
    pecas: &Pecas,
    pegada: &Pegada,
    captura: Option<&Captura>,
    pos: (f64, f64),
) -> Option<f64> {
    let (dx, dy) = (
        pos.0 - pegada.pixel_do_clique.0,
        pos.1 - pegada.pixel_do_clique.1,
    );
    if dx.hypot(dy) < ZONA_MORTA_PX * pecas.escala {
        return Some(0.0);
    }
    medida_do_cursor(pecas, pegada, captura, pos)
}

/// A medida que o cursor dá fora da zona morta: o encosto exato (B2), ou o raio. `None` se o raio não mede nesta vista.
pub(crate) fn medida_do_cursor(
    pecas: &Pecas,
    pegada: &Pegada,
    captura: Option<&Captura>,
    pos: (f64, f64),
) -> Option<f64> {
    if let Some(c) = captura
        && e_encosto_exato(pecas, pegada, c)
    {
        let d = (c.ponto_objeto - pegada.clique).dot(pegada.normal);
        // Face do mesmo plano, ou captura que já está na altura do clique: não é encosto (B2), vale o raio.
        if d.abs() > FOLGA_DO_ENCOSTO_M {
            return Some(d);
        }
    }
    // Linha-guia em pé ou inclinada (não foi encosto exato): a altura é a do ponto que o cursor marca na guia, no
    // milímetro. Pelo raio, o topo ficava longe do que se via (0,798 com o cursor marcado em 0,970).
    if let Some(c) = captura
        && c.tipo == TipoCaptura::Guia
    {
        let d = (c.ponto_objeto - pegada.clique).dot(pegada.normal);
        if d.abs() > FOLGA_DO_ENCOSTO_M {
            return Some((d * 1000.0).round() / 1000.0);
        }
    }
    let (w, h) = pecas.viewport;
    let raio = pecas.camera.raio_do_pixel(pos.0, pos.1, w, h)?;
    let n = normal_no_mundo(pecas, pegada.normal);
    let p0 = crate::inferencia::mundo_de_metros(&pecas.transformacao, pegada.clique);
    let s = ponto_da_normal_mais_perto_do_raio(raio.origem, raio.direcao, p0, n)?;
    Some(s.round() / 1000.0)
}

/// O ponto da reta da normal (`p0 + s n`) mais perto do raio (`origem + t dir`), como `s` em mm, com o ajuste do olho: se
/// esse ponto fica atrás da origem do raio, o mais perto é a própria origem. `None` se o raio é quase paralelo à normal
/// (menos de `ANGULO_MINIMO_DO_RAIO_GRAUS`).
pub(crate) fn ponto_da_normal_mais_perto_do_raio(
    origem: V3,
    direcao: V3,
    p0: V3,
    n: V3,
) -> Option<f64> {
    let dir = normalizar(direcao);
    let b = dot(n, dir);
    if b.abs() > ANGULO_MINIMO_DO_RAIO_GRAUS.to_radians().cos() {
        return None;
    }
    // `w0` vai do olho ao ponto inicial; `e` e `d` são as projeções dele no raio e na normal.
    let w0 = subtrair(p0, origem);
    let d = dot(n, w0);
    let e = dot(dir, w0);
    let mut s = (b * e - d) / (1.0 - b * b);
    // O raio começa no olho: se o ponto mais perto da normal fica atrás dele, o mais perto é o próprio olho.
    if e + s * b < 0.0 {
        s = -d;
    }
    Some(s)
}

/// A distância que o cursor dá, com o limite (o que a gravação e a prévia usam quando não há medida digitada).
fn distancia_do_cursor_limitada(
    pecas: &Pecas,
    pegada: &Pegada,
    captura: Option<&Captura>,
    pos: (f64, f64),
) -> (Option<f64>, Distancia) {
    let cru = distancia_do_cursor(pecas, pegada, captura, pos);
    let d = limitar(pegada, cru.unwrap_or(pegada.ultima_do_cursor));
    (cru, d)
}

/// Os contornos da prévia: a base (as arestas da face, furos incluídos), o topo (a mesma figura deslocada pela distância)
/// e as verticais de cada vértice. Em mm no mundo. Só lê a geometria: não passa pela porta.
pub(crate) fn linhas_do_prisma(
    pecas: &Pecas,
    pegada: &Pegada,
    metros: f64,
) -> Vec<vista3d::Linha3d> {
    let Some(f) = pecas.alvos.face(pegada.face) else {
        return Vec::new();
    };
    let t = pecas.transformacao;
    let mundo = |p: DVec3| inferencia::mundo_de_metros(&t, p);
    let topo = |p: DVec3| p + pegada.normal * metros;
    let mut linhas = Vec::new();
    for a in pecas
        .alvos
        .arestas
        .iter()
        .filter(|a| f.vertices.contains(&a.vertices[0]) && f.vertices.contains(&a.vertices[1]))
    {
        linhas.push(vista3d::Linha3d {
            a: mundo(a.a),
            b: mundo(a.b),
            cor: COR_DA_PREVIA,
        });
        linhas.push(vista3d::Linha3d {
            a: mundo(topo(a.a)),
            b: mundo(topo(a.b)),
            cor: COR_DA_PREVIA,
        });
    }
    for v in &f.vertices {
        if let Some(vt) = pecas.alvos.vertice(*v) {
            linhas.push(vista3d::Linha3d {
                a: mundo(vt.ponto),
                b: mundo(topo(vt.ponto)),
                cor: COR_DA_PREVIA,
            });
        }
    }
    linhas
}

/// Faces acertadas a menos disto (mm) do acerto mais perto contam como o mesmo ponto: num canto ou aresta, as faces
/// que se encontram ali. Entre elas, o desempate é pela frente, não pela distância (que varia com o arredondamento).
const JANELA_DO_CLIQUE_MM: f64 = 1e-3;

/// Teste raio-triângulo com a folga da barra (mm, no mundo). `None` se o raio não acerta o triângulo pela frente.
fn acerto_com_folga(origem: V3, dir: V3, v: &[V3; 3]) -> Option<f64> {
    let (e1, e2) = (subtrair(v[1], v[0]), subtrair(v[2], v[0]));
    let p = cruz(dir, e2);
    let det = dot(e1, p);
    if det.abs() < 1e-12 {
        return None;
    }
    let inv = 1.0 / det;
    let s = subtrair(origem, v[0]);
    let u = dot(s, p) * inv;
    if !(-FOLGA_DA_BARRA..=1.0 + FOLGA_DA_BARRA).contains(&u) {
        return None;
    }
    let q = cruz(s, e1);
    let w = dot(dir, q) * inv;
    if w < -FOLGA_DA_BARRA || u + w > 1.0 + FOLGA_DA_BARRA {
        return None;
    }
    let t = dot(e2, q) * inv;
    (t > 0.0).then_some(t)
}

/// O que o clique de Puxar ou de Contorno acha sob o cursor, com a regra de grupo (G5b).
#[derive(Clone, Copy, Debug)]
pub(crate) enum FaceDoClique {
    /// Nenhuma face deste modelo ali (vazio, outro objeto, peça, tampa do corte).
    Nenhuma,
    /// A face (id) e o ponto do acerto (mm, no mundo).
    Pega(u32, V3),
    /// A face é de um grupo que a regra de grupo não deixa mexer.
    Recusada,
}

/// A face do modelo em edição que o clique pega (C2), com a regra de grupo (G5b). Entre as faces que o raio acerta,
/// vale a mais perto; mas as que estão a menos de `JANELA_DO_CLIQUE_MM` dela contam como o mesmo ponto (um canto ou
/// aresta), e entre elas vale a que o observador vê de mais frente, e depois a de menor id. Assim o clique num canto ou
/// aresta exatos não depende do arredondamento (C2, teste de 1e-9 px). Se alguma dessas faces é editável, só as
/// editáveis concorrem.
pub(crate) fn face_do_clique(
    pecas: &Pecas,
    regra: crate::escolha::RegraDeGrupo,
    pos: (f64, f64),
) -> FaceDoClique {
    let (w, h) = pecas.viewport;
    let Some(raio) = pecas.camera.raio_do_pixel(pos.0, pos.1, w, h) else {
        return FaceDoClique::Nenhuma;
    };
    if regra == crate::escolha::RegraDeGrupo::Desligada {
        // Outro objeto ou uma peça mais perto: o cursor não está numa face do modelo em edição. Uma instância de grupo
        // que a regra não deixa mexer é recusada, para a frase dizer por quê.
        if let Some((acerto, _)) = inferencia::face_sob_o_cursor(&pecas.contexto(), pos) {
            match acerto.alvo {
                AlvoDaCaptura::DoObjeto(AlvoRef::Face(_)) => {}
                AlvoDaCaptura::DoObjeto(a @ AlvoRef::Instancia(_))
                    if !regra.editavel(&pecas.alvos, a) =>
                {
                    return FaceDoClique::Recusada;
                }
                _ => return FaceDoClique::Nenhuma,
            }
        }
    } else {
        // Com a regra ligada, uma face solta vence a instância de P fechado que está sob ela. Nada e Tampa seguem
        // para o laço, como quando `face_sob_o_cursor` não acha face.
        match inferencia::face_sob_com_regra(&pecas.contexto(), regra, &raio) {
            inferencia::FaceSob::Outro(_) => return FaceDoClique::Nenhuma,
            inferencia::FaceSob::DoObjeto(acerto) => match acerto.alvo {
                AlvoDaCaptura::DoObjeto(AlvoRef::Face(_)) => {}
                AlvoDaCaptura::DoObjeto(a @ AlvoRef::Instancia(_))
                    if !regra.editavel(&pecas.alvos, a) =>
                {
                    return FaceDoClique::Recusada;
                }
                _ => return FaceDoClique::Nenhuma,
            },
            inferencia::FaceSob::Nada | inferencia::FaceSob::Tampa => {}
        }
    }
    let t = pecas.transformacao;
    let dir = normalizar(raio.direcao);
    // (distância, id da face, frente, ponto, editável)
    let mut acertos: Vec<(f64, u32, f64, V3, bool)> = Vec::new();
    for f in &pecas.alvos.faces {
        let normal = normalizar(t.aplicar_vetor([f.normal.x, f.normal.y, f.normal.z]));
        let frente = -dot(normal, dir);
        for tri in &f.triangulos {
            let mundo = tri.map(|q| inferencia::mundo_de_metros(&t, q));
            let Some(s) = acerto_com_folga(raio.origem, dir, &mundo) else {
                continue;
            };
            let ponto = somar(raio.origem, escalar(dir, s));
            // Com o corte ligado, o que ele retira não é face.
            if !super::edicao_livre::plano_fica(&pecas.corte, ponto) {
                continue;
            }
            // A regra só se consulta quando o raio acerta (custo do clique em modelo grande).
            let editavel = regra.editavel(&pecas.alvos, AlvoRef::Face(f.id));
            acertos.push((s, f.id, frente, ponto, editavel));
        }
    }
    let mais_perto = acertos.iter().map(|a| a.0).fold(f64::INFINITY, f64::min);
    let na_janela: Vec<_> = acertos
        .iter()
        .filter(|a| a.0 <= mais_perto + JANELA_DO_CLIQUE_MM)
        .copied()
        .collect();
    // Se há editável na janela, só as editáveis concorrem: a face de P fechado não tapa a de um retângulo solto.
    let concorrem: Vec<_> = if na_janela.iter().any(|a| a.4) {
        na_janela.into_iter().filter(|a| a.4).collect()
    } else {
        na_janela
    };
    let Some((_, id, frente, ponto, editavel)) = concorrem
        .into_iter()
        .min_by(|a, b| b.2.total_cmp(&a.2).then(a.1.cmp(&b.1)))
    else {
        return FaceDoClique::Nenhuma;
    };
    // Com o corte, a face vista de costas é a tampa (não é alvo), como em `face_sob_o_cursor`.
    if pecas.corte.is_some() && frente < 0.0 {
        return FaceDoClique::Nenhuma;
    }
    if !editavel {
        return FaceDoClique::Recusada;
    }
    FaceDoClique::Pega(id, ponto)
}

impl Sessao {
    /// Um clique com Puxar (C2 e C6). Sem face pega, pega a face sob o cursor; com ela, grava a distância do cursor.
    pub(crate) fn clicar_puxar(&mut self, pos: (f64, f64)) {
        self.garantir_captura();
        let captura = self.edicao_livre.as_ref().and_then(|e| e.captura);
        self.clicar_puxar_com(pos, captura);
    }

    /// O clique do puxar com a captura dada: a do cursor, ou a do aperto de um arrasto (B6).
    pub(crate) fn clicar_puxar_com(&mut self, pos: (f64, f64), captura: Option<Captura>) {
        self.esquecer_o_gravado();
        let Some(pecas) = self.pecas_da_edicao() else {
            return;
        };
        let pegada = self
            .edicao_livre
            .as_ref()
            .and_then(|e| e.puxar.pegada.clone());
        match pegada {
            None => self.pegar_face(&pecas, pos, captura),
            Some(pegada) => {
                let (_, d) = distancia_do_cursor_limitada(&pecas, &pegada, captura.as_ref(), pos);
                if d.metros.abs() < 1e-12 {
                    self.mensagem =
                        if medida_do_cursor(&pecas, &pegada, captura.as_ref(), pos).is_none() {
                            MENSAGEM_NAO_MEDE.to_owned()
                        } else {
                            "Mova o cursor para indicar a distância.".to_owned()
                        };
                    return;
                }
                self.gravar_puxar(d.metros);
            }
        }
    }

    /// Um clique ou Enter novo: o que ele disser já não é o "Puxado ..." da gravação anterior, e sai no próximo movimento.
    fn esquecer_o_gravado(&mut self) {
        if let Some(e) = self.edicao_livre.as_mut() {
            e.puxar.gravado = false;
        }
    }

    /// O primeiro clique: pega a face sob o cursor, calcula os dois limites e guarda o ponto do clique (C2, C3).
    fn pegar_face(&mut self, pecas: &Pecas, pos: (f64, f64), captura: Option<Captura>) {
        if captura.is_none() {
            self.mensagem = "Aponte para uma face deste modelo.".to_owned();
            return;
        }
        let regra = self.regra_de_grupo();
        let (face, ponto_do_acerto) = match face_do_clique(pecas, regra, pos) {
            FaceDoClique::Pega(face, ponto) => (face, ponto),
            FaceDoClique::Recusada => {
                self.mensagem = super::grupos_livres::frase_de_recusa(regra).to_owned();
                // O movimento que vem logo depois do clique não a apaga.
                self.guardar_aviso_do_comando();
                return;
            }
            FaceDoClique::Nenhuma => {
                self.mensagem = "Clique numa face deste modelo para puxar.".to_owned();
                return;
            }
        };
        let Some(alvo_face) = pecas.alvos.face(face) else {
            return;
        };
        let normal = alvo_face.normal;
        let Some(objeto) = self.editando_livre() else {
            return;
        };
        let Some(modelo) = self.modelo_livre_do_projeto(objeto) else {
            return;
        };
        let (frente, tras) = match (
            puxar::limite_do_puxar(&modelo, face, true),
            puxar::limite_do_puxar(&modelo, face, false),
        ) {
            (Ok(frente), Ok(tras)) => (frente, tras),
            (Err(erro), _) | (_, Err(erro)) => {
                self.mensagem = erro.to_string();
                return;
            }
        };
        // O ponto do clique é o que o raio acertou na face (B1). A captura pode estar numa borda, a alguns mm do que o
        // clique pegou: ela não entra na distância, senão um clique perto de uma borda já daria uma medida.
        let clique = inferencia::ponto_objeto_de_mundo(&pecas.transformacao, ponto_do_acerto);
        if let Some(e) = self.edicao_livre.as_mut() {
            e.puxar.pegada = Some(Pegada {
                face,
                normal,
                clique,
                pixel_do_clique: pos,
                limite_frente: frente,
                limite_tras: tras,
                ultima_do_cursor: 0.0,
            });
            e.puxar.sob_cursor = None;
            e.puxar.alvos = Some(Arc::clone(&pecas.alvos));
            e.puxar.cabe_menor = false;
            e.puxar.gravado = false;
        }
        self.mensagem.clear();
        self.atualizar_previa_do_puxar();
    }

    /// Grava o puxar de `metros` (com sinal) na face pega, num passo "Puxar" (C6). Recusado, a pegada e a caixa ficam e
    /// a mensagem diz por quê. Gravado, nada fica escolhido e a ferramenta segue ativa.
    fn gravar_puxar(&mut self, metros: f64) -> bool {
        let Some(objeto) = self.editando_livre() else {
            return false;
        };
        let Some(face) = self
            .edicao_livre
            .as_ref()
            .and_then(|e| e.puxar.pegada.as_ref())
            .map(|p| p.face)
        else {
            return false;
        };
        // Só a recusa em que uma distância menor serve pede outra: o erro do puxar é guardado como tal (não se compara a
        // frase). O núcleo devolve a recusa já como texto, por isso a marca sai do próprio erro, dentro da operação.
        let mut cabe = false;
        let resultado = self.gravar_acao_livre(objeto, NOME_DO_PASSO, |m| {
            puxar::puxar(m, face, metros, Some(PRAZO_DA_ACAO))
                .map(|p| (p, p.mudou))
                .inspect_err(|erro| {
                    cabe = cabe_menor_distancia(erro);
                })
        });
        match resultado {
            Err(erro) => {
                self.mensagem = erro.to_string();
                if let Some(e) = self.edicao_livre.as_mut() {
                    e.puxar.cabe_menor = cabe;
                }
                false
            }
            Ok(None) => {
                self.mensagem = "A distância é zero: nada mudou.".to_owned();
                false
            }
            Ok(Some(_)) => {
                if let Some(e) = self.edicao_livre.as_mut() {
                    e.puxar = EstadoDoPuxar {
                        gravado: true,
                        ..EstadoDoPuxar::default()
                    };
                    e.caixa.limpar();
                    e.desenho = Default::default();
                    e.escolhidos.clear();
                }
                self.mensagem = format!(
                    "Puxado {} mm {}.",
                    numero_da_distancia_mm(metros),
                    lado_da_distancia(metros)
                );
                true
            }
        }
    }

    /// Enter com Puxar: a medida digitada põe a distância (positiva no sentido do cursor, negativa no contrário). Sem
    /// medida, vale como o clique: a distância do cursor. Sem face pega, avisa.
    pub(crate) fn enter_puxar(&mut self) {
        self.garantir_captura();
        self.esquecer_o_gravado();
        let Some(e) = self.edicao_livre.as_ref() else {
            return;
        };
        let Some(pegada) = e.puxar.pegada.clone() else {
            self.mensagem = "Clique na face antes de digitar a distância.".to_owned();
            return;
        };
        if e.caixa.vazia() {
            let (Some(pos), captura) = (e.cursor, e.captura) else {
                self.mensagem = "Mova o cursor para indicar a distância.".to_owned();
                return;
            };
            self.clicar_puxar_com(pos, captura);
            return;
        }
        let valor = match e.caixa.valor_com_sinal_mm() {
            Ok(v) => v,
            Err(erro) => {
                self.mensagem = erro.to_string();
                return;
            }
        };
        // Além do limite, a porta recusa (B4): a caixa segue com o número.
        self.gravar_puxar(sentido_do_cursor(&pegada) * valor / 1000.0);
    }

    /// A prévia e o rodapé do puxar: o cursor atualiza a última distância; a medida digitada, se há e se lê, manda. As
    /// duas saem da mesma `Distancia` que a gravação usa (C5).
    pub(crate) fn atualizar_previa_do_puxar(&mut self) {
        let Some(pegada) = self
            .edicao_livre
            .as_ref()
            .and_then(|e| e.puxar.pegada.clone())
        else {
            if let Some(e) = self.edicao_livre.as_mut() {
                e.desenho.previa.clear();
                e.desenho.medidas = None;
            }
            return;
        };
        let Some(pecas) = self.pecas_da_edicao() else {
            return;
        };
        let Some((captura, cursor, caixa)) = self
            .edicao_livre
            .as_ref()
            .map(|e| (e.captura, e.cursor, e.caixa.clone()))
        else {
            return;
        };
        let mut pegada = pegada;
        let (cru, do_cursor) = match cursor {
            Some(pos) => distancia_do_cursor_limitada(&pecas, &pegada, captura.as_ref(), pos),
            None => (None, limitar(&pegada, pegada.ultima_do_cursor)),
        };
        // Vista que não mede: nem o raio nem o encosto dão medida (a zona morta não conta aqui).
        let nao_mede = cursor
            .is_some_and(|pos| medida_do_cursor(&pecas, &pegada, captura.as_ref(), pos).is_none());
        if let Some(m) = cru {
            pegada.ultima_do_cursor = m;
        }
        // A medida digitada além do limite: a prévia mostra a peça até o limite, e o rodapé diz a mesma frase que o
        // Enter recebe (a porta recusa, B4). Assim, rodapé e gravação não discordam.
        let mut digitada_alem = false;
        let mut ilegivel = false;
        let d = if caixa.vazia() {
            do_cursor
        } else {
            match caixa.valor_com_sinal_mm() {
                Ok(mm) => {
                    let d = limitar(&pegada, sentido_do_cursor(&pegada) * mm / 1000.0);
                    digitada_alem = d.no_limite;
                    d
                }
                Err(_) => {
                    ilegivel = true;
                    do_cursor
                }
            }
        };
        let previa = linhas_do_prisma(&pecas, &pegada, d.metros);
        // D6: a caixa que não se lê não mostra a distância do cursor como se valesse. D2: sem medida no raio, o rodapé
        // diz que a vista não mede (o cursor só vale com a medida digitada ou a câmera girada).
        let medidas = if ilegivel {
            "Medida não entendida.".to_owned()
        } else if digitada_alem {
            texto_da_recusa_do_limite(d)
        } else if nao_mede && caixa.vazia() && d.metros.abs() < 1e-12 {
            // Com a última distância guardada, é ela que o clique grava: o rodapé a mostra. Sem distância, o rodapé diz só o aviso (item 9): "Distância: 0 mm" cortava a frase na tela.
            MENSAGEM_NAO_MEDE.to_owned()
        } else {
            texto_da_distancia(d)
        };
        if let Some(e) = self.edicao_livre.as_mut() {
            // A última distância do cursor fica guardada na pegada (ela decide o sentido da medida digitada).
            e.puxar.pegada = Some(pegada);
            e.desenho.previa = previa;
            e.desenho.medidas = Some(medidas);
        }
    }

    /// O arrasto do Puxar, do Contorno, do Mover, do Girar e da Escala com o botão apertado (D3): quando ele passa de
    /// `limiar_px` (vezes a escala), a face do aperto é pega, ou o primeiro ponto é marcado no aperto, e a prévia
    /// acompanha o cursor. O soltar grava como um clique (ver `soltar_com_desenho`). Sem aperto com captura, só move.
    pub fn arrastar_puxar(&mut self, pos: (f64, f64), limiar_px: f64) {
        if !matches!(
            self.ferramenta,
            Ferramenta::Puxar
                | Ferramenta::Offset
                | Ferramenta::Mover
                | Ferramenta::Girar
                | Ferramenta::Escala
        ) || self.edicao_livre.is_none()
        {
            return;
        }
        self.mover_aviso_do_puxar();
        let aperto = self
            .edicao_livre
            .as_ref()
            .filter(|e| {
                e.puxar.pegada.is_none()
                    && e.offset.pegada.is_none()
                    && e.transformar.pegada.is_none()
            })
            .and_then(|e| e.desenho.aperto.map(|(p, _)| p));
        if let Some(aperto) = aperto
            && e_arrasto(aperto, pos, limiar_px)
        {
            self.clicar_no_aperto_do_desenho();
            let marcou = self.mover_tem_pegada();
            if let Some(e) = self.edicao_livre.as_mut() {
                e.arrasto_do_mover = marcou;
            }
        }
        self.mover_na_edicao_livre(pos);
    }

    /// O aviso do puxar (uma recusa, uma caixa que não se lê, um pedido de clique) sai com o próximo movimento ou tecla
    /// (D6). A distância do rodapé fica. Chamada pelas teclas; o movimento do cursor usa `mover_aviso_do_puxar`.
    pub(crate) fn soltar_aviso_do_puxar(&mut self) {
        if !matches!(self.ferramenta, Ferramenta::Puxar | Ferramenta::Offset) {
            return;
        }
        if let Some(e) = self.edicao_livre.as_mut() {
            e.puxar.cabe_menor = false;
            e.puxar.gravado = false;
            e.offset.recusado = false;
            e.offset.gravado = false;
        }
        self.mensagem.clear();
    }

    /// O movimento do cursor no puxar: sai com o aviso de recusa (D6), mas não com o "Puxado ..." de uma gravação feita
    /// (item 7 da rodada 2 da tela): esse fica até uma tecla ou uma face pega, como a faixa do retângulo.
    pub(crate) fn mover_aviso_do_puxar(&mut self) {
        if self
            .edicao_livre
            .as_ref()
            .is_some_and(|e| e.puxar.gravado || e.offset.gravado)
        {
            return;
        }
        self.soltar_aviso_do_puxar();
    }

    /// O texto do rodapé no puxar: sem face, o passo; com ela, a distância corrente e o que fazer.
    pub(crate) fn texto_do_passo_do_puxar(&self) -> String {
        let Some(e) = self.edicao_livre.as_ref() else {
            return String::new();
        };
        // Depois de uma recusa, o passo pede outra distância (D5): não convida a clicar no mesmo lugar.
        let proximo = if e.puxar.cabe_menor {
            "Escolha uma distância menor."
        } else {
            "Clique para puxar, ou digite a distância e tecle Enter. Esc cancela."
        };
        match (e.puxar.pegada.is_some(), e.desenho.medidas.as_deref()) {
            (false, _) => "Clique na face que vai puxar. Esc sai.".to_owned(),
            (true, Some(MENSAGEM_NAO_MEDE)) => MENSAGEM_NAO_MEDE.to_owned(),
            // A mesma frase já é a mensagem da recusa (o status junta mensagem e passo): não se repete.
            (true, Some(medidas))
                if self.mensagem.trim_end_matches('.') == medidas.trim_end_matches('.') =>
            {
                proximo.to_owned()
            }
            (true, Some(medidas)) => {
                // A frase de recusa já termina em ponto.
                let ponto = if medidas.ends_with('.') { "" } else { "." };
                format!("{medidas}{ponto} {proximo}")
            }
            (true, None) => proximo.to_owned(),
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn pegada_de_teste(frente: Option<f64>, tras: Option<f64>) -> Pegada {
        Pegada {
            face: 1,
            normal: DVec3::Z,
            clique: DVec3::ZERO,
            pixel_do_clique: (0.0, 0.0),
            limite_frente: frente.map(|d| Limite {
                distancia: d,
                encosta: true,
            }),
            limite_tras: tras.map(|d| Limite {
                distancia: d,
                encosta: false,
            }),
            ultima_do_cursor: 0.0,
        }
    }

    #[test]
    fn limitar_para_no_limite_do_sentido_e_diz_que_esta_nele() {
        let p = pegada_de_teste(Some(0.72), Some(0.5));
        assert_eq!(
            limitar(&p, 0.1),
            Distancia {
                metros: 0.1,
                no_limite: false
            }
        );
        assert_eq!(
            limitar(&p, 0.9),
            Distancia {
                metros: 0.72,
                no_limite: true
            },
            "para no limite do sentido positivo"
        );
        assert_eq!(
            limitar(&p, -0.9),
            Distancia {
                metros: -0.5,
                no_limite: true
            },
            "e o negativo tem o limite dele"
        );
        let livre = pegada_de_teste(None, None);
        assert_eq!(limitar(&livre, 9.0).metros, 9.0, "caminho livre não limita");
    }

    #[test]
    fn texto_do_rodape_diz_no_limite_com_os_mesmos_mm() {
        let d = Distancia {
            metros: 0.72,
            no_limite: true,
        };
        assert_eq!(texto_da_distancia(d), "No limite: 720 mm para fora");
        let d = Distancia {
            metros: 0.1,
            no_limite: false,
        };
        assert_eq!(texto_da_distancia(d), "Distância: 100 mm para fora");
        // D1: o sinal não aparece; o lado diz o sentido.
        let d = Distancia {
            metros: -0.05,
            no_limite: false,
        };
        assert_eq!(texto_da_distancia(d), "Distância: 50 mm para dentro");
        let zero = Distancia {
            metros: 0.0,
            no_limite: true,
        };
        assert!(texto_da_distancia(zero).contains("não pode ir para esse lado"));
    }

    #[test]
    fn folga_do_encosto_aceita_o_limite_e_so_passa_dela() {
        // B2/D4: o encosto aceita até 1e-5 m além do limite (como a porta); além disso, está fora e para no limite.
        let p = pegada_de_teste(Some(0.72), None);
        let dentro = limitar(&p, 0.72 + 5e-6);
        assert!(!dentro.no_limite, "dentro da folga não está no limite");
        assert_eq!(dentro.metros, 0.72, "e a medida vai para o limite exato");
        let fora = limitar(&p, 0.72 + 2e-5);
        assert!(fora.no_limite, "passou da folga: está no limite");
        // Sem encosto, o limite é exato: 5e-6 m além já passa.
        let exato = pegada_de_teste(None, Some(0.5));
        assert!(limitar(&exato, -(0.5 + 5e-6)).no_limite);
    }

    #[test]
    fn sem_movimento_a_medida_digitada_vai_para_fora() {
        let mut p = pegada_de_teste(None, None);
        assert_eq!(sentido_do_cursor(&p), 1.0, "sem movimento: para fora");
        p.ultima_do_cursor = -0.02;
        assert_eq!(sentido_do_cursor(&p), -1.0, "cursor do lado de dentro");
        p.ultima_do_cursor = 0.02;
        assert_eq!(sentido_do_cursor(&p), 1.0);
    }
}

#[cfg(test)]
mod sessao_testes {
    //! As provas do puxar pela sessão (C1 a C7): a caixa de 600 x 560 x 720 mm, com o clique, o cursor e a medida
    //! digitada, como o programa faz. O sólido confere-se pela malha de triângulos do modo (`AlvosLivres`): cada aresta
    //! de triângulo sai num sentido e volta no outro, e o volume é a soma de divergência.
    use std::collections::BTreeMap;

    use modelo::{Id, ObjetoLivre};
    use modelo_livre::{AlvosLivres, DVec3, de_geometria};

    use super::*;
    use crate::{Ferramenta, Modificadores, Sessao};

    const VOLUME_DA_CAIXA: f64 = 0.6 * 0.56 * 0.72;
    /// Caixa com o topo puxado 100 mm: a caixa mais um prisma de 0,6 x 0,56 x 0,1 m.
    const VOLUME_COM_100_PARA_FORA: f64 = VOLUME_DA_CAIXA + 0.6 * 0.56 * 0.1;
    /// O mesmo prisma para dentro: a caixa menos o prisma.
    const VOLUME_COM_100_PARA_DENTRO: f64 = VOLUME_DA_CAIXA - 0.6 * 0.56 * 0.1;

    fn sessao_com_caixa() -> (Sessao, Id<ObjetoLivre>) {
        let mut s = Sessao::nova();
        s.definir_viewport(1000.0, 800.0);
        let id = s.inserir_modelo_livre().expect("inserir");
        let caixa = modelo_livre::caixa_em_mm([600.0, 560.0, 720.0]).expect("caixa");
        s.gravar_geometria_livre(id, caixa, "Teste")
            .expect("gravar");
        s.enquadrar_tudo();
        s.entrar_na_edicao_livre(id).expect("entrar");
        (s, id)
    }

    /// O ponto (mm locais do objeto) no mundo (mm), com a posição do projeto.
    fn mundo_do_objeto(s: &Sessao, id: Id<ObjetoLivre>, local_mm: [f64; 3]) -> V3 {
        let o = s.projeto().modelos_livres().obter(id).expect("objeto");
        vista3d::cena::posicao_do_modelo_livre(s.projeto(), o).aplicar(local_mm)
    }

    /// O pixel de um ponto do mundo (mm), com a câmera atual.
    fn pixel_de(s: &mut Sessao, p: V3) -> (f64, f64) {
        let (w, h) = s.viewport();
        let m = s.camera_vista().matriz_visao_projecao(w / h);
        let (x, y, _) = vista3d::projetar_com(&m, p, w, h).expect("ponto visível");
        (x, y)
    }

    /// O pixel de um ponto do objeto (mm locais).
    fn pixel_do_objeto(s: &mut Sessao, id: Id<ObjetoLivre>, local_mm: [f64; 3]) -> (f64, f64) {
        let p = mundo_do_objeto(s, id, local_mm);
        pixel_de(s, p)
    }

    /// O cursor vai ao pixel e clica (o que o programa faz com um clique: movimento antes, depois o clique).
    fn clicar(s: &mut Sessao, pixel: (f64, f64)) {
        s.fita_mover(pixel.0, pixel.1);
        s.clicar_em(0, pixel.0, pixel.1, Modificadores::NENHUM);
    }

    /// A malha do objeto (metros, no sistema do objeto) pelos alvos do modo.
    fn alvos_do(s: &Sessao, id: Id<ObjetoLivre>) -> AlvosLivres {
        let o = s.projeto().modelos_livres().obter(id).expect("objeto");
        let (m, _) = de_geometria(&o.geometria).expect("abre");
        AlvosLivres::de_modelo(&m)
    }

    /// Volume e se a malha fecha: cada aresta de triângulo tem exatamente um uso em cada sentido. Vértices quantizados
    /// em nanômetros, para que o mesmo ponto de dois triângulos conte como o mesmo.
    fn malha_fechada_e_volume(alvos: &AlvosLivres) -> (bool, f64) {
        let q = |p: DVec3| {
            (
                (p.x * 1e9).round() as i64,
                (p.y * 1e9).round() as i64,
                (p.z * 1e9).round() as i64,
            )
        };
        let mut usos: BTreeMap<(_, _), usize> = BTreeMap::new();
        let mut volume = 0.0;
        for f in &alvos.faces {
            for t in &f.triangulos {
                volume += t[0].dot(t[1].cross(t[2])) / 6.0;
                for k in 0..3 {
                    *usos.entry((q(t[k]), q(t[(k + 1) % 3]))).or_insert(0) += 1;
                }
            }
        }
        let fecha = usos
            .iter()
            .all(|((a, b), n)| *n == 1 && usos.get(&(*b, *a)) == Some(&1));
        (fecha, volume)
    }

    fn perto(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    /// A face de cima (normal para cima) da caixa, pelo id.
    fn face_de_cima(alvos: &AlvosLivres) -> u32 {
        alvos
            .faces
            .iter()
            .find(|f| f.normal.z > 0.99)
            .expect("topo")
            .id
    }

    #[test]
    fn caixa_puxada_com_medida_digitada_e_solido_fechado_com_o_volume_esperado() {
        // O aceite do plano (C6 e B6.1): topo puxado 100 mm pela caixa digitada: 6 faces, malha fechada, volume da
        // caixa mais o prisma de 0,6 x 0,56 x 0,1 m.
        let (mut s, id) = sessao_com_caixa();
        s.definir_ferramenta(Ferramenta::Puxar);
        let topo = pixel_do_objeto(&mut s, id, [300.0, 280.0, 720.0]);
        clicar(&mut s, topo);
        // Com a face pega, o rodapé diz a distância corrente (zero, sem movimento) e o que fazer.
        assert!(s.status().contains("Distância: 0 mm"), "{}", s.status());
        assert!(s.status().contains("Clique para puxar"), "{}", s.status());
        s.fita_definir_texto("100");
        s.enter_do_rodape();
        // C6: a mensagem diz o puxar, e o rodapé volta a pedir a face (a ferramenta segue ativa, nada escolhido).
        assert!(
            s.status().starts_with("Puxado 100 mm para fora."),
            "{}",
            s.status()
        );
        assert!(
            s.status().contains("Clique na face que vai puxar"),
            "{}",
            s.status()
        );
        let alvos = alvos_do(&s, id);
        assert_eq!(alvos.faces.len(), 6, "a caixa puxada continua com 6 faces");
        let (fecha, volume) = malha_fechada_e_volume(&alvos);
        assert!(fecha, "a malha não fecha");
        assert!(perto(volume, VOLUME_COM_100_PARA_FORA), "volume {volume}");
        assert!(
            s.escolhidos_livres().is_empty(),
            "nada escolhido depois de gravar"
        );
        assert_eq!(
            s.ferramenta(),
            Ferramenta::Puxar,
            "a ferramenta segue ativa"
        );
    }

    #[test]
    fn medida_digitada_negativa_leva_o_topo_para_dentro() {
        let (mut s, id) = sessao_com_caixa();
        s.definir_ferramenta(Ferramenta::Puxar);
        let topo = pixel_do_objeto(&mut s, id, [300.0, 280.0, 720.0]);
        clicar(&mut s, topo);
        s.fita_definir_texto("-100");
        s.enter_do_rodape();
        let (fecha, volume) = malha_fechada_e_volume(&alvos_do(&s, id));
        assert!(fecha);
        assert!(perto(volume, VOLUME_COM_100_PARA_DENTRO), "volume {volume}");
    }

    #[test]
    fn sem_movimento_o_digitado_vai_para_fora_e_com_o_cursor_dentro_vai_para_dentro() {
        // C4: sem movimento, a medida vai para fora; com o cursor do lado de dentro, a mesma medida vai para dentro.
        let (mut s, id) = sessao_com_caixa();
        s.definir_ferramenta(Ferramenta::Puxar);
        let topo = pixel_do_objeto(&mut s, id, [300.0, 280.0, 720.0]);
        clicar(&mut s, topo);
        // O cursor sobre um ponto 50 mm abaixo do topo, na reta da normal: o raio dá -50 mm.
        let dentro = pixel_do_objeto(&mut s, id, [300.0, 280.0, 670.0]);
        s.fita_mover(dentro.0, dentro.1);
        assert!(
            s.status().contains("Distância: 50 mm para dentro"),
            "{}",
            s.status()
        );
        s.fita_definir_texto("100");
        s.enter_do_rodape();
        let (fecha, volume) = malha_fechada_e_volume(&alvos_do(&s, id));
        assert!(fecha);
        assert!(perto(volume, VOLUME_COM_100_PARA_DENTRO), "volume {volume}");
    }

    #[test]
    fn cursor_no_raio_da_normal_da_a_distancia_em_mm_inteiros_e_clique_grava() {
        // C3: o cursor sobre o ponto 100 mm acima do topo, na reta da normal, dá exatamente 100 mm, e o clique grava.
        let (mut s, id) = sessao_com_caixa();
        s.definir_ferramenta(Ferramenta::Puxar);
        let topo = pixel_do_objeto(&mut s, id, [300.0, 280.0, 720.0]);
        clicar(&mut s, topo);
        let acima = pixel_do_objeto(&mut s, id, [300.0, 280.0, 820.0]);
        s.fita_mover(acima.0, acima.1);
        assert!(s.status().contains("Distância: 100 mm"), "{}", s.status());
        s.clicar_em(0, acima.0, acima.1, Modificadores::NENHUM);
        let (fecha, volume) = malha_fechada_e_volume(&alvos_do(&s, id));
        assert!(fecha);
        assert!(perto(volume, VOLUME_COM_100_PARA_FORA), "volume {volume}");
    }

    #[test]
    fn encosto_exato_na_ponta_de_fora_do_contorno_da_face_da_a_distancia_sem_arredondar() {
        // C3: a captura é uma ponta que não é do contorno do topo (o canto de baixo, em z=0): a distância sai exata,
        // do ponto do clique (no plano do topo, z=720 mm) até o canto: -720 mm.
        let (mut s, id) = sessao_com_caixa();
        s.definir_ferramenta(Ferramenta::Puxar);
        let topo = pixel_do_objeto(&mut s, id, [300.0, 280.0, 720.0]);
        clicar(&mut s, topo);
        let alvos = alvos_do(&s, id);
        let pecas = s.pecas_da_edicao().expect("pecas");
        let pegada = s
            .edicao_livre
            .as_ref()
            .and_then(|e| e.puxar.pegada.clone())
            .expect("pegada");
        assert_eq!(pegada.face, face_de_cima(&alvos));
        let canto = alvos
            .vertices
            .iter()
            .find(|v| v.ponto.z.abs() < 1e-12 && v.ponto.x.abs() < 1e-12 && v.ponto.y.abs() < 1e-12)
            .expect("canto de baixo");
        let captura = Captura {
            ponto: mundo_de_metros_teste(&pecas, canto.ponto),
            ponto_objeto: canto.ponto,
            tipo: TipoCaptura::Ponta,
            alvo: AlvoDaCaptura::DoObjeto(AlvoRef::Vertice(canto.id)),
            distancia_px: 0.0,
            projetada: false,
        };
        let d = distancia_do_cursor(&pecas, &pegada, Some(&captura), (0.0, 0.0)).expect("d");
        assert!(perto(d, -0.72), "{d}");
        // Um canto da própria face (no contorno do topo) não é encosto exato: a distância sai pelo raio, em mm inteiros
        // (a reta da normal e o raio não se cruzam no plano, então não dá zero).
        let do_topo = alvos
            .vertices
            .iter()
            .find(|v| {
                (v.ponto.z - 0.72).abs() < 1e-12
                    && v.ponto.x.abs() < 1e-12
                    && v.ponto.y.abs() < 1e-12
            })
            .expect("canto de cima");
        let proprio = Captura {
            alvo: AlvoDaCaptura::DoObjeto(AlvoRef::Vertice(do_topo.id)),
            ponto_objeto: do_topo.ponto,
            ponto: mundo_de_metros_teste(&pecas, do_topo.ponto),
            ..captura
        };
        let pixel = pixel_de(&mut s, mundo_de_metros_teste(&pecas, do_topo.ponto));
        let raio = distancia_do_cursor(&pecas, &pegada, Some(&proprio), pixel).expect("raio");
        let mm = raio * 1000.0;
        assert!(
            (mm - mm.round()).abs() < 1e-9,
            "pelo raio, em mm inteiros: {raio}"
        );
        assert!(
            raio.abs() > 1e-6,
            "não é o encosto exato (que daria zero): {raio}"
        );
    }

    /// O ponto (metros do objeto) no mundo (mm), como a sessão faz.
    fn mundo_de_metros_teste(pecas: &Pecas, p: DVec3) -> V3 {
        inferencia::mundo_de_metros(&pecas.transformacao, p)
    }

    #[test]
    fn passar_do_limite_para_no_limite_e_o_rodape_diz_no_limite() {
        // C3: a caixa de 720 mm; o topo para dentro encosta no fundo (limite exato, 720 mm). O cursor 1,5 m abaixo do
        // topo passa do limite: para nele, e o rodapé diz "No limite: 720 mm".
        let (mut s, id) = sessao_com_caixa();
        s.definir_ferramenta(Ferramenta::Puxar);
        let topo = pixel_do_objeto(&mut s, id, [300.0, 280.0, 720.0]);
        clicar(&mut s, topo);
        let longe = pixel_do_objeto(&mut s, id, [300.0, 280.0, -780.0]);
        s.fita_mover(longe.0, longe.1);
        // Para dentro, o sinal é negativo: "No limite: -720 mm".
        assert!(
            s.status().contains("No limite: 720 mm para dentro"),
            "{}",
            s.status()
        );
    }

    #[test]
    fn digitar_alem_do_limite_recusa_com_a_frase_de_b4_e_a_caixa_segue() {
        let (mut s, id) = sessao_com_caixa();
        s.definir_ferramenta(Ferramenta::Puxar);
        let topo = pixel_do_objeto(&mut s, id, [300.0, 280.0, 720.0]);
        clicar(&mut s, topo);
        s.fita_definir_texto("-800");
        s.enter_do_rodape();
        assert!(
            s.status().contains("Aqui dá para puxar no máximo 720 mm"),
            "{}",
            s.status()
        );
        assert_eq!(
            s.caixa_de_medidas_livre(),
            Some("-800"),
            "a caixa segue com o número"
        );
        let (fecha, volume) = malha_fechada_e_volume(&alvos_do(&s, id));
        assert!(fecha);
        assert!(perto(volume, VOLUME_DA_CAIXA), "modelo intacto: {volume}");
    }

    #[test]
    fn rodape_com_medida_alem_do_limite_diz_a_frase_que_o_enter_recebe() {
        // C4/C5: o rodapé e o Enter falam a mesma frase; a prévia para no limite (não passa pela porta).
        let (mut s, id) = sessao_com_caixa();
        s.definir_ferramenta(Ferramenta::Puxar);
        let topo = pixel_do_objeto(&mut s, id, [300.0, 280.0, 720.0]);
        clicar(&mut s, topo);
        s.fita_definir_texto("-800");
        s.atualizar_previa_do_puxar();
        let rodape = s.texto_do_passo_do_puxar();
        let frase = "Aqui dá para puxar no máximo 720 mm: depois disso a peça se atravessa.";
        assert!(rodape.contains(frase), "{rodape}");
        assert!(
            !rodape.contains("mm mm") && !rodape.contains("No limite"),
            "{rodape}"
        );
        s.enter_do_rodape();
        // O status junta mensagem e passo: a frase aparece uma vez só, e sem unidade repetida.
        assert_eq!(s.status().matches(frase).count(), 1, "{}", s.status());
        assert!(!s.status().contains("mm mm"), "{}", s.status());
        assert_eq!(s.caixa_de_medidas_livre(), Some("-800"), "a caixa segue");
    }

    #[test]
    fn puxar_o_topo_ate_o_fundo_recusa_por_apagar_a_peca() {
        // B4: o topo empurrado até o fundo some a peça inteira: recusa com `Sumiria`, e nada muda.
        let (mut s, id) = sessao_com_caixa();
        s.definir_ferramenta(Ferramenta::Puxar);
        let topo = pixel_do_objeto(&mut s, id, [300.0, 280.0, 720.0]);
        clicar(&mut s, topo);
        s.fita_definir_texto("-720");
        s.enter_do_rodape();
        assert!(
            s.status().contains("apagaria a peça inteira"),
            "{}",
            s.status()
        );
        assert!(perto(
            malha_fechada_e_volume(&alvos_do(&s, id)).1,
            VOLUME_DA_CAIXA
        ));
    }

    #[test]
    fn previa_rodape_e_gravacao_usam_o_mesmo_numero() {
        // C5: a prévia põe o topo na distância do cursor (100 mm), o rodapé diz 100 mm, e a gravação dá o volume dessa
        // distância.
        let (mut s, id) = sessao_com_caixa();
        s.definir_ferramenta(Ferramenta::Puxar);
        let topo = pixel_do_objeto(&mut s, id, [300.0, 280.0, 720.0]);
        clicar(&mut s, topo);
        let acima = pixel_do_objeto(&mut s, id, [300.0, 280.0, 820.0]);
        s.fita_mover(acima.0, acima.1);
        let esperado = mundo_do_objeto(&s, id, [600.0, 560.0, 820.0]);
        let pontas: Vec<V3> = s
            .previa_do_desenho_livre()
            .iter()
            .flat_map(|l| [l.a, l.b])
            .collect();
        assert!(
            pontas.iter().any(|p| (p[0] - esperado[0]).abs() < 1e-6
                && (p[1] - esperado[1]).abs() < 1e-6
                && (p[2] - esperado[2]).abs() < 1e-6),
            "o canto (600, 560, 820) do topo devia estar na prévia"
        );
        assert!(s.status().contains("Distância: 100 mm"), "{}", s.status());
        s.clicar_em(0, acima.0, acima.1, Modificadores::NENHUM);
        let (fecha, volume) = malha_fechada_e_volume(&alvos_do(&s, id));
        assert!(fecha);
        assert!(perto(volume, VOLUME_COM_100_PARA_FORA), "{volume}");
    }

    #[test]
    fn esc_larga_a_face_pega_depois_a_ferramenta_e_depois_o_modo() {
        // C7: a primeira camada solta a face e a caixa; a segunda, a ferramenta; a terceira, sai do modo.
        let (mut s, id) = sessao_com_caixa();
        s.definir_ferramenta(Ferramenta::Puxar);
        let topo = pixel_do_objeto(&mut s, id, [300.0, 280.0, 720.0]);
        clicar(&mut s, topo);
        s.esc_na_edicao_livre();
        assert_eq!(
            s.ferramenta(),
            Ferramenta::Puxar,
            "o primeiro Esc só solta a face"
        );
        assert!(
            s.edicao_livre
                .as_ref()
                .is_some_and(|e| e.puxar.pegada.is_none())
        );
        s.esc_na_edicao_livre();
        assert_eq!(
            s.ferramenta(),
            Ferramenta::Selecionar,
            "o segundo volta a Selecionar"
        );
        assert!(s.editando_livre().is_some());
        s.esc_na_edicao_livre();
        assert!(
            s.editando_livre().is_none(),
            "com Selecionar e nada escolhido, o terceiro Esc sai do modo"
        );
    }

    #[test]
    fn desfazer_depois_do_puxar_volta_a_caixa() {
        let (mut s, id) = sessao_com_caixa();
        s.definir_ferramenta(Ferramenta::Puxar);
        let topo = pixel_do_objeto(&mut s, id, [300.0, 280.0, 720.0]);
        clicar(&mut s, topo);
        s.fita_definir_texto("100");
        s.enter_do_rodape();
        assert!(perto(
            malha_fechada_e_volume(&alvos_do(&s, id)).1,
            VOLUME_COM_100_PARA_FORA
        ));
        s.desfazer();
        let (fecha, volume) = malha_fechada_e_volume(&alvos_do(&s, id));
        assert!(fecha);
        assert!(perto(volume, VOLUME_DA_CAIXA), "{volume}");
    }

    #[test]
    fn arrasto_pega_no_aperto_e_grava_no_soltar() {
        // B6: o aperto sobre o topo pega a face; o soltar, 100 mm acima, grava.
        let (mut s, id) = sessao_com_caixa();
        s.definir_ferramenta(Ferramenta::Puxar);
        let aperto = pixel_do_objeto(&mut s, id, [300.0, 280.0, 720.0]);
        let solto = pixel_do_objeto(&mut s, id, [300.0, 280.0, 820.0]);
        s.fita_mover(aperto.0, aperto.1);
        s.desenho_apertar(aperto);
        s.soltar_com_desenho(0, aperto, solto, Modificadores::NENHUM, 4.0);
        let (fecha, volume) = malha_fechada_e_volume(&alvos_do(&s, id));
        assert!(fecha);
        assert!(
            perto(volume, VOLUME_COM_100_PARA_FORA),
            "{volume}: {}",
            s.status()
        );
    }

    #[test]
    fn destaque_da_face_sob_o_cursor_some_fora_do_modelo() {
        let (mut s, id) = sessao_com_caixa();
        s.definir_ferramenta(Ferramenta::Puxar);
        let topo = pixel_do_objeto(&mut s, id, [300.0, 280.0, 720.0]);
        s.fita_mover(topo.0, topo.1);
        assert!(
            !s.destaques_livres().is_empty(),
            "a face sob o cursor fica destacada"
        );
        s.fita_mover(1.0, 1.0);
        assert!(
            s.destaques_livres().is_empty(),
            "fora do modelo, nada fica destacado"
        );
    }

    /// Oito direções a 1e-9 px do ponto: o clique exato em canto ou aresta tem de dar a mesma face nas oito (o
    /// arredondamento do Windows já quebrou isso em outro lugar).
    fn oito_desvios(p: (f64, f64)) -> Vec<(f64, f64)> {
        let e = 1e-9;
        [
            (1.0, 0.0),
            (-1.0, 0.0),
            (0.0, 1.0),
            (0.0, -1.0),
            (1.0, 1.0),
            (1.0, -1.0),
            (-1.0, 1.0),
            (-1.0, -1.0),
        ]
        .iter()
        .map(|(dx, dy)| (p.0 + dx * e, p.1 + dy * e))
        .collect()
    }

    #[test]
    fn clique_em_canto_exato_pega_a_mesma_face_nas_oito_direcoes() {
        let mut resultados = Vec::new();
        let (mut s0, id0) = sessao_com_caixa();
        let canto = pixel_do_objeto(&mut s0, id0, [600.0, 560.0, 720.0]);
        for p in std::iter::once(canto).chain(oito_desvios(canto)) {
            let (mut s, id) = sessao_com_caixa();
            s.definir_ferramenta(Ferramenta::Puxar);
            clicar(&mut s, p);
            let pegada = s.edicao_livre.as_ref().and_then(|e| e.puxar.pegada.clone());
            resultados.push(pegada.map(|g| (g.face, g.normal)));
            let _ = id;
        }
        assert!(resultados[0].is_some(), "o canto pega uma face");
        for r in &resultados {
            assert_eq!(r, &resultados[0], "o desvio de 1e-9 px mudou a face pega");
        }
    }

    #[test]
    fn clique_em_aresta_exata_pega_a_mesma_face_nas_oito_direcoes() {
        let mut resultados = Vec::new();
        let (mut s0, id0) = sessao_com_caixa();
        let aresta = pixel_do_objeto(&mut s0, id0, [300.0, 0.0, 720.0]);
        for p in std::iter::once(aresta).chain(oito_desvios(aresta)) {
            let (mut s, _) = sessao_com_caixa();
            s.definir_ferramenta(Ferramenta::Puxar);
            clicar(&mut s, p);
            let pegada = s.edicao_livre.as_ref().and_then(|e| e.puxar.pegada.clone());
            resultados.push(pegada.map(|g| (g.face, g.normal)));
        }
        assert!(resultados[0].is_some(), "a aresta pega uma face");
        for r in &resultados {
            assert_eq!(r, &resultados[0], "o desvio de 1e-9 px mudou a face pega");
        }
    }

    #[test]
    fn fora_do_modo_e_so_leitura_o_puxar_nao_entra() {
        let mut s = Sessao::nova();
        s.definir_ferramenta(Ferramenta::Puxar);
        assert_eq!(s.ferramenta(), Ferramenta::Selecionar);
        assert_eq!(
            s.status(),
            "Entre num modelo livre (duplo clique) para puxar."
        );
        let (mut s, _) = sessao_com_caixa();
        s.definir_somente_leitura(true);
        s.definir_ferramenta(Ferramenta::Puxar);
        assert_eq!(s.ferramenta(), Ferramenta::Selecionar);
        assert!(s.status().contains("não dá para puxar"), "{}", s.status());
    }

    /// C5, medida: o tempo de cada movimento do puxar com 20 mil entidades (769 caixas, 19 994 entidades). Meta: 8 ms
    /// por movimento. Marcado `#[ignore]`: é uma medida, não uma regra. Rodar em release com
    /// `cargo test --release -p editor --lib puxar_livre -- --ignored --nocapture`.
    #[test]
    #[ignore = "medida de tempo (C5): rodar em release, com --ignored --nocapture"]
    fn tempo_do_movimento_do_puxar_com_20_mil_entidades() {
        use std::time::Instant;
        let mut s = Sessao::nova();
        s.definir_viewport(1366.0, 768.0);
        let id = s.inserir_modelo_livre().expect("inserir");
        let modelo = modelo_livre::casos::caixas_diretas(769);
        let entidades = modelo_livre::contar_entidades(modelo.modelo());
        let geometria = modelo_livre::para_geometria(&modelo).expect("geometria");
        s.gravar_geometria_livre(id, geometria, "Teste")
            .expect("gravar");
        s.enquadrar_tudo();
        s.entrar_na_edicao_livre(id).expect("entrar");
        s.definir_ferramenta(Ferramenta::Puxar);
        let topo = pixel_do_objeto(&mut s, id, [300.0, 300.0, 600.0]);
        clicar(&mut s, topo);
        assert!(
            s.edicao_livre
                .as_ref()
                .is_some_and(|e| e.puxar.pegada.is_some()),
            "a face não foi pega"
        );
        // O cursor percorre uma grade sobre o topo: cada movimento refaz a captura e a prévia.
        let mut pixels = Vec::new();
        for i in 0..400usize {
            let x = 20.0 + (i % 20) as f64 * 50.0;
            let y = 20.0 + (i / 20) as f64 * 50.0;
            pixels.push(pixel_do_objeto(&mut s, id, [x, y, 600.0]));
        }
        let mut tempos = Vec::with_capacity(pixels.len());
        for (x, y) in pixels {
            let t = Instant::now();
            s.fita_mover(x, y);
            tempos.push(t.elapsed());
        }
        tempos.sort();
        let no = |q: f64| tempos[((tempos.len() as f64 * q) as usize).min(tempos.len() - 1)];
        println!(
            "PUXAR_TEMPO entidades={entidades} movimentos={} p50={:?} p95={:?} max={:?}",
            tempos.len(),
            no(0.5),
            no(0.95),
            tempos[tempos.len() - 1]
        );
    }

    #[test]
    fn as_setas_nao_travam_o_eixo_no_puxar() {
        // O puxar anda na normal da face: a trava de eixo não entra nele.
        let (mut s, _id) = sessao_com_caixa();
        s.definir_ferramenta(Ferramenta::Puxar);
        s.alternar_trava_na_edicao(crate::fita::EixoMundo::X);
        let trava = s.edicao_livre.as_ref().and_then(|e| e.inferencia.trava);
        assert!(trava.is_none(), "a trava entrou no puxar: {trava:?}");
    }

    #[test]
    fn depois_de_gravar_nada_fica_pego_nem_escolhido() {
        // C6: "Puxado 100 mm.", a ferramenta continua, nada escolhido, e a face pega é solta.
        let (mut s, id) = sessao_com_caixa();
        s.definir_ferramenta(Ferramenta::Puxar);
        let topo = pixel_do_objeto(&mut s, id, [300.0, 280.0, 720.0]);
        clicar(&mut s, topo);
        s.fita_definir_texto("100");
        s.enter_do_rodape();
        assert!(
            s.status().contains("Puxado 100 mm para fora."),
            "{}",
            s.status()
        );
        assert_eq!(s.ferramenta(), Ferramenta::Puxar, "a ferramenta continua");
        let e = s.edicao_livre.as_ref().expect("segue na edição");
        assert!(e.puxar.pegada.is_none(), "a face pega foi solta");
        assert!(e.escolhidos.is_empty(), "nada escolhido depois de gravar");
        assert!(e.caixa.vazia(), "a caixa foi limpa");
    }

    #[test]
    fn geometria_nova_no_meio_do_puxar_larga_a_face_pega() {
        // A face pega guarda a malha em que foi pega: uma malha nova (outra geometria no objeto) a larga.
        let (mut s, id) = sessao_com_caixa();
        s.definir_ferramenta(Ferramenta::Puxar);
        let topo = pixel_do_objeto(&mut s, id, [300.0, 280.0, 720.0]);
        clicar(&mut s, topo);
        assert!(
            s.edicao_livre
                .as_ref()
                .is_some_and(|e| e.puxar.pegada.is_some()),
            "a face não foi pega"
        );
        let outra = modelo_livre::caixa_em_mm([400.0, 400.0, 400.0]).expect("caixa");
        s.gravar_geometria_livre(id, outra, "Outra")
            .expect("gravar");
        let segue_pega = s
            .edicao_livre
            .as_ref()
            .is_some_and(|e| e.puxar.pegada.is_some());
        assert!(!segue_pega, "a face pega sobreviveu a uma malha nova");
    }

    // ------------------------------------------------------------------------ rodada 1 (revisão da parte C)

    /// B1: o clique pega o que o raio acertou, não a captura. Um clique a 3 mm da borda (a captura gruda na aresta) e o
    /// cursor 100 mm acima, na normal: a medida é 100, e não 100 mais o desvio da captura.
    #[test]
    fn clique_perto_da_borda_mede_pelo_ponto_do_raio() {
        for ponto in [[300.0, 557.0, 720.0], [300.0, 3.0, 720.0]] {
            let (mut s, id) = sessao_com_caixa();
            s.definir_ferramenta(Ferramenta::Puxar);
            let px = pixel_do_objeto(&mut s, id, ponto);
            clicar(&mut s, px);
            let acima = pixel_do_objeto(&mut s, id, [ponto[0], ponto[1], 820.0]);
            s.fita_mover(acima.0, acima.1);
            assert!(
                s.status().contains("Distância: 100 mm para fora"),
                "{ponto:?}: {}",
                s.status()
            );
            s.clicar_em(0, acima.0, acima.1, Modificadores::NENHUM);
            let (fecha, volume) = malha_fechada_e_volume(&alvos_do(&s, id));
            assert!(fecha);
            assert!(
                perto(volume, VOLUME_COM_100_PARA_FORA),
                "{ponto:?}: {volume}"
            );
        }
    }

    /// B1: digitar 100 depois de um clique perto da borda, sem mover, vai para fora (a zona morta não escolhe lado).
    #[test]
    fn clique_perto_da_borda_sem_mover_e_o_digitado_vai_para_fora() {
        for ponto in [[300.0, 557.0, 720.0], [300.0, 3.0, 720.0]] {
            let (mut s, id) = sessao_com_caixa();
            s.definir_ferramenta(Ferramenta::Puxar);
            let px = pixel_do_objeto(&mut s, id, ponto);
            clicar(&mut s, px);
            assert!(
                s.status().contains("Distância: 0 mm"),
                "{ponto:?}: {}",
                s.status()
            );
            s.fita_definir_texto("100");
            s.enter_do_rodape();
            assert!(
                s.status().contains("Puxado 100 mm para fora."),
                "{ponto:?}: {}",
                s.status()
            );
            let (fecha, volume) = malha_fechada_e_volume(&alvos_do(&s, id));
            assert!(fecha);
            assert!(
                perto(volume, VOLUME_COM_100_PARA_FORA),
                "{ponto:?}: {volume}"
            );
        }
    }

    /// B1: a zona morta de 4 px. Dentro dela a distância é zero e nenhum lado está escolhido: o digitado vai para fora.
    #[test]
    fn zona_morta_do_clique_da_zero_e_nao_escolhe_lado() {
        let (mut s, id) = sessao_com_caixa();
        s.definir_ferramenta(Ferramenta::Puxar);
        let topo = pixel_do_objeto(&mut s, id, [300.0, 280.0, 720.0]);
        clicar(&mut s, topo);
        s.fita_mover(topo.0 + 1.0, topo.1 + 1.0);
        assert!(s.status().contains("Distância: 0 mm"), "{}", s.status());
        s.fita_definir_texto("100");
        s.enter_do_rodape();
        assert!(
            s.status().contains("Puxado 100 mm para fora."),
            "{}",
            s.status()
        );
    }

    /// B1: dois cliques no mesmo lugar não gravam nada e deixam a face pega.
    #[test]
    fn dois_cliques_no_mesmo_lugar_nao_gravam() {
        let (mut s, id) = sessao_com_caixa();
        s.definir_ferramenta(Ferramenta::Puxar);
        let topo = pixel_do_objeto(&mut s, id, [300.0, 280.0, 720.0]);
        clicar(&mut s, topo);
        clicar(&mut s, topo);
        assert!(
            s.status()
                .contains("Mova o cursor para indicar a distância."),
            "{}",
            s.status()
        );
        assert!(perto(
            malha_fechada_e_volume(&alvos_do(&s, id)).1,
            VOLUME_DA_CAIXA
        ));
        assert!(
            s.edicao_livre
                .as_ref()
                .is_some_and(|e| e.puxar.pegada.is_some())
        );
    }

    /// B2: o tampo em volta de um retângulo desenhado no mesmo plano não encosta. O cursor sobre ele mede pelo raio e não
    /// trava em zero.
    #[test]
    fn cursor_no_tampo_em_volta_do_retangulo_nao_trava_em_zero() {
        let (mut s, id) = sessao_com_caixa();
        s.definir_ferramenta(Ferramenta::Retangulo);
        let a = pixel_do_objeto(&mut s, id, [100.0, 100.0, 720.0]);
        let b = pixel_do_objeto(&mut s, id, [250.0, 250.0, 720.0]);
        clicar(&mut s, a);
        clicar(&mut s, b);
        s.definir_ferramenta(Ferramenta::Puxar);
        let dentro = pixel_do_objeto(&mut s, id, [175.0, 175.0, 720.0]);
        clicar(&mut s, dentro);
        let pegada = s
            .edicao_livre
            .as_ref()
            .and_then(|e| e.puxar.pegada.clone())
            .expect("o retângulo foi pego");
        assert!(pegada.normal.z > 0.99, "{pegada:?}");
        let tampo = pixel_do_objeto(&mut s, id, [450.0, 400.0, 720.0]);
        s.fita_mover(tampo.0, tampo.1);
        assert!(s.status().contains("Distância:"), "{}", s.status());
        assert!(
            !s.status().contains("Distância: 0 mm"),
            "o tampo em volta travou em zero: {}",
            s.status()
        );
    }

    /// C7 com número na caixa (B3): a primeira tecla só limpa a caixa; a face pega sai na segunda.
    #[test]
    fn esc_com_numero_na_caixa_limpa_a_caixa_e_so_depois_solta_a_face() {
        let (mut s, id) = sessao_com_caixa();
        s.definir_ferramenta(Ferramenta::Puxar);
        let topo = pixel_do_objeto(&mut s, id, [300.0, 280.0, 720.0]);
        clicar(&mut s, topo);
        s.fita_definir_texto("100");
        s.esc_na_edicao_livre();
        assert!(
            s.caixa_de_medidas_livre().is_none_or(|t| t.is_empty()),
            "a caixa ficou"
        );
        assert!(
            s.edicao_livre
                .as_ref()
                .is_some_and(|e| e.puxar.pegada.is_some()),
            "o primeiro Esc soltou a face"
        );
        s.esc_na_edicao_livre();
        assert!(
            s.edicao_livre
                .as_ref()
                .is_some_and(|e| e.puxar.pegada.is_none()),
            "o segundo Esc não soltou a face"
        );
        let _ = id;
    }

    /// D2: a vista de topo não mede. O rodapé diz, o clique também, e a distância digitada segue valendo.
    #[test]
    fn vista_de_topo_nao_mede_o_cursor_e_o_digitado_segue() {
        use crate::camera::{TipoProjecao, VistaPronta};
        let (mut s, id) = sessao_com_caixa();
        s.definir_projecao(TipoProjecao::Paralela);
        s.definir_vista(VistaPronta::Topo);
        s.definir_ferramenta(Ferramenta::Puxar);
        let topo = pixel_do_objeto(&mut s, id, [300.0, 280.0, 720.0]);
        clicar(&mut s, topo);
        assert!(
            s.status()
                .contains("Nesta vista o cursor não mede: digite a distância ou gire a câmera."),
            "{}",
            s.status()
        );
        let outro = pixel_do_objeto(&mut s, id, [200.0, 150.0, 720.0]);
        clicar(&mut s, outro);
        assert!(
            s.status().contains("Nesta vista o cursor não mede"),
            "{}",
            s.status()
        );
        assert!(!s.status().contains("Mova o cursor"), "{}", s.status());
        s.fita_definir_texto("100");
        s.enter_do_rodape();
        assert!(
            s.status().contains("Puxado 100 mm para fora."),
            "{}",
            s.status()
        );
    }

    /// D2 e D7: entre 2° e 15° da normal o raio não mede. Paralela, vista de topo com a câmera a 80°: o raio cai 10°.
    #[test]
    fn raio_entre_2_e_15_graus_da_normal_nao_mede() {
        use crate::camera::{TipoProjecao, VistaPronta};
        let (mut s, id) = sessao_com_caixa();
        s.definir_projecao(TipoProjecao::Paralela);
        s.definir_vista(VistaPronta::Topo);
        s.definir_elevacao_da_camera(80.0);
        s.definir_ferramenta(Ferramenta::Puxar);
        let topo = pixel_do_objeto(&mut s, id, [300.0, 280.0, 720.0]);
        clicar(&mut s, topo);
        let pecas = s.pecas_da_edicao().expect("pecas");
        let pegada = s
            .edicao_livre
            .as_ref()
            .and_then(|e| e.puxar.pegada.clone())
            .expect("pegada");
        let n = normal_no_mundo(&pecas, pegada.normal);
        let (w, h) = pecas.viewport;
        let raio = pecas
            .camera
            .raio_do_pixel(topo.0, topo.1, w, h)
            .expect("raio");
        let angulo = dot(n, normalizar(raio.direcao)).abs().acos().to_degrees();
        assert!(
            angulo > 2.0 && angulo < 15.0,
            "o ângulo da prova é {angulo}"
        );
        s.fita_mover(topo.0 + 30.0, topo.1);
        assert!(
            s.status().contains("Nesta vista o cursor não mede"),
            "{}",
            s.status()
        );
    }

    /// D7: o ponto da normal mais perto do raio pode ficar atrás do olho. Então vale a altura do olho sobre a face (o
    /// ajuste), e não o número cru. Olho em (10, 0, 100), raio para baixo e para longe da normal: o cru daria 105 mm e o
    /// ajuste dá 100 (a altura do olho).
    #[test]
    fn ponto_da_normal_atras_do_olho_vale_a_altura_do_olho() {
        let origem: V3 = [10.0, 0.0, 100.0];
        let direcao: V3 = [1.0, 0.0, -0.5];
        let p0: V3 = [0.0; 3];
        let n: V3 = [0.0, 0.0, 1.0];
        let s = ponto_da_normal_mais_perto_do_raio(origem, direcao, p0, n).expect("mede");
        assert!(
            (s - 100.0).abs() < 1e-9,
            "o ajuste deu {s}, devia dar a altura do olho (100)"
        );
        // Do lado de cá do olho, o mesmo cálculo acha o ponto da reta (sem ajuste): o olho olhando para a normal.
        let direcao_de_ca: V3 = [-1.0, 0.0, -0.5];
        let s_de_ca =
            ponto_da_normal_mais_perto_do_raio(origem, direcao_de_ca, p0, n).expect("mede");
        assert!(s_de_ca > 0.0 && s_de_ca < 100.0, "{s_de_ca}");
    }

    /// D7: a normal da face sai do giro do objeto. Girado 30°, a face lateral mede o cursor na normal do mundo.
    #[test]
    fn face_lateral_de_objeto_girado_mede_na_normal_do_mundo() {
        let (mut s, id) =
            sessao_com_caixa_na_pose(crate::camera::TipoProjecao::Perspectiva, 30.0, 0.0);
        s.definir_ferramenta(Ferramenta::Puxar);
        let lateral = pixel_do_objeto(&mut s, id, [600.0, 280.0, 360.0]);
        clicar(&mut s, lateral);
        let pecas = s.pecas_da_edicao().expect("pecas");
        let giro = pecas.transformacao.aplicar_vetor([1.0, 0.0, 0.0]);
        let giro = normalizar(giro);
        let ponto = mundo_do_objeto(&s, id, [600.0, 280.0, 360.0]);
        let alvo = somar(ponto, escalar(giro, 100.0));
        let px = pixel_de(&mut s, alvo);
        s.fita_mover(px.0, px.1);
        assert!(
            s.status().contains("Distância: 100 mm para fora"),
            "{}",
            s.status()
        );
    }

    /// D7: com o corte ligado, o que ele retira não é face: o clique no tampo, acima do corte, não pega.
    #[test]
    fn corte_ligado_nao_deixa_pegar_o_que_ele_retira() {
        let (mut s, id) = sessao_com_caixa();
        s.definir_altura_corte_3d(500.0);
        s.alternar_corte_3d();
        s.definir_ferramenta(Ferramenta::Puxar);
        let topo = pixel_do_objeto(&mut s, id, [300.0, 280.0, 720.0]);
        clicar(&mut s, topo);
        assert!(
            s.edicao_livre
                .as_ref()
                .is_some_and(|e| e.puxar.pegada.is_none()),
            "pegou o que o corte retira: {}",
            s.status()
        );
    }

    /// D7: outro objeto na frente da face tapa o clique. A face de trás não pega.
    #[test]
    fn outro_objeto_na_frente_nao_deixa_pegar_a_face_de_tras() {
        let mut s = Sessao::nova();
        s.definir_viewport(1000.0, 800.0);
        let tras = s.inserir_modelo_livre().expect("inserir");
        let caixa_de_tras = modelo_livre::caixa_em_mm([600.0, 560.0, 720.0]).expect("caixa");
        s.gravar_geometria_livre(tras, caixa_de_tras, "Tras")
            .expect("gravar");
        // O objeto novo nasce deslocado: a frente é uma caixa grande, centrada sobre o tampo de trás (a posição de uma
        // caixa é o centro dela), começando na altura do tampo. Tapa o tampo visto de qualquer câmera do teste.
        let topo = mundo_do_objeto(&s, tras, [300.0, 280.0, 720.0]);
        let frente = s.inserir_modelo_livre().expect("inserir");
        let caixa_da_frente = modelo_livre::caixa_em_mm([3000.0, 3000.0, 400.0]).expect("caixa");
        s.gravar_geometria_livre(frente, caixa_da_frente, "Frente")
            .expect("gravar");
        s.posicionar_modelo_livre(frente, topo[0], topo[1], 720.0, 0.0)
            .expect("posicionar");
        s.enquadrar_tudo();
        s.entrar_na_edicao_livre(tras).expect("entrar");
        s.definir_ferramenta(Ferramenta::Puxar);
        let clique = pixel_do_objeto(&mut s, tras, [300.0, 280.0, 720.0]);
        clicar(&mut s, clique);
        assert!(
            s.edicao_livre
                .as_ref()
                .is_some_and(|e| e.puxar.pegada.is_none()),
            "pegou a face de trás: {}",
            s.status()
        );
    }

    /// D3: o arrasto pega a face quando passa do limiar; com a face pega, a prévia e a distância acompanham o cursor, e o
    /// soltar grava.
    #[test]
    fn arrasto_pega_a_face_ao_passar_do_limiar_e_mostra_a_distancia() {
        let (mut s, id) = sessao_com_caixa();
        s.definir_ferramenta(Ferramenta::Puxar);
        let aperto = pixel_do_objeto(&mut s, id, [300.0, 280.0, 720.0]);
        let solto = pixel_do_objeto(&mut s, id, [300.0, 280.0, 820.0]);
        s.fita_mover(aperto.0, aperto.1);
        s.desenho_apertar(aperto);
        s.arrastar_puxar((aperto.0 + 1.0, aperto.1), 4.0);
        assert!(
            s.edicao_livre
                .as_ref()
                .is_some_and(|e| e.puxar.pegada.is_none()),
            "abaixo do limiar, não pega"
        );
        s.arrastar_puxar(solto, 4.0);
        assert!(
            s.edicao_livre
                .as_ref()
                .is_some_and(|e| e.puxar.pegada.is_some()),
            "{}",
            s.status()
        );
        assert!(
            s.status().contains("Distância: 100 mm para fora"),
            "{}",
            s.status()
        );
        assert!(
            !s.previa_do_desenho_livre().is_empty(),
            "sem prévia no arrasto"
        );
        s.soltar_com_desenho(0, aperto, solto, Modificadores::NENHUM, 4.0);
        let (fecha, volume) = malha_fechada_e_volume(&alvos_do(&s, id));
        assert!(fecha);
        assert!(
            perto(volume, VOLUME_COM_100_PARA_FORA),
            "{volume}: {}",
            s.status()
        );
    }

    /// D5: depois de passar do limite, o rodapé pede outra distância e não convida a clicar no mesmo lugar. Movendo o
    /// mouse, o aviso da recusa sai e o convite volta.
    #[test]
    fn recusa_pede_outra_distancia_e_o_aviso_sai_no_movimento() {
        let (mut s, id) = sessao_com_caixa();
        s.definir_ferramenta(Ferramenta::Puxar);
        let topo = pixel_do_objeto(&mut s, id, [300.0, 280.0, 720.0]);
        clicar(&mut s, topo);
        s.fita_definir_texto("-800");
        s.enter_do_rodape();
        assert!(s.status().contains("no máximo 720 mm"), "{}", s.status());
        assert!(
            s.status().contains("Escolha uma distância menor."),
            "{}",
            s.status()
        );
        assert!(!s.status().contains("Clique para puxar"), "{}", s.status());
        s.fita_mover(topo.0 + 40.0, topo.1 + 40.0);
        assert!(
            !s.status().contains("no máximo"),
            "o aviso ficou: {}",
            s.status()
        );
        assert!(s.status().contains("Clique para puxar"), "{}", s.status());
    }

    /// A recusa por ser pequena demais (0,02 mm) diz a própria frase e não convida a escolher uma distância menor, que a
    /// contradiria: só a recusa por limite pede outra.
    #[test]
    fn distancia_pequena_demais_nao_convida_a_escolher_outra() {
        let (mut s, id) = sessao_com_caixa();
        s.definir_ferramenta(Ferramenta::Puxar);
        let topo = pixel_do_objeto(&mut s, id, [300.0, 280.0, 720.0]);
        clicar(&mut s, topo);
        s.fita_definir_texto("0,02");
        s.enter_do_rodape();
        assert!(
            s.status().contains("menor que 0,05 mm; nada foi puxado"),
            "{}",
            s.status()
        );
        assert!(
            !s.status().contains("Escolha uma distância menor."),
            "o convite contradiz a recusa: {}",
            s.status()
        );
    }

    /// A recusa "apagaria a peça inteira" diz a própria frase e convida a escolher outra distância: uma menor não apaga
    /// a peça (o `Sumiria` é uma recusa em que a distância menor serve).
    #[test]
    fn sumiria_convida_a_escolher_outra_distancia() {
        let (mut s, id) = sessao_com_caixa();
        s.definir_ferramenta(Ferramenta::Puxar);
        let topo = pixel_do_objeto(&mut s, id, [300.0, 280.0, 720.0]);
        clicar(&mut s, topo);
        s.fita_definir_texto("-720");
        s.enter_do_rodape();
        assert!(
            s.status().contains("apagaria a peça inteira"),
            "{}",
            s.status()
        );
        assert!(
            s.status().contains("Escolha uma distância menor."),
            "a recusa devia convidar a uma distância menor: {}",
            s.status()
        );
    }

    /// Limite zero (o fundo do rabo de andorinha, puxado para cima, encosta nas laterais que se estreitam): não há
    /// distância menor que sirva. A recusa digitada diz "os lados se atravessam" e não convida a escolher outra.
    #[test]
    fn limite_zero_recusa_sem_convidar_a_outra_distancia() {
        let mut s = Sessao::nova();
        s.definir_viewport(1000.0, 800.0);
        let id = s.inserir_modelo_livre().expect("inserir");
        let rabo = modelo_livre::casos::geometria_rabo_de_andorinha();
        s.gravar_geometria_livre(id, rabo, "Teste").expect("gravar");
        s.enquadrar_tudo();
        s.entrar_na_edicao_livre(id).expect("entrar");
        s.definir_ferramenta(Ferramenta::Puxar);
        let fundo = pixel_do_objeto(&mut s, id, [450.0, 200.0, 620.0]);
        clicar(&mut s, fundo);
        assert!(
            s.edicao_livre
                .as_ref()
                .is_some_and(|e| e.puxar.pegada.is_some()),
            "a face do fundo não foi pega: {}",
            s.status()
        );
        s.fita_definir_texto("50");
        s.enter_do_rodape();
        assert!(
            s.status()
                .contains("Esta face não pode ir para esse lado: os lados se atravessam."),
            "{}",
            s.status()
        );
        assert!(
            !s.status().contains("Escolha uma distância menor."),
            "o convite não tem distância menor que sirva: {}",
            s.status()
        );
    }

    /// D6: a caixa que não se lê diz que não entendeu a medida, sem mostrar a distância do cursor; e a distância zero diz
    /// a frase nova.
    #[test]
    fn caixa_ilegivel_e_distancia_zero_tem_as_frases_novas() {
        let (mut s, id) = sessao_com_caixa();
        s.definir_ferramenta(Ferramenta::Puxar);
        let topo = pixel_do_objeto(&mut s, id, [300.0, 280.0, 720.0]);
        clicar(&mut s, topo);
        s.fita_definir_texto("5x");
        s.atualizar_previa_do_puxar();
        assert!(
            s.status().contains("Medida não entendida"),
            "{}",
            s.status()
        );
        s.fita_definir_texto("0");
        s.enter_do_rodape();
        assert!(
            s.status().contains("A distância é zero: nada mudou."),
            "{}",
            s.status()
        );
    }

    /// D4: o número do limite que a tela mostra é o da porta, com o mesmo texto da recusa, para 120 alturas fracionadas.
    /// O limite (o fundo, encostado) sai com 2 casas truncadas, e a frase da tela é a do `ErroPuxar::Limite`.
    #[test]
    fn o_limite_da_tela_e_o_da_porta_sao_o_mesmo_texto() {
        let mut conferidos = 0;
        for k in 0..120u32 {
            let altura = 150.0 + f64::from(k) * 3.1337 + f64::from(k % 7) * 0.0123;
            let geometria = modelo_livre::caixa_em_mm([600.0, 560.0, altura]).expect("caixa");
            let (mut m, _) = modelo_livre::de_geometria(&geometria).expect("abre");
            let alvos = AlvosLivres::de_modelo(&m);
            let face = face_de_cima(&alvos);
            let pedida = -(altura + 0.02) / 1000.0;
            let porta = match puxar::puxar(&mut m, face, pedida, None) {
                Err(erro @ ErroPuxar::Limite { .. }) => erro.to_string(),
                outro => panic!("altura {altura}: a porta devia recusar pelo limite: {outro:?}"),
            };
            let d = Distancia {
                metros: -altura / 1000.0,
                no_limite: true,
            };
            let tela = texto_da_recusa_do_limite(d);
            assert_eq!(tela, porta, "altura {altura}");
            let numero = numero_do_limite_mm(altura / 1000.0);
            assert!(
                porta.contains(&format!("máximo {numero} mm")),
                "{porta} / {numero}"
            );
            conferidos += 1;
        }
        assert_eq!(conferidos, 120);
    }

    /// Sessão com a câmera fixa (C8): o objeto parado, girado 30° e em nível elevado (1 m), em perspectiva e paralela.
    /// A câmera fica como o enquadramento a deixou; o topo puxado com `100` digitado dá a caixa mais 100 mm, fechada, e
    /// o desfazer volta à caixa.
    fn sessao_com_caixa_na_pose(
        projecao: crate::camera::TipoProjecao,
        rotacao_graus: f64,
        base_mm: f64,
    ) -> (Sessao, Id<ObjetoLivre>) {
        let mut s = Sessao::nova();
        s.definir_viewport(1000.0, 800.0);
        s.definir_projecao(projecao);
        let id = s.inserir_modelo_livre().expect("inserir");
        let caixa = modelo_livre::caixa_em_mm([600.0, 560.0, 720.0]).expect("caixa");
        s.gravar_geometria_livre(id, caixa, "Teste")
            .expect("gravar");
        if rotacao_graus != 0.0 || base_mm != 0.0 {
            s.posicionar_modelo_livre(id, 0.0, 0.0, base_mm, rotacao_graus)
                .expect("posicionar");
        }
        s.enquadrar_tudo();
        s.entrar_na_edicao_livre(id).expect("entrar");
        (s, id)
    }

    #[test]
    fn puxar_com_100_digitado_em_perspectiva_e_paralela_parado_girado_e_elevado() {
        use crate::camera::TipoProjecao;
        let poses = [(0.0, 0.0), (30.0, 0.0), (0.0, 1000.0)];
        for projecao in [TipoProjecao::Perspectiva, TipoProjecao::Paralela] {
            for (rotacao, base) in poses {
                let (mut s, id) = sessao_com_caixa_na_pose(projecao, rotacao, base);
                let quadro = format!("{projecao:?} girado {rotacao} base {base}");
                s.definir_ferramenta(Ferramenta::Puxar);
                let topo = pixel_do_objeto(&mut s, id, [300.0, 280.0, 720.0]);
                clicar(&mut s, topo);
                assert!(
                    s.edicao_livre
                        .as_ref()
                        .is_some_and(|e| e.puxar.pegada.is_some()),
                    "{quadro}: a face não foi pega: {}",
                    s.status()
                );
                let acima = pixel_do_objeto(&mut s, id, [300.0, 280.0, 900.0]);
                s.fita_mover(acima.0, acima.1);
                s.fita_definir_texto("100");
                s.enter_do_rodape();
                assert!(
                    s.status().contains("Puxado 100 mm para fora."),
                    "{quadro}: {}",
                    s.status()
                );
                let (fecha, volume) = malha_fechada_e_volume(&alvos_do(&s, id));
                assert!(fecha, "{quadro}: malha aberta");
                assert!(
                    perto(volume, VOLUME_COM_100_PARA_FORA),
                    "{quadro}: volume {volume}"
                );
                s.desfazer();
                let (fecha, volume) = malha_fechada_e_volume(&alvos_do(&s, id));
                assert!(fecha, "{quadro}: malha aberta depois do desfazer");
                assert!(
                    perto(volume, VOLUME_DA_CAIXA),
                    "{quadro}: desfeito {volume}"
                );
            }
        }
    }

    /// Item 7 da rodada 2 da tela: o "Puxado ..." fica na faixa depois do Enter e de um movimento que não pega face. Sai
    /// com uma tecla, ou com uma face pega. Conferido pelo que o programa lê (`status()`), com os passos que ele dá: o
    /// Enter (`enter_de_desenho`), o movimento do cursor (`fita_mover`) e o clique (`clicar_em`).
    #[test]
    fn puxado_fica_na_faixa_ate_uma_tecla_ou_uma_face_pega() {
        let (mut s, id) = sessao_com_caixa();
        s.definir_ferramenta(Ferramenta::Puxar);
        let topo = pixel_do_objeto(&mut s, id, [300.0, 280.0, 720.0]);
        clicar(&mut s, topo);
        s.fita_definir_texto("100");
        s.enter_de_desenho();
        assert!(
            s.status().starts_with("Puxado 100 mm para fora."),
            "{}",
            s.status()
        );
        assert!(
            s.status().contains("Clique na face que vai puxar"),
            "{}",
            s.status()
        );
        let no_meio = pixel_do_objeto(&mut s, id, [100.0, 100.0, 300.0]);
        s.fita_mover(no_meio.0 + 3.0, no_meio.1 + 2.0);
        assert!(
            s.status().starts_with("Puxado 100 mm para fora."),
            "o movimento sem face tirou a mensagem: {}",
            s.status()
        );
        // Uma face pega (um clique que pega) tira a mensagem: a próxima gravação diz a sua.
        let lado = pixel_do_objeto(&mut s, id, [0.0, 280.0, 360.0]);
        clicar(&mut s, lado);
        assert!(
            !s.status().contains("Puxado"),
            "a face pega deixou a mensagem: {}",
            s.status()
        );
        s.fita_definir_texto("5");
        s.enter_de_desenho();
        assert!(s.status().starts_with("Puxado 5 mm para"), "{}", s.status());
        s.fita_digitar('7');
        assert!(
            !s.status().contains("Puxado"),
            "a tecla não tirou a mensagem: {}",
            s.status()
        );
    }

    /// Item 8 da rodada 2 da tela: a recusa sai da faixa com o segundo Esc, que solta a face (o primeiro só limpa a caixa).
    #[test]
    fn segundo_esc_tira_a_recusa_da_faixa_na_hora() {
        let (mut s, id) = sessao_com_caixa();
        s.definir_ferramenta(Ferramenta::Puxar);
        let topo = pixel_do_objeto(&mut s, id, [300.0, 280.0, 720.0]);
        clicar(&mut s, topo);
        s.fita_definir_texto("-900");
        s.enter_de_desenho();
        assert!(s.status().contains("no máximo 720 mm"), "{}", s.status());
        s.esc_na_edicao_livre();
        assert!(
            s.status().contains("no máximo 720 mm"),
            "o primeiro Esc não devia tirar a recusa: {}",
            s.status()
        );
        s.esc_na_edicao_livre();
        assert!(
            !s.status().contains("no máximo"),
            "o segundo Esc deixou a recusa: {}",
            s.status()
        );
        assert!(
            s.edicao_livre
                .as_ref()
                .is_some_and(|e| e.puxar.pegada.is_none()),
            "o segundo Esc não soltou a face"
        );
    }

    /// Item 9 da rodada 2 da tela: sem distância, na vista de topo, a faixa diz só o aviso (a frase de "Distância: 0 mm"
    /// cortava o aviso na tela).
    #[test]
    fn vista_de_topo_sem_distancia_diz_so_o_aviso() {
        use crate::camera::{TipoProjecao, VistaPronta};
        let (mut s, id) = sessao_com_caixa();
        s.definir_projecao(TipoProjecao::Paralela);
        s.definir_vista(VistaPronta::Topo);
        s.definir_ferramenta(Ferramenta::Puxar);
        let topo = pixel_do_objeto(&mut s, id, [300.0, 280.0, 720.0]);
        clicar(&mut s, topo);
        assert_eq!(
            s.status(),
            "Nesta vista o cursor não mede: digite a distância ou gire a câmera.",
        );
    }

    /// Item 10 da rodada 2 da tela: a vírgula decimal da caixa vale (12,5 mm), e a faixa diz o máximo com a vírgula
    /// (a mesma conta da porta). O limite exato de uma face que apaga a peça (720 mm, o chão) não é aceito: a porta diz
    /// "apagaria a peça inteira", e isso fica para outra rodada (ver o relatório).
    #[test]
    fn virgula_decimal_vale_e_a_faixa_diz_o_maximo() {
        let (mut s, id) = sessao_com_caixa();
        s.definir_ferramenta(Ferramenta::Puxar);
        let topo = pixel_do_objeto(&mut s, id, [300.0, 280.0, 720.0]);
        clicar(&mut s, topo);
        s.fita_definir_texto("12,5");
        s.enter_de_desenho();
        assert!(
            s.status().starts_with("Puxado 12,5 mm para fora."),
            "{}",
            s.status()
        );
        let (mut s, id) = sessao_com_caixa();
        s.definir_ferramenta(Ferramenta::Puxar);
        let topo = pixel_do_objeto(&mut s, id, [300.0, 280.0, 720.0]);
        clicar(&mut s, topo);
        s.fita_definir_texto("-900");
        s.enter_de_desenho();
        assert!(s.status().contains("no máximo 720 mm"), "{}", s.status());
    }

    /// A mesma medida tem o mesmo número no rodapé, no limite e no "Puxado ...": até 2 casas, sem perder um centésimo no
    /// ponto flutuante (2,03 não vira 2,02).
    #[test]
    fn a_mesma_medida_tem_o_mesmo_numero_na_distancia_no_limite_e_no_puxado() {
        for c in 1..=300_000u32 {
            let metros = f64::from(c) / 100.0 / 1000.0;
            let certo = match (c / 100, c % 100) {
                (i, 0) => i.to_string(),
                (i, f) if f % 10 == 0 => format!("{i},{}", f / 10),
                (i, f) => format!("{i},{f:02}"),
            };
            assert_eq!(numero_da_distancia_mm(metros), certo);
            assert_eq!(numero_do_limite_mm(metros), certo);
        }
        for (digitado, numero) in [("1,85", "1,85"), ("12,55", "12,55"), ("0,05", "0,05")] {
            let (mut s, id) = sessao_com_caixa();
            s.definir_ferramenta(Ferramenta::Puxar);
            let topo = pixel_do_objeto(&mut s, id, [300.0, 280.0, 720.0]);
            clicar(&mut s, topo);
            s.fita_definir_texto(digitado);
            s.atualizar_previa_do_puxar();
            let esperado = format!("Distância: {numero} mm para fora");
            assert!(s.status().starts_with(&esperado), "{}", s.status());
            s.enter_de_desenho();
            let esperado = format!("Puxado {numero} mm para fora.");
            assert!(s.status().starts_with(&esperado), "{}", s.status());
        }
    }

    /// D2: quem já tinha distância e gira a câmera para a vista de topo fica com ela, e o rodapé a mostra: é o que o clique
    /// grava.
    #[test]
    fn girar_para_a_vista_de_topo_com_distancia_mostra_a_que_o_clique_grava() {
        use crate::camera::{TipoProjecao, VistaPronta};
        let (mut s, id) = sessao_com_caixa();
        s.definir_ferramenta(Ferramenta::Puxar);
        let topo = pixel_do_objeto(&mut s, id, [300.0, 280.0, 720.0]);
        clicar(&mut s, topo);
        let alto = pixel_do_objeto(&mut s, id, [300.0, 280.0, 870.0]);
        s.fita_mover(alto.0, alto.1);
        s.definir_projecao(TipoProjecao::Paralela);
        s.definir_vista(VistaPronta::Topo);
        let p = pixel_do_objeto(&mut s, id, [200.0, 150.0, 720.0]);
        s.fita_mover(p.0, p.1);
        assert!(
            s.status().starts_with("Distância: 150 mm para fora"),
            "{}",
            s.status()
        );
        clicar(&mut s, p);
        assert!(
            s.status().starts_with("Puxado 150 mm para fora."),
            "{}",
            s.status()
        );
    }

    /// D6: depois de uma gravação, o aviso de um clique ou Enter sem face também sai no próximo movimento.
    #[test]
    fn aviso_depois_de_gravar_sai_no_proximo_movimento() {
        for enter in [false, true] {
            let (mut s, id) = sessao_com_caixa();
            s.definir_ferramenta(Ferramenta::Puxar);
            let topo = pixel_do_objeto(&mut s, id, [300.0, 280.0, 720.0]);
            clicar(&mut s, topo);
            s.fita_definir_texto("100");
            s.enter_de_desenho();
            if enter {
                s.enter_de_desenho();
            } else {
                clicar(&mut s, (3.0, 3.0));
            }
            assert!(!s.status().starts_with("Puxado"), "{}", s.status());
            assert!(
                !s.status().starts_with("Clique na face que"),
                "{}",
                s.status()
            );
            s.fita_mover(20.0, 20.0);
            assert_eq!(s.status(), "Clique na face que vai puxar. Esc sai.");
        }
    }
}
