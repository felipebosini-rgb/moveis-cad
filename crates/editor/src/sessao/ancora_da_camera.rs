//! A âncora da câmera: a referência de perspectiva (a distância do alvo) é posta na face que está
//! sob o cursor, antes de cada passo da roda e de cada arrasto de deslocar. Assim o passo anda
//! em proporção ao que se vê, e não em proporção a um alvo invisível colado no olho (o que fazia
//! a câmera ficar pesada de perto).
//!
//! **A imagem não muda**: só a referência. O olho e os ângulos ficam como estão, e o alvo vai
//! para a profundidade medida, sobre o eixo da visão (ver [`Camera::ancorar`]).
//!
//! **Medição.** O raio do cursor (ou do centro da vista) procura a face mais perto, sem contar o
//! que o corte 3D retirou. Ao atravessar uma chapa, a medição passa para a face de trás (a
//! "avesso", vista de dentro), para a pessoa não ficar presa entre as duas faces de uma chapa.
//!
//! **Cache.** A medição do cursor guarda-se em [`Medida`]; ela vale enquanto o cursor, a versão
//! da cena, o corte e a câmera forem os mesmos. A roda parada no mesmo ponto não refaz o raio.

use vista3d::matematica::{V3, dot, escalar, somar, subtrair};
use vista3d::{CameraVista, CenaVista, PlanoDeCorte, Raio, ReferenciaObjeto, projetar_com};

use super::Sessao;
use super::modelo_livre::ALCANCE_DA_LINHA_PX;
use crate::camera::{Camera, DISTANCIA_MINIMA, TipoProjecao};
use crate::fita::{e_avesso, raio_caixa, raio_triangulo, retirado};

/// Referência mínima com a folga de ponto flutuante: a face a 1 mm (ou menos) conta como encostada.
const MINIMO_COM_FOLGA: f64 = DISTANCIA_MINIMA * (1.0 + 1e-6);
/// Até esta profundidade (mm), a face vista de trás (avesso) é ignorada ao atravessar uma chapa.
const PULAR_AVESSO_ATE: f64 = 100.0;
/// Piso da referência quando não há nada sob o cursor nem no centro (mm).
const PISO_DA_REFERENCIA: f64 = 1000.0;

/// Uma medição do cursor: onde o raio acertou (ou `None`) e com que câmera e cena foi feita.
#[derive(Clone, Debug, PartialEq)]
struct Medida {
    cursor: (f64, f64),
    versao_cena: u64,
    corte: Option<PlanoDeCorte>,
    camera: Camera,
    ponto: Option<V3>,
}

/// O estado da âncora. Fica num campo de [`Sessao`].
#[derive(Clone, Debug, Default)]
pub struct AncoraDaCamera {
    medida: Option<Medida>,
    /// A medição de aproximar já encostou numa face e está dentro da chapa (ver `medir_ponto`).
    dentro_da_chapa: bool,
    /// A âncora saltou para a profundidade do cursor: o giro e a troca de projeção devem medir o
    /// centro da vista antes de girar (ver `assentar_alvo`).
    pub(super) saltou: bool,
    /// Um arrasto de deslocar está em curso (a âncora é posta só no começo do arrasto).
    pub(super) deslocando: bool,
    /// O alvo de antes do primeiro salto da âncora. Só é lido com `saltou` verdadeiro, e regravado a cada
    /// salto novo: serve ao giro quando o centro da vista não acerta nada.
    pub(super) alvo_antes: Option<V3>,
}

/// A face mais perto do raio: a profundidade `t` e se é avesso (vista de trás). Só conta o que o
/// corte deixa: um triângulo com os três vértices retirados não conta, nem um acerto cujo ponto
/// foi retirado. Ignora `t < minimo` e, se a face é avesso, `t < pular_avesso_ate`.
///
/// A poda é entre objetos: só olha as caixas que o raio cruza, em ordem de entrada, e para quando a
/// melhor face já é mais perto que a próxima caixa. Dentro de um objeto, todos os triângulos são
/// testados.
pub(crate) fn face_mais_perto(
    cena: &CenaVista,
    corte: Option<PlanoDeCorte>,
    raio: &Raio,
    minimo: f64,
    pular_avesso_ate: f64,
) -> Option<(f64, bool)> {
    let mut candidatos: Vec<(f64, &vista3d::ObjetoVista)> = cena
        .objetos
        .iter()
        .filter_map(|o| raio_caixa(raio, o.caixa.min, o.caixa.max).map(|entrada| (entrada, o)))
        .collect();
    candidatos.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut melhor: Option<(f64, bool)> = None;
    for (entrada, objeto) in candidatos {
        if melhor.is_some_and(|(t, _)| t <= entrada) {
            break;
        }
        for i in 0..objeto.malha.triangulos.len() {
            let v = objeto.malha.vertices_do_triangulo(i);
            if v.iter().all(|q| retirado(&corte, *q)) {
                continue;
            }
            let Some(t) = raio_triangulo(raio, &v) else {
                continue;
            };
            if t < minimo {
                continue;
            }
            let avesso = e_avesso(&v, raio);
            if avesso && t < pular_avesso_ate {
                continue;
            }
            let ponto = somar(raio.origem, escalar(raio.direcao, t));
            if retirado(&corte, ponto) {
                continue;
            }
            if melhor.is_none_or(|(m, _)| t < m) {
                melhor = Some((t, avesso));
            }
        }
    }
    melhor
}

/// A tampa do corte. Quando o olho está do lado retirado e o acerto é o avesso (a face de trás vista pelo
/// corte), a tela pinta essa face como tampa no plano. Então a profundidade é a do cruzamento do raio com
/// o plano, se ele vem antes da face e passa de `minimo`; senão, a da face. `minimo` é 0 na medição sem
/// folga (`a`) e `MINIMO_COM_FOLGA` na de dentro da chapa (`b`).
fn com_tampa(
    corte: Option<PlanoDeCorte>,
    raio: &Raio,
    face: Option<(f64, bool)>,
    minimo: f64,
) -> Option<(f64, bool)> {
    let (t, avesso) = face?;
    let Some(plano) = corte else {
        return face;
    };
    if plano.fica(raio.origem) || !avesso {
        return face;
    }
    let cruzamento = -plano.distancia(raio.origem) / dot(plano.normal(), raio.direcao);
    if cruzamento.is_finite() && cruzamento > minimo && cruzamento < t {
        Some((cruzamento, avesso))
    } else {
        face
    }
}

/// O ponto do segmento `a..b` no parâmetro `s` (0 em `a`, 1 em `b`).
fn ponto_entre(a: V3, b: V3, s: f64) -> V3 {
    somar(a, escalar(subtrair(b, a), s))
}

