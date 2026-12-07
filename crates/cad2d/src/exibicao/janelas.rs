//! Janelas do espaço do papel: a matriz do modelo para a folha, o contorno que recorta e o ajuste
//! da janela quando o contorno muda.
//!
//! # Regras (medidas no AutoCAD 2020, `cad17`)
//!
//! - Modelo para folha: `Centro + S · (R(Giro) · (P − Alvo) − CentroVista)`, com `S` a escala
//!   (altura da janela na folha / altura da vista) e `R` o giro anti-horário.
//! - A janela de número 1 é a própria folha e não mostra o modelo. Janela desligada, sem altura
//!   de vista ou sem tamanho só aparece como borda. Vista que não é "de cima" não mostra o
//!   modelo (aviso). Janela dentro de janela ou de bloco não existe.
//! - **Recorte por contorno**: o contorno é uma polilinha ou um círculo (não arco) da mesma
//!   folha, com extrusão (0, 0, 1); é a borda da janela e o retângulo não aparece. Contorno que
//!   não vale (de outro tipo, apagado, com extrusão diferente) volta ao retângulo, com aviso.
//! - O arco do contorno (bojo da polilinha, círculo) vira retas pela tolerância das opções
//!   ([`OpcoesExibicao::tolerancia_mm`](super::OpcoesExibicao)), em mm convertida para a unidade
//!   da folha; o programa original usava passos fixos de 5 graus nos arcos e 72 lados no
//!   círculo. Com a tolerância padrão (0,01 mm) o recorte erra no máximo 0,01 mm; no
//!   AutoCAD o recorte é exato, então esta é a melhor aproximação, não a exata.
//! - O polígono e o retângulo do recorte são de dentro: a caixa do polígono cortada pelo
//!   retângulo da janela.

use std::collections::HashSet;

use modelo::{Documento2D, Entidade2D, Forma2D, Id, Janela, Ponto2D};

use super::Primitiva;
use super::TETO_DE_PONTOS_POR_ENTIDADE;
use super::geometria::{
    Matriz2D, OrcamentoDeLados, caixa_dos_pontos, lados_do_arco, lados_minimos, ponto_no_poligono,
};

/// A matriz do modelo para a folha da janela.
pub fn matriz_da_janela(j: &Janela) -> Matriz2D {
    matriz_da_janela_com_escala(j, j.escala())
}

/// A matriz da janela com a escala `s` (folha / modelo) dada em vez da gravada na janela. É o que
/// a janela de **vista** usa: a escala vem da vista (`1/denominador`), e `altura_vista` não conta.
pub fn matriz_da_janela_com_escala(j: &Janela, s: f64) -> Matriz2D {
    let (si, co) = j.giro.to_radians().sin_cos();
    Matriz2D {
        a: s * co,
        b: -s * si,
        c: s * si,
        d: s * co,
        e: j.centro.x - s * (co * j.alvo.x - si * j.alvo.y) - s * j.centro_vista.x,
        f: j.centro.y - s * (si * j.alvo.x + co * j.alvo.y) - s * j.centro_vista.y,
    }
}

/// A extrusão é a de cima (0, 0, 1)? Outra, e o recorte sairia espelhado.
pub(crate) fn extrusao_de_cima(e: &Entidade2D) -> bool {
    let x = e.comuns.extrusao;
    x.x.abs() <= 1e-9 && x.y.abs() <= 1e-9 && x.z > 0.0
}

/// A entidade vale como contorno de recorte (polilinha ou círculo)?
pub fn serve_de_contorno(e: &Entidade2D) -> bool {
    matches!(e.forma, Forma2D::Polilinha(_) | Forma2D::Circulo(_))
}

/// O polígono (coordenadas da folha) do contorno de recorte de uma janela: a polilinha (sempre
/// fechada; os arcos do bojo em retas pela tolerância, na unidade da folha) ou o círculo. Vazio
/// se é de outro tipo ou se a extrusão não é (0, 0, 1). No máximo
/// [`TETO_DE_PONTOS_POR_ENTIDADE`] pontos nos arcos (ver [`poligono_do_contorno_limitado`]).
pub fn poligono_do_contorno(e: &Entidade2D, tolerancia: f64) -> Vec<Ponto2D> {
    poligono_do_contorno_limitado(e, tolerancia, TETO_DE_PONTOS_POR_ENTIDADE).0
}

