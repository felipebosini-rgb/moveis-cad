//! A geometria das alças das entidades comuns: linha, polilinha, círculo, arco, texto, MTEXT,
//! inserção e ponto.

use modelo::{Entidade2D, Forma2D, Ponto2D, Texto, Vetor3D};

use super::alcas::{Alca, TipoAlca};
use super::geometria::{
    arco_por_3_pontos, meio_do_arco, p2, ponto_do_arco, ponto_no_circulo,
    tolerancia_de_coincidencia, varredura_do_arco,
};
use super::{Recusa, Segmento};

/// Um ponto da entidade que andou (antes e depois). Serve para achar as cotas ligadas a ele (parte
/// C da etapa 3).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PontoMovido {
    pub antes: Ponto2D,
    pub depois: Ponto2D,
}

fn soma(v: Vetor3D, dx: f64, dy: f64) -> Vetor3D {
    Vetor3D::novo(v.x + dx, v.y + dy, v.z)
}

/// Os pontos característicos da entidade (os que uma cota pode ter como origem).
pub fn pontos_da_entidade(forma: &Forma2D) -> Vec<Ponto2D> {
    match forma {
        Forma2D::Linha(l) => vec![p2(l.inicio), p2(l.fim)],
        Forma2D::Polilinha(p) => p.vertices.iter().map(|v| Ponto2D::novo(v.x, v.y)).collect(),
        Forma2D::Arco(a) => vec![
            p2(a.centro),
            ponto_do_arco(a, a.angulo_inicio),
            ponto_do_arco(a, a.angulo_fim),
        ],
        Forma2D::Circulo(c) => vec![p2(c.centro)],
        Forma2D::Texto(t) => {
            let mut v = vec![p2(t.posicao)];
            if t.usa_ponto_alinhamento() {
                v.push(p2(t.ponto_alinhamento));
            }
            v
        }
        Forma2D::TextoMultilinha(t) => vec![p2(t.posicao)],
        Forma2D::Insercao(i) => vec![p2(i.posicao)],
        Forma2D::Ponto(p) => vec![p2(p.posicao)],
        _ => Vec::new(),
    }
}

fn transladar_texto(t: &mut Texto, dx: f64, dy: f64) {
    t.posicao = soma(t.posicao, dx, dy);
    if t.usa_ponto_alinhamento() {
        t.ponto_alinhamento = soma(t.ponto_alinhamento, dx, dy);
    }
}

/// Move a entidade inteira. `false` se a forma não se move assim.
fn transladar(forma: &mut Forma2D, dx: f64, dy: f64) -> bool {
    match forma {
        Forma2D::Linha(l) => {
            l.inicio = soma(l.inicio, dx, dy);
            l.fim = soma(l.fim, dx, dy);
        }
        Forma2D::Polilinha(p) => {
            for v in &mut p.vertices {
                v.x += dx;
                v.y += dy;
            }
        }
        Forma2D::Circulo(c) => c.centro = soma(c.centro, dx, dy),
        Forma2D::Arco(a) => a.centro = soma(a.centro, dx, dy),
        Forma2D::Texto(t) => transladar_texto(t, dx, dy),
        Forma2D::TextoMultilinha(t) => t.posicao = soma(t.posicao, dx, dy),
        Forma2D::Ponto(p) => p.posicao = soma(p.posicao, dx, dy),
        Forma2D::Insercao(i) => {
            i.posicao = soma(i.posicao, dx, dy);
            // Os atributos andam junto (só a posição muda; não é preciso sincronizar o bloco).
            for a in &mut i.atributos {
                transladar_texto(&mut a.texto, dx, dy);
            }
        }
        _ => return false,
    }
    true
}