/// A linha solta de um modelo livre mais perto do cursor, se estiver ao alcance (em pixels vezes a escala).
///
/// O segmento é recortado em profundidade: a parte atrás de `perto` sai, e uma ponta atrás do plano próximo é
/// trocada pelo ponto dele em `perto`. Depois de projetar a parte que sobra, a fração `u` da tela do cursor
/// dá o parâmetro do ponto no segmento: na perspectiva, `s = u·za / (zb·(1−u) + u·za)`, com `za` e `zb` as
/// profundidades das pontas (a tela é linear em 1/profundidade); na paralela, `s = u`.
///
/// Conta se a profundidade é maior que `MINIMO_COM_FOLGA` quando `aproximando` (senão, basta `>= perto`) e, se
/// houver face escolhida (`face_ate`), é mais perto que ela. O corte retira o que ele tira.
#[allow(clippy::too_many_arguments)]
fn linha_solta_sob_o_cursor(
    cena: &CenaVista,
    vista: &CameraVista,
    camera: &Camera,
    corte: Option<PlanoDeCorte>,
    cursor: (f64, f64),
    viewport: (f64, f64),
    escala: f64,
    perto: f64,
    aproximando: bool,
    face_ate: Option<f64>,
) -> Option<(f64, V3)> {
    let (largura, altura) = viewport;
    let m = vista.matriz_visao_projecao(largura / altura);
    let alcance = ALCANCE_DA_LINHA_PX * escala;
    let perspectiva = camera.projecao == TipoProjecao::Perspectiva;
    let mut melhor: Option<(f64, V3)> = None;
    for o in &cena.objetos {
        if !matches!(o.referencia, ReferenciaObjeto::ModeloLivre { .. }) {
            continue;
        }
        for [i, j] in o.soltas.iter().copied() {
            let (a0, b0) = (o.malha.posicoes[i as usize], o.malha.posicoes[j as usize]);
            if retirado(&corte, a0) && retirado(&corte, b0) {
                continue;
            }
            let (za0, zb0) = (profundidade(camera, a0), profundidade(camera, b0));
            if za0 < perto && zb0 < perto {
                continue;
            }
            // Recorte: a ponta atrás do plano próximo vai para o ponto dele em `perto`.
            let k = (perto - za0) / (zb0 - za0);
            let (a, za) = if za0 < perto {
                (ponto_entre(a0, b0, k), perto)
            } else {
                (a0, za0)
            };
            let (b, zb) = if zb0 < perto {
                (ponto_entre(a0, b0, k), perto)
            } else {
                (b0, zb0)
            };
            let (Some(pa), Some(pb)) = (
                projetar_com(&m, a, largura, altura),
                projetar_com(&m, b, largura, altura),
            ) else {
                continue;
            };
            let (dx, dy) = (pb.0 - pa.0, pb.1 - pa.1);
            let len2 = dx * dx + dy * dy;
            let u = if len2 > 0.0 {
                (((cursor.0 - pa.0) * dx + (cursor.1 - pa.1) * dy) / len2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let d_px =
                ((pa.0 + dx * u - cursor.0).powi(2) + (pa.1 + dy * u - cursor.1).powi(2)).sqrt();
            if d_px > alcance {
                continue;
            }
            let s = if perspectiva {
                u * za / (zb * (1.0 - u) + u * za)
            } else {
                u
            };
            let p = ponto_entre(a, b, s);
            if retirado(&corte, p) {
                continue;
            }
            let prof = profundidade(camera, p);
            if prof < perto || (aproximando && prof <= MINIMO_COM_FOLGA) {
                continue;
            }
            if face_ate.is_some_and(|t| prof >= t) {
                continue;
            }
            if melhor.is_none_or(|(m0, _)| prof < m0) {
                melhor = Some((prof, p));
            }
        }
    }
    melhor
}

/// Profundidade de um ponto: a distância do olho a ele, medida ao longo da direção de visão.
fn profundidade(camera: &Camera, p: V3) -> f64 {
    let (frente, _, _) = camera.direcoes();
    dot(subtrair(p, camera.posicao()), frente)
}

impl Sessao {
    /// O centro da área de vista, em pixels.
    fn centro_da_vista_px(&self) -> (f64, f64) {
        let (largura, altura) = self.viewport;
        (largura / 2.0, altura / 2.0)
    }

    /// O raio da câmera que passa pelo pixel `cursor` (origem no canto superior esquerdo).
    fn raio_do_pixel(&self, cursor: (f64, f64)) -> Raio {
        let (largura, altura) = self.viewport;
        let ndc = (
            2.0 * cursor.0 / largura - 1.0,
            1.0 - 2.0 * cursor.1 / altura,
        );
        self.camera.raio_do_cursor(ndc, largura / altura)
    }

    /// Mede o ponto sob o pixel `cursor`, sem guardar nada no cache. Com `aproximando`, ao encostar
    /// numa face (a 1 mm ou menos) a sessão lembra que está dentro da chapa; enquanto estiver, a
    /// próxima medição pula a face de trás de até 100 mm, e a referência vai para a face seguinte.
    /// Quando a medição já não está dentro (a face seguinte é a mesma), a flag volta a falso.
    ///
    /// Antes de escolher a face, a tampa do corte (ver `com_tampa`). Depois, a linha solta ao alcance
    /// do cursor, se estiver mais perto que a face.
    fn medir_ponto(&mut self, cursor: (f64, f64), aproximando: bool) -> Option<V3> {
        let cena = self.cena();
        let corte = self.corte_3d();
        let vista = self.camera_vista();
        let perto = vista.perto;
        let raio = self.raio_do_pixel(cursor);
        let a = com_tampa(
            corte,
            &raio,
            face_mais_perto(&cena, corte, &raio, perto, 0.0),
            0.0,
        );
        let escolhida = if !aproximando {
            a
        } else {
            if a.is_some_and(|(t, _)| t <= MINIMO_COM_FOLGA) {
                self.ancora.dentro_da_chapa = true;
            }
            if !self.ancora.dentro_da_chapa {
                a
            } else {
                let b = com_tampa(
                    corte,
                    &raio,
                    face_mais_perto(&cena, corte, &raio, MINIMO_COM_FOLGA, PULAR_AVESSO_ATE),
                    MINIMO_COM_FOLGA,
                );
                if b == a {
                    self.ancora.dentro_da_chapa = false;
                }
                b
            }
        };
        let ponto_da_face = escolhida.map(|(t, _)| somar(raio.origem, escalar(raio.direcao, t)));
        let face_ate = escolhida.map(|(t, _)| t);
        let camera = self.camera;
        let linha = linha_solta_sob_o_cursor(
            &cena,
            &vista,
            &camera,
            corte,
            cursor,
            self.viewport,
            self.escala,
            perto,
            aproximando,
            face_ate,
        );
        match linha {
            Some((_, p)) => Some(p),
            None => ponto_da_face,
        }
    }

    /// A profundidade sob o pixel `cursor`, com cache: reaproveita a medição quando o cursor, a
    /// versão da cena, o corte e a câmera são os mesmos. Quando a medição guardada é de um ponto
    /// no mínimo e a pessoa aproxima, mede de novo (é ali que a regra da chapa decide).
    pub fn medir_profundidade(&mut self, cursor: (f64, f64), aproximando: bool) -> Option<f64> {
        let _ = self.cena();
        let camera = self.camera;
        let versao = self.versao_cena;
        let corte = self.corte_3d();
        if let Some(m) = &self.ancora.medida
            && m.cursor == cursor
            && m.versao_cena == versao
            && m.corte == corte
            && m.camera == camera
        {
            let p = m.ponto?;
            let t = profundidade(&camera, p);
            if !(aproximando && t <= MINIMO_COM_FOLGA) {
                return Some(t);
            }
        }
        let ponto = self.medir_ponto(cursor, aproximando);
        self.ancora.medida = Some(Medida {
            cursor,
            versao_cena: versao,
            corte,
            camera,
            ponto,
        });
        ponto.map(|p| profundidade(&camera, p))
    }

    /// A profundidade de referência para a âncora: a do cursor; senão, a do centro da vista; senão,
    /// a distância atual ou o piso (1000 mm). Com um modelo livre em edição, o piso não passa da
    /// profundidade do centro da caixa dele (se estiver à frente do olho): assim o passo não salta
    /// por cima de uma linha solta, que não tem face para o raio acertar.
    pub fn referencia_da_camera(&mut self, cursor: (f64, f64), aproximando: bool) -> f64 {
        if let Some(d) = self.medir_profundidade(cursor, aproximando) {
            return d;
        }
        let centro = self.centro_da_vista_px();
        if centro != cursor
            && let Some(p) = self.medir_ponto(centro, aproximando)
        {
            return profundidade(&self.camera, p);
        }
        // Com um modelo livre em edição, o piso vale sozinho (sem o máximo com a distância antiga): o
        // passo não salta para uma distância velha que passa por cima do objeto.
        let piso = self.piso_da_referencia();
        if self.editando_livre().is_some() {
            return piso;
        }
        self.camera.distancia.max(piso)
    }

    /// O piso da referência: 1000 mm, ou menos se um modelo livre em edição tem o centro da caixa
    /// à frente do olho mais perto que isso.
    fn piso_da_referencia(&mut self) -> f64 {
        let Some(objeto) = self.editando_livre() else {
            return PISO_DA_REFERENCIA;
        };
        let cena = self.cena();
        let referencia = ReferenciaObjeto::ModeloLivre { objeto };
        let Some(o) = cena.objetos.iter().find(|o| o.referencia == referencia) else {
            return PISO_DA_REFERENCIA;
        };
        let d = profundidade(&self.camera, o.caixa.centro());
        if d > 0.0 {
            PISO_DA_REFERENCIA.min(d)
        } else {
            PISO_DA_REFERENCIA
        }
    }

    /// Põe a âncora na profundidade sob o pixel `cursor` (só na perspectiva) e marca que ela
    /// saltou. Quando o salto começa, guarda o alvo de antes (ver `alvo_antes`). O olho e a imagem
    /// não mudam.
    pub(super) fn ancorar_no_cursor(&mut self, cursor: (f64, f64), aproximando: bool) {
        if self.camera.projecao != TipoProjecao::Perspectiva {
            return;
        }
        let referencia = self.referencia_da_camera(cursor, aproximando);
        if !self.ancora.saltou {
            self.ancora.alvo_antes = Some(self.camera.alvo);
        }
        self.camera.ancorar(referencia);
        self.ancora.saltou = true;
    }

    /// Aproxima (`passos` > 0) ou afasta (`passos` < 0) com a âncora no cursor. `None` é o centro
    /// da vista. Na perspectiva, a âncora vai antes do passo; a medição do cursor continua valendo
    /// depois do passo, porque o ponto sob o cursor não muda na tela.
    pub fn aproximar_do_cursor(&mut self, passos: f64, cursor: Option<(f64, f64)>) {
        let (largura, altura) = self.viewport;
        let pixel = cursor.unwrap_or_else(|| self.centro_da_vista_px());
        let ndc = cursor.map(|c| (2.0 * c.0 / largura - 1.0, 1.0 - 2.0 * c.1 / altura));
        let aspecto = self.aspecto();
        if self.camera.projecao == TipoProjecao::Perspectiva {
            self.ancorar_no_cursor(pixel, passos > 0.0);
        }
        self.camera.aproximar(passos, ndc, aspecto);
        let camera_nova = self.camera;
        if let Some(m) = self.ancora.medida.as_mut()
            && m.cursor == pixel
        {
            m.camera = camera_nova;
        }
        if passos <= 0.0 {
            // Ao recuar, o que estava atrás do olho pode tapar o cursor: a medida guardada não vale mais.
            self.ancora.medida = None;
        }
    }

    /// Antes de girar ou trocar de projeção: se a âncora saltou para o cursor, mede o centro da vista
    /// e ancora nele. Se o centro não acerta nada, ancora na profundidade do alvo de antes do salto
    /// (se for maior que `DISTANCIA_MINIMA`). Assim o giro não cai na parede distante onde o cursor
    /// estava. Sempre zera o salto.
    pub fn assentar_alvo(&mut self) {
        if self.ancora.saltou && self.camera.projecao == TipoProjecao::Perspectiva {
            let centro = self.centro_da_vista_px();
            match self.medir_ponto(centro, false) {
                Some(p) => {
                    let d = profundidade(&self.camera, p);
                    self.camera.ancorar(d);
                }
                None => {
                    if let Some(antes) = self.ancora.alvo_antes {
                        let d = profundidade(&self.camera, antes);
                        if d > DISTANCIA_MINIMA {
                            self.camera.ancorar(d);
                        }
                    }
                }
            }
        }
        self.ancora.saltou = false;
    }

    /// Um arrasto novo da câmera começou: o próximo deslocar põe a âncora no cursor.
    pub fn comecar_arrasto_da_camera(&mut self) {
        self.ancora.deslocando = false;
    }

    /// Põe a âncora no cursor no começo de um arrasto de deslocar (ver `arrastar_camera_em`).
    pub(super) fn ancorar_para_deslocar(&mut self, cursor: (f64, f64)) {
        self.ancorar_no_cursor(cursor, false);
    }
}

#[cfg(test)]
mod testes {
    use std::sync::Arc;

    use super::*;
    use crate::camera::VistaPronta;
    use crate::mouse::{Botoes, Modificadores};
    use modelo::{Id, Transformacao};
    use vista3d::MalhaMundo;
    use vista3d::matematica::distancia as dist;

    use crate::corte_ajustavel::DirecaoDoCorte;

    const LARGURA: f64 = 1000.0;
    const ALTURA: f64 = 800.0;

    /// Uma chapa de 2.000 mm (x) por `espessura` (y) por 2.000 mm (z), com a face da frente em `y0`.
    fn cena_com_chapa(y0: f64, espessura: f64) -> CenaVista {
        let mut c = CenaVista::vazia();
        let t = Transformacao::translacao(-1000.0, y0, -1000.0);
        c.adicionar(
            ReferenciaObjeto::Decoracao { malha: Id::novo() },
            "chapa".into(),
            MalhaMundo::caixa_orientada(&t, 2000.0, espessura, 2000.0, [10, 20, 30, 255]),
        );
        c
    }

    /// Câmera de frente, com o alvo na origem e o olho em y = −`distancia` (olhando para +Y).
    fn camera_a(distancia: f64) -> Camera {
        let mut c = Camera {
            distancia,
            ..Camera::default()
        };
        c.definir_vista(VistaPronta::Frente);
        c
    }

    fn sessao_com(cena: CenaVista, camera: Camera) -> Sessao {
        let mut s = Sessao::nova();
        s.definir_viewport(LARGURA, ALTURA);
        s.cena = Some(Arc::new(cena));
        s.camera = camera;
        s
    }

    fn olho(s: &Sessao) -> V3 {
        s.camera().posicao()
    }

    /// Pixel onde o ponto `p` aparece na vista.
    fn pixel(s: &mut Sessao, p: V3) -> (f64, f64) {
        let (x, y, _) = s.camera_vista().projetar(p, LARGURA, ALTURA).unwrap();
        (x, y)
    }

    fn todos_finitos(v: V3) -> bool {
        v.iter().all(|x| x.is_finite())
    }

    /// Liga o corte De frente na cota `y` (mm, no eixo Y): o plano fica em y, com a normal [0, 1, 0].
    fn cortar_em_y(s: &mut Sessao, y: f64) {
        let caixa = s.cena().caixa();
        s.corte.escolher_direcao(DirecaoDoCorte::DeFrente, &caixa);
        // O eixo do De frente é −Y, por isso a cota é −y.
        assert!(s.corte.definir_cota(-y));
        s.corte.ligar(&caixa);
        let plano = s
            .corte_3d()
            .expect("o corte De frente deveria estar ligado");
        assert_eq!(plano.normal(), [0.0, 1.0, 0.0]);
        assert!(plano.distancia([0.0, y, 0.0]).abs() < 1e-9);
    }

    // Teste 1: alvo a 10 mm do olho, chapa a 2.000 mm sob o cursor: um passo anda 300 mm.
    #[test]
    fn passo_da_roda_anda_em_proporcao_a_face_sob_o_cursor() {
        let mut s = sessao_com(cena_com_chapa(1990.0, 110.0), camera_a(10.0));
        let antes = olho(&s);
        s.roda(1.0, (500.0, 400.0));
        let passo = dist(olho(&s), antes);
        assert!((passo - 300.0).abs() < 5.0, "o passo foi de {passo} mm");
    }

    // Teste 2: deslocar 100 px leva o ponto agarrado 100 px na tela (tolerância 0,5 px).
    #[test]
    fn deslocar_leva_o_ponto_agarrado_os_pixels_do_mouse() {
        let mut s = sessao_com(cena_com_chapa(1990.0, 110.0), camera_a(10.0));
        // A face da frente, no centro da tela: o raio do centro a acerta a 2.000 mm.
        let ponto = [0.0, 1990.0, 0.0];
        let antes = pixel(&mut s, ponto);
        let mods = Modificadores {
            shift: true,
            ..Modificadores::default()
        };
        s.arrastar_camera(Botoes::MEIO, mods, 100.0, 0.0);
        let depois = pixel(&mut s, ponto);
        assert!(
            (depois.0 - antes.0 - 100.0).abs() < 0.5,
            "o ponto foi de {antes:?} para {depois:?}"
        );
        assert!((depois.1 - antes.1).abs() < 0.5);
    }

    // Teste 4: roda parada no mesmo cursor: o ponto sob ele fica parado na tela após 10 passos.
    #[test]
    fn roda_parada_no_mesmo_cursor_deixa_o_ponto_parado_na_tela() {
        let mut s = sessao_com(cena_com_chapa(1990.0, 110.0), camera_a(10.0));
        let cursor = (700.0, 300.0);
        let ndc = (
            2.0 * cursor.0 / LARGURA - 1.0,
            1.0 - 2.0 * cursor.1 / ALTURA,
        );
        let raio = s.camera().raio_do_cursor(ndc, LARGURA / ALTURA);
        // O ponto da chapa sob o cursor: a 2.000 mm ao longo do raio (o parâmetro é a profundidade).
        let p = somar(raio.origem, escalar(raio.direcao, 2000.0));
        assert!(
            p[1] > 1989.0 && p[1] < 1991.0,
            "o raio não acerta a chapa: {p:?}"
        );
        for _ in 0..10 {
            s.roda(1.0, cursor);
        }
        let (x, y) = pixel(&mut s, p);
        assert!(
            (x - cursor.0).abs() < 0.5 && (y - cursor.1).abs() < 0.5,
            "({x}, {y})"
        );
    }

    // Teste 5: aproximar até atravessar a chapa: o olho chega ao outro lado, e em nenhuma janela
    // de 60 passos seguidos ele anda menos de 1 mm.
    #[test]
    fn aproximar_atravessa_a_chapa_sem_travar() {
        for passo in [1.0f64, 0.1] {
            // 300 passos de 1, ou 3.000 de 0,1: a mesma distância pedida à roda.
            let n = (300.0 / passo).round() as usize;
            let mut s = sessao_com(cena_com_chapa(1000.0, 18.0), camera_a(2000.0));
            let mut ys = vec![olho(&s)[1]];
            for _ in 0..n {
                s.aproximar_do_cursor(passo, None);
                ys.push(olho(&s)[1]);
            }
            let ultimo = *ys.last().unwrap();
            assert!(
                ultimo > 1018.0,
                "passo {passo}: o olho parou em y = {ultimo}"
            );
            for i in 0..ys.len().saturating_sub(60) {
                let anda = ys[i + 60] - ys[i];
                assert!(
                    anda >= 1.0,
                    "passo {passo}: 60 passos a partir de {i} andam {anda} mm"
                );
            }
        }
    }

    // Teste 6: vazio sob o cursor e no centro: o passo anda 150 mm (a distância era 10).
    #[test]
    fn sem_nada_sob_o_cursor_o_passo_anda_150_mm() {
        // Medido ao longo da visão: com o cursor num canto, o zoom também fixa o ponto sob ele, o
        // que move o olho de lado, mas o avanço em profundidade é o de 150 mm.
        for cursor in [None, Some((10.0, 10.0))] {
            let mut s = sessao_com(CenaVista::vazia(), camera_a(10.0));
            let (frente, _, _) = s.camera().direcoes();
            let antes = olho(&s);
            s.aproximar_do_cursor(1.0, cursor);
            let passo = dot(subtrair(olho(&s), antes), frente);
            assert!(
                (passo - 150.0).abs() < 1e-6,
                "{cursor:?}: o passo foi de {passo} mm"
            );
        }
    }

    // Teste 7: peça a 50 mm do olho, dentro da caixa da cena, alvo a 10.000 mm: o plano próximo
    // fica abaixo de 50 mm.
    #[test]
    fn dentro_da_caixa_o_plano_proximo_fica_perto_da_peca() {
        let mut cena = CenaVista::vazia();
        let caixa = Transformacao::translacao(-20000.0, -20000.0, -20000.0);
        cena.adicionar(
            ReferenciaObjeto::Decoracao { malha: Id::novo() },
            "caixa".into(),
            MalhaMundo::caixa_orientada(&caixa, 40000.0, 40000.0, 40000.0, [1, 1, 1, 255]),
        );
        // Peça a 50 mm do olho (olho em y = −10.000).
        let peca = Transformacao::translacao(-100.0, -9950.0, -100.0);
        cena.adicionar(
            ReferenciaObjeto::Decoracao { malha: Id::novo() },
            "peca".into(),
            MalhaMundo::caixa_orientada(&peca, 200.0, 50.0, 200.0, [10, 20, 30, 255]),
        );
        let mut s = sessao_com(cena, camera_a(10000.0));
        let perto = s.camera_vista().perto;
        assert!(perto < 50.0, "o plano próximo ficou em {perto} mm");
    }

    // Teste 8: com o cursor num fundo distante e a chapa no centro, girar mantém a chapa do centro
    // no centro (o alvo fica na face dela); trocar para paralela mantém a altura visível na
    // profundidade da chapa.
    #[test]
    fn girar_e_trocar_de_projecao_usam_o_que_esta_no_meio_da_tela() {
        let mut cena = cena_com_chapa(1490.0, 20.0);
        let fundo = Transformacao::translacao(-10000.0, 7990.0, -10000.0);
        cena.adicionar(
            ReferenciaObjeto::Decoracao { malha: Id::novo() },
            "fundo".into(),
            MalhaMundo::caixa_orientada(&fundo, 20000.0, 20.0, 20000.0, [1, 1, 1, 255]),
        );
        let mut s = sessao_com(cena, camera_a(10.0));
        // A âncora vai para o fundo (8.000 mm), como um zoom com o cursor lá.
        s.ancorar_no_cursor((900.0, 100.0), false);
        let mods = Modificadores::default();
        s.arrastar_camera(Botoes::MEIO, mods, 10.0, 0.0);
        let alvo = s.camera().alvo;
        assert!(
            (alvo[1] - 1490.0).abs() < 1e-6 && alvo[0].abs() < 1e-6 && alvo[2].abs() < 1e-6,
            "o alvo devia estar na face da chapa: {alvo:?}"
        );
        // Girar põe o olho em volta do alvo, à mesma distância dele.
        assert!(
            (dist(olho(&s), alvo) - 1500.0).abs() < 1e-6,
            "a distância mudou"
        );
        let centro_da_chapa = pixel(&mut s, [0.0, 1490.0, 0.0]);
        assert!(
            (centro_da_chapa.0 - LARGURA / 2.0).abs() < 0.5
                && (centro_da_chapa.1 - ALTURA / 2.0).abs() < 0.5,
            "a chapa saiu do centro: {centro_da_chapa:?}"
        );
        // Trocar para paralela: a altura visível é a da perspectiva na profundidade da chapa.
        s.ancorar_no_cursor((900.0, 100.0), false);
        s.alternar_projecao();
        let esperada = 2.0 * 1500.0 * 22.5f64.to_radians().tan();
        assert!(
            (s.camera().altura_visivel() - esperada).abs() < 1e-6,
            "altura {} mm, esperada {esperada} mm",
            s.camera().altura_visivel()
        );
    }

    // Teste 9: depois de enquadrar tudo, girar não muda o alvo.
    #[test]
    fn depois_de_enquadrar_tudo_girar_nao_muda_o_alvo() {
        let mut s = sessao_com(cena_com_chapa(1490.0, 20.0), camera_a(10.0));
        s.ancorar_no_cursor((900.0, 100.0), false);
        s.enquadrar_tudo();
        let alvo = s.camera().alvo;
        s.arrastar_camera(Botoes::MEIO, Modificadores::default(), 50.0, 0.0);
        assert_eq!(s.camera().alvo, alvo);
    }

    // Teste 10: com corte 3D que retira a chapa, a referência é a de trás.
    #[test]
    fn com_corte_que_retira_a_face_da_frente_a_referencia_e_a_de_tras() {
        // A face da frente está em y = 1.990 e a de trás em y = 2.100. O corte em y = 1.995 tira a
        // da frente; a de trás, vista pelo corte, é a tampa no plano: profundidade 2.005.
        let mut s = sessao_com(cena_com_chapa(1990.0, 110.0), camera_a(10.0));
        cortar_em_y(&mut s, 1995.0);
        let d = s.medir_profundidade((500.0, 400.0), false).unwrap();
        assert!((d - 2005.0).abs() < 1e-6, "a profundidade foi {d} mm");
    }

    // Teste 11: afastar logo depois de chegar a 1 mm funciona, tudo finito.
    #[test]
    fn afastar_logo_depois_de_chegar_a_1_mm_funciona() {
        let mut s = sessao_com(cena_com_chapa(1000.0, 18.0), camera_a(2000.0));
        for _ in 0..200 {
            s.aproximar_do_cursor(1.0, None);
            if s.camera().distancia <= DISTANCIA_MINIMA * 1.0001 {
                break;
            }
        }
        assert!(s.camera().distancia <= DISTANCIA_MINIMA * 1.0001);
        s.aproximar_do_cursor(-1.0, None);
        let c = *s.camera();
        assert!(c.distancia.is_finite() && c.distancia > DISTANCIA_MINIMA);
        assert!(todos_finitos(c.alvo) && todos_finitos(c.posicao()));
    }

    /// Uma parede de frente em y = 3.000 (vista de +Y), grande o bastante para cobrir a tela.
    fn parede_em_3000() -> MalhaMundo {
        let t = Transformacao::translacao(-10000.0, 3000.0, -10000.0);
        MalhaMundo::caixa_orientada(&t, 20000.0, 20.0, 20000.0, [1, 1, 1, 255])
    }

    fn com_objeto(cena: &mut CenaVista, nome: &str, malha: MalhaMundo) {
        cena.adicionar(
            ReferenciaObjeto::Decoracao { malha: Id::novo() },
            nome.into(),
            malha,
        );
    }

    fn centro_px() -> (f64, f64) {
        (LARGURA / 2.0, ALTURA / 2.0)
    }

    // Item 1: afastar invalida a medida. Depois de recuar até ficar atrás da chapa, a roda para a
    // frente não pode saltar para a parede (y = 3.000) por causa da medida guardada.
    #[test]
    fn afastar_nao_deixa_a_medida_antiga_tapar_o_cursor() {
        let mut cena = cena_com_chapa(1000.0, 18.0);
        com_objeto(&mut cena, "parede", parede_em_3000());
        // Olho em y = 1.100 olhando para +Y: a chapa (y = 1.000) está atrás dele.
        let mut camera = camera_a(10.0);
        camera.alvo = [0.0, 1110.0, 0.0];
        let mut s = sessao_com(cena, camera);
        assert!((olho(&s)[1] - 1100.0).abs() < 1e-6);
        for _ in 0..50 {
            if olho(&s)[1] < 1000.0 {
                break;
            }
            s.roda(-1.0, centro_px());
        }
        assert!(
            olho(&s)[1] < 1000.0,
            "o olho não recuou: y = {}",
            olho(&s)[1]
        );
        s.roda(1.0, centro_px());
        assert!(
            olho(&s)[1] < 1000.0,
            "a roda para a frente pulou a chapa: y = {}",
            olho(&s)[1]
        );
    }

    // Item 1, segundo caso: com o olho em y = 1.100 (como no teste de cima), afasta até ele ficar atrás de
    // y = 1.000 e desloca 100 px: a face da chapa sob o cursor anda 100 px.
    #[test]
    fn deslocar_depois_de_afastar_anda_com_a_face_sob_o_cursor() {
        let mut cena = cena_com_chapa(1000.0, 18.0);
        com_objeto(&mut cena, "parede", parede_em_3000());
        let mut camera = camera_a(10.0);
        camera.alvo = [0.0, 1110.0, 0.0];
        let mut s = sessao_com(cena, camera);
        assert!((olho(&s)[1] - 1100.0).abs() < 1e-6);
        for _ in 0..50 {
            if olho(&s)[1] < 1000.0 {
                break;
            }
            s.roda(-1.0, centro_px());
        }
        assert!(
            olho(&s)[1] < 1000.0,
            "o olho não recuou: y = {}",
            olho(&s)[1]
        );
        let ponto = [0.0, 1000.0, 0.0];
        let antes = pixel(&mut s, ponto);
        let mods = Modificadores {
            shift: true,
            ..Modificadores::default()
        };
        s.arrastar_camera(Botoes::MEIO, mods, 100.0, 0.0);
        let depois = pixel(&mut s, ponto);
        assert!(
            (depois.0 - antes.0 - 100.0).abs() < 0.5,
            "o ponto foi de {antes:?} para {depois:?}"
        );
    }

    // Item 2: com o corte em y = 1.995, o olho atravessa o plano e a chapa sem travar.
    #[test]
    fn com_corte_aproximar_atravessa_o_plano_e_a_chapa_sem_travar() {
        let mut s = sessao_com(cena_com_chapa(1990.0, 110.0), camera_a(10.0));
        cortar_em_y(&mut s, 1995.0);
        let mut ys = vec![olho(&s)[1]];
        for _ in 0..400 {
            s.roda(1.0, centro_px());
            ys.push(olho(&s)[1]);
        }
        let ultimo = *ys.last().unwrap();
        assert!(ultimo > 2100.0, "o olho parou em y = {ultimo}");
        for i in 0..ys.len().saturating_sub(60) {
            let anda = ys[i + 60] - ys[i];
            assert!(anda >= 1.0, "60 passos a partir de {i} andam {anda} mm");
        }
    }

    // Item 2: chapa inteira retirada pelo corte, com outra atrás: vale a de trás.
    #[test]
    fn chapa_inteira_retirada_deixa_ver_a_de_tras() {
        let mut cena = cena_com_chapa(1990.0, 110.0);
        let atras = Transformacao::translacao(-1000.0, 2500.0, -1000.0);
        com_objeto(
            &mut cena,
            "atras",
            MalhaMundo::caixa_orientada(&atras, 2000.0, 10.0, 2000.0, [1, 1, 1, 255]),
        );
        let mut s = sessao_com(cena, camera_a(10.0));
        // O corte fica com o que está acima de y = 2.200: a chapa (1.990 a 2.100) sai toda.
        cortar_em_y(&mut s, 2200.0);
        let d = s.medir_profundidade(centro_px(), false).unwrap();
        assert!((d - 2510.0).abs() < 1e-6, "a profundidade foi {d} mm");
    }

    // Item 4: uma linha solta a 500 mm, com parede a 4.000: um passo anda 75 mm.
    #[test]
    fn linha_solta_no_centro_conta_como_a_face_da_frente() {
        let mut cena = CenaVista::vazia();
        com_objeto(&mut cena, "parede", parede_em_3000());
        // Olho na origem; parede em y = 3.000 (passo de 450 mm). A linha fica em y = 500.
        let linha = MalhaMundo {
            posicoes: vec![[-10.0, 500.0, 0.0], [10.0, 500.0, 0.0]],
            ..Default::default()
        };
        cena.adicionar(
            ReferenciaObjeto::ModeloLivre { objeto: Id::novo() },
            "linha".into(),
            linha,
        );
        cena.objetos.last_mut().unwrap().soltas = vec![[0, 1]];
        let mut camera = camera_a(10.0);
        camera.alvo = [0.0, 10.0, 0.0];
        let mut s = sessao_com(cena, camera);
        let (frente, _, _) = s.camera().direcoes();
        let antes = olho(&s);
        s.aproximar_do_cursor(1.0, None);
        let passo = dot(subtrair(olho(&s), antes), frente);
        assert!((passo - 75.0).abs() < 1e-6, "o passo foi de {passo} mm");
    }

    // Item 4: a linha a 100 px do cursor não conta: vale a parede (passo de 600 mm, a 4.000).
    #[test]
    fn linha_solta_longe_do_cursor_nao_conta() {
        let mut cena = CenaVista::vazia();
        com_objeto(
            &mut cena,
            "parede",
            MalhaMundo::caixa_orientada(
                &Transformacao::translacao(-10000.0, 4000.0, -10000.0),
                20000.0,
                20.0,
                20000.0,
                [1, 1, 1, 255],
            ),
        );
        let linha = MalhaMundo {
            posicoes: vec![[-10.0, 500.0, 0.0], [10.0, 500.0, 0.0]],
            ..Default::default()
        };
        cena.adicionar(
            ReferenciaObjeto::ModeloLivre { objeto: Id::novo() },
            "linha".into(),
            linha,
        );
        cena.objetos.last_mut().unwrap().soltas = vec![[0, 1]];
        let mut camera = camera_a(10.0);
        camera.alvo = [0.0, 10.0, 0.0];
        let mut s = sessao_com(cena, camera);
        let (frente, _, _) = s.camera().direcoes();
        let antes = olho(&s);
        s.aproximar_do_cursor(1.0, Some((600.0, 400.0)));
        let passo = dot(subtrair(olho(&s), antes), frente);
        assert!((passo - 600.0).abs() < 1e-6, "o passo foi de {passo} mm");
    }

    // Item 5: o alvo está no vazio a 1.500 mm; o cursor acerta uma parede a 8.000 que não cobre o
    // centro. Depois da roda, girar põe o alvo na profundidade do antigo, não na da parede.
    #[test]
    fn girar_com_o_centro_vazio_volta_a_profundidade_do_alvo_antigo() {
        let mut cena = CenaVista::vazia();
        let parede = Transformacao::translacao(1000.0, 8000.0, -10000.0);
        com_objeto(
            &mut cena,
            "parede",
            MalhaMundo::caixa_orientada(&parede, 10000.0, 20.0, 20000.0, [1, 1, 1, 255]),
        );
        let mut camera = camera_a(1500.0);
        camera.alvo = [0.0, 1490.0, 0.0];
        let mut s = sessao_com(cena, camera);
        let alvo_antigo = s.camera().alvo;
        s.roda(1.0, (900.0, 400.0));
        let esperada = dot(subtrair(alvo_antigo, olho(&s)), s.camera().direcoes().0);
        s.arrastar_camera(Botoes::MEIO, Modificadores::default(), 10.0, 0.0);
        let distancia = dist(olho(&s), s.camera().alvo);
        assert!(
            (distancia - esperada).abs() < 1e-3,
            "o alvo ficou a {distancia} mm, e o antigo estava a {esperada} mm"
        );
        assert!(
            distancia < 3000.0,
            "o alvo foi para a parede: {distancia} mm"
        );
    }

    // Item 6: deslocar com o cursor fora do centro, sobre uma chapa mais perto que o fundo do centro.
    #[test]
    fn deslocar_com_o_cursor_fora_do_centro_anda_com_a_chapa_da_frente() {
        let mut cena = CenaVista::vazia();
        com_objeto(&mut cena, "fundo", parede_em_3000());
        // Chapa a 1.000 mm, de x = 200 a 1.000: o cursor (800, 400) acerta ela; o centro, o fundo.
        let chapa1 = Transformacao::translacao(200.0, 990.0, -1000.0);
        com_objeto(
            &mut cena,
            "chapa1",
            MalhaMundo::caixa_orientada(&chapa1, 800.0, 18.0, 2000.0, [10, 20, 30, 255]),
        );
        let mut s = sessao_com(cena, camera_a(10.0));
        let (w, h) = (LARGURA, ALTURA);
        let ndc = (2.0 * 800.0 / w - 1.0, 1.0 - 2.0 * 400.0 / h);
        let raio = s.camera().raio_do_cursor(ndc, w / h);
        let ponto = somar(raio.origem, escalar(raio.direcao, 1000.0));
        let mods = Modificadores {
            shift: true,
            ..Modificadores::default()
        };
        let antes = pixel(&mut s, ponto);
        s.arrastar_camera_em((800.0, 400.0), Botoes::MEIO, mods, 100.0, 0.0);
        let depois = pixel(&mut s, ponto);
        assert!(
            (depois.0 - antes.0 - 100.0).abs() < 0.5 && (depois.1 - antes.1).abs() < 0.5,
            "o ponto foi de {antes:?} para {depois:?}"
        );
    }

    // Item 6: um segundo arrasto, depois de comecar_arrasto_da_camera, sobre outra peça mede de novo.
    #[test]
    fn segundo_arrasto_mede_de_novo_sobre_outra_peca() {
        let mut cena = CenaVista::vazia();
        com_objeto(&mut cena, "fundo", parede_em_3000());
        let chapa1 = Transformacao::translacao(200.0, 990.0, -1000.0);
        com_objeto(
            &mut cena,
            "chapa1",
            MalhaMundo::caixa_orientada(&chapa1, 800.0, 18.0, 2000.0, [10, 20, 30, 255]),
        );
        // Outra peça à frente, a 2.500 mm, à esquerda: o cursor (200, 400) acerta ela.
        let chapa2 = Transformacao::translacao(-1000.0, 2490.0, -1000.0);
        com_objeto(
            &mut cena,
            "chapa2",
            MalhaMundo::caixa_orientada(&chapa2, 1000.0, 18.0, 2000.0, [10, 20, 30, 255]),
        );
        let mut s = sessao_com(cena, camera_a(10.0));
        let mods = Modificadores {
            shift: true,
            ..Modificadores::default()
        };
        s.arrastar_camera_em((800.0, 400.0), Botoes::MEIO, mods, 20.0, 0.0);
        s.comecar_arrasto_da_camera();
        let ndc = (2.0 * 200.0 / LARGURA - 1.0, 1.0 - 2.0 * 400.0 / ALTURA);
        let raio = s.camera().raio_do_cursor(ndc, LARGURA / ALTURA);
        let ponto = somar(raio.origem, escalar(raio.direcao, 2500.0));
        let antes = pixel(&mut s, ponto);
        s.arrastar_camera_em((200.0, 400.0), Botoes::MEIO, mods, 50.0, 0.0);
        let depois = pixel(&mut s, ponto);
        assert!(
            (depois.0 - antes.0 - 50.0).abs() < 0.5,
            "o ponto da segunda peça foi de {antes:?} para {depois:?}"
        );
    }

    // Item 7: custo. Uma medição com ~3 milhões de triângulos, à frente do olho, em menos de 250 ms.
    #[test]
    #[cfg_attr(
        debug_assertions,
        ignore = "rodada diária: mede a velocidade em release"
    )]
    fn uma_medicao_com_tres_milhoes_de_triangulos_cabe_em_250_ms() {
        // Grade de 1.225 x 1.225 quadrados (2 triângulos cada): 3.001.250 triângulos, em y = 2.000.
        const N: usize = 1225;
        let mut posicoes = Vec::with_capacity((N + 1) * (N + 1));
        for j in 0..=N {
            for i in 0..=N {
                posicoes.push([-612.5 + i as f64, 2000.0, -612.5 + j as f64]);
            }
        }
        let mut triangulos = Vec::with_capacity(2 * N * N);
        for j in 0..N {
            for i in 0..N {
                let a = (j * (N + 1) + i) as u32;
                let c = a + (N + 1) as u32;
                triangulos.push([a, c, a + 1]);
                triangulos.push([a + 1, c, c + 1]);
            }
        }
        let cores = vec![[10, 20, 30, 255]; triangulos.len()];
        let malha = MalhaMundo {
            posicoes,
            triangulos,
            cores,
            ..Default::default()
        };
        let mut cena = CenaVista::vazia();
        com_objeto(&mut cena, "grade", malha);
        let mut s = sessao_com(cena, camera_a(10.0));
        let inicio = std::time::Instant::now();
        let d = s.medir_profundidade(centro_px(), false);
        let tempo = inicio.elapsed();
        eprintln!("medição com 3.001.250 triângulos: {tempo:?}");
        assert!(d.is_some_and(|d| (d - 2010.0).abs() < 1e-6), "medida {d:?}");
        assert!(tempo.as_millis() < 250, "a medição levou {tempo:?}");
    }

    fn parede_em_4000() -> MalhaMundo {
        let t = Transformacao::translacao(-10000.0, 4000.0, -10000.0);
        MalhaMundo::caixa_orientada(&t, 20000.0, 20.0, 20000.0, [1, 1, 1, 255])
    }

    /// Uma linha solta de modelo livre entre dois pontos (mm), ligada por uma aresta sem face.
    fn com_linha(cena: &mut CenaVista, a: V3, b: V3) {
        let linha = MalhaMundo {
            posicoes: vec![a, b],
            ..Default::default()
        };
        cena.adicionar(
            ReferenciaObjeto::ModeloLivre { objeto: Id::novo() },
            "linha".into(),
            linha,
        );
        cena.objetos.last_mut().unwrap().soltas = vec![[0, 1]];
    }

    // Item A: olho a 0,93 mm da tampa do corte (o olho do lado retirado): a medição sai na tampa, e a
    // âncora vai para 1 mm, sem passar.
    #[test]
    fn tampa_a_93_centesimos_de_mm_conta_e_a_ancora_vai_a_1_mm() {
        // Chapa de 1.000 a 1.018. O corte em y = 1.005 tira a face da frente; a de trás, vista pelo corte, é a
        // tampa. O olho está em y = 1.004,07: a tampa fica a 0,93 mm.
        let cena = cena_com_chapa(1000.0, 18.0);
        let mut camera = camera_a(1.0);
        camera.alvo = [0.0, 1005.07, 0.0];
        let mut s = sessao_com(cena, camera);
        cortar_em_y(&mut s, 1005.0);
        let d = s.medir_profundidade(centro_px(), false).unwrap();
        assert!((d - 0.93).abs() < 1e-6, "a tampa deu {d} mm");
        s.ancorar_no_cursor(centro_px(), false);
        s.arrastar_camera(Botoes::MEIO, Modificadores::default(), 10.0, 0.0);
        assert!((s.camera().distancia - 1.0).abs() < 1e-9);
    }

    // Item A: linha solta a 0,93 mm do olho, com parede a 4.000 mm: a medição sai na linha.
    #[test]
    fn linha_a_93_centesimos_de_mm_conta_e_a_ancora_vai_a_1_mm() {
        let mut cena = CenaVista::vazia();
        com_objeto(&mut cena, "parede", parede_em_4000());
        com_linha(&mut cena, [-10.0, 0.93, 0.0], [10.0, 0.93, 0.0]);
        let mut camera = camera_a(1.0);
        camera.alvo = [0.0, 1.0, 0.0];
        let mut s = sessao_com(cena, camera);
        let d = s.medir_profundidade(centro_px(), false).unwrap();
        assert!((d - 0.93).abs() < 1e-6, "a linha deu {d} mm");
        s.ancorar_no_cursor(centro_px(), false);
        s.arrastar_camera(Botoes::MEIO, Modificadores::default(), 10.0, 0.0);
        assert!((s.camera().distancia - 1.0).abs() < 1e-9);
    }

    // Item A: aproximar da linha solta com passos de 1, sem travar: passa dela (a parede leva adiante).
    #[test]
    fn aproximar_atravessa_a_linha_sem_travar() {
        let mut cena = CenaVista::vazia();
        com_objeto(&mut cena, "parede", parede_em_4000());
        com_linha(&mut cena, [-10.0, 500.0, 0.0], [10.0, 500.0, 0.0]);
        let mut camera = camera_a(10.0);
        camera.alvo = [0.0, 10.0, 0.0];
        let mut s = sessao_com(cena, camera);
        let mut ys = vec![olho(&s)[1]];
        for _ in 0..600 {
            s.roda(1.0, centro_px());
            ys.push(olho(&s)[1]);
        }
        let ultimo = *ys.last().unwrap();
        assert!(ultimo > 500.0, "o olho parou em y = {ultimo}");
        for i in 0..ys.len().saturating_sub(60) {
            let anda = ys[i + 60] - ys[i];
            assert!(anda >= 1.0, "60 passos a partir de {i} andam {anda} mm");
        }
    }

    // Item B: linha de 200 a 4.000 mm de profundidade, com o cursor no meio dela na tela: a profundidade é
    // 2·200·4.000 / 4.200 = 380,952 mm (a tela é linear em 1/profundidade, não na distância).
    #[test]
    fn linha_obliqua_no_meio_da_tela_acha_a_profundidade_certa() {
        let mut cena = CenaVista::vazia();
        com_linha(&mut cena, [-100.0, 200.0, 0.0], [-100.0, 4000.0, 0.0]);
        let mut camera = camera_a(10.0);
        camera.alvo = [0.0, 10.0, 0.0];
        let mut s = sessao_com(cena, camera);
        let pa = pixel(&mut s, [-100.0, 200.0, 0.0]);
        let pb = pixel(&mut s, [-100.0, 4000.0, 0.0]);
        let meio = ((pa.0 + pb.0) / 2.0, (pa.1 + pb.1) / 2.0);
        let d = s.medir_profundidade(meio, false).unwrap();
        assert!((d - 380.952).abs() < 0.01, "a profundidade foi {d} mm");
    }

    // Item B: linha com uma ponta atrás do olho e o cursor sobre ela (no ponto a 500 mm): usa a linha, não a parede.
    #[test]
    fn linha_com_uma_ponta_atras_do_olho_e_o_cursor_sobre_ela_usa_a_linha() {
        let mut cena = CenaVista::vazia();
        com_objeto(&mut cena, "parede", parede_em_4000());
        // A ponta (-100, -50, 0) está atrás do olho (na origem); a outra, (-100, 1.000, 0), está à frente.
        com_linha(&mut cena, [-100.0, -50.0, 0.0], [-100.0, 1000.0, 0.0]);
        let mut camera = camera_a(10.0);
        camera.alvo = [0.0, 10.0, 0.0];
        let mut s = sessao_com(cena, camera);
        let sobre_a_linha = pixel(&mut s, [-100.0, 500.0, 0.0]);
        let d = s.medir_profundidade(sobre_a_linha, false).unwrap();
        assert!(
            (d - 500.0).abs() < 1e-3,
            "a profundidade foi {d} mm (a parede é a 4.000)"
        );
    }
}