/// [`poligono_do_contorno`] com um teto de `pontos` para os arcos: se não cabem, perdem lados
/// (nunca abaixo de [`LADOS_MINIMOS_POR_VOLTA`](super::LADOS_MINIMOS_POR_VOLTA) por volta). Devolve
/// também se algum arco foi simplificado e se o contorno foi cortado por falta de orçamento
/// (nesse caso o polígono sai vazio e a janela é recortada pelo retângulo).
pub fn poligono_do_contorno_limitado(
    e: &Entidade2D,
    tolerancia: f64,
    pontos: usize,
) -> (Vec<Ponto2D>, bool, bool) {
    if !extrusao_de_cima(e) {
        return (Vec::new(), false, false);
    }
    let mut pts: Vec<Ponto2D> = Vec::new();
    let mut orc = OrcamentoDeLados::novo(pontos, 0);
    match &e.forma {
        Forma2D::Polilinha(p) => {
            let n = p.vertices.len();
            orc =
                OrcamentoDeLados::novo(pontos, p.vertices.iter().filter(|v| v.bojo != 0.0).count());
            for j in 0..n {
                let (va, vb) = (p.vertices[j], p.vertices[(j + 1) % n]);
                pts.push(Ponto2D::novo(va.x, va.y));
                let (dx, dy) = (vb.x - va.x, vb.y - va.y);
                let comp = dx.hypot(dy);
                if va.bojo == 0.0 || comp == 0.0 {
                    continue;
                }
                let teta = 4.0 * va.bojo.atan();
                let r = comp * (1.0 + va.bojo * va.bojo) / (4.0 * va.bojo.abs());
                let cx = (va.x + vb.x) / 2.0 - dy * (1.0 - va.bojo * va.bojo) / (4.0 * va.bojo);
                let cy = (va.y + vb.y) / 2.0 + dx * (1.0 - va.bojo * va.bojo) / (4.0 * va.bojo);
                let a1 = (va.y - cy).atan2(va.x - cx);
                let ideal = lados_do_arco(r, teta, tolerancia).max(2);
                let Some(passos) = orc.pedir(ideal, lados_minimos(teta).min(ideal), 1) else {
                    return (Vec::new(), orc.reduzido, true);
                };
                for k in 1..passos {
                    let a = a1 + teta * k as f64 / passos as f64;
                    pts.push(Ponto2D::novo(cx + r * a.cos(), cy + r * a.sin()));
                }
            }
        }
        Forma2D::Circulo(c) => {
            // Múltiplo de 4: os quatro extremos do círculo são vértices e a caixa do polígono é a do
            // círculo (a janela segue a caixa do contorno).
            let passos = lados_do_arco(c.raio, std::f64::consts::TAU, tolerancia)
                .max(8)
                .div_ceil(4)
                * 4;
            for k in 0..passos {
                let a = std::f64::consts::TAU * k as f64 / passos as f64;
                pts.push(Ponto2D::novo(
                    c.centro.x + c.raio * a.cos(),
                    c.centro.y + c.raio * a.sin(),
                ));
            }
        }
        _ => {}
    }
    if pts.iter().any(|p| !(p.x.is_finite() && p.y.is_finite())) {
        return (Vec::new(), orc.reduzido, false);
    }
    (pts, orc.reduzido, false)
}

/// O contorno dá um polígono de recorte? Só olha a extrusão e se os números do contorno são
/// finitos e bastam (3 vértices, ou um círculo), sem calcular o polígono. Serve para decidir se o
/// contorno é a borda da janela quando o modelo não vai ser desenhado nela (janela dentro de
/// bloco): ver [`poligono_do_contorno_limitado`] para o polígono de verdade.
pub(crate) fn contorno_com_poligono(e: &Entidade2D) -> bool {
    if !extrusao_de_cima(e) {
        return false;
    }
    match &e.forma {
        Forma2D::Polilinha(p) => {
            p.vertices.len() >= 3
                && p.vertices
                    .iter()
                    .all(|v| v.x.is_finite() && v.y.is_finite() && v.bojo.is_finite())
        }
        Forma2D::Circulo(c) => {
            c.centro.x.is_finite() && c.centro.y.is_finite() && c.raio.is_finite()
        }
        _ => false,
    }
}

/// A caixa do polígono do contorno: `(centro, largura, altura)`, o retângulo que a janela passa a
/// ter quando o contorno é editado. `None` se o contorno não dá polígono.
pub fn caixa_do_contorno(e: &Entidade2D, tolerancia: f64) -> Option<(Ponto2D, f64, f64)> {
    let pol = poligono_do_contorno(e, tolerancia);
    if pol.len() < 3 {
        return None;
    }
    let (mn, mx) = caixa_dos_pontos(&pol)?;
    Some((
        Ponto2D::novo((mn.x + mx.x) / 2.0, (mn.y + mx.y) / 2.0),
        mx.x - mn.x,
        mx.y - mn.y,
    ))
}

/// O ponto `q` (da folha) aparece pelo recorte da primitiva? Sem recorte: sempre.
pub fn dentro_do_recorte(p: &Primitiva, q: Ponto2D) -> bool {
    let Some(r) = &p.recorte else {
        return true;
    };
    q.x >= r.min.x
        && q.x <= r.max.x
        && q.y >= r.min.y
        && q.y <= r.max.y
        && r.poligono
            .as_ref()
            .is_none_or(|pol| ponto_no_poligono(q, pol))
}

/// Os contornos de recorte das janelas **travadas** das folhas do documento
/// ([`Janela::travada`]): o contorno faz parte do enquadramento da janela, então as edições do
/// `cad2d` (comandos, alças, apagar) o tratam como entidade travada.
pub fn contornos_de_janelas_travadas(documento: &Documento2D) -> HashSet<Id<Entidade2D>> {
    documento
        .folhas
        .iter()
        .flat_map(|f| f.entidades.iter())
        .filter_map(|e| match &e.forma {
            Forma2D::Janela(j) if j.travada => j.contorno,
            _ => None,
        })
        .collect()
}