/// Muda a entidade (no lugar) como a alça `alca` levada a `para`. Devolve os pontos da entidade que
/// andaram. Se não dá (a alça é de outra entidade, o raio ficaria zero, as pontas do arco
/// coincidiriam ou o arco por três pontos não existe) devolve a recusa **sem mudar a entidade**.
///
/// `para` tem de ser finito (quem chama confere); o resultado com número que não é finito é
/// conferido por [`super::mover_alca_de`].
pub fn aplicar_alca(
    entidade: &mut Entidade2D,
    alca: &Alca,
    para: Ponto2D,
) -> Result<Vec<PontoMovido>, Recusa> {
    let mut pontos: Vec<PontoMovido> = Vec::new();
    let mut andou = |de: Ponto2D, ate: Ponto2D| {
        if de.x != ate.x || de.y != ate.y {
            pontos.push(PontoMovido {
                antes: de,
                depois: ate,
            });
        }
    };
    match (alca.tipo, &mut entidade.forma) {
        (TipoAlca::Mover, forma) => {
            let (dx, dy) = (para.x - alca.ponto.x, para.y - alca.ponto.y);
            let antes = pontos_da_entidade(forma);
            if !transladar(forma, dx, dy) {
                return Err(Recusa::AlcaNaoServe);
            }
            for a in antes {
                andou(a, Ponto2D::novo(a.x + dx, a.y + dy));
            }
        }
        (TipoAlca::Ponta, Forma2D::Linha(l)) => {
            let ponta = if alca.indice == 0 {
                &mut l.inicio
            } else {
                &mut l.fim
            };
            andou(p2(*ponta), para);
            *ponta = Vetor3D::novo(para.x, para.y, ponta.z);
        }
        (TipoAlca::Ponta, Forma2D::Arco(a)) => {
            // [CONFERIR] a alça da ponta do AutoCAD: aqui o arco passa pela ponta nova, pelo meio
            // antigo e pela outra ponta.
            let c0 = p2(a.centro);
            let p0 = ponto_do_arco(a, a.angulo_inicio);
            let p1 = ponto_do_arco(a, a.angulo_fim);
            let pm = meio_do_arco(a);
            let (outra, esta) = if alca.indice == 0 { (p1, p0) } else { (p0, p1) };
            let coincide =
                (para.x - outra.x).hypot(para.y - outra.y) <= tolerancia_de_coincidencia(outra);
            if coincide {
                return Err(Recusa::PontasDoArcoCoincidem);
            }
            let novo = if alca.indice == 0 {
                arco_por_3_pontos(para, pm, p1)
            } else {
                arco_por_3_pontos(p0, pm, para)
            }
            .ok_or(Recusa::ArcoPorPontosAlinhados)?;
            a.centro = Vetor3D::novo(novo.centro.x, novo.centro.y, a.centro.z);
            a.raio = novo.raio;
            a.angulo_inicio = novo.angulo_inicio;
            a.angulo_fim = novo.angulo_fim;
            andou(c0, novo.centro);
            andou(esta, para);
        }
        (TipoAlca::Vertice, Forma2D::Polilinha(p)) => {
            let Some(v) = p.vertices.get_mut(alca.indice) else {
                return Err(Recusa::AlcaNaoServe);
            };
            andou(Ponto2D::novo(v.x, v.y), para);
            v.x = para.x;
            v.y = para.y;
        }
        (TipoAlca::Quadrante, Forma2D::Circulo(c)) => {
            let raio = (para.x - c.centro.x).hypot(para.y - c.centro.y);
            if raio.is_nan() || raio <= 0.0 {
                return Err(Recusa::RaioZero);
            }
            c.raio = raio;
        }
        (TipoAlca::MeioArco, Forma2D::Arco(a)) => {
            let c0 = p2(a.centro);
            let (p0, p1) = (
                ponto_do_arco(a, a.angulo_inicio),
                ponto_do_arco(a, a.angulo_fim),
            );
            let novo = arco_por_3_pontos(p0, para, p1).ok_or(Recusa::ArcoPorPontosAlinhados)?;
            a.centro = Vetor3D::novo(novo.centro.x, novo.centro.y, a.centro.z);
            a.raio = novo.raio;
            a.angulo_inicio = novo.angulo_inicio;
            a.angulo_fim = novo.angulo_fim;
            andou(c0, novo.centro);
        }
        _ => return Err(Recusa::AlcaNaoServe),
    }
    Ok(pontos)
}

/// Os segmentos da entidade (o círculo e o arco em pedaços de até 7,5 graus). A polilinha vai em
/// segmentos retos (o bojo não entra no esboço, como no programa original).
pub fn segmentos_da_entidade(forma: &Forma2D) -> Vec<Segmento> {
    let mut v: Vec<Segmento> = Vec::new();
    match forma {
        Forma2D::Linha(l) => v.push((p2(l.inicio), p2(l.fim))),
        Forma2D::Polilinha(p) => {
            let pt = |k: usize| Ponto2D::novo(p.vertices[k].x, p.vertices[k].y);
            for k in 0..p.vertices.len().saturating_sub(1) {
                v.push((pt(k), pt(k + 1)));
            }
            if p.fechada && p.vertices.len() > 2 {
                v.push((pt(p.vertices.len() - 1), pt(0)));
            }
        }
        Forma2D::Circulo(c) => pedacos(&mut v, c.centro, c.raio, 0.0, 360.0),
        Forma2D::Arco(a) => pedacos(
            &mut v,
            a.centro,
            a.raio,
            a.angulo_inicio,
            varredura_do_arco(a),
        ),
        _ => {}
    }
    v
}

fn pedacos(v: &mut Vec<Segmento>, centro: Vetor3D, raio: f64, inicio: f64, varre: f64) {
    let n = ((varre / 7.5).ceil() as usize).clamp(4, 100_000);
    for k in 0..n {
        let a = inicio + varre * k as f64 / n as f64;
        let b = inicio + varre * (k + 1) as f64 / n as f64;
        v.push((
            ponto_no_circulo(centro, raio, a),
            ponto_no_circulo(centro, raio, b),
        ));
    }
}

/// Os segmentos da entidade com a alça em `para`, para a prévia da tela: a linha da alça ao ponteiro
/// e os segmentos da entidade como ficaria. Não muda a entidade (aplica numa cópia). Se a alça não
/// vale (raio zero, arco por pontos alinhados), só a linha da alça ao ponteiro.
pub fn esboco_da_entidade(entidade: &Entidade2D, alca: &Alca, para: Ponto2D) -> Vec<Segmento> {
    let mut v = vec![(alca.ponto, para)];
    if !(para.x.is_finite() && para.y.is_finite()) {
        return v;
    }
    let mut copia = entidade.clone();
    if aplicar_alca(&mut copia, alca, para).is_ok() {
        v.extend(segmentos_da_entidade(&copia.forma));
    }
    v
}