/// Estado de uma janela antes do ajuste, para a edição desfazer (a edição é da etapa 3).
#[derive(Clone, Debug, PartialEq)]
pub struct JanelaAjustada {
    pub janela: Id<Entidade2D>,
    pub centro: Ponto2D,
    pub largura: f64,
    pub altura: f64,
    pub centro_vista: Ponto2D,
    pub altura_vista: f64,
}

/// A entidade `contorno` (já mudada) é contorno de recorte de janelas de `lista`: o retângulo de
/// cada uma passa a ser a caixa do contorno novo (no AutoCAD, 10, 40 e 41 da janela recortada são
/// a caixa do contorno). A escala (altura na folha / altura da vista) e o conteúdo ficam parados
/// na folha: a altura da vista acompanha a altura nova e o centro da vista compensa o
/// deslocamento do centro da janela. `[CONFERIR]` no AutoCAD: editar o contorno de uma janela
/// recortada.
///
/// Contorno achatado (largura ou altura zero) ou janela sem escala: a janela fica como estava
/// (com altura 0 o DXF saía com erro na auditoria do AutoCAD e a escala se perdia). Devolve o
/// estado anterior das janelas que mudaram (para desfazer); a edição propriamente dita
/// (alças, desfazer) é da etapa 3.
pub fn ajustar_janelas_do_contorno(
    lista: &mut [Entidade2D],
    contorno: Id<Entidade2D>,
    tolerancia: f64,
) -> Vec<JanelaAjustada> {
    let Some(e) = lista.iter().find(|e| e.id == contorno) else {
        return Vec::new();
    };
    if !serve_de_contorno(e) {
        return Vec::new();
    }
    let Some((centro, l, a)) = caixa_do_contorno(e, tolerancia) else {
        return Vec::new();
    };
    let mut guardadas = Vec::new();
    for f in lista.iter_mut() {
        let id = f.id;
        let Forma2D::Janela(j) = &mut f.forma else {
            continue;
        };
        if j.contorno != Some(contorno) {
            continue;
        }
        // A janela travada não muda de tamanho, de lugar nem de vista (etapa 6A).
        if j.travada {
            continue;
        }
        if l <= 1e-9 || a <= 1e-9 || j.escala() <= 0.0 {
            continue;
        }
        guardadas.push(JanelaAjustada {
            janela: id,
            centro: Ponto2D::novo(j.centro.x, j.centro.y),
            largura: j.largura,
            altura: j.altura,
            centro_vista: Ponto2D::novo(j.centro_vista.x, j.centro_vista.y),
            altura_vista: j.altura_vista,
        });
        let s = j.escala();
        let mut dx = centro.x - j.centro.x;
        let mut dy = centro.y - j.centro.y;
        if dx.abs() <= 1e-9 {
            dx = 0.0;
        }
        if dy.abs() <= 1e-9 {
            dy = 0.0;
        }
        j.centro_vista.x += dx / s;
        j.centro_vista.y += dy / s;
        if (a - j.altura).abs() > 1e-9 {
            j.altura_vista = a / s;
        }
        if dx != 0.0 {
            j.centro.x = centro.x;
        }
        if dy != 0.0 {
            j.centro.y = centro.y;
        }
        if (l - j.largura).abs() > 1e-9 {
            j.largura = l;
        }
        if (a - j.altura).abs() > 1e-9 {
            j.altura = a;
        }
    }
    guardadas
}

/// Refaz, no sentido contrário, o ajuste de [`ajustar_janelas_do_contorno`].
pub fn desfazer_ajuste_das_janelas(lista: &mut [Entidade2D], guardadas: &[JanelaAjustada]) {
    for g in guardadas.iter().rev() {
        if let Some(Forma2D::Janela(j)) = lista
            .iter_mut()
            .find(|e| e.id == g.janela)
            .map(|e| &mut e.forma)
        {
            j.centro.x = g.centro.x;
            j.centro.y = g.centro.y;
            j.largura = g.largura;
            j.altura = g.altura;
            j.centro_vista.x = g.centro_vista.x;
            j.centro_vista.y = g.centro_vista.y;
            j.altura_vista = g.altura_vista;
        }
    }
}

/// O contorno da janela, se vale (existe na lista da folha e é polilinha ou círculo).
pub(crate) fn contorno_da_janela<'a>(
    j: &Janela,
    lista: &'a [Entidade2D],
) -> Option<&'a Entidade2D> {
    let id = j.contorno?;
    let e = lista.iter().find(|e| e.id == id)?;
    match &e.forma {
        Forma2D::Polilinha(_) => Some(e),
        // Arco não é círculo: no modelo o arco é outra forma, então o círculo basta.
        Forma2D::Circulo(_) => Some(e),
        _ => None,
    }
}
